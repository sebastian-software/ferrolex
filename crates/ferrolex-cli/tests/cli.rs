//! Runs the command line tool as a process.

use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use tempfile::TempDir;

/// A directory with some files, in which the program runs.
struct Project(TempDir);

impl Project {
    fn new<Contents: AsRef<[u8]>>(files: &[(&str, Contents)]) -> Self {
        let project = Self(TempDir::new().expect("the directory is created"));
        for (name, contents) in files {
            project.write(name, contents);
        }
        project
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn write(&self, name: &str, contents: impl AsRef<[u8]>) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().expect("a file has a parent"))
            .expect("the directory is created");
        fs::write(path, contents).expect("the file is written");
    }

    /// The program without the words and the choices of the person who runs the tests.
    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ferrolex"));
        command
            .current_dir(&self.0)
            .env("CI", "true")
            .env("DO_NOT_TRACK", "1")
            .env("APP_TRACKING_STATE_DIR", self.path("tracking"))
            .env("XDG_CONFIG_HOME", self.path("config"))
            .args(arguments);
        command
    }

    /// Runs the program with arguments that are separated by spaces.
    fn run(&self, arguments: &str) -> Finished {
        self.run_all(&arguments.split_whitespace().collect::<Vec<_>>())
    }

    fn run_all(&self, arguments: &[&str]) -> Finished {
        finish(self.command(arguments).stdin(Stdio::null()))
    }

    fn run_with_input(&self, arguments: &str, input: &str) -> Finished {
        let arguments: Vec<_> = arguments.split_whitespace().collect();
        let mut child = self
            .command(&arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the program starts");
        let mut stdin = child.stdin.take().expect("the input is a pipe");
        stdin
            .write_all(input.as_bytes())
            .expect("the program reads the input");
        drop(stdin);
        Finished::new(child.wait_with_output().expect("the program ends"))
    }
}

/// What a process has left behind.
#[derive(Debug)]
struct Finished {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Finished {
    fn new(output: std::process::Output) -> Self {
        Self {
            code: output.status.code(),
            stdout: String::from_utf8(output.stdout).expect("the output is UTF-8"),
            stderr: String::from_utf8(output.stderr).expect("the messages are UTF-8"),
        }
    }

    /// Checks the exit code and the whole output. There must not be any messages.
    #[track_caller]
    fn assert(&self, code: i32, stdout: &str) {
        assert_eq!(self.code, Some(code), "{self:?}");
        assert_eq!(self.stdout, stdout);
        assert_eq!(self.stderr, "");
    }

    /// Checks that there is no output, only a message with these parts.
    #[track_caller]
    fn assert_failure(&self, code: i32, parts: &[&str]) {
        assert_eq!(self.code, Some(code), "{self:?}");
        assert_eq!(self.stdout, "");
        for part in parts {
            assert!(self.stderr.contains(part), "{part} is missing: {self:?}");
        }
    }

    fn json(&self) -> Vec<Value> {
        self.stdout
            .lines()
            .map(|line| serde_json::from_str(line).expect("each line is JSON"))
            .collect()
    }
}

fn finish(command: &mut Command) -> Finished {
    Finished::new(command.output().expect("the program runs"))
}

const NO_FILES: &[(&str, &str)] = &[];

#[test]
fn help_and_version_are_a_success() {
    let project = Project::new(NO_FILES);
    let version = format!("ferrolex {}\n", env!("CARGO_PKG_VERSION"));
    for arguments in ["--version", "-V"] {
        project.run(arguments).assert(0, &version);
    }
    let help = project.run("--help");
    help.assert(0, &help.stdout);
    assert!(help.stdout.contains("Exit status:"));
    for command in ["check", "suggest", "explain", "analyze", "compile"] {
        let help = project.run(&format!("{command} --help"));
        help.assert(0, &help.stdout);
        let usage = format!("Usage: ferrolex {command} ");
        assert!(help.stdout.contains(&usage), "{help:?}");
    }
}

/// The help shows examples that people copy, so they have to work.
#[test]
fn examples_in_the_help_work() {
    let affix = "SET UTF-8\nREP 1\nREP iev eiv\nCOMPOUNDFLAG C\n";
    let project = Project::new(&[
        ("words.txt", "word\nsome\ntext\n"),
        ("en_US.aff", affix),
        ("en_US.dic", "2\nreceive\nword\n"),
        ("de_DE.aff", affix),
        ("de_DE.dic", "2\nHaustür/C\nschlüssel/C\n"),
        ("README.md", "word"),
        ("CHANGELOG.md", "word"),
        ("src/lib.rs", "word"),
    ]);
    let mut count = 0;
    // `compile` writes the file for the next two.
    for command in [
        "check",
        "suggest",
        "explain",
        "analyze",
        "compile",
        "inspect",
        "validate",
        "dictionary",
    ] {
        let help = project.run(&format!("{command} --help")).stdout;
        let (_, examples) = help.split_once("Example").expect("there are examples");
        for example in examples.lines() {
            let Some((_, arguments)) = example.split_once("ferrolex ") else {
                continue;
            };
            // There are no downloads in tests.
            let code = if arguments.contains("install") { 3 } else { 0 };
            let finished = if example.contains(" | ") {
                project.run_with_input(arguments, "some text")
            } else {
                project.run(arguments)
            };
            assert_eq!(finished.code, Some(code), "{example}: {finished:?}");
            count += 1;
        }
    }
    assert_eq!(count, 12);
}

#[test]
fn messages_name_the_problem_and_the_exit_code_its_kind() {
    let project = Project::new(&[("broken.txt", b"\xff".as_slice())]);

    let refused = project.run("check --tyop word");
    refused.assert_failure(
        2,
        &["unexpected argument '--tyop'", "Usage: ferrolex check"],
    );
    let no_dictionary = project.run("check word");
    no_dictionary.assert_failure(2, &["error: no dictionary: use `--dictionary`"]);

    let missing = project.run("check --dictionary missing.txt word");
    missing.assert_failure(3, &["error: could not read `missing.txt`: "]);
    assert_eq!(missing.stderr.lines().count(), 1, "{missing:?}");
    let not_text = project.run("check --dictionary broken.txt word");
    not_text.assert_failure(3, &["error: could not read `broken.txt`: "]);
}

/// The variables from which `app-tracking` concludes that the program runs in CI.
const CI_VARIABLES: [&str; 8] = [
    "CI",
    "CONTINUOUS_INTEGRATION",
    "GITHUB_ACTIONS",
    "GITLAB_CI",
    "BUILDKITE",
    "CIRCLECI",
    "JENKINS_URL",
    "TF_BUILD",
];

#[test]
fn downloads_without_online_services_fail_and_name_the_archive() {
    let path = std::path::Path::new("dictionaries").join("vi_VN");
    let project = Project::new(NO_FILES);
    for (ci, reason) in [
        (true, "online services are not available in CI"),
        (
            false,
            "online services are off; `ferrolex telemetry services`",
        ),
    ] {
        for command in ["fetch", "install"] {
            let mut program =
                project.command(&["dictionary", command, "vi_VN", "--cache", "dictionaries"]);
            if !ci {
                // Like a script on a computer: not in CI, but without a terminal.
                program.env_remove("DO_NOT_TRACK");
                for variable in CI_VARIABLES {
                    program.env_remove(variable);
                }
            }
            let failed = finish(program.stdin(Stdio::null()));
            failed.assert_failure(
                3,
                &[
                    reason,
                    &format!("unpack it into `{}`", path.display()),
                    "https://assets.ferrolex.dev/dictionaries/vi_VN/",
                ],
            );
            assert!(!failed.stderr.contains("downloading"), "{failed:?}");
            let state = project.path("tracking");
            assert!(!state.exists(), "nothing is stored without an answer");
        }
    }
}

#[test]
fn flat_archives_need_a_locale_directory() {
    let project = Project::new(NO_FILES);
    let failed = project.run("dictionary install de_AT --cache dictionaries");
    let path = std::path::Path::new("dictionaries").join("de_AT");
    failed.assert_failure(3, &[&format!("unpack it into `{}`", path.display())]);
}

/// People can unpack an archive into the cache, but also something else.
#[test]
fn other_files_in_the_dictionary_cache_are_not_used() {
    for file in ["cache/vi_VN/vi_VN.aff", "cache/vi_VN/vi_VN.dic"] {
        let project = Project::new(&[(file, "SET UTF-8\n")]);
        for command in ["fetch", "install"] {
            let failed = project.run(&format!("dictionary {command} vi_VN --cache cache"));
            failed.assert_failure(
                3,
                &[
                    "error: could not use the dictionary cache: `cache",
                    "was not replaced",
                    "dictionary install --replace",
                ],
            );
        }
    }
}

#[test]
fn only_install_accepts_replace_and_still_requires_a_download() {
    let project = Project::new(&[("cache/vi_VN/vi_VN.aff", "old")]);
    project
        .run("dictionary fetch vi_VN --cache cache --replace")
        .assert_failure(2, &["--replace"]);
    project
        .run("dictionary install vi_VN --cache cache --replace")
        .assert_failure(3, &["could not download"]);
    project
        .run("dictionary install vi_VN --cache cache")
        .assert_failure(3, &["was not replaced"]);
}

#[test]
fn choices_for_online_services_need_a_terminal_or_an_explicit_answer() {
    let project = Project::new(NO_FILES);
    let status = project.run("telemetry status");
    assert_eq!(status.code, Some(0));
    assert_ne!(status.stdout, "");
    for arguments in ["telemetry enable", "telemetry profile reset"] {
        project.run(arguments).assert_failure(2, &["error: "]);
    }

    // Without a terminal and outside of CI, choices can be turned off and are stored.
    let telemetry = |action| {
        let mut program = project.command(&["telemetry", action]);
        for variable in CI_VARIABLES {
            program.env_remove(variable);
        }
        finish(program.env_remove("DO_NOT_TRACK").stdin(Stdio::null()))
    };
    let disabled = telemetry("disable");
    assert_eq!(disabled.code, Some(0), "{disabled:?}");
    let profile = fs::read_dir(project.path("tracking"))
        .expect("the choices are stored")
        .next()
        .expect("there is one profile")
        .expect("the profile can be read");
    let state = profile.path().join("ferrolex/events-v1/state.json");
    assert!(state.is_file(), "{}", state.display());
    fs::write(state, "damaged").expect("the state can be written");
    let failed = telemetry("status");
    failed.assert_failure(3, &["error: "]);
    // The message is a whole sentence, so no cause follows it.
    assert!(failed.stderr.ends_with(".\n"), "{failed:?}");
}

#[test]
fn compiled_word_lists_have_the_same_words() {
    for (contents, description) in [
        ("# comment\n Straße \n\n東京\nStraße\n", "2 words"),
        // Tabs in a comment or at the end of a line are not frequencies.
        ("# comment\t5\nStraße\t\n東京\n", "2 words"),
        (
            "# comment\t5\nStraße\t1\n東京\t9\n",
            "frequency-annotated words",
        ),
    ] {
        let project = Project::new(&[("words.txt", contents)]);
        let compiled = project.run("compile --dictionary words.txt -o words.flexdic");
        assert_eq!(compiled.code, Some(0), "{compiled:?}");
        assert_eq!(
            compiled.stdout,
            format!("compiled: words.flexdic ({description})\n")
        );
        for source in ["--dictionary words.txt", "--compiled words.flexdic"] {
            for word in ["Straße", "東京"] {
                let checked = project.run(&format!("check {source} {word}"));
                checked.assert(0, &format!("accepted: {word}\n"));
            }
            for word in ["Strasse", "comment", "5"] {
                let checked = project.run(&format!("check {source} {word}"));
                checked.assert(1, &format!("misspelled: {word}\n"));
            }
        }
        let inspected = project.run("inspect words.flexdic");
        assert_eq!(inspected.code, Some(0));
        assert!(inspected.stdout.contains("\nentries: 2\n"), "{inspected:?}");
        project
            .run("validate --compiled words.flexdic")
            .assert(0, "valid: words.flexdic\n");
    }
}

#[test]
fn compile_reports_long_running_phases_on_stderr() {
    let project = Project::new(&[("words.txt", "alpha\nbeta\n")]);
    let compiled = project.run("compile --dictionary words.txt -o words.flexdic");
    assert_eq!(
        compiled.stderr,
        "reading word list from words.txt...\n\
         building word-list artifact...\n\
         writing compiled artifact to words.flexdic...\n"
    );
}

#[test]
fn compile_never_overwrites_its_source() {
    let project = Project::new(&[("words.txt", "alpha\nbeta\n")]);
    let source = project.path("words.txt");
    fs::hard_link(&source, project.path("hardlink.txt")).expect("links are supported");
    #[cfg(unix)]
    std::os::unix::fs::symlink("words.txt", project.path("symlink.txt"))
        .expect("links are supported");
    #[cfg(unix)]
    let outputs = ["words.txt", "./words.txt", "hardlink.txt", "symlink.txt"];
    #[cfg(not(unix))]
    let outputs = ["words.txt", "./words.txt", "hardlink.txt"];
    for output in outputs {
        project
            .run(&format!("compile --dictionary words.txt -o {output}"))
            .assert_failure(2, &["refers to source dictionary `words.txt`"]);
        let words = fs::read(&source).expect("the source still exists");
        assert_eq!(words, b"alpha\nbeta\n", "{output}");
    }
}

#[cfg(unix)]
#[test]
fn compile_replaces_an_existing_write_only_file() {
    use std::os::unix::fs::PermissionsExt as _;

    let project = Project::new(&[("words.txt", "alpha\nbeta\n")]);
    let output = project.path("words.flexdic");
    let compile = || project.run("compile --dictionary words.txt -o words.flexdic");
    let set_mode = |mode| {
        fs::set_permissions(&output, fs::Permissions::from_mode(mode))
            .expect("the test owns the file");
    };
    assert_eq!(compile().code, Some(0));
    let expected = fs::read(&output).expect("the file is readable");

    project.write("words.flexdic", vec![0; expected.len() + 100]);
    set_mode(0o200);
    let compiled = compile();
    set_mode(0o600);
    assert_eq!(compiled.code, Some(0), "{compiled:?}");
    assert_eq!(fs::read(&output).expect("the file is readable"), expected);
}

#[test]
fn check_reads_words_files_and_the_standard_input() {
    let project = Project::new(&[
        ("words.txt", "Café\nStraße\n-ish\n--file=x\n"),
        ("first.txt", "Café, Straße!\n"),
        ("second.txt", "Café\nCafé, Strasse!\n"),
    ]);
    let check = "check --dictionary words.txt";

    // With another form of the last letter.
    project
        .run(&format!("{check} Cafe\u{301}"))
        .assert(0, "accepted: Cafe\u{301}\n");
    for word in ["-ish", "--file=x"] {
        project
            .run(&format!("{check} -- {word}"))
            .assert(0, &format!("accepted: {word}\n"));
    }
    project
        .run(&format!("{check} --file first.txt"))
        .assert(0, "");
    project
        .run(&format!("{check} --file first.txt second.txt first.txt"))
        .assert(1, "second.txt:2:7: misspelled: Strasse\n");
    project
        .run_with_input(&format!("{check} --file -"), "Straße mispelt\n")
        .assert(1, "-:1:8: misspelled: mispelt\n");
    for files in ["--file - -", "--file - --file first.txt -"] {
        project
            .run(&format!("{check} {files}"))
            .assert_failure(2, &["error: the standard input can only be read once"]);
    }
}

#[test]
fn check_looks_up_hyphenated_words_as_a_whole() {
    let project = Project::new(&[
        // Only the suffix knows the letter ê and the pronoun.
        ("pt.aff", "SET UTF-8\nSFX L Y 1\nSFX L er ê-lo er\n"),
        ("pt.dic", "2\nfazer/L\nanti\n"),
        ("text.txt", "fazê-lo anti-fazê-lo\nfazê faze-lo\n"),
    ]);

    project
        .run("check --hunspell pt.aff --file text.txt")
        .assert(
            1,
            "text.txt:2:1: misspelled: fazê\n\
             text.txt:2:6: misspelled: faze\n\
             text.txt:2:11: misspelled: lo\n",
        );
}

#[test]
fn check_and_suggest_write_json() {
    let project = Project::new(&[("words.txt", "correct\nreceive\nrecipe\nquo\"te\n")]);
    let checked = project.run("check --format=json --dictionary words.txt quo\"te");
    assert_eq!(checked.code, Some(0));
    assert_eq!(
        checked.json(),
        [json!({
            "type": "word",
            "command": "check",
            "word": "quo\"te",
            "status": "accepted",
        })]
    );

    let suggested = project.run("suggest --format json --dictionary words.txt recieve");
    assert_eq!(suggested.code, Some(0));
    let suggestions = suggested.json();
    assert_eq!(
        suggestions.first(),
        Some(&json!({ "type": "suggestion", "word": "receive" }))
    );
    assert_eq!(
        suggestions.last(),
        Some(&json!({
            "type": "suggestion-summary",
            "word": "recieve",
            "completeness": "complete",
            "complete": true,
        }))
    );
}

#[test]
fn all_dictionaries_contribute_suggestions() {
    let project = Project::new(&[
        ("words.txt", "receive\n"),
        ("more.txt", "deceive\n"),
        ("en.aff", "SET UTF-8\nREP 1\nREP iev eiv\n"),
        ("en.dic", "1\nreceiver\n"),
        ("de.aff", "SET UTF-8\nREP 1\nREP hc ch\n"),
        ("de.dic", "1\nSuche\n"),
    ]);
    project.run("compile --dictionary more.txt -o more.flexdic");
    let dictionaries =
        "--dictionary words.txt --compiled more.flexdic --hunspell en.aff --hunspell de.aff";
    for (word, suggestion) in [
        ("recieve", "receive"),
        ("decieve", "deceive"),
        ("reciever", "receiver"),
        ("Suhce", "Suche"),
    ] {
        project
            .run(&format!("check {dictionaries} {suggestion}"))
            .assert(0, &format!("accepted: {suggestion}\n"));
        let suggested = project.run(&format!("suggest {dictionaries} {word}"));
        assert_eq!(suggested.code, Some(0));
        let mut lines = suggested.stdout.lines();
        let line = format!("suggestion: {suggestion}");
        assert!(lines.any(|actual| actual == line), "{suggested:?}");
    }
}

#[test]
fn suggestions_can_be_limited() {
    let project = Project::new(&[("words.txt", "cat\ncot\ncut\n")]);
    let suggest = "suggest --dictionary words.txt";
    project
        .run(&format!("{suggest} cxt"))
        .assert(0, "suggestion: cat\nsuggestion: cot\nsuggestion: cut\n");
    project
        .run(&format!("{suggest} --max-results 1 cxt"))
        .assert(0, "suggestion: cat\n");
}

#[test]
fn analyze_reports_findings_as_text_and_json() {
    let project = Project::new(&[("words.txt", "receive\n"), ("source.txt", "recieve\n")]);
    let analyze = "analyze --dictionary words.txt source.txt";
    project
        .run(analyze)
        .assert(1, "source.txt:1:1: misspelled: recieve\n");
    project.run(&format!("{analyze} --suggest")).assert(
        1,
        "source.txt:1:1: misspelled: recieve\nsource.txt:1:1: suggestion: receive\n",
    );
    let mut finding = json!({
        "type": "finding",
        "kind": "spelling",
        "command": "analyze",
        "path": "source.txt",
        "line": 1,
        "column": 1,
        "word": "recieve",
        "suggestions": [],
    });
    let analyzed = project.run(&format!("{analyze} --format json"));
    assert_eq!(analyzed.json(), [finding.clone()]);
    finding["suggestions"] = json!(["receive"]);
    finding["completeness"] = "complete".into();
    let analyzed = project.run(&format!("{analyze} --format json --suggest"));
    assert_eq!(analyzed.json(), [finding]);
}

#[test]
fn analyze_follows_the_project_configuration() {
    let project = Project::new(&[
        ("config/words.txt", "Auth\n"),
        (
            "config/ferrolex.conf",
            "dictionary = words.txt\n\
             ignore-word = Ferrolex\n\
             ignore-pattern = ^generated_[a-z]+$\n\
             single-letter-prefix = separate\n",
        ),
        ("source.txt", "Ferrolex OAuth generated_token\n"),
        ("invalid.conf", "ignore-pattern = [\n"),
    ]);
    project
        .run("analyze --config config/ferrolex.conf source.txt")
        .assert(0, "");
    project
        .run("analyze --config invalid.conf --dictionary config/words.txt source.txt")
        .assert_failure(
            3,
            &["error: invalid project configuration `invalid.conf`: "],
        );
}

#[test]
fn analyze_follows_directives_in_comments() {
    let ignored = "<!-- ferrolex:ignore typo -->\ntypo\n";
    let project = Project::new(&[
        ("words.txt", "known\n"),
        ("page.md", ignored),
        ("page.txt", ignored),
        ("malformed.md", "<!-- ferrolex:ignore -->\n"),
    ]);
    for arguments in ["page.md", "page.txt --comment-syntax html"] {
        project
            .run(&format!("analyze --dictionary words.txt {arguments}"))
            .assert(0, "");
    }
    project
        .run("analyze --dictionary words.txt malformed.md")
        .assert(
            1,
            "malformed.md:1:1: malformed directive: missing-ignored-words\n",
        );
}

#[test]
fn analyze_selects_files_by_their_names() {
    let project = Project::new(&[
        ("words.txt", "known\n"),
        ("src/.ignore", "generated.rs\n"),
        ("src/generated.rs", "typo"),
        ("src/lib.rs", "typo"),
        ("src/notes.md", "typo"),
        ("src/tests.rs", "typo"),
    ]);
    for (arguments, names) in [
        ("", ["lib.rs", "notes.md", "tests.rs"].as_slice()),
        ("--include *.rs", &["lib.rs", "tests.rs"]),
        ("--exclude *.md --exclude tests.*", &["lib.rs"]),
        ("--include *.rs --exclude tests.*", &["lib.rs"]),
        (
            "--no-ignore --include *.rs",
            &["generated.rs", "lib.rs", "tests.rs"],
        ),
    ] {
        let analyzed = project.run(&format!(
            "analyze --dictionary words.txt --format json {arguments} src"
        ));
        assert_eq!(analyzed.code, Some(1), "{analyzed:?}");
        let findings = analyzed.json();
        let paths = findings
            .iter()
            .map(|finding| finding["path"].as_str().expect("a path is text"));
        let names = names
            .iter()
            .map(|name| Path::new("src").join(name).display().to_string());
        assert_eq!(
            paths.collect::<Vec<_>>(),
            names.collect::<Vec<_>>(),
            "{arguments}"
        );
    }
}

#[test]
fn analyze_skips_metadata_and_files_without_text() {
    let project = Project::new(&[
        ("words.txt", b"correct\n".as_slice()),
        ("src/.git/index", b"mispelt"),
        ("src/binary.bin", b"\xff"),
        ("src/source.txt", b"mispelt"),
    ]);
    let analyzed = project.run("analyze --dictionary words.txt src");
    assert_eq!(analyzed.code, Some(1));
    let source = Path::new("src").join("source.txt");
    let finding = format!("{}:1:1: misspelled: mispelt\n", source.display());
    assert_eq!(analyzed.stdout, finding);
    assert!(
        analyzed.stderr.contains("skipping non-UTF-8 input"),
        "{analyzed:?}"
    );
}

#[test]
fn analyze_reports_files_in_the_order_of_their_paths() {
    let project = Project::new(&[("words.txt", "receive\n")]);
    let mut expected = String::new();
    for number in 10..60 {
        let path = Path::new("src").join(format!("{number}.txt"));
        // Some files take much longer than those after them.
        let lines = if number % 8 == 0 { 2_000 } else { 1 };
        project.write(&path.to_string_lossy(), "recieve\n".repeat(lines));
        for line in 1..=lines {
            let place = format!("{}:{line}:1", path.display());
            writeln!(expected, "{place}: misspelled: recieve").unwrap();
            writeln!(expected, "{place}: suggestion: receive").unwrap();
        }
    }
    project
        .run("analyze --dictionary words.txt --suggest src")
        .assert(1, &expected);
}

#[test]
fn words_of_a_project_are_known_in_its_directory() {
    let project = Project::new(&[("source.txt", "projectterm\n")]);
    let path = Path::new(".").join(".ferrolex/words.txt");
    let path = path.display();
    project
        .run("dictionary add-word projectterm")
        .assert(0, &format!("added: {path}\n"));
    project
        .run("dictionary add-word projectterm")
        .assert(0, &format!("already present: {path}\n"));

    project
        .run("check projectterm")
        .assert(0, "accepted: projectterm\n");
    project
        .run("suggest projecttrm")
        .assert(0, "suggestion: projectterm\n");
    project.run("analyze source.txt").assert(0, "");
}

#[test]
fn global_words_are_known_everywhere() {
    let project = Project::new(NO_FILES);
    let other = Project::new(NO_FILES);
    let added = project.run("dictionary add-word --global globalterm");
    assert_eq!(added.code, Some(0), "{added:?}");

    let mut check = other.command(&["check", "globalterm"]);
    finish(check.env("XDG_CONFIG_HOME", project.path("config")))
        .assert(0, "accepted: globalterm\n");
    assert_eq!(other.run("check globalterm").code, Some(2));
}

#[test]
fn hunspell_dictionaries_are_loaded_from_their_files() {
    let project = Project::new(&[
        ("en.aff", "SET UTF-8\nTRY o\nSFX S N 1\nSFX S 0 s .\n"),
        ("en.dic", "1\nword/S\n"),
        ("source.txt", "words\n"),
    ]);
    for (arguments, stdout) in [
        ("check --hunspell en.aff words", "accepted: words\n"),
        ("suggest --hunspell en.aff wrods", "suggestion: words\n"),
        ("analyze --hunspell en.aff source.txt", ""),
        (
            "explain --hunspell en.aff words",
            "status: accepted\nword: words\n  stem: word\n  \
             suffix: flag=S strip=\"\" add=\"s\"\n",
        ),
        ("validate en.aff en.dic", "valid: en.dic\n"),
    ] {
        project.run(arguments).assert(0, stdout);
    }
}

#[test]
fn invalid_hunspell_dictionaries_are_a_finding_only_for_validate() {
    let project = Project::new(&[
        ("en.aff", "SET UTF-8\nICONV 1\nICONV only-source\n"),
        ("en.dic", "1\nword\n"),
    ]);
    project.run("check --hunspell en.aff word").assert_failure(
        3,
        &["error: invalid Hunspell dictionary `en.aff`: affix file, line 3: "],
    );

    let validated = project.run("validate en.aff en.dic");
    assert_eq!(validated.code, Some(1));
    assert!(validated.stdout.starts_with("en.aff:3: "), "{validated:?}");

    let validated = project.run("validate --format json en.aff en.dic");
    assert_eq!(validated.code, Some(1));
    let [problem, result] = &validated.json()[..] else {
        panic!("there are two records: {validated:?}");
    };
    assert_eq!(problem["type"], "diagnostic");
    assert_eq!(problem["path"], "en.aff");
    assert_eq!(problem["line"], 3);
    assert_eq!(problem["tolerable"], false);
    assert_eq!(
        *result,
        json!({ "type": "validation", "path": "en.dic", "status": "invalid" })
    );
}

#[test]
fn slightly_malformed_hunspell_dictionaries_need_tolerance() {
    let project = Project::new(&[
        ("en.aff", "SET UTF-8\nREP 1\nREP a b\nREP c d\n"),
        ("en.dic", "1\nword\n"),
    ]);
    let hint = "hint: `--tolerant` accepts the files\n";
    project
        .run("check --hunspell en.aff word")
        .assert_failure(3, &[hint]);
    let validated = project.run("validate en.aff en.dic");
    assert_eq!(validated.code, Some(1));
    assert!(validated.stdout.ends_with(hint), "{validated:?}");

    project
        .run("check --hunspell en.aff --tolerant word")
        .assert(0, "accepted: word\n");
    project
        .run("validate --tolerant en.aff en.dic")
        .assert(0, "valid: en.dic\n");
}

#[test]
fn hunspell_dictionaries_use_the_declared_charset() {
    let words = b"1\ncaf\xe9\n".as_slice();
    let project = Project::new(&[
        ("latin.aff", b"SET ISO-8859-1\n".as_slice()),
        ("latin.dic", words),
        ("unknown.aff", b"SET unknown\n"),
        ("unknown.dic", words),
    ]);
    project
        .run("validate latin.aff latin.dic")
        .assert(0, "valid: latin.dic\n");
    project
        .run("check --hunspell latin.aff café")
        .assert(0, "accepted: café\n");
    assert_eq!(
        project.run("validate unknown.aff unknown.dic").code,
        Some(1)
    );
}

#[test]
fn malformed_compiled_word_lists_are_a_finding_only_for_validate() {
    let project = Project::new(&[("words.flexdic", "not compiled")]);
    let validated = project.run("validate --format json --compiled words.flexdic");
    assert_eq!(validated.code, Some(1));
    assert_eq!(
        validated.json(),
        [
            json!({
                "type": "diagnostic",
                "command": "validate",
                "path": "words.flexdic",
                "line": null,
                "message": "compiled dictionary header is truncated (12 bytes)",
                "tolerable": false,
            }),
            json!({ "type": "validation", "path": "words.flexdic", "status": "invalid" }),
        ]
    );
    for arguments in ["inspect words.flexdic", "check --compiled words.flexdic a"] {
        project.run(arguments).assert_failure(
            3,
            &["error: invalid compiled word list `words.flexdic`: compiled dictionary header"],
        );
    }
    project
        .run("validate --compiled missing.flexdic")
        .assert_failure(3, &["could not read `missing.flexdic`"]);
}

#[test]
fn oversized_compiled_word_lists_are_not_read() {
    let project = Project::new(&[("words.flexdic", "")]);
    fs::File::options()
        .write(true)
        .open(project.path("words.flexdic"))
        .and_then(|file| file.set_len((128 << 20) + 1))
        .expect("the file can grow");
    project
        .run("check --compiled words.flexdic word")
        .assert_failure(3, &["exceeds the 128 MiB"]);
}

/// Loading checks only the header and the checksum, validating checks everything.
#[test]
fn validate_checks_the_whole_compiled_word_list() {
    let project = Project::new(&[("words.txt", "word\n")]);
    project.run("compile --dictionary words.txt -o words.flexdic");
    let mut bytes = fs::read(project.path("words.flexdic")).expect("the file is readable");
    let data_offset = u64::from_le_bytes(bytes[40..48].try_into().expect("eight bytes"));
    bytes[usize::try_from(data_offset).expect("a small file")] = 0xff;
    refresh_checksum(&mut bytes);
    project.write("words.flexdic", bytes);

    assert_eq!(project.run("inspect words.flexdic").code, Some(0));
    project
        .run("validate --compiled words.flexdic")
        .assert(1, "words.flexdic: word 0 is not valid UTF-8\n");
}

fn refresh_checksum(bytes: &mut [u8]) {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    bytes[16..24].fill(0);
    let checksum = bytes.iter().fold(OFFSET_BASIS, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(PRIME)
    });
    bytes[16..24].copy_from_slice(&checksum.to_le_bytes());
}

#[test]
fn ranking_files_beside_a_dictionary_enable_expansion() {
    let project = Project::new(&[
        ("en_US.aff", "SET UTF-8\n"),
        ("en_US.dic", "2\ncat\ncut\n"),
        ("en.freq.tsv", "# ferrolex-frequency-v1 en\ncut\t100\n"),
        (
            "en.errors.tsv",
            "ferrolex-errors-v1\ten\n0\t1\t0\t0\t0\t0\t0\t0\t0\t0",
        ),
    ]);
    project
        .run("suggest --hunspell en_US.aff cet")
        .assert(0, "suggestion: cut\nsuggestion: cat\n");
}

#[test]
fn analyze_ranks_repeated_words_in_their_own_context() {
    let source = format!("# Source SHA-256: {}", "a".repeat(64));
    let project = Project::new(&[
        ("en_US.aff", "SET UTF-8\n"),
        ("en_US.dic", "3\ncat\ncut\nthe\n"),
        (
            "en.freq.tsv",
            &format!("# ferrolex-frequency-v1 en\n{source}\ncat\t5\ncut\t100\n"),
        ),
        (
            "en.pairs.tsv",
            &format!("# ferrolex-pairs-v1 en\n{source}\nthe\tcat\t5\n"),
        ),
        (
            "en.errors-v2.tsv",
            "ferrolex-errors-v2\ten\n0\t1\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0",
        ),
        ("source.txt", "cet\nthe cet\nthe. cet\n"),
    ]);
    let result = project.run("analyze --hunspell en_US.aff --suggest --format json source.txt");
    let rows = result.json();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["suggestions"][0], "cut");
    assert_eq!(rows[1]["suggestions"][0], "cat");
    assert_eq!(rows[2]["suggestions"][0], "cut");
}
