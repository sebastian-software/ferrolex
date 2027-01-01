//! `ferrolex analyze`

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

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
use crate::parallel::{for_each_in_order, thread_count};
use crate::sources::{Purpose, load_dictionaries};

const MAX_ANALYSIS_SUGGESTION_CACHE_ENTRIES: usize = 4_096;

fn load_project_config(command: &AnalyzeCommand) -> Result<Option<ProjectConfig>, CliError> {
    command
        .config
        .as_ref()
        .map(|path| {
            let text = fs::read_to_string(path).map_err(CliError::read(path))?;
            text.parse().map_err(|source| CliError::ProjectConfig {
                path: path.clone(),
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
            .config
            .as_ref()
            .and_then(|path| path.parent())
            .unwrap_or(Path::new("."));
        sources
            .word_lists
            .extend(project.dictionary_paths().map(|path| base.join(path)));
        sources.compiled.extend(
            project
                .compiled_dictionary_paths()
                .map(|path| base.join(path)),
        );
        sources
            .hunspell
            .extend(project.hunspell_paths().map(|path| base.join(path)));
    }
    let purpose = if command.suggest {
        Purpose::Suggestions
    } else {
        Purpose::Recognition
    };
    let dictionary = load_dictionaries(&sources, purpose)?;
    let mut builder = Analyzer::builder(&dictionary);
    let mut include_patterns = command.include.clone();
    let mut exclude_patterns = command.exclude.clone();
    let comment_syntax = command
        .comment_syntax()
        .or_else(|| project.as_ref()?.comment_syntax());
    if let Some(config) = &project {
        builder = builder
            .project_config(config)
            .map_err(|source| CliError::IgnorePattern {
                path: command.config.clone().expect("project has a config path"),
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
        !command.no_ignore,
    )?;
    let files = FileAnalyzer {
        analyzer,
        comment_syntax,
        suggestion_engine: command
            .suggest
            .then(|| AnalysisSuggestionEngine::new(&dictionary)),
        format: command.format,
    };
    let mut has_diagnostic = false;
    let mut stopped_searches = 0_usize;
    let mut report = Report::new(command.format);
    for_each_in_order(
        &paths,
        thread_count(),
        |path| files.analyze(path),
        |path, analysis| {
            let Some(analysis) = analysis? else {
                eprintln!("warning: skipping non-UTF-8 input '{}'", path.display());
                return Ok(());
            };
            has_diagnostic |= analysis.has_diagnostic;
            stopped_searches += analysis.stopped_searches;
            report.append(&analysis.report)?;
            report.flush()
        },
    )?;
    if stopped_searches > 0 && command.format == OutputFormat::Text {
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

/// Finds the misspelled words in one file after another, also on several threads.
struct FileAnalyzer<'dictionary> {
    analyzer: Analyzer<'dictionary>,
    comment_syntax: Option<CommentSyntax>,
    suggestion_engine: Option<AnalysisSuggestionEngine<'dictionary>>,
    format: OutputFormat,
}

struct FileAnalysis {
    report: Report<Vec<u8>>,
    has_diagnostic: bool,
    /// How many searches for suggestions reached the time limit.
    stopped_searches: usize,
}

impl FileAnalyzer<'_> {
    /// Returns nothing if the file does not contain text.
    fn analyze(&self, path: &Path) -> Result<Option<FileAnalysis>, CliError> {
        let Some(source) = read_analysis_source(path)? else {
            return Ok(None);
        };
        let mut report = Report::in_memory(self.format);
        let mut has_diagnostic = false;
        let mut stopped_searches = 0;
        let line_index = LineIndex::new(&source);
        let comment_syntax = self
            .comment_syntax
            .clone()
            .unwrap_or_else(|| comment_syntax_for_path(path));
        let document = Document::new(&source).with_comment_syntax(comment_syntax);
        let analysis = self.analyzer.check(&document);
        for finding in analysis.findings() {
            let position = line_index.line_and_column(&source, finding.range().start);
            let suggestions = self
                .suggestion_engine
                .as_ref()
                .map(|engine| engine.suggestions(finding, &source));
            if suggestions
                .as_ref()
                .is_some_and(|suggestions| suggestions.completeness != Completeness::Complete)
            {
                stopped_searches += 1;
            }
            report_analysis_finding(&mut report, path, position, finding, suggestions.as_ref())?;
            has_diagnostic = true;
        }
        for diagnostic in analysis.directive_diagnostics() {
            let position = line_index.line_and_column(&source, diagnostic.range().start);
            report_directive_diagnostic(&mut report, path, position, diagnostic)?;
            has_diagnostic = true;
        }
        Ok(Some(FileAnalysis {
            report,
            has_diagnostic,
            stopped_searches,
        }))
    }
}

fn report_directive_diagnostic(
    report: &mut Report<Vec<u8>>,
    path: &Path,
    (line, column): (usize, usize),
    diagnostic: &DirectiveDiagnostic,
) -> Result<(), CliError> {
    match report.format {
        OutputFormat::Text => report.write(format_args!(
            "{}:{line}:{column}: malformed directive: {}",
            path.display(),
            directive_problem_code(diagnostic.problem())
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

/// Returns nothing if the file is not in UTF-8.
fn read_analysis_source(path: &Path) -> Result<Option<String>, CliError> {
    match fs::read_to_string(path) {
        Ok(source) => Ok(Some(source)),
        Err(source) if source.kind() == io::ErrorKind::InvalidData => Ok(None),
        Err(source) => Err(CliError::read(path)(source)),
    }
}

fn comment_syntax_for_path(path: &Path) -> CommentSyntax {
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

fn analysis_paths(
    path: &Path,
    include_patterns: &[String],
    exclude_patterns: &[String],
    respect_ignore_files: bool,
) -> Result<Vec<PathBuf>, CliError> {
    let metadata = fs::metadata(path).map_err(CliError::read(path))?;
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
        .map_err(CliError::Walk)?;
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
    CliError::Pattern {
        pattern: pattern.to_owned(),
        source,
    }
}

fn report_analysis_finding(
    report: &mut Report<Vec<u8>>,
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

// Only bridge horizontal whitespace. Never look through punctuation or
// across a line break to find a more distant neighbor.
fn neighbors(source: &str, range: std::ops::Range<usize>) -> (Option<&str>, Option<&str>) {
    let before = &source[..range.start];
    let after = &source[range.end..];
    let left = before.trim_end_matches([' ', '\t']);
    let right = after.trim_start_matches([' ', '\t']);
    let boundary = |c: char| !c.is_alphabetic() && !matches!(c, '\'' | '’');
    let valid = |word: &&str| !word.is_empty() && word.len() <= 256;
    let previous = left
        .rsplit(boundary)
        .next()
        .filter(valid)
        .filter(|_| left.len() < before.len());
    let next = right
        .split(boundary)
        .next()
        .filter(valid)
        .filter(|_| right.len() < after.len());
    (previous, next)
}

/// Finds suggestions for words that may occur many times.
struct AnalysisSuggestionEngine<'dictionary> {
    suggester: Suggester<'dictionary>,
    uses_context: bool,
    cache: Mutex<HashMap<SuggestionKey, Suggestions>>,
}

/// A word and its neighbors.
type SuggestionKey = (String, Option<String>, Option<String>);

impl<'dictionary> AnalysisSuggestionEngine<'dictionary> {
    fn new(dictionary: &'dictionary dyn Dictionary) -> Self {
        let options = SuggestOptions::default().with_max_results(3);
        Self {
            suggester: Suggester::new(dictionary, options),
            uses_context: dictionary
                .as_suggestion_source()
                .is_some_and(ferrolex_core::SuggestionSource::uses_context),
            cache: Mutex::default(),
        }
    }

    fn suggestions(&self, finding: &Finding<'_>, source: &str) -> Suggestions {
        let (previous, next) =
            if self.uses_context && finding.class() == ferrolex_code::TokenClass::NaturalWord {
                neighbors(source, finding.range())
            } else {
                (None, None)
            };
        let mut suggestions = self.base_suggestions(finding.word(), previous, next);
        for word in &mut suggestions.words {
            if let Some(identifier) = finding.whole_identifier_suggestion(word) {
                *word = identifier;
            }
        }
        suggestions
    }

    fn base_suggestions(
        &self,
        word: &str,
        previous: Option<&str>,
        next: Option<&str>,
    ) -> Suggestions {
        let key = (
            word.to_owned(),
            previous.map(str::to_owned),
            next.map(str::to_owned),
        );
        if let Some(suggestions) = self.cache().get(&key) {
            return suggestions.clone();
        }
        // Other threads can use the cache during the search.
        let suggestions = self.suggester.suggest_with_context(word, previous, next);
        let mut cache = self.cache();
        if cache.len() < MAX_ANALYSIS_SUGGESTION_CACHE_ENTRIES {
            cache.insert(key, suggestions.clone());
        }
        suggestions
    }

    fn cache(&self) -> MutexGuard<'_, HashMap<SuggestionKey, Suggestions>> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

const fn directive_problem_code(problem: DirectiveProblem) -> &'static str {
    match problem {
        DirectiveProblem::MissingIgnoredWords => "missing-ignored-words",
        DirectiveProblem::UnexpectedArguments => "unexpected-arguments",
        DirectiveProblem::UnknownDirective => "unknown-directive",
        _ => "unsupported",
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use ferrolex_core::{SuggestionSource, WordList};
    use tempfile::TempDir;

    use super::*;

    /// Suggests "receive" for everything, always too late, and counts how often it is asked.
    #[derive(Debug)]
    struct CountingDictionary {
        searches: AtomicUsize,
    }

    impl Dictionary for CountingDictionary {
        fn contains(&self, _word: &str) -> bool {
            false
        }

        fn as_suggestion_source(&self) -> Option<&dyn SuggestionSource> {
            Some(self)
        }
    }

    impl SuggestionSource for CountingDictionary {
        fn suggest_within(&self, _word: &str, _time_limit: Option<Duration>) -> Suggestions {
            self.searches.fetch_add(1, Ordering::Relaxed);
            Suggestions::new(vec!["receive".to_owned()], Completeness::TimeLimitReached)
        }
    }

    #[test]
    fn chooses_comment_presets_from_file_extensions() {
        assert_eq!(
            comment_syntax_for_path(Path::new("lib.rs")),
            CommentSyntax::line("//")
        );
        assert_eq!(
            comment_syntax_for_path(Path::new("query.sql")),
            CommentSyntax::line("--")
        );
        assert_eq!(
            comment_syntax_for_path(Path::new("README.md")),
            CommentSyntax::Html
        );
        assert_eq!(
            comment_syntax_for_path(Path::new("words.txt")),
            CommentSyntax::None
        );
    }

    #[test]
    fn context_respects_sentence_and_line_boundaries() {
        assert_eq!(
            super::neighbors("A cet sleeps.", 2..5),
            (Some("A"), Some("sleeps"))
        );
        assert_eq!(super::neighbors("A. cet\nsleeps", 3..6), (None, None));
        assert_eq!(super::neighbors("cet, please", 0..3), (None, None));
    }

    #[test]
    fn analysis_suggestion_engine_memoizes_repeated_words() {
        let dictionary = CountingDictionary {
            searches: AtomicUsize::new(0),
        };
        let engine = AnalysisSuggestionEngine::new(&dictionary);

        // The second answer also has to tell that the search was not complete.
        for _ in 0..2 {
            let suggestions = engine.base_suggestions("recieve", None, None);
            assert_eq!(suggestions.words, ["receive"]);
            assert_eq!(suggestions.completeness, Completeness::TimeLimitReached);
        }
        assert_eq!(dictionary.searches.load(Ordering::Relaxed), 1);
        engine.base_suggestions("recieve", Some("will"), None);
        engine.base_suggestions("recieve", None, Some("mail"));
        assert_eq!(dictionary.searches.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn cached_analysis_suggestions_keep_identifier_context() {
        let dictionary = WordList::new(["Account", "Authentication", "OAuth", "Provider"])
            .expect("test words are valid");
        let analyzer = Analyzer::builder(&dictionary).build();
        let source = "OAuthAuthentcationProvider AccountAuthentcationProvider";
        let analysis = analyzer.check(&Document::new(source));
        let engine = AnalysisSuggestionEngine::new(&dictionary);

        assert_eq!(analysis.findings().len(), 2);
        assert_eq!(
            engine.suggestions(&analysis.findings()[0], source).words,
            ["OAuthAuthenticationProvider"]
        );
        assert_eq!(
            engine.suggestions(&analysis.findings()[1], source).words,
            ["AccountAuthenticationProvider"]
        );
    }

    /// Creates `files` below a temporary directory and returns the relative paths
    /// that `analyze` selects from it.
    fn selected_files(
        files: &[(&str, &str)],
        includes: &[&str],
        excludes: &[&str],
        respect_ignore_files: bool,
    ) -> Vec<String> {
        let directory = TempDir::new().expect("the directory is created");
        for (file, contents) in files {
            let path = directory.path().join(file);
            fs::create_dir_all(path.parent().expect("a file has a parent"))
                .expect("the temporary directory is writable");
            fs::write(path, contents).expect("the temporary directory is writable");
        }
        let owned =
            |patterns: &[&str]| patterns.iter().map(ToString::to_string).collect::<Vec<_>>();
        analysis_paths(
            directory.path(),
            &owned(includes),
            &owned(excludes),
            respect_ignore_files,
        )
        .expect("the patterns are valid and the files are readable")
        .iter()
        .map(|path| {
            path.strip_prefix(directory.path())
                .expect("selected files are below the root")
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect()
    }

    #[test]
    fn analyze_selects_files_with_root_relative_globs() {
        let files = [
            ("lib.rs", ""),
            ("src/main.rs", ""),
            ("src/notes.md", ""),
            (".config/tool.rs", ""),
            ("target/debug/build.rs", ""),
            ("crates/app/target/out.rs", ""),
        ];

        assert_eq!(
            selected_files(&files, &["**/*.rs"], &["target/**"], true),
            [
                ".config/tool.rs",
                "crates/app/target/out.rs",
                "lib.rs",
                "src/main.rs"
            ]
        );
        assert_eq!(selected_files(&files, &["*.rs"], &[], true), ["lib.rs"]);
        assert_eq!(
            selected_files(&files, &["**/*.rs"], &["**/target", ".*/**"], true),
            ["lib.rs", "src/main.rs"]
        );
        assert_eq!(
            selected_files(
                &[("docs/a.txt", ""), ("src/docs", "")],
                &[],
                &["**/docs/"],
                true
            ),
            ["src/docs"],
            "a trailing slash excludes directories only"
        );
    }

    /// Excluded and version-control directories must not even be opened.
    #[cfg(unix)]
    #[test]
    fn analyze_does_not_open_directories_it_skips() {
        use std::os::unix::fs::PermissionsExt as _;

        let directory = TempDir::new().expect("the directory is created");
        let file = directory.path().join("a.txt");
        fs::write(&file, "").expect("the temporary directory is writable");
        let locked = [".hg", "private"].map(|name| directory.path().join(name));
        let set_mode = |mode| {
            for path in &locked {
                fs::set_permissions(path, fs::Permissions::from_mode(mode))
                    .expect("the test owns the directory");
            }
        };
        for path in &locked {
            fs::create_dir(path).expect("the temporary directory is writable");
        }
        set_mode(0o000);
        let selected = ["private", "private/", "private/**"].map(|exclude| {
            analysis_paths(
                directory.path(),
                &["**/*.txt".to_owned()],
                &[exclude.to_owned()],
                false,
            )
        });
        set_mode(0o755);

        for paths in selected {
            assert_eq!(
                paths.expect("no skipped directory is opened"),
                std::slice::from_ref(&file)
            );
        }
    }

    #[test]
    fn analyze_respects_ignore_files_unless_told_otherwise() {
        let files = [
            (".gitignore", "*.log\n!keep.log\n/build/\n"),
            (".ignore", "vendor/\n"),
            ("build/out.txt", ""),
            ("debug.log", ""),
            ("docs/.gitignore", "draft.txt\n"),
            ("docs/draft.txt", ""),
            ("docs/guide.txt", ""),
            ("keep.log", ""),
            ("vendor/lib.txt", ""),
            (".git/config", ""),
        ];

        assert_eq!(
            selected_files(&files, &["**/*.txt", "**/*.log"], &[], true),
            ["docs/guide.txt", "keep.log"]
        );
        assert_eq!(
            selected_files(&files, &[], &["**/.gitignore", ".ignore"], false),
            [
                "build/out.txt",
                "debug.log",
                "docs/draft.txt",
                "docs/guide.txt",
                "keep.log",
                "vendor/lib.txt"
            ],
            "version-control metadata stays out even without ignore rules"
        );
    }

    #[test]
    fn analyze_accepts_an_ignored_file_named_explicitly() {
        let directory = TempDir::new().expect("the directory is created");
        let ignored = directory.path().join("ignored.txt");
        fs::write(directory.path().join(".gitignore"), "ignored.txt\n")
            .expect("the temporary directory is writable");
        fs::write(&ignored, "").expect("the temporary directory is writable");

        assert_eq!(
            analysis_paths(&ignored, &[], &[], true).expect("the file is readable"),
            [ignored]
        );
    }

    #[cfg(unix)]
    #[test]
    fn analyze_does_not_follow_symbolic_links() {
        let directory = TempDir::new().expect("the directory is created");
        let file = directory.path().join("real/file.txt");
        fs::create_dir_all(file.parent().expect("a file has a parent"))
            .expect("the temporary directory is writable");
        fs::write(&file, "").expect("the temporary directory is writable");
        std::os::unix::fs::symlink(&file, directory.path().join("link.txt"))
            .expect("the temporary directory is writable");
        std::os::unix::fs::symlink("real", directory.path().join("linked"))
            .expect("the temporary directory is writable");

        assert_eq!(
            analysis_paths(directory.path(), &[], &[], true).expect("paths are readable"),
            [file]
        );
    }

    #[test]
    fn analyze_reports_an_invalid_glob() {
        let directory = TempDir::new().expect("the directory is created");
        let invalid = ["!target/**".to_owned()];
        for (includes, excludes) in [(&invalid[..], &[][..]), (&[], &invalid)] {
            let error = analysis_paths(directory.path(), includes, excludes, true)
                .expect_err("a leading `!` is not negation");
            assert_eq!(error.to_string(), "invalid pattern `!target/**`");
        }
    }
}
