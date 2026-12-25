//! CLI integration and parser tests.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, SystemTime};

use ferrolex_code::{Analyzer, CommentSyntax, Document};
use ferrolex_compiler::{CompiledDictionary, LoadError, MAX_COMPILED_ARTIFACT_BYTES};
use ferrolex_core::{
    Completeness, Dictionary, SuggestionSource, Suggestions, UserWordError, WordList,
};
use ferrolex_hunspell::{ImportOptions, import};
use ferrolex_suggest::{SuggestOptions, Suggester};

use crate::args::{
    AnalyzeCommand, CheckCommand, CheckInput, CheckTarget, Command, CompileCommand,
    DictionaryCommand, DictionarySources, ExplainCommand, OutputFormat, SuggestCommand,
    ValidateCommand, parse_arguments,
};
use crate::commands::analyze::{
    AnalysisSuggestionEngine, analysis_paths, analyze, comment_syntax_for_path,
    read_analysis_source,
};
use crate::commands::explain::render_explanation;
use crate::commands::suggest::completeness_code;
use crate::error::CliError;
use crate::help;
use crate::output::{LineIndex, RunOutcome};
use crate::sources::{import_hunspell_files, load_dictionaries, read_compiled_artifact};
use crate::user_dictionary::{STALE_TEMPORARY_FILE_AGE, add_word, hidden_sibling, lock};

static NEXT_TEMPORARY_FILE: AtomicUsize = AtomicUsize::new(0);

fn run(arguments: impl IntoIterator<Item = String>) -> Result<RunOutcome, CliError> {
    crate::run(&parse_arguments(arguments)?)
}

/// Suggests "receive" for everything, always too late, and counts how often it is asked.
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
fn parses_repeated_dictionary_options() {
    let command = parse_arguments(
        [
            "ferrolex",
            "check",
            "--dictionary",
            "en.txt",
            "--dictionary",
            "technical.txt",
            "OAuth",
        ]
        .map(str::to_owned),
    )
    .expect("the command is valid");

    assert_eq!(
        command,
        Command::Check(CheckCommand {
            sources: DictionarySources {
                dictionary_paths: vec![PathBuf::from("en.txt"), PathBuf::from("technical.txt")],
                ..DictionarySources::default()
            },
            output_format: OutputFormat::Text,
            target: CheckTarget::Word("OAuth".to_owned()),
        })
    );
}

#[test]
fn parses_repeated_and_positional_file_inputs() {
    let command = parse_arguments(
        [
            "ferrolex",
            "check",
            "--dictionary",
            "words.txt",
            "--file",
            "first.txt",
            "--file=-",
            "second.txt",
        ]
        .map(str::to_owned),
    )
    .expect("multiple file inputs are valid");

    assert_eq!(
        command,
        Command::Check(CheckCommand {
            sources: DictionarySources {
                dictionary_paths: vec![PathBuf::from("words.txt")],
                ..DictionarySources::default()
            },
            output_format: OutputFormat::Text,
            target: CheckTarget::Inputs(vec![
                CheckInput::File(PathBuf::from("first.txt")),
                CheckInput::Stdin,
                CheckInput::File(PathBuf::from("second.txt")),
            ]),
        })
    );
}

#[test]
fn parses_option_shaped_words_literally_after_the_option_separator() {
    for word in ["-ish", "--file=x"] {
        let command = parse_arguments(
            ["ferrolex", "check", "--dictionary", "words.txt", "--", word].map(str::to_owned),
        )
        .expect("the option separator makes the word unambiguous");

        assert_eq!(
            command,
            Command::Check(CheckCommand {
                sources: DictionarySources {
                    dictionary_paths: vec![PathBuf::from("words.txt")],
                    ..DictionarySources::default()
                },
                output_format: OutputFormat::Text,
                target: CheckTarget::Word(word.to_owned()),
            })
        );
    }
}

#[test]
fn rejects_mixed_word_and_file_inputs_or_repeated_stdin() {
    for arguments in [
        ["ferrolex", "check", "word", "--file", "input.txt"].as_slice(),
        ["ferrolex", "check", "--file", "-", "--file", "-"].as_slice(),
    ] {
        assert!(matches!(
            parse_arguments(arguments.iter().map(|argument| (*argument).to_owned())),
            Err(CliError::Usage(_))
        ));
    }
}

#[test]
fn parses_explain_with_one_hunspell_source_and_word() {
    let command = parse_arguments(
        [
            "ferrolex",
            "explain",
            "--hunspell",
            "de_DE.aff",
            "Haustürschlüssel",
        ]
        .map(str::to_owned),
    )
    .expect("the explain command is valid");

    assert_eq!(
        command,
        Command::Explain(ExplainCommand {
            hunspell_affix_path: PathBuf::from("de_DE.aff"),
            tolerant: false,
            word: "Haustürschlüssel".to_owned(),
        })
    );
    parse_arguments(["ferrolex", "explain", "word"].map(str::to_owned)).unwrap_err();
}

#[test]
fn renders_explanations() {
    let dictionary = import(
        b"SET UTF-8\nFORBIDDENWORD F\nPFX P Y 1\nPFX P 0 up .\nSFX S Y 1\nSFX S t ts t\n\
          COMPOUNDFLAG C\nCOMPOUNDMIN 1\nONLYINCOMPOUND O\nNEEDAFFIX N\n",
        "6\nroot/PS\nhaus/C\ntür/C\nbad/F\nfugen/OC\nstem/NS\n".as_bytes(),
    )
    .expect("the dictionary is valid");
    let explain = |word| render_explanation(&dictionary.explain(word));

    assert_eq!(
        explain("uproots"),
        "status: accepted\nword: uproots\n  stem: root\n  prefix: flag=P strip=\"\" add=\"up\"\n  \
         suffix: flag=S strip=\"t\" add=\"ts\""
    );
    assert_eq!(
        explain("haustür"),
        "status: accepted\ncompound: haus + tür\npart: haus\n  stem: haus\npart: tür\n  \
         stem: tür"
    );
    assert_eq!(explain("12"), "status: accepted\nnumber: 12");
    assert_eq!(
        explain("bad"),
        "status: rejected\nreason: the dictionary forbids it (bad)"
    );
    assert_eq!(
        explain("fugen"),
        "status: rejected\nreason: only allowed in compounds (fugen)"
    );
    assert_eq!(
        explain("stem"),
        "status: rejected\nreason: needs an affix (stem)"
    );
    assert_eq!(explain("missing"), "status: rejected\nreason: not found");
}

#[test]
fn permits_an_automatic_user_dictionary_source() {
    let command = parse_arguments(["ferrolex", "check", "word"].map(str::to_owned))
        .expect("a user dictionary may supply the source at runtime");

    assert_eq!(
        command,
        Command::Check(CheckCommand {
            sources: DictionarySources::default(),
            output_format: OutputFormat::Text,
            target: CheckTarget::Word("word".to_owned()),
        })
    );
}

#[test]
fn add_word_serializes_updates_and_sweeps_only_stale_temporary_files() {
    let directory = temporary_directory();
    let dictionary_path = directory.path.join("words.txt");
    let stale_temporary = directory.path.join(".words.txt.tmp-41-0");
    let fresh_temporary = directory.path.join(".words.txt.tmp-42-0");
    let backup = directory.path.join(".words.txt.tmp-backup");
    let stale_time = SystemTime::now()
        .checked_sub(STALE_TEMPORARY_FILE_AGE + Duration::from_secs(1))
        .expect("fixture timestamp remains representable");
    for (path, modified) in [
        (&stale_temporary, stale_time),
        (&fresh_temporary, SystemTime::now()),
        (&backup, stale_time),
    ] {
        fs::File::create(path)
            .expect("fixture is writable")
            .set_times(fs::FileTimes::new().set_modified(modified))
            .expect("fixture timestamp is writable");
    }

    let lock_path = hidden_sibling(&dictionary_path, "lock");
    fs::write(&lock_path, "persistent lock fixture").expect("lock fixture is writable");
    let old_lock_time = SystemTime::now()
        .checked_sub(Duration::from_secs(60))
        .expect("fixture timestamp remains representable");
    fs::File::options()
        .write(true)
        .open(lock_path)
        .expect("lock fixture opens")
        .set_times(fs::FileTimes::new().set_modified(old_lock_time))
        .expect("lock fixture timestamp is writable");
    let held = lock(&dictionary_path).expect("test holds the lock");
    let concurrent_path = dictionary_path.clone();
    let writer = thread::spawn(move || {
        add_word("second", &concurrent_path).expect("concurrent word is eventually added");
    });
    thread::sleep(Duration::from_millis(50));
    fs::write(&dictionary_path, "first\n").expect("first writer commits while holding lock");
    drop(held);
    writer.join().expect("concurrent writer does not panic");

    assert_eq!(
        fs::read_to_string(&dictionary_path).expect("dictionary remains readable"),
        "first\nsecond\n"
    );
    assert!(!stale_temporary.exists());
    assert!(fresh_temporary.exists());
    assert!(backup.exists());
}

#[test]
fn add_word_keeps_everything_else_in_the_file() {
    let dictionary = temporary_file("# Names\nZoe\n\n# Terms\ncafé");
    let read = || fs::read_to_string(&dictionary.path).expect("dictionary is readable");

    // With another form of the last letter.
    add_word("cafe\u{301}", &dictionary.path).expect("the word is valid");
    assert_eq!(read(), "# Names\nZoe\n\n# Terms\ncafé");
    add_word("Adele\u{301}", &dictionary.path).expect("the word is valid");
    assert_eq!(read(), "# Names\nZoe\n\n# Terms\ncafé\nAdelé\n");
}

#[cfg(unix)]
#[test]
fn add_word_keeps_permissions_and_links() {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    let directory = temporary_directory();
    let dictionary = directory.path.join("shared.txt");
    let link = directory.path.join("words.txt");
    fs::write(&dictionary, "first\n").expect("dictionary is writable");
    fs::set_permissions(&dictionary, fs::Permissions::from_mode(0o600))
        .expect("permissions can change");
    symlink(&dictionary, &link).expect("links are supported");

    add_word("second", &link).expect("the word is valid");

    let link_type = fs::symlink_metadata(&link).expect("the link exists");
    assert!(link_type.is_symlink());
    assert_eq!(
        fs::read_to_string(&dictionary).expect("dictionary is readable"),
        "first\nsecond\n"
    );
    let metadata = fs::metadata(&dictionary).expect("dictionary exists");
    assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
}

#[cfg(unix)]
#[test]
fn add_word_creates_the_file_behind_a_link() {
    use std::os::unix::fs::symlink;

    let directory = temporary_directory();
    let shared = directory.path.join("shared");
    fs::create_dir(&shared).expect("the directory is writable");
    symlink("words.txt", shared.join("current.txt")).expect("links are supported");
    let link = directory.path.join("words.txt");
    symlink("shared/current.txt", &link).expect("links are supported");

    add_word("first", &link).expect("the word is valid");
    add_word("second", &link).expect("the word is valid");

    assert!(link.is_symlink());
    assert!(shared.join("current.txt").is_symlink());
    assert_eq!(
        fs::read_to_string(shared.join("words.txt")).expect("dictionary is readable"),
        "first\nsecond\n"
    );
}

#[cfg(unix)]
#[test]
fn add_word_reports_links_that_lead_nowhere() {
    use std::os::unix::fs::symlink;

    let directory = temporary_directory();
    let circle = directory.path.join("circle.txt");
    symlink("circle.txt", &circle).expect("links are supported");
    let missing = directory.path.join("missing.txt");
    symlink("missing/words.txt", &missing).expect("links are supported");

    for link in [&circle, &missing] {
        assert!(matches!(
            add_word("first", link),
            Err(CliError::WriteUserDictionary { .. })
        ));
        assert!(link.is_symlink());
    }
}

#[test]
fn accepts_help_after_the_check_command() {
    let command = parse_arguments(["ferrolex", "check", "--help"].map(str::to_owned))
        .expect("help is always valid");

    assert_eq!(command, Command::Help(help::CHECK));
}

#[test]
fn parses_version_flags_without_arguments() {
    for flag in ["--version", "-V"] {
        assert_eq!(
            parse_arguments(["ferrolex", flag].map(str::to_owned)).expect("version flag is valid"),
            Command::Version
        );
    }
}

#[test]
fn accepts_equals_form_for_value_options() {
    let command = parse_arguments(
        [
            "ferrolex",
            "suggest",
            "--dictionary=words.txt",
            "--format=json",
            "--max-results=4",
            "word",
        ]
        .map(str::to_owned),
    )
    .expect("equals form is valid");

    assert_eq!(
        command,
        Command::Suggest(SuggestCommand {
            sources: DictionarySources {
                dictionary_paths: vec![PathBuf::from("words.txt")],
                ..DictionarySources::default()
            },
            options: SuggestOptions {
                max_results: Some(4),
                ..SuggestOptions::default()
            },
            output_format: OutputFormat::Json,
            word: "word".to_owned(),
        })
    );
}

#[test]
fn rejects_empty_equals_form_paths_as_usage_errors() {
    for arguments in [
        ["ferrolex", "check", "--dictionary=", "word"].as_slice(),
        ["ferrolex", "dictionary", "add-word", "--workspace=", "word"].as_slice(),
    ] {
        assert!(matches!(
            parse_arguments(arguments.iter().map(|argument| (*argument).to_owned())),
            Err(CliError::Usage(_))
        ));
    }
}

#[test]
fn rejects_unknown_or_repeated_output_formats() {
    for arguments in [
        ["ferrolex", "check", "--format", "yaml", "word"].as_slice(),
        [
            "ferrolex", "check", "--format", "json", "--format", "text", "word",
        ]
        .as_slice(),
    ] {
        assert!(matches!(
            parse_arguments(arguments.iter().map(|argument| (*argument).to_owned())),
            Err(CliError::Usage(_))
        ));
    }
}

#[test]
fn distinguishes_usage_and_runtime_errors() {
    assert!(CliError::Usage("invalid invocation".to_owned()).is_usage());
    assert!(
        !CliError::ReadInput {
            path: PathBuf::from("missing.txt"),
            source: io::Error::new(io::ErrorKind::NotFound, "missing"),
        }
        .is_usage()
    );
}

#[test]
fn parses_analyze_with_a_comment_prefix() {
    let command = parse_arguments(
        [
            "ferrolex",
            "analyze",
            "--dictionary",
            "words.txt",
            "--comment-prefix",
            "//",
            "lib.rs",
        ]
        .map(str::to_owned),
    )
    .expect("the command is valid");

    assert_eq!(
        command,
        Command::Analyze(AnalyzeCommand {
            sources: DictionarySources {
                dictionary_paths: vec![PathBuf::from("words.txt")],
                ..DictionarySources::default()
            },
            config_path: None,
            comment_syntax: Some(CommentSyntax::line("//")),
            include_patterns: Vec::new(),
            exclude_patterns: Vec::new(),
            respect_ignore_files: true,
            suggest: false,
            output_format: OutputFormat::Text,
            path: PathBuf::from("lib.rs"),
        })
    );
}

#[test]
fn parses_analyze_with_a_dash_comment_prefix() {
    let command = parse_arguments(
        [
            "ferrolex",
            "analyze",
            "--dictionary",
            "words.txt",
            "--comment-prefix=--",
            "query.sql",
        ]
        .map(str::to_owned),
    )
    .expect("the command is valid");

    assert_eq!(
        command,
        Command::Analyze(AnalyzeCommand {
            sources: DictionarySources {
                dictionary_paths: vec![PathBuf::from("words.txt")],
                ..DictionarySources::default()
            },
            config_path: None,
            comment_syntax: Some(CommentSyntax::line("--")),
            include_patterns: Vec::new(),
            exclude_patterns: Vec::new(),
            respect_ignore_files: true,
            suggest: false,
            output_format: OutputFormat::Text,
            path: PathBuf::from("query.sql"),
        })
    );
}

#[test]
fn treats_help_like_comment_prefixes_as_option_values() {
    let command = parse_arguments(
        [
            "ferrolex",
            "analyze",
            "--dictionary",
            "words.txt",
            "--comment-prefix",
            "-h",
            "query.sql",
        ]
        .map(str::to_owned),
    )
    .expect("the command is valid");

    assert_eq!(
        command,
        Command::Analyze(AnalyzeCommand {
            sources: DictionarySources {
                dictionary_paths: vec![PathBuf::from("words.txt")],
                ..DictionarySources::default()
            },
            config_path: None,
            comment_syntax: Some(CommentSyntax::line("-h")),
            include_patterns: Vec::new(),
            exclude_patterns: Vec::new(),
            respect_ignore_files: true,
            suggest: false,
            output_format: OutputFormat::Text,
            path: PathBuf::from("query.sql"),
        })
    );
}

#[test]
fn parses_analyze_with_html_comments() {
    let command = parse_arguments(
        [
            "ferrolex",
            "analyze",
            "--dictionary",
            "words.txt",
            "--suggest",
            "--comment-syntax",
            "html",
            "README.md",
        ]
        .map(str::to_owned),
    )
    .expect("the command is valid");

    assert_eq!(
        command,
        Command::Analyze(AnalyzeCommand {
            sources: DictionarySources {
                dictionary_paths: vec![PathBuf::from("words.txt")],
                ..DictionarySources::default()
            },
            config_path: None,
            comment_syntax: Some(CommentSyntax::Html),
            include_patterns: Vec::new(),
            exclude_patterns: Vec::new(),
            respect_ignore_files: true,
            suggest: true,
            output_format: OutputFormat::Text,
            path: PathBuf::from("README.md"),
        })
    );
}

#[test]
fn parses_analyze_with_a_persistent_project_config() {
    let command = parse_arguments(
        [
            "ferrolex",
            "analyze",
            "--dictionary",
            "words.txt",
            "--config",
            ".ferrolex/config",
            "src/lib.rs",
        ]
        .map(str::to_owned),
    )
    .expect("the command is valid");

    assert_eq!(
        command,
        Command::Analyze(AnalyzeCommand {
            sources: DictionarySources {
                dictionary_paths: vec![PathBuf::from("words.txt")],
                ..DictionarySources::default()
            },
            config_path: Some(PathBuf::from(".ferrolex/config")),
            comment_syntax: None,
            include_patterns: Vec::new(),
            exclude_patterns: Vec::new(),
            respect_ignore_files: true,
            suggest: false,
            output_format: OutputFormat::Text,
            path: PathBuf::from("src/lib.rs"),
        })
    );
}

#[test]
fn parses_analyze_file_selection_patterns() {
    let command = parse_arguments(
        [
            "ferrolex",
            "analyze",
            "--dictionary",
            "words.txt",
            "--include",
            "**/*.rs",
            "--exclude",
            "target/**",
            "--no-ignore",
            "src",
        ]
        .map(str::to_owned),
    )
    .expect("the command is valid");

    assert!(matches!(
        command,
        Command::Analyze(AnalyzeCommand {
            include_patterns,
            exclude_patterns,
            respect_ignore_files: false,
            ..
        })
            if include_patterns == ["**/*.rs"] && exclude_patterns == ["target/**"]
    ));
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
fn parses_hunspell_dictionaries_for_check_and_analysis() {
    let check = parse_arguments(
        [
            "ferrolex",
            "check",
            "--hunspell",
            "de.aff",
            "--hunspell",
            "en.aff",
            "Wort",
        ]
        .map(str::to_owned),
    )
    .expect("the command is valid");
    let analyze = parse_arguments(
        ["ferrolex", "analyze", "--hunspell", "de.aff", "src/lib.rs"].map(str::to_owned),
    )
    .expect("the command is valid");

    assert_eq!(
        check,
        Command::Check(CheckCommand {
            sources: DictionarySources {
                hunspell_affix_paths: vec![PathBuf::from("de.aff"), PathBuf::from("en.aff")],
                ..DictionarySources::default()
            },
            output_format: OutputFormat::Text,
            target: CheckTarget::Word("Wort".to_owned()),
        })
    );
    assert_eq!(
        analyze,
        Command::Analyze(AnalyzeCommand {
            sources: DictionarySources {
                hunspell_affix_paths: vec![PathBuf::from("de.aff")],
                ..DictionarySources::default()
            },
            output_format: OutputFormat::Text,
            config_path: None,
            comment_syntax: None,
            include_patterns: Vec::new(),
            exclude_patterns: Vec::new(),
            respect_ignore_files: true,
            suggest: false,
            path: PathBuf::from("src/lib.rs"),
        })
    );
}

#[test]
fn parses_tolerant_hunspell_validation() {
    let command = parse_arguments(
        ["ferrolex", "validate", "--tolerant", "de.aff", "de.dic"].map(str::to_owned),
    )
    .expect("the command is valid");

    assert_eq!(
        command,
        Command::Validate(ValidateCommand::Hunspell {
            tolerant: true,
            aff_path: PathBuf::from("de.aff"),
            dic_path: PathBuf::from("de.dic"),
            output_format: OutputFormat::Text,
        })
    );
}

#[test]
fn parses_plain_word_list_compilation() {
    let command = parse_arguments(
        [
            "ferrolex",
            "compile",
            "--dictionary",
            "words.txt",
            "-o",
            "words.flex",
        ]
        .map(str::to_owned),
    )
    .expect("the command is valid");

    assert_eq!(
        command,
        Command::Compile(CompileCommand {
            dictionary_path: PathBuf::from("words.txt"),
            output_path: PathBuf::from("words.flex"),
        })
    );
}

#[test]
fn rejects_compilation_of_a_hunspell_pair() {
    let arguments = [
        "ferrolex",
        "compile",
        "de.aff",
        "de.dic",
        "-o",
        "de.flexdic",
    ];
    assert!(matches!(
        parse_arguments(arguments.map(str::to_owned)),
        Err(CliError::Usage(_))
    ));
}

#[test]
fn parses_artifact_inspection() {
    let command = parse_arguments(["ferrolex", "inspect", "words.flexdic"].map(str::to_owned))
        .expect("the command is valid");

    assert_eq!(command, Command::Inspect(PathBuf::from("words.flexdic")));
}

#[test]
fn parses_plain_word_list_suggestions() {
    let command = parse_arguments(
        [
            "ferrolex",
            "suggest",
            "--dictionary",
            "words.txt",
            "recieve",
        ]
        .map(str::to_owned),
    )
    .expect("the command is valid");

    assert_eq!(
        command,
        Command::Suggest(SuggestCommand {
            sources: DictionarySources {
                dictionary_paths: vec![PathBuf::from("words.txt")],
                ..DictionarySources::default()
            },
            options: SuggestOptions::default(),
            output_format: OutputFormat::Text,
            word: "recieve".to_owned(),
        })
    );
}

#[test]
fn parses_layered_suggestion_sources() {
    let command = parse_arguments(
        [
            "ferrolex",
            "suggest",
            "--dictionary",
            "base.txt",
            "--dictionary",
            "technical.txt",
            "--compiled",
            "project.flex",
            "--hunspell",
            "de.aff",
            "recieve",
        ]
        .map(str::to_owned),
    )
    .expect("layered suggestion sources are valid");

    assert_eq!(
        command,
        Command::Suggest(SuggestCommand {
            sources: DictionarySources {
                dictionary_paths: vec![PathBuf::from("base.txt"), PathBuf::from("technical.txt"),],
                compiled_paths: vec![PathBuf::from("project.flex")],
                hunspell_affix_paths: vec![PathBuf::from("de.aff")],
                ..DictionarySources::default()
            },
            output_format: OutputFormat::Text,
            options: SuggestOptions::default(),
            word: "recieve".to_owned(),
        })
    );
}

#[test]
fn completeness_codes_are_stable() {
    assert_eq!(completeness_code(Completeness::Complete), "complete");
    assert_eq!(
        completeness_code(Completeness::TimeLimitReached),
        "time-limit-reached"
    );
}

#[test]
fn parses_suggestion_limits() {
    let options = |arguments: &[&str]| {
        let arguments = ["ferrolex", "suggest", "--hunspell", "en.aff"]
            .iter()
            .chain(arguments)
            .chain(&["recieve"])
            .map(ToString::to_string);
        match parse_arguments(arguments).expect("the command is valid") {
            Command::Suggest(command) => command.options,
            command => panic!("unexpected command {command:?}"),
        }
    };

    assert_eq!(options(&[]), SuggestOptions::default());
    assert_eq!(
        options(&["--max-results", "3", "--time-limit", "50"]),
        SuggestOptions {
            max_results: Some(3),
            time_limit: Some(Duration::from_millis(50)),
        }
    );
    assert_eq!(
        options(&["--no-time-limit"]),
        SuggestOptions {
            max_results: None,
            time_limit: None,
        }
    );
}

#[test]
fn parses_installed_hunspell_suggestions() {
    let command = parse_arguments(
        ["ferrolex", "suggest", "--hunspell", "de.aff", "Hauser"].map(str::to_owned),
    )
    .expect("the command is valid");

    assert_eq!(
        command,
        Command::Suggest(SuggestCommand {
            sources: DictionarySources {
                hunspell_affix_paths: vec![PathBuf::from("de.aff")],
                ..DictionarySources::default()
            },
            output_format: OutputFormat::Text,
            options: SuggestOptions::default(),
            word: "Hauser".to_owned(),
        })
    );
}

#[test]
fn rejects_invalid_suggestion_limits() {
    for options in [
        &["--max-results", "0"] as &[&str],
        &["--max-results", "two"],
        &["--max-results", "3", "--max-results", "4"],
        &["--time-limit", "0"],
        &["--time-limit", "50", "--no-time-limit"],
    ] {
        let arguments = ["ferrolex", "suggest", "--dictionary", "words.txt"]
            .iter()
            .chain(options)
            .chain(&["recieve"])
            .map(ToString::to_string);
        assert!(parse_arguments(arguments).is_err(), "{options:?}");
    }
}

#[test]
fn parses_compiled_dictionary_check_input() {
    let command = parse_arguments(
        ["ferrolex", "check", "--compiled", "words.flex", "Straße"].map(str::to_owned),
    )
    .expect("the command is valid");

    assert_eq!(
        command,
        Command::Check(CheckCommand {
            sources: DictionarySources {
                compiled_paths: vec![PathBuf::from("words.flex")],
                ..DictionarySources::default()
            },
            output_format: OutputFormat::Text,
            target: CheckTarget::Word("Straße".to_owned()),
        })
    );
}

#[test]
fn suggests_from_a_plain_word_list() {
    let dictionary = temporary_dictionary("receive\nrecipe\n");
    let arguments = [
        "ferrolex".to_owned(),
        "suggest".to_owned(),
        "--dictionary".to_owned(),
        dictionary.path.to_string_lossy().into_owned(),
        "recieve".to_owned(),
    ];

    assert_eq!(
        run(arguments).expect("dictionary is readable"),
        RunOutcome::Success
    );
}

#[test]
fn all_sources_contribute_suggestions() {
    let words = temporary_dictionary("receive\n");
    let sources = temporary_hunspell_sources("SET UTF-8\nREP 1\nREP iev eiv\n", "1\nreceiver\n");
    let dictionary = load_dictionaries(
        &DictionarySources {
            dictionary_paths: vec![words.path.clone()],
            hunspell_affix_paths: vec![sources.affix_path.clone()],
            ..DictionarySources::default()
        },
        "suggest",
    )
    .expect("the dictionaries load");
    let suggester = Suggester::new(&dictionary, SuggestOptions::default());

    assert_eq!(suggester.suggest("recieve").words[0], "receive");
    assert!(
        suggester
            .suggest("reciever")
            .words
            .contains(&"receiver".to_owned())
    );
}

#[test]
fn analysis_suggestion_engine_memoizes_repeated_words() {
    let dictionary = CountingDictionary {
        searches: AtomicUsize::new(0),
    };
    let mut engine = AnalysisSuggestionEngine::new(&dictionary);

    // The second answer also has to tell that the search was not complete.
    for _ in 0..2 {
        let suggestions = engine.base_suggestions("recieve");
        assert_eq!(suggestions.words, ["receive"]);
        assert_eq!(suggestions.completeness, Completeness::TimeLimitReached);
    }
    assert_eq!(dictionary.searches.load(Ordering::Relaxed), 1);
}

#[test]
fn cached_analysis_suggestions_keep_identifier_context() {
    let dictionary = WordList::new(["Account", "Authentication", "OAuth", "Provider"])
        .expect("test words are valid");
    let analyzer = Analyzer::builder(&dictionary).build();
    let analysis = analyzer.check(&Document::new(
        "OAuthAuthentcationProvider AccountAuthentcationProvider",
    ));
    let mut engine = AnalysisSuggestionEngine::new(&dictionary);

    assert_eq!(analysis.findings().len(), 2);
    assert_eq!(
        engine.suggestions(&analysis.findings()[0]).words,
        ["OAuthAuthenticationProvider"]
    );
    assert_eq!(
        engine.suggestions(&analysis.findings()[1]).words,
        ["AccountAuthenticationProvider"]
    );
}

#[test]
fn analyzes_with_a_persistent_project_config() {
    let dictionary = temporary_dictionary("Auth\n");
    let source = temporary_file("Ferrolex OAuth generated_token\n");
    let config = temporary_file(
        "ignore-word = Ferrolex\nignore-pattern = ^generated_[a-z]+$\nsingle-letter-prefix = separate\n",
    );
    let arguments = [
        "ferrolex".to_owned(),
        "analyze".to_owned(),
        "--dictionary".to_owned(),
        dictionary.path.to_string_lossy().into_owned(),
        "--config".to_owned(),
        config.path.to_string_lossy().into_owned(),
        source.path.to_string_lossy().into_owned(),
    ];

    assert_eq!(
        run(arguments).expect("project policy is readable"),
        RunOutcome::Success
    );
}

#[test]
fn analyzes_html_comment_directives() {
    let dictionary = temporary_dictionary("known\n");
    let source = temporary_file("<!-- ferrolex:ignore typo -->\ntypo\n");
    let arguments = [
        "ferrolex".to_owned(),
        "analyze".to_owned(),
        "--dictionary".to_owned(),
        dictionary.path.to_string_lossy().into_owned(),
        "--suggest".to_owned(),
        "--comment-syntax".to_owned(),
        "html".to_owned(),
        source.path.to_string_lossy().into_owned(),
    ];

    assert_eq!(
        run(arguments).expect("HTML directives are recognized"),
        RunOutcome::Success
    );
}

#[test]
fn parses_a_catalog_pinned_dictionary_fetch() {
    let command = parse_arguments([
        "ferrolex".to_owned(),
        "dictionary".to_owned(),
        "fetch".to_owned(),
        "de_DE".to_owned(),
        "--cache".to_owned(),
        ".dictionary-cache".to_owned(),
    ])
    .expect("the reviewed fetch command is valid");

    assert_eq!(
        command,
        Command::Dictionary(DictionaryCommand::Fetch {
            locale: "de_DE".to_owned(),
            cache_path: PathBuf::from(".dictionary-cache"),
        })
    );
}

#[test]
fn parses_a_catalog_pinned_dictionary_install() {
    let command = parse_arguments([
        "ferrolex".to_owned(),
        "dictionary".to_owned(),
        "install".to_owned(),
        "de_DE".to_owned(),
        "--cache".to_owned(),
        ".dictionary-cache".to_owned(),
    ])
    .expect("the reviewed install command is valid");

    assert_eq!(
        command,
        Command::Dictionary(DictionaryCommand::Install {
            locale: "de_DE".to_owned(),
            cache_path: PathBuf::from(".dictionary-cache"),
        })
    );
}

#[test]
fn dictionary_fetch_requires_a_caller_selected_cache() {
    let error = parse_arguments(["ferrolex", "dictionary", "fetch", "de_DE"].map(str::to_owned))
        .expect_err("the installer must not infer a cache location");

    assert!(matches!(error, CliError::Usage(message) if message.contains("--cache")));
}

#[test]
fn parses_a_catalog_listing_without_network_parameters() {
    let command = parse_arguments(["ferrolex", "dictionary", "list"].map(str::to_owned))
        .expect("list needs no download configuration");

    assert_eq!(command, Command::Dictionary(DictionaryCommand::List));
}

#[test]
fn rejects_compile_without_an_output_path() {
    let error =
        parse_arguments(["ferrolex", "compile", "--dictionary", "words.txt"].map(str::to_owned))
            .expect_err("an output artifact is required");

    assert!(matches!(error, CliError::Usage(message) if message.contains("-o")));
}

#[test]
fn compiles_plain_word_list_semantics_into_an_artifact() {
    let dictionary = temporary_dictionary("# ignored\n Straße \n\n東京\n");
    let output = temporary_file("");
    let arguments = [
        "ferrolex".to_owned(),
        "compile".to_owned(),
        "--dictionary".to_owned(),
        dictionary.path.to_string_lossy().into_owned(),
        "-o".to_owned(),
        output.path.to_string_lossy().into_owned(),
    ];

    assert_eq!(
        run(arguments).expect("dictionary and output are usable"),
        RunOutcome::Success
    );
    let compiled =
        CompiledDictionary::load(fs::read(&output.path).expect("the compiler wrote the artifact"))
            .expect("the compiler wrote a valid fast-load header");
    assert!(compiled.contains("Straße"));
    assert!(compiled.contains("東京"));
    compiled.validate().expect("the artifact is fully valid");
}

#[test]
fn compile_and_check_share_frequency_word_list_semantics() {
    let dictionary = temporary_dictionary("# comment\t5\ncat\t1\ncut\t9\n");
    assert_eq!(
        run([
            "ferrolex".to_owned(),
            "check".to_owned(),
            "--dictionary".to_owned(),
            dictionary.path.to_string_lossy().into_owned(),
            "cat".to_owned(),
        ])
        .expect("frequency word lists are recognized by check"),
        RunOutcome::Success
    );

    let output = temporary_file("");
    run([
        "ferrolex".to_owned(),
        "compile".to_owned(),
        "--dictionary".to_owned(),
        dictionary.path.to_string_lossy().into_owned(),
        "-o".to_owned(),
        output.path.to_string_lossy().into_owned(),
    ])
    .expect("frequency word list compiles");
    let compiled =
        CompiledDictionary::load(fs::read(&output.path).expect("the compiler wrote the artifact"))
            .expect("the artifact loads");
    assert!(compiled.contains("cat"));
    assert!(!compiled.contains("cat\t1"));
}

#[test]
fn tabs_in_comments_and_trailing_tabs_remain_plain_word_list_syntax() {
    let dictionary = temporary_dictionary("# comment\t5\ncat\t\n");
    let output = temporary_file("");
    run([
        "ferrolex".to_owned(),
        "compile".to_owned(),
        "--dictionary".to_owned(),
        dictionary.path.to_string_lossy().into_owned(),
        "-o".to_owned(),
        output.path.to_string_lossy().into_owned(),
    ])
    .expect("plain word list with tabs compiles");
    let compiled =
        CompiledDictionary::load(fs::read(&output.path).expect("the compiler wrote the artifact"))
            .expect("the artifact loads");
    assert!(compiled.contains("cat"));
    assert_eq!(
        run([
            "ferrolex".to_owned(),
            "check".to_owned(),
            "--dictionary".to_owned(),
            dictionary.path.to_string_lossy().into_owned(),
            "cat".to_owned(),
        ])
        .expect("plain word list remains usable by check"),
        RunOutcome::Success
    );
}

#[test]
fn checks_a_compiled_dictionary_artifact() {
    let source = temporary_dictionary("Straße\n");
    let artifact = temporary_file("");
    run([
        "ferrolex".to_owned(),
        "compile".to_owned(),
        "--dictionary".to_owned(),
        source.path.to_string_lossy().into_owned(),
        "-o".to_owned(),
        artifact.path.to_string_lossy().into_owned(),
    ])
    .expect("the artifact compiles");

    assert_eq!(
        run([
            "ferrolex".to_owned(),
            "check".to_owned(),
            "--compiled".to_owned(),
            artifact.path.to_string_lossy().into_owned(),
            "Straße".to_owned(),
        ])
        .expect("the artifact is readable"),
        RunOutcome::Success
    );
}

#[test]
fn inspects_a_compiled_word_list() {
    let words = temporary_dictionary("ant\nzebra\n");
    let artifact = temporary_file("");
    run([
        "ferrolex".to_owned(),
        "compile".to_owned(),
        "--dictionary".to_owned(),
        words.path.to_string_lossy().into_owned(),
        "-o".to_owned(),
        artifact.path.to_string_lossy().into_owned(),
    ])
    .expect("the word list compiles");
    let inspect = |path: &Path| {
        run([
            "ferrolex".to_owned(),
            "inspect".to_owned(),
            path.to_string_lossy().into_owned(),
        ])
    };

    assert_eq!(
        inspect(&artifact.path).expect("the artifact is valid"),
        RunOutcome::Success
    );
    assert!(matches!(
        inspect(&words.path),
        Err(CliError::LoadArtifact { .. })
    ));
}

#[test]
fn rejects_an_oversized_compiled_artifact_before_reading_it() {
    let artifact = temporary_file("");
    fs::OpenOptions::new()
        .write(true)
        .open(&artifact.path)
        .expect("temporary artifact is writable")
        .set_len(u64::try_from(MAX_COMPILED_ARTIFACT_BYTES + 1).expect("limit fits u64"))
        .expect("sparse length is supported");

    assert!(matches!(
        read_compiled_artifact(&artifact.path),
        Err(CliError::LoadArtifact {
            source: LoadError::ArtifactTooLarge { .. },
            ..
        })
    ));
}

#[test]
fn validates_a_compiled_artifact_with_the_paranoid_check() {
    let source = temporary_dictionary("Straße\n");
    let artifact = temporary_file("");
    let compile_arguments = [
        "ferrolex".to_owned(),
        "compile".to_owned(),
        "--dictionary".to_owned(),
        source.path.to_string_lossy().into_owned(),
        "-o".to_owned(),
        artifact.path.to_string_lossy().into_owned(),
    ];
    run(compile_arguments).expect("compiler inputs are usable");
    let validate_arguments = [
        "ferrolex".to_owned(),
        "validate".to_owned(),
        "--compiled".to_owned(),
        artifact.path.to_string_lossy().into_owned(),
    ];

    assert_eq!(
        run(validate_arguments).expect("artifact is readable"),
        RunOutcome::Success
    );
}

#[test]
fn compiled_validation_runs_the_full_structural_check_after_fast_loading() {
    let source = temporary_dictionary("word\n");
    let artifact = temporary_file("");
    let compile_arguments = [
        "ferrolex".to_owned(),
        "compile".to_owned(),
        "--dictionary".to_owned(),
        source.path.to_string_lossy().into_owned(),
        "-o".to_owned(),
        artifact.path.to_string_lossy().into_owned(),
    ];
    run(compile_arguments).expect("compiler inputs are usable");

    let mut bytes = fs::read(&artifact.path).expect("the artifact exists");
    let data_offset = u64::from_le_bytes(
        bytes[40..48]
            .try_into()
            .expect("compiled header has a data offset"),
    );
    let data_offset = usize::try_from(data_offset).expect("test platform supports offsets");
    bytes[data_offset] = 0xff;
    refresh_compiled_checksum(&mut bytes);
    fs::write(&artifact.path, bytes).expect("the artifact is writable");
    let validate_arguments = [
        "ferrolex".to_owned(),
        "validate".to_owned(),
        "--compiled".to_owned(),
        artifact.path.to_string_lossy().into_owned(),
    ];

    assert_eq!(
        run(validate_arguments).expect("the artifact is readable"),
        RunOutcome::Misspelled
    );
}

#[test]
fn parses_compiled_artifact_validation_without_changing_hunspell_syntax() {
    let command =
        parse_arguments(["ferrolex", "validate", "--compiled", "words.flex"].map(str::to_owned))
            .expect("the command is valid");

    assert_eq!(
        command,
        Command::Validate(ValidateCommand::Compiled {
            path: PathBuf::from("words.flex"),
            output_format: OutputFormat::Text,
        })
    );
}

#[test]
fn rejects_incomplete_hunspell_validation_paths() {
    let error = parse_arguments(["ferrolex", "validate", "de.aff"].map(str::to_owned))
        .expect_err("both dictionary files are required");

    assert!(matches!(error, CliError::Usage(message) if message.contains("AFF path")));
}

fn validate_files(options: &[&str], affix: &str, words: &[u8]) -> RunOutcome {
    let affix = temporary_file(affix);
    let words = temporary_bytes(words);
    let arguments = ["ferrolex", "validate"]
        .iter()
        .chain(options)
        .map(ToString::to_string)
        .chain([&affix, &words].map(|file| file.path.to_string_lossy().into_owned()));
    run(arguments).expect("the files are readable")
}

#[test]
fn hunspell_validation_reports_errors_with_the_exit_code() {
    let valid = "SET UTF-8\nSFX S N 1\nSFX S 0 s .\n";
    assert_eq!(
        validate_files(&[], valid, b"1\nword/S\n"),
        RunOutcome::Success
    );
    let unknown_charset = "SET unknown\n";
    assert_eq!(
        validate_files(&[], unknown_charset, b"1\nword\n"),
        RunOutcome::Misspelled
    );
}

#[test]
fn hunspell_validation_uses_the_declared_charset() {
    assert_eq!(
        validate_files(&[], "SET ISO-8859-1\n", b"1\ncaf\xe9\n"),
        RunOutcome::Success
    );
}

#[test]
fn slightly_malformed_files_need_tolerance() {
    let wrong_count = "SET UTF-8\nREP 1\nREP a b\nREP c d\n";
    assert_eq!(
        validate_files(&[], wrong_count, b"1\nword\n"),
        RunOutcome::Misspelled
    );
    assert_eq!(
        validate_files(&["--tolerant"], wrong_count, b"1\nword\n"),
        RunOutcome::Success
    );

    let sources = temporary_hunspell_sources(wrong_count, "1\nword\n");
    let import =
        |options| import_hunspell_files(&sources.affix_path, &sources.dictionary_path, options);
    let error = import(ImportOptions::default()).expect_err("the count is wrong");
    assert!(error.to_string().ends_with("; `--tolerant` accepts it"));
    import(ImportOptions::tolerant()).unwrap();
}

#[test]
fn commands_load_hunspell_files() {
    let sources = temporary_hunspell_sources("SET UTF-8\nSFX S N 1\nSFX S 0 s .\n", "1\nword/S\n");
    let source = temporary_file("words\n");
    let source = source.path.to_string_lossy();
    for (command, argument) in [
        ("check", "words"),
        ("explain", "words"),
        ("suggest", "wrods"),
        ("analyze", source.as_ref()),
    ] {
        let arguments = [
            "ferrolex",
            command,
            "--hunspell",
            &sources.affix_path.to_string_lossy(),
            argument,
        ]
        .map(str::to_owned);
        assert_eq!(
            run(arguments).expect("the dictionary loads"),
            RunOutcome::Success,
            "{command}"
        );
    }
}

#[test]
fn rejects_an_option_where_a_dictionary_path_is_required() {
    let error = parse_arguments(
        ["ferrolex", "check", "--dictionary", "--unknown", "word"].map(str::to_owned),
    )
    .expect_err("an option is not a dictionary path");

    assert!(matches!(error, CliError::Usage(message) if message.contains("requires a path")));
}

#[test]
fn returns_conventional_check_exit_codes() {
    let dictionary = temporary_dictionary("Straße\n");
    let arguments = |word: &str| {
        [
            "ferrolex".to_owned(),
            "check".to_owned(),
            "--dictionary".to_owned(),
            dictionary.path.to_string_lossy().into_owned(),
            word.to_owned(),
        ]
    };

    assert_eq!(
        run(arguments("Straße")).expect("dictionary is readable"),
        RunOutcome::Success
    );
    assert_eq!(
        run(arguments("Strasse")).expect("dictionary is readable"),
        RunOutcome::Misspelled
    );
}

#[test]
fn checks_single_words_with_the_same_nfc_fallback_as_files() {
    let dictionary = temporary_dictionary("café\n");
    let arguments = [
        "ferrolex".to_owned(),
        "check".to_owned(),
        "--dictionary".to_owned(),
        dictionary.path.to_string_lossy().into_owned(),
        "cafe\u{301}".to_owned(),
    ];

    assert_eq!(
        run(arguments).expect("dictionary and word are readable"),
        RunOutcome::Success
    );
}

#[test]
fn add_word_rejects_entries_that_would_be_lost_on_reload() {
    let dictionary = temporary_dictionary("normal\n");

    let error =
        add_word("#tag", &dictionary.path).expect_err("comment-looking words cannot be persisted");

    assert!(matches!(
        error,
        CliError::InvalidUserWord(UserWordError::NotStorable)
    ));
    assert_eq!(
        fs::read_to_string(&dictionary.path).expect("dictionary remains readable"),
        "normal\n"
    );
}

#[test]
fn checks_every_natural_language_word_in_a_file() {
    let dictionary = temporary_dictionary("Café\nStraße\n");
    let input = temporary_file("Café, Strasse!\nStraße\n");
    let arguments = [
        "ferrolex".to_owned(),
        "check".to_owned(),
        "--dictionary".to_owned(),
        dictionary.path.to_string_lossy().into_owned(),
        "--file".to_owned(),
        input.path.to_string_lossy().into_owned(),
    ];

    assert_eq!(
        run(arguments).expect("inputs are readable"),
        RunOutcome::Misspelled
    );
}

#[test]
fn counts_columns_as_unicode_scalar_values() {
    let text = "Café\nStrasse";
    assert_eq!(LineIndex::new(text).line_and_column(text, 6), (2, 1));
}

#[test]
fn analyze_skips_vcs_metadata_and_non_utf8_files() {
    let dictionary = temporary_dictionary("correct\n");
    let directory = temporary_directory();
    let source = directory.path.join("source.txt");
    let binary = directory.path.join("binary.bin");
    let git_index = directory.path.join(".git/index");
    let metadata_file = directory.path.join(".hg");
    fs::create_dir_all(git_index.parent().expect("index has a parent"))
        .expect("the temporary directory is writable");
    fs::write(&source, "misspelt").expect("the temporary directory is writable");
    fs::write(&binary, [0xff]).expect("the temporary directory is writable");
    fs::write(&git_index, [0xff]).expect("the temporary directory is writable");
    fs::write(&metadata_file, "correct").expect("the temporary directory is writable");

    assert_eq!(
        analysis_paths(&directory.path, &[], &[], true).expect("paths are readable"),
        vec![metadata_file, binary.clone(), source]
    );
    assert_eq!(
        read_analysis_source(&binary).expect("binary files are skipped"),
        None
    );
    assert_eq!(
        analyze(&AnalyzeCommand {
            sources: DictionarySources {
                dictionary_paths: vec![dictionary.path.clone()],
                ..DictionarySources::default()
            },
            config_path: None,
            comment_syntax: None,
            include_patterns: Vec::new(),
            exclude_patterns: Vec::new(),
            respect_ignore_files: true,
            suggest: false,
            output_format: OutputFormat::Text,
            path: directory.path.clone(),
        })
        .expect("analysis continues after a non-UTF-8 file"),
        RunOutcome::Misspelled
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
    let directory = temporary_directory();
    for (file, contents) in files {
        let path = directory.path.join(file);
        fs::create_dir_all(path.parent().expect("a file has a parent"))
            .expect("the temporary directory is writable");
        fs::write(path, contents).expect("the temporary directory is writable");
    }
    let owned = |patterns: &[&str]| patterns.iter().map(ToString::to_string).collect::<Vec<_>>();
    analysis_paths(
        &directory.path,
        &owned(includes),
        &owned(excludes),
        respect_ignore_files,
    )
    .expect("the patterns are valid and the files are readable")
    .iter()
    .map(|path| {
        path.strip_prefix(&directory.path)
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

    let directory = temporary_directory();
    let file = directory.path.join("a.txt");
    fs::write(&file, "").expect("the temporary directory is writable");
    let locked = [".hg", "private"].map(|name| directory.path.join(name));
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
            &directory.path,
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
    let directory = temporary_directory();
    let ignored = directory.path.join("ignored.txt");
    fs::write(directory.path.join(".gitignore"), "ignored.txt\n")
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
    let directory = temporary_directory();
    let file = directory.path.join("real/file.txt");
    fs::create_dir_all(file.parent().expect("a file has a parent"))
        .expect("the temporary directory is writable");
    fs::write(&file, "").expect("the temporary directory is writable");
    std::os::unix::fs::symlink(&file, directory.path.join("link.txt"))
        .expect("the temporary directory is writable");
    std::os::unix::fs::symlink("real", directory.path.join("linked"))
        .expect("the temporary directory is writable");

    assert_eq!(
        analysis_paths(&directory.path, &[], &[], true).expect("paths are readable"),
        [file]
    );
}

#[test]
fn analyze_reports_an_invalid_glob() {
    let directory = temporary_directory();
    let invalid = ["!target/**".to_owned()];
    for (includes, excludes) in [(&invalid[..], &[][..]), (&[], &invalid)] {
        let error = analysis_paths(&directory.path, includes, excludes, true)
            .expect_err("a leading `!` is not negation");
        assert!(error.to_string().starts_with("invalid glob `!target/**`: "));
    }
}

struct TemporaryDictionary {
    path: PathBuf,
}

struct TemporaryDirectory {
    path: PathBuf,
}

struct TemporaryHunspellSources {
    affix_path: PathBuf,
    dictionary_path: PathBuf,
}

impl Drop for TemporaryHunspellSources {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.affix_path);
        let _ = fs::remove_file(&self.dictionary_path);
    }
}

impl Drop for TemporaryDictionary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

impl Drop for TemporaryDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn temporary_dictionary(contents: &str) -> TemporaryDictionary {
    temporary_file(contents)
}

fn temporary_file(contents: &str) -> TemporaryDictionary {
    temporary_bytes(contents.as_bytes())
}

fn temporary_bytes(contents: &[u8]) -> TemporaryDictionary {
    let sequence = NEXT_TEMPORARY_FILE.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "ferrolex-cli-test-{}-{sequence}.txt",
        std::process::id()
    ));
    fs::write(&path, contents).expect("the temporary directory is writable");
    TemporaryDictionary { path }
}

fn temporary_directory() -> TemporaryDirectory {
    let sequence = NEXT_TEMPORARY_FILE.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "ferrolex-cli-test-directory-{}-{sequence}",
        std::process::id()
    ));
    fs::create_dir(&path).expect("the temporary directory is writable");
    TemporaryDirectory { path }
}

fn temporary_hunspell_sources(affix: &str, dictionary: &str) -> TemporaryHunspellSources {
    let sequence = NEXT_TEMPORARY_FILE.fetch_add(1, Ordering::Relaxed);
    let stem = std::env::temp_dir().join(format!(
        "ferrolex-cli-hunspell-test-{}-{sequence}",
        std::process::id()
    ));
    let affix_path = stem.with_extension("aff");
    let dictionary_path = stem.with_extension("dic");
    fs::write(&affix_path, affix).expect("the temporary directory is writable");
    fs::write(&dictionary_path, dictionary).expect("the temporary directory is writable");
    TemporaryHunspellSources {
        affix_path,
        dictionary_path,
    }
}

fn refresh_compiled_checksum(bytes: &mut [u8]) {
    const CHECKSUM_OFFSET: usize = 16;
    const CHECKSUM_END: usize = 24;
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    let checksum = bytes
        .iter()
        .enumerate()
        .fold(OFFSET_BASIS, |hash, (index, byte)| {
            let byte = if (CHECKSUM_OFFSET..CHECKSUM_END).contains(&index) {
                0
            } else {
                *byte
            };
            (hash ^ u64::from(byte)).wrapping_mul(PRIME)
        });
    bytes[CHECKSUM_OFFSET..CHECKSUM_END].copy_from_slice(&checksum.to_le_bytes());
}
