//! `ferrolex analyze`

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ferralk::ferralk_glob::{Pattern, PatternError, PatternOptions, path_bytes};
use ferralk::{ErrorPolicy, Verdict, WalkEntry, WalkEntryKind, WalkOptions, Walker};
use ferrolex_code::{
    Analyzer, CommentSyntax, DirectiveDiagnostic, DirectiveProblem, Document, Finding,
    ProjectConfig,
};
use ferrolex_core::{Completeness, Dictionary, Suggestions};
use ferrolex_suggest::{SuggestOptions, Suggester};
use serde_json::json;

use crate::args::{AnalyzeCommand, OutputFormat};
use crate::commands::suggest::completeness_code;
use crate::error::CliError;
use crate::output::{LineIndex, Report, RunOutcome};
use crate::sources::load_dictionaries;

const MAX_ANALYSIS_SUGGESTION_CACHE_ENTRIES: usize = 4_096;

fn load_project_config(command: &AnalyzeCommand) -> Result<Option<ProjectConfig>, CliError> {
    command
        .config_path
        .as_ref()
        .map(|config_path| {
            let text =
                fs::read_to_string(config_path).map_err(|source| CliError::ReadProjectConfig {
                    path: config_path.clone(),
                    source,
                })?;
            ProjectConfig::from_text(&text).map_err(|source| CliError::ProjectConfig {
                path: config_path.clone(),
                source,
            })
        })
        .transpose()
}

pub(crate) fn analyze(command: &AnalyzeCommand) -> Result<RunOutcome, CliError> {
    let project = load_project_config(command)?;
    let mut sources = command.sources.clone();
    if let Some(project) = &project {
        let base = command
            .config_path
            .as_ref()
            .and_then(|path| path.parent())
            .unwrap_or(Path::new("."));
        sources
            .dictionary_paths
            .extend(project.dictionary_paths().map(|path| base.join(path)));
        sources.compiled_paths.extend(
            project
                .compiled_dictionary_paths()
                .map(|path| base.join(path)),
        );
        sources
            .hunspell_affix_paths
            .extend(project.hunspell_paths().map(|path| base.join(path)));
    }
    let dictionary = load_dictionaries(&sources, "analyze")?;
    let mut builder = Analyzer::builder(&dictionary);
    let mut include_patterns = command.include_patterns.clone();
    let mut exclude_patterns = command.exclude_patterns.clone();
    let project_comment_syntax = project.as_ref().and_then(ProjectConfig::comment_syntax);
    if let Some(config) = &project {
        builder =
            builder
                .project_config(config)
                .map_err(|source| CliError::ApplyProjectConfig {
                    path: command
                        .config_path
                        .clone()
                        .expect("project has a config path"),
                    source,
                })?;
        include_patterns.extend(config.include_patterns().map(str::to_owned));
        exclude_patterns.extend(config.exclude_patterns().map(str::to_owned));
    }
    let analyzer = builder.build();
    let paths = analysis_paths(
        &command.path,
        &include_patterns,
        &exclude_patterns,
        command.respect_ignore_files,
    )?;
    let mut suggestion_engine = command
        .suggest
        .then(|| AnalysisSuggestionEngine::new(&dictionary));
    let mut has_diagnostic = false;
    let mut stopped_searches = 0_usize;
    let mut report = Report::new(command.output_format);
    for path in paths {
        let Some(source) = read_analysis_source(&path)? else {
            continue;
        };
        let line_index = LineIndex::new(&source);
        let document = analysis_document(
            &source,
            &path,
            command.comment_syntax.as_ref(),
            project_comment_syntax.as_ref(),
        );
        let analysis = analyzer.check(&document);
        for finding in analysis.findings() {
            let position = line_index.line_and_column(&source, finding.range().start);
            let suggestions = suggestion_engine
                .as_mut()
                .map(|engine| engine.suggestions(finding));
            if suggestions
                .as_ref()
                .is_some_and(|suggestions| suggestions.completeness != Completeness::Complete)
            {
                stopped_searches += 1;
            }
            report_analysis_finding(&mut report, &path, position, finding, suggestions.as_ref())?;
            has_diagnostic = true;
        }
        for diagnostic in analysis.directive_diagnostics() {
            let position = line_index.line_and_column(&source, diagnostic.range().start);
            report_directive_diagnostic(&mut report, &path, position, diagnostic)?;
            has_diagnostic = true;
        }
        report.flush()?;
    }
    if stopped_searches > 0 && command.output_format == OutputFormat::Text {
        eprintln!(
            "the search for suggestions stopped at the time limit for {stopped_searches} findings; `ferrolex suggest` with a higher `--time-limit` may find more"
        );
    }
    Ok(if has_diagnostic {
        RunOutcome::Misspelled
    } else {
        RunOutcome::Success
    })
}

fn report_directive_diagnostic(
    report: &mut Report,
    path: &Path,
    (line, column): (usize, usize),
    diagnostic: &DirectiveDiagnostic,
) -> Result<(), CliError> {
    match report.format {
        OutputFormat::Text => report.write(format_args!(
            "{}:{line}:{column}: malformed directive: {:?}",
            path.display(),
            diagnostic.problem()
        )),
        OutputFormat::Json => report.write(json!({
            "type": "finding",
            "kind": "directive",
            "command": "analyze",
            "path": path.display().to_string(),
            "line": line,
            "column": column,
            "problem": directive_problem_code(diagnostic.problem()),
        })),
    }
}

pub(crate) fn read_analysis_source(path: &Path) -> Result<Option<String>, CliError> {
    match fs::read_to_string(path) {
        Ok(source) => Ok(Some(source)),
        Err(source) if source.kind() == io::ErrorKind::InvalidData => {
            eprintln!("warning: skipping non-UTF-8 input '{}'", path.display());
            Ok(None)
        }
        Err(source) => Err(CliError::ReadInput {
            path: path.to_path_buf(),
            source,
        }),
    }
}

pub(crate) fn analysis_document<'source>(
    source: &'source str,
    path: &Path,
    command_syntax: Option<&CommentSyntax>,
    project_syntax: Option<&CommentSyntax>,
) -> Document<'source> {
    let syntax = command_syntax
        .or(project_syntax)
        .cloned()
        .unwrap_or_else(|| comment_syntax_for_path(path));
    Document::new(source).with_comment_syntax(syntax)
}

pub(crate) fn comment_syntax_for_path(path: &Path) -> CommentSyntax {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some(
            "rs" | "c" | "cc" | "cpp" | "h" | "hpp" | "java" | "js" | "jsx" | "ts" | "tsx" | "go"
            | "swift" | "kt",
        ) => CommentSyntax::line("//"),
        Some("py" | "rb" | "sh" | "bash" | "zsh" | "yaml" | "yml" | "toml") => {
            CommentSyntax::line("#")
        }
        Some("sql" | "lua" | "hs") => CommentSyntax::line("--"),
        Some("md" | "markdown" | "html" | "htm" | "xml") => CommentSyntax::Html,
        _ => CommentSyntax::None,
    }
}

pub(crate) fn analysis_paths(
    path: &Path,
    include_patterns: &[String],
    exclude_patterns: &[String],
    respect_ignore_files: bool,
) -> Result<Vec<PathBuf>, CliError> {
    let metadata = fs::metadata(path).map_err(|source| CliError::ReadInput {
        path: path.to_path_buf(),
        source,
    })?;
    if metadata.is_file() {
        return Ok(vec![path.to_path_buf()]);
    }
    let includes = include_patterns
        .iter()
        .map(|pattern| compile_include(path, pattern))
        .collect::<Result<Vec<_>, _>>()?;
    let mut walker = Walker::new(path)
        .respect_git_ignore(respect_ignore_files)
        .error_policy(ErrorPolicy::Abort)
        .options(WalkOptions::default().sort(true));
    for pattern in exclude_patterns {
        walker
            .try_exclude(pattern)
            .map_err(|source| invalid_glob(pattern, source))?;
    }
    // The walker itself gets no includes: with them it would still enter an
    // excluded directory, and it would not offer other directories for pruning.
    let result = walker
        .visit(|entry| match entry.kind() {
            WalkEntryKind::Directory if is_vcs_metadata_directory(entry) => Verdict::Prune,
            WalkEntryKind::File
                if includes.is_empty()
                    || includes.iter().any(|include| {
                        include.is_match_glob_path(path_bytes(entry.relative_path()))
                    }) =>
            {
                Verdict::Keep
            }
            _ => Verdict::Skip,
        })
        .map_err(CliError::WalkInput)?;
    let (entries, _) = result.into_parts();
    Ok(entries.into_iter().map(WalkEntry::into_path).collect())
}

fn compile_include(root: &Path, pattern: &str) -> Result<Pattern, CliError> {
    // The walker rejects patterns that can never match, such as `!src/**`.
    Walker::new(root)
        .include(pattern)
        .and_then(|_| Pattern::compile(pattern, PatternOptions::walker().match_hidden(true)))
        .map_err(|source| invalid_glob(pattern, source))
}

fn is_vcs_metadata_directory(directory: &WalkEntry) -> bool {
    directory
        .basename()
        .and_then(OsStr::to_str)
        .is_some_and(|name| matches!(name, ".git" | ".hg" | ".svn"))
}

fn invalid_glob(pattern: &str, source: PatternError) -> CliError {
    CliError::InvalidGlob {
        pattern: pattern.to_owned(),
        source,
    }
}

fn report_analysis_finding(
    report: &mut Report,
    path: &Path,
    (line, column): (usize, usize),
    finding: &Finding<'_>,
    suggestions: Option<&Suggestions>,
) -> Result<(), CliError> {
    let word = finding.word();
    let replacements = suggestions.map_or(&[][..], |suggestions| &suggestions.words);
    match report.format {
        OutputFormat::Text => {
            let path = path.display();
            report.write(format_args!("{path}:{line}:{column}: misspelled: {word}"))?;
            for replacement in replacements {
                report.write(format_args!(
                    "{path}:{line}:{column}: suggestion: {replacement}"
                ))?;
            }
            Ok(())
        }
        OutputFormat::Json => {
            let mut record = json!({
                "type": "finding",
                "kind": "spelling",
                "command": "analyze",
                "path": path.display().to_string(),
                "line": line,
                "column": column,
                "word": word,
                "suggestions": replacements,
            });
            if let Some(suggestions) = suggestions {
                record["completeness"] = completeness_code(suggestions.completeness).into();
            }
            report.write(record)
        }
    }
}

/// Finds suggestions for words that may occur many times.
pub(crate) struct AnalysisSuggestionEngine<'dictionary, D: ?Sized> {
    suggester: Suggester<'dictionary, D>,
    cache: HashMap<String, Suggestions>,
}

impl<'dictionary, D: Dictionary + ?Sized> AnalysisSuggestionEngine<'dictionary, D> {
    pub(crate) fn new(dictionary: &'dictionary D) -> Self {
        let options = SuggestOptions {
            max_results: Some(3),
            ..SuggestOptions::default()
        };
        Self {
            suggester: Suggester::new(dictionary, options),
            cache: HashMap::new(),
        }
    }

    pub(crate) fn suggestions(&mut self, finding: &Finding<'_>) -> Suggestions {
        let mut suggestions = self.base_suggestions(finding.word());
        for word in &mut suggestions.words {
            if let Some(identifier) = finding.whole_identifier_suggestion(word) {
                *word = identifier;
            }
        }
        suggestions
    }

    pub(crate) fn base_suggestions(&mut self, word: &str) -> Suggestions {
        if let Some(suggestions) = self.cache.get(word) {
            return suggestions.clone();
        }
        let suggestions = self.suggester.suggest(word);
        if self.cache.len() < MAX_ANALYSIS_SUGGESTION_CACHE_ENTRIES {
            self.cache.insert(word.to_owned(), suggestions.clone());
        }
        suggestions
    }
}

pub(crate) const fn directive_problem_code(problem: DirectiveProblem) -> &'static str {
    match problem {
        DirectiveProblem::MissingIgnoredWords => "missing-ignored-words",
        DirectiveProblem::UnexpectedArguments => "unexpected-arguments",
        DirectiveProblem::UnknownDirective => "unknown-directive",
        _ => "unsupported",
    }
}
