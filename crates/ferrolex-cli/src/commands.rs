//! Command execution and dictionary integration.

use super::*;

pub(crate) fn explain(command: &ExplainCommand) -> Result<RunOutcome, CliError> {
    let dictionary = load_hunspell_dictionary(&command.hunspell_affix_path, command.tolerant)?;
    print!("{}", render_explanation(&dictionary.explain(&command.word)));
    Ok(RunOutcome::Success)
}

pub(crate) fn render_explanation(explanation: &Explanation) -> String {
    let lines = match explanation {
        Explanation::Accepted(pieces) => {
            let mut lines = vec!["status: accepted".to_owned()];
            for piece in pieces {
                render_piece(&mut lines, piece);
            }
            lines
        }
        Explanation::Rejected(rejection) => vec![
            "status: rejected".to_owned(),
            format!("reason: {}", rejection_label(rejection)),
        ],
        _ => vec!["status: unknown".to_owned()],
    };
    lines.join("\n") + "\n"
}

fn render_piece(lines: &mut Vec<String>, piece: &AcceptedPiece) {
    match piece {
        AcceptedPiece::Number(number) => lines.push(format!("number: {number}")),
        AcceptedPiece::Word(derivation) => {
            lines.push(format!("word: {}", derivation.word));
            render_derivation(lines, derivation);
        }
        AcceptedPiece::Compound(parts) => {
            let words: Vec<_> = parts.iter().map(|part| part.word.as_str()).collect();
            lines.push(format!("compound: {}", words.join(" + ")));
            for part in parts {
                lines.push(format!("part: {}", part.word));
                render_derivation(lines, part);
            }
        }
        _ => {}
    }
}

fn render_derivation(lines: &mut Vec<String>, derivation: &Derivation) {
    lines.push(format!("  stem: {}", derivation.stem));
    for affix in &derivation.affixes {
        let kind = match affix.kind {
            AffixKind::Prefix => "prefix",
            AffixKind::Suffix => "suffix",
        };
        lines.push(format!(
            "  {kind}: flag={} strip={:?} add={:?}",
            affix.flag, affix.strip, affix.add
        ));
    }
}

fn rejection_label(rejection: &Rejection) -> String {
    match rejection {
        Rejection::Forbidden { stem } => format!("the dictionary forbids it ({stem})"),
        Rejection::OnlyInCompound { stem } => format!("only allowed in compounds ({stem})"),
        Rejection::NeedsAffix { stem } => format!("needs an affix ({stem})"),
        Rejection::NotFound => "not found".to_owned(),
        _ => "unknown".to_owned(),
    }
}

pub(crate) fn suggest(command: &SuggestCommand) -> Result<RunOutcome, CliError> {
    let dictionary = load_dictionaries(&command.sources, "suggest")?;
    let result = Suggester::new(&dictionary, command.options).suggest(&command.word);
    for word in &result.words {
        match command.output_format {
            OutputFormat::Text => println!("suggestion: {word}"),
            OutputFormat::Json => print_json(json!({ "type": "suggestion", "word": word })),
        }
    }
    let is_complete = result.completeness == Completeness::Complete;
    match command.output_format {
        OutputFormat::Json => print_json(json!({
            "type": "suggestion-summary",
            "word": command.word,
            "completeness": completeness_code(result.completeness),
            "complete": is_complete,
        })),
        OutputFormat::Text if !is_complete => eprintln!(
            "the search stopped at the time limit; there may be more suggestions with a higher `--time-limit`"
        ),
        OutputFormat::Text => {}
    }
    Ok(RunOutcome::Success)
}

pub(crate) const fn completeness_code(completeness: Completeness) -> &'static str {
    match completeness {
        Completeness::Complete => "complete",
        Completeness::TimeLimitReached => "time-limit-reached",
        _ => "incomplete",
    }
}

pub(crate) fn dictionary(command: &DictionaryCommand) -> Result<RunOutcome, CliError> {
    match command {
        DictionaryCommand::List => {
            for source in LIBREOFFICE_CATALOG {
                println!(
                    "{}\trevision={}\timport={}\tspdx={}\tnotice={}",
                    source.locale(),
                    source.revision(),
                    if source.requires_tolerant_import() {
                        "tolerant"
                    } else {
                        "default"
                    },
                    source.license_spdx_expression(),
                    source.license_notice_url()
                );
            }
            Ok(RunOutcome::Success)
        }
        DictionaryCommand::Fetch { locale, cache_path } => {
            let (source, installed) = fetch_catalog_dictionary(locale, cache_path)?;
            println!("fetched: {}", installed.aff_path().display());
            println!("fetched: {}", installed.dic_path().display());
            println!("license: {}", source.license_spdx_expression());
            println!("notice: {}", source.license_notice_url());
            print_tolerance_hint(source);
            Ok(RunOutcome::Success)
        }
        DictionaryCommand::Install { locale, cache_path } => {
            let (source, installed) = fetch_catalog_dictionary(locale, cache_path)?;
            println!("installed: {}", installed.aff_path().display());
            println!("installed: {}", installed.dic_path().display());
            println!("license: {}", source.license_spdx_expression());
            println!("notice: {}", source.license_notice_url());
            eprintln!("loading {locale}...");
            import_hunspell_files(
                installed.aff_path(),
                installed.dic_path(),
                catalog_import_options(source),
            )?;
            println!("ready: {locale}");
            print_tolerance_hint(source);
            Ok(RunOutcome::Success)
        }
        DictionaryCommand::AddWord { word, path } => add_user_dictionary_word(word, path),
    }
}

fn print_tolerance_hint(source: LibreOfficeDictionary) {
    if source.requires_tolerant_import() {
        println!("hint: the files are slightly malformed; use them with `--tolerant`");
    }
}

pub(crate) fn add_user_dictionary_word(word: &str, path: &Path) -> Result<RunOutcome, CliError> {
    let parent = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|source| CliError::WriteUserDictionary {
        path: path.to_path_buf(),
        source,
    })?;
    let _lock = UserDictionaryLock::acquire(path)?;
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(source) => {
            return Err(CliError::ReadDictionary {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let dictionary = UserDictionary::from_text(Normalization::Nfc, &text);
    let added = dictionary.insert(word).map_err(CliError::InvalidUserWord)?;
    atomic_write(path, &dictionary.to_text())?;
    println!(
        "{}: {}",
        if added { "added" } else { "already present" },
        path.display()
    );
    Ok(RunOutcome::Success)
}

pub(crate) fn atomic_write(path: &Path, text: &str) -> Result<(), CliError> {
    let parent = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|source| CliError::WriteUserDictionary {
        path: path.to_path_buf(),
        source,
    })?;
    sweep_stale_temporary_siblings(path);
    let temporary = temporary_sibling(path);
    let mut created = false;
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|source| CliError::WriteUserDictionary {
                path: temporary.clone(),
                source,
            })?;
        created = true;
        file.write_all(text.as_bytes())
            .map_err(|source| CliError::WriteUserDictionary {
                path: temporary.clone(),
                source,
            })?;
        file.sync_all()
            .map_err(|source| CliError::WriteUserDictionary {
                path: temporary.clone(),
                source,
            })?;
        fs::rename(&temporary, path).map_err(|source| CliError::WriteUserDictionary {
            path: path.to_path_buf(),
            source,
        })?;
        sync_parent_directory(parent).map_err(|source| CliError::WriteUserDictionary {
            path: parent.to_path_buf(),
            source,
        })
    })();
    if result.is_err() && created {
        let _ = fs::remove_file(&temporary);
    }
    result
}

pub(crate) struct UserDictionaryLock {
    pub(crate) file: fs::File,
}

impl UserDictionaryLock {
    pub(crate) fn acquire(dictionary_path: &Path) -> Result<Self, CliError> {
        let lock_path = hidden_sibling(dictionary_path, "lock");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|source| CliError::WriteUserDictionary {
                path: lock_path.clone(),
                source,
            })?;
        file.lock_exclusive()
            .map_err(|source| CliError::WriteUserDictionary {
                path: lock_path,
                source,
            })?;
        Ok(Self { file })
    }
}

impl Drop for UserDictionaryLock {
    fn drop(&mut self) {
        let _ = fs2::FileExt::unlock(&self.file);
    }
}

pub(crate) fn hidden_sibling(path: &Path, suffix: &str) -> PathBuf {
    let parent = path.parent().unwrap_or(Path::new("."));
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().unwrap_or(std::ffi::OsStr::new("words")));
    name.push(".");
    name.push(suffix);
    parent.join(name)
}

pub(crate) fn temporary_sibling(path: &Path) -> PathBuf {
    hidden_sibling(
        path,
        &format!(
            "tmp-{}-{}",
            std::process::id(),
            TEMPORARY_FILE_COUNTER.fetch_add(1, Ordering::Relaxed)
        ),
    )
}

pub(crate) fn sweep_stale_temporary_siblings(path: &Path) {
    let parent = path.parent().unwrap_or(Path::new("."));
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    let current_prefix = format!(".{name}.tmp-");
    let legacy_user_prefix = format!(".{name}.");
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };
        let legacy_user_pid = file_name
            .strip_prefix(&legacy_user_prefix)
            .and_then(|value| value.strip_suffix(".tmp"))
            .is_some_and(|pid| !pid.is_empty() && pid.bytes().all(|byte| byte.is_ascii_digit()));
        let belongs_to_path = file_name.starts_with(&current_prefix) || legacy_user_pid;
        if belongs_to_path && file_is_stale(&entry.path(), STALE_TEMPORARY_FILE_AGE) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

pub(crate) fn file_is_stale(path: &Path, maximum_age: Duration) -> bool {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age >= maximum_age)
}

#[cfg(unix)]
pub(crate) fn sync_parent_directory(parent: &Path) -> io::Result<()> {
    fs::File::open(parent)?.sync_all()
}

#[cfg(not(unix))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "all platforms share one fallible directory-sync call site"
)]
pub(crate) fn sync_parent_directory(_parent: &Path) -> io::Result<()> {
    Ok(())
}

pub(crate) fn fetch_catalog_dictionary(
    locale: &str,
    cache_path: &Path,
) -> Result<(LibreOfficeDictionary, InstalledDictionary), CliError> {
    let source = find_locale(locale).ok_or_else(|| {
        CliError::Usage(format!(
            "unsupported LibreOffice locale `{locale}`; run `ferrolex dictionary list`"
        ))
    })?;
    let manifest = source.manifest().map_err(CliError::DictionaryManifest)?;
    let aff_url = source.aff_url();
    let host = aff_url
        .strip_prefix("https://")
        .and_then(|url| url.split('/').next())
        .unwrap_or("the pinned dictionary source");
    eprintln!("fetching {locale} from {host}...");
    let installed = DictionaryInstaller::new(UreqFetcher)
        .install(&manifest, cache_path)
        .map_err(CliError::FetchDictionary)?;
    Ok((source, installed))
}

pub(crate) fn compile(command: &CompileCommand) -> Result<RunOutcome, CliError> {
    let source_path = &command.dictionary_path;
    eprintln!("reading word list from {}...", source_path.display());
    let text = fs::read_to_string(source_path).map_err(|source| CliError::ReadDictionary {
        path: source_path.clone(),
        source,
    })?;
    let (compiled, description) = if is_frequency_word_list(&text) {
        eprintln!("building frequency-annotated word-list artifact...");
        (
            compile_frequency_word_list(&text).map_err(CliError::CompileFrequencyList)?,
            "frequency-annotated words".to_owned(),
        )
    } else {
        let dictionary = WordList::from_text(Normalization::Exact, &text);
        eprintln!("building word-list artifact...");
        (
            compile_words(dictionary.words()).map_err(CliError::CompileDictionary)?,
            format!("{} words", dictionary.len()),
        )
    };
    let write_error = |source| CliError::WriteArtifact {
        path: command.output_path.clone(),
        source,
    };
    // Check the same open file that will receive the bytes, before truncating it.
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&command.output_path)
        .map_err(write_error)?;
    let mut output = same_file::Handle::from_file(file).map_err(write_error)?;
    if same_file::Handle::from_path(source_path).map_err(write_error)? == output {
        return Err(CliError::Usage(format!(
            "output `{}` refers to source dictionary `{}`",
            command.output_path.display(),
            source_path.display()
        )));
    }
    eprintln!(
        "writing compiled artifact to {}...",
        command.output_path.display()
    );
    let file = output.as_file_mut();
    if file.metadata().map_err(write_error)?.is_file() {
        file.set_len(0).map_err(write_error)?;
    }
    file.write_all(&compiled).map_err(write_error)?;

    println!(
        "compiled: {} ({description})",
        command.output_path.display(),
    );
    Ok(RunOutcome::Success)
}

pub(crate) fn check(command: &CheckCommand) -> Result<RunOutcome, CliError> {
    let checker = load_dictionaries(&command.sources, "check")?;

    match &command.target {
        CheckTarget::Word(word) => Ok(check_word(&checker, word, command.output_format)),
        CheckTarget::Inputs(inputs) => check_inputs(&checker, inputs, command.output_format),
    }
}

pub(crate) fn load_word_list(text: &str) -> Result<WordList, CliError> {
    if is_frequency_word_list(text) {
        let entries = parse_frequency_word_list(text).map_err(CliError::CompileFrequencyList)?;
        return WordList::new(entries.into_iter().map(|(word, _)| word))
            .map_err(CliError::InvalidDictionary);
    }
    Ok(WordList::from_text(Normalization::Exact, text))
}

/// Loads the user dictionaries and the dictionaries that a command names.
pub(crate) fn load_dictionaries(
    sources: &DictionarySources,
    command: &str,
) -> Result<Checker, CliError> {
    let mut builder = Checker::builder();
    for dictionary in load_user_dictionaries()? {
        builder = builder.dictionary(dictionary);
    }
    for path in &sources.dictionary_paths {
        let text = fs::read_to_string(path).map_err(|source| CliError::ReadDictionary {
            path: path.clone(),
            source,
        })?;
        builder = builder.dictionary(load_word_list(&text)?);
    }
    for path in &sources.compiled_paths {
        builder = builder.dictionary(load_artifact(path)?);
    }
    for path in &sources.hunspell_affix_paths {
        builder = builder.dictionary(load_hunspell_dictionary(path, sources.tolerant)?);
    }
    let checker = builder.build();
    if checker.dictionary_count() == 0 {
        return Err(CliError::Usage(format!(
            "{command} requires a dictionary option or a workspace/global user dictionary"
        )));
    }
    Ok(checker)
}

pub(crate) fn load_artifact(path: &Path) -> Result<CompiledDictionary, CliError> {
    CompiledDictionary::load(read_compiled_artifact(path)?).map_err(|source| {
        CliError::LoadArtifact {
            path: path.to_path_buf(),
            source,
        }
    })
}

/// Loads an affix file and the dictionary file with the same name next to it.
pub(crate) fn load_hunspell_dictionary(
    aff_path: &Path,
    tolerant: bool,
) -> Result<HunspellDictionary, CliError> {
    let options = import_options(tolerant);
    import_hunspell_files(aff_path, &aff_path.with_extension("dic"), options)
}

fn import_options(tolerant: bool) -> ImportOptions {
    if tolerant {
        ImportOptions::tolerant()
    } else {
        ImportOptions::default()
    }
}

pub(crate) fn import_hunspell_files(
    aff_path: &Path,
    dic_path: &Path,
    options: ImportOptions,
) -> Result<HunspellDictionary, CliError> {
    let read = |path: &Path| {
        fs::read(path).map_err(|source| CliError::ReadInput {
            path: path.to_path_buf(),
            source,
        })
    };
    let affix = read(aff_path)?;
    let words = read(dic_path)?;
    import_with_options(&affix, &words, options).map_err(|source| {
        let tolerant = ImportOptions::tolerant();
        CliError::ImportHunspell {
            aff_path: aff_path.to_path_buf(),
            source,
            is_tolerable: options != tolerant
                && import_with_options(&affix, &words, tolerant).is_ok(),
        }
    })
}

pub(crate) fn check_word(checker: &Checker, word: &str, output_format: OutputFormat) -> RunOutcome {
    let accepted = contains_normalized(checker, word);
    if output_format == OutputFormat::Json {
        print_json(json!({
            "type": "word",
            "command": "check",
            "word": word,
            "status": if accepted { "accepted" } else { "misspelled" },
        }));
    } else if accepted {
        println!("accepted: {word}");
    } else {
        println!("misspelled: {word}");
    }

    if accepted {
        RunOutcome::Success
    } else {
        RunOutcome::Misspelled
    }
}

/// Writes findings to the standard output. There can be many of them, so they are
/// collected and written together, at the latest after each file.
struct Report {
    output: io::BufWriter<io::StdoutLock<'static>>,
    format: OutputFormat,
}

impl Report {
    fn new(format: OutputFormat) -> Self {
        Self {
            output: io::BufWriter::new(io::stdout().lock()),
            format,
        }
    }

    fn write(&mut self, line: impl fmt::Display) -> Result<(), CliError> {
        writeln!(self.output, "{line}").map_err(CliError::WriteOutput)
    }

    fn flush(&mut self) -> Result<(), CliError> {
        self.output.flush().map_err(CliError::WriteOutput)
    }
}

pub(crate) fn check_inputs(
    checker: &Checker,
    inputs: &[CheckInput],
    output_format: OutputFormat,
) -> Result<RunOutcome, CliError> {
    let mut outcome = RunOutcome::Success;
    let mut report = Report::new(output_format);

    for input in inputs {
        let input_outcome = match input {
            CheckInput::File(path) => check_file(checker, path, &mut report)?,
            CheckInput::Stdin => check_stdin(checker, &mut report)?,
        };
        if input_outcome == RunOutcome::Misspelled {
            outcome = RunOutcome::Misspelled;
        }
    }

    Ok(outcome)
}

fn check_file(checker: &Checker, path: &Path, report: &mut Report) -> Result<RunOutcome, CliError> {
    let text = fs::read_to_string(path).map_err(|source| CliError::ReadInput {
        path: path.to_path_buf(),
        source,
    })?;
    check_source(checker, path, &text, report)
}

fn check_stdin(checker: &Checker, report: &mut Report) -> Result<RunOutcome, CliError> {
    let path = Path::new("-");
    let mut text = String::new();
    io::stdin()
        .read_to_string(&mut text)
        .map_err(|source| CliError::ReadInput {
            path: path.to_path_buf(),
            source,
        })?;
    check_source(checker, path, &text, report)
}

fn check_source(
    checker: &Checker,
    path: &Path,
    text: &str,
    report: &mut Report,
) -> Result<RunOutcome, CliError> {
    let mut misspelled = false;

    let line_index = LineIndex::new(text);
    for issue in check_text(checker, text) {
        let word = issue.word();
        let (line, column) = line_index.line_and_column(text, issue.range().start);
        match report.format {
            OutputFormat::Text => {
                let path = path.display();
                report.write(format_args!("{path}:{line}:{column}: misspelled: {word}"))?;
            }
            OutputFormat::Json => report.write(json!({
                "type": "finding",
                "kind": "spelling",
                "command": "check",
                "path": path.display().to_string(),
                "line": line,
                "column": column,
                "word": word,
            }))?,
        }
        misspelled = true;
    }
    report.flush()?;

    Ok(if misspelled {
        RunOutcome::Misspelled
    } else {
        RunOutcome::Success
    })
}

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
                .map_or_else(Vec::new, |engine| engine.suggestions(finding));
            report_analysis_finding(&mut report, &path, position, finding, &suggestions)?;
            has_diagnostic = true;
        }
        for diagnostic in analysis.directive_diagnostics() {
            let position = line_index.line_and_column(&source, diagnostic.range().start);
            report_directive_diagnostic(&mut report, &path, position, diagnostic)?;
            has_diagnostic = true;
        }
        report.flush()?;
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
    diagnostic: &ferrolex_code::DirectiveDiagnostic,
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
    finding: &ferrolex_code::Finding<'_>,
    suggestions: &[String],
) -> Result<(), CliError> {
    let word = finding.word();
    match report.format {
        OutputFormat::Text => {
            let path = path.display();
            report.write(format_args!("{path}:{line}:{column}: misspelled: {word}"))?;
            for replacement in suggestions {
                report.write(format_args!(
                    "{path}:{line}:{column}: suggestion: {replacement}"
                ))?;
            }
            Ok(())
        }
        OutputFormat::Json => report.write(json!({
            "type": "finding",
            "kind": "spelling",
            "command": "analyze",
            "path": path.display().to_string(),
            "line": line,
            "column": column,
            "word": word,
            "suggestions": suggestions,
        })),
    }
}

/// Finds suggestions for words that may occur many times.
pub(crate) struct AnalysisSuggestionEngine<'dictionary, D: ?Sized> {
    suggester: Suggester<'dictionary, D>,
    pub(crate) cache: HashMap<String, Vec<String>>,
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

    pub(crate) fn suggestions(&mut self, finding: &ferrolex_code::Finding<'_>) -> Vec<String> {
        self.base_suggestions(finding.word())
            .into_iter()
            .map(|word| finding.whole_identifier_suggestion(&word).unwrap_or(word))
            .collect()
    }

    pub(crate) fn base_suggestions(&mut self, word: &str) -> Vec<String> {
        if let Some(suggestions) = self.cache.get(word) {
            return suggestions.clone();
        }
        let suggestions = self.suggester.suggest(word).words;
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

pub(crate) fn validate(command: &ValidateCommand) -> Result<RunOutcome, CliError> {
    match command {
        ValidateCommand::Hunspell {
            tolerant,
            aff_path,
            dic_path,
            output_format,
        } => validate_hunspell(*tolerant, aff_path, dic_path, *output_format),
        ValidateCommand::Compiled {
            path,
            output_format,
        } => validate_compiled(path, *output_format),
    }
}

pub(crate) fn validate_hunspell(
    tolerant: bool,
    aff_path: &Path,
    dic_path: &Path,
    output_format: OutputFormat,
) -> Result<RunOutcome, CliError> {
    match import_hunspell_files(aff_path, dic_path, import_options(tolerant)) {
        Ok(_) => {
            print_validation_result(dic_path, true, output_format);
            Ok(RunOutcome::Success)
        }
        Err(CliError::ImportHunspell {
            source,
            is_tolerable,
            ..
        }) => {
            print_import_error(&source, aff_path, dic_path, is_tolerable, output_format);
            print_validation_result(dic_path, false, output_format);
            Ok(RunOutcome::Misspelled)
        }
        Err(error) => Err(error),
    }
}

fn print_import_error(
    error: &ImportError,
    aff_path: &Path,
    dic_path: &Path,
    is_tolerable: bool,
    output_format: OutputFormat,
) {
    let path = match error.file() {
        SourceFile::Dictionary => dic_path,
        _ => aff_path,
    }
    .display();
    match output_format {
        OutputFormat::Text => {
            let line = error
                .line()
                .map_or_else(String::new, |line| format!(":{line}"));
            println!("{path}{line}: {}", error.message());
            if is_tolerable {
                println!("hint: `--tolerant` accepts the files");
            }
        }
        OutputFormat::Json => print_json(json!({
            "type": "diagnostic",
            "command": "validate",
            "path": path.to_string(),
            "line": error.line(),
            "message": error.message(),
            "tolerable": is_tolerable,
        })),
    }
}

pub(crate) fn print_validation_result(path: &Path, valid: bool, output_format: OutputFormat) {
    match output_format {
        OutputFormat::Text if valid => println!("valid: {}", path.display()),
        OutputFormat::Text => {}
        OutputFormat::Json => print_json(json!({
            "type": "validation",
            "path": path.display().to_string(),
            "status": if valid { "valid" } else { "invalid" },
        })),
    }
}

pub(crate) fn validate_compiled(
    path: &Path,
    output_format: OutputFormat,
) -> Result<RunOutcome, CliError> {
    load_artifact(path)?
        .validate()
        .map_err(|source| CliError::ValidateArtifact {
            path: path.to_path_buf(),
            source,
        })?;
    print_validation_result(path, true, output_format);
    Ok(RunOutcome::Success)
}

pub(crate) fn inspect_artifact(path: &Path) -> Result<RunOutcome, CliError> {
    let bytes = read_compiled_artifact(path)?;
    let metadata = inspect_compiled_artifact(&bytes).map_err(|source| CliError::LoadArtifact {
        path: path.to_path_buf(),
        source,
    })?;
    println!("artifact: {}", path.display());
    println!("format: FLEXDIC");
    println!("format-version: {}", metadata.format_version());
    println!("feature-bits: {:#x}", metadata.feature_bits());
    println!("entries: {}", metadata.word_count());
    Ok(RunOutcome::Success)
}

pub(crate) fn read_compiled_artifact(path: &Path) -> Result<Vec<u8>, CliError> {
    let size = fs::metadata(path)
        .map_err(|source| CliError::ReadInput {
            path: path.to_path_buf(),
            source,
        })?
        .len();
    if size > u64::try_from(MAX_COMPILED_ARTIFACT_BYTES).expect("usize fits u64") {
        return Err(CliError::ArtifactTooLarge {
            path: path.to_path_buf(),
            actual: size,
        });
    }
    fs::read(path).map_err(|source| CliError::ReadInput {
        path: path.to_path_buf(),
        source,
    })
}

pub(crate) fn print_json(value: impl fmt::Display) {
    println!("{value}");
}
