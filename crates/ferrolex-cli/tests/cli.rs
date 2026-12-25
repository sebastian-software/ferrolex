//! Runs the command line tool as a process.

use std::fs;
use std::io::Write as _;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_TEMPORARY_DIRECTORY: AtomicUsize = AtomicUsize::new(0);

fn temporary_directory(label: &str) -> std::path::PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "ferrolex-cli-{label}-{}-{}",
        std::process::id(),
        NEXT_TEMPORARY_DIRECTORY.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&directory).expect("temporary directory is created");
    directory
}

/// The program without the choices that a developer has made for online services.
fn ferrolex() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ferrolex"));
    command.env("CI", "true").env("DO_NOT_TRACK", "1").env(
        "APP_TRACKING_STATE_DIR",
        std::env::temp_dir().join("ferrolex-cli-no-state"),
    );
    command
}

fn run(arguments: &[&str]) -> Output {
    ferrolex()
        .args(arguments)
        .output()
        .expect("CLI binary runs")
}

fn run_in(directory: &std::path::Path, arguments: &[&str]) -> Output {
    ferrolex()
        .current_dir(directory)
        .args(arguments)
        .output()
        .expect("CLI binary runs")
}

fn run_with_config_home(
    directory: &std::path::Path,
    config_home: &std::path::Path,
    arguments: &[&str],
) -> Output {
    ferrolex()
        .current_dir(directory)
        .env("XDG_CONFIG_HOME", config_home)
        .args(arguments)
        .output()
        .expect("CLI binary runs")
}

fn run_with_stdin(directory: &std::path::Path, arguments: &[&str], input: &str) -> Output {
    let mut child = ferrolex()
        .current_dir(directory)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("CLI binary starts");
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(input.as_bytes())
        .expect("stdin fixture is written");
    child.wait_with_output().expect("CLI binary exits")
}

fn json_lines(output: &Output) -> Vec<serde_json::Value> {
    String::from_utf8(output.stdout.clone())
        .expect("stdout is UTF-8")
        .lines()
        .map(|line| serde_json::from_str(line).expect("each stdout line is JSON"))
        .collect()
}

#[test]
fn every_command_has_a_focused_help_screen() {
    for command in [
        "check",
        "suggest",
        "explain",
        "analyze",
        "compile",
        "inspect",
        "validate",
        "dictionary",
        "telemetry",
    ] {
        let output = run(&[command, "--help"]);
        assert!(output.status.success(), "{command} help succeeds");
        let stdout = String::from_utf8(output.stdout).expect("help is UTF-8");
        assert!(stdout.starts_with(&format!("Usage: ferrolex {command}")));
        assert!(stdout.contains("Exit status:"));
    }
}

#[test]
fn version_and_error_contract_cross_the_process_boundary() {
    let version = run(&["--version"]);
    assert!(version.status.success());
    assert!(
        String::from_utf8(version.stdout)
            .expect("version is UTF-8")
            .starts_with("ferrolex ")
    );

    let usage = run(&["check", "word"]);
    assert_eq!(usage.status.code(), Some(2));
    assert!(
        String::from_utf8(usage.stderr)
            .expect("usage diagnostic is UTF-8")
            .contains("Usage: ferrolex")
    );

    let runtime = run(&["check", "--dictionary", "does-not-exist.txt", "word"]);
    assert_eq!(runtime.status.code(), Some(3));
    let stderr = String::from_utf8(runtime.stderr).expect("runtime diagnostic is UTF-8");
    assert!(stderr.contains("could not read dictionary"));
    assert!(!stderr.contains("Usage: ferrolex"));
}

#[test]
fn downloads_without_online_services_fail_and_name_the_archive() {
    let directory = temporary_directory("no-online-services");
    let state = directory.join("state");
    for (ci, reason) in [
        (true, "online services are not available in CI"),
        (
            false,
            "online services are off; `ferrolex telemetry services`",
        ),
    ] {
        for command in ["fetch", "install"] {
            let mut program = ferrolex();
            if !ci {
                // Like a script on a computer: not in CI, but without a terminal.
                program.env_remove("DO_NOT_TRACK");
                program.env_remove("CI").env_remove("GITHUB_ACTIONS");
            }
            let output = program
                .current_dir(&directory)
                .env("APP_TRACKING_STATE_DIR", &state)
                .args(["dictionary", command, "vi_VN", "--cache", "dictionaries"])
                .stdin(Stdio::null())
                .output()
                .expect("CLI binary runs");
            assert_eq!(output.status.code(), Some(3));
            assert_eq!(output.stdout, b"");
            let stderr = String::from_utf8(output.stderr).expect("the diagnostic is UTF-8");
            for part in [
                reason,
                "unpack it into `dictionaries`",
                "https://assets.ferrolex.dev/dictionaries/vi_VN/",
            ] {
                assert!(stderr.contains(part), "{part} is missing in: {stderr}");
            }
            assert!(!stderr.contains("downloading"), "{stderr}");
            assert!(!state.exists(), "nothing is stored without an answer");
        }
    }
    fs::remove_dir_all(directory).expect("temporary fixture is removed");
}

#[test]
fn choices_for_online_services_need_a_terminal_or_an_explicit_answer() {
    let status = run(&["telemetry", "status"]);
    assert!(status.status.success());
    assert_ne!(status.stdout, b"");
    let incomplete: [&[&str]; 2] = [&["telemetry", "enable"], &["telemetry", "profile", "reset"]];
    for arguments in incomplete {
        let output = run(arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        assert!(output.stdout.is_empty(), "{arguments:?}");
    }
}

#[test]
fn compile_reports_long_running_phases_on_stderr() {
    let directory = temporary_directory("compile-progress");
    fs::write(directory.join("words.txt"), "alpha\nbeta\n").expect("dictionary fixture is written");

    let output = run_in(
        &directory,
        &[
            "compile",
            "--dictionary",
            "words.txt",
            "-o",
            "words.flexdic",
        ],
    );

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        "compiled: words.flexdic (2 words)\n"
    );
    assert_eq!(
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        concat!(
            "reading word list from words.txt...\n",
            "building word-list artifact...\n",
            "writing compiled artifact to words.flexdic...\n",
        )
    );

    fs::remove_dir_all(directory).expect("temporary fixture is removed");
}

#[test]
fn compile_rejects_output_aliases_without_changing_sources() {
    let directory = temporary_directory("compile-source-alias");
    let words = b"alpha\nbeta\n";
    fs::write(directory.join("words.txt"), words).unwrap();
    fs::hard_link(directory.join("words.txt"), directory.join("hardlink.txt")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("words.txt", directory.join("symlink.txt")).unwrap();

    let outputs = vec!["words.txt", "./words.txt", "hardlink.txt"];
    #[cfg(unix)]
    let outputs = {
        let mut outputs = outputs;
        outputs.push("symlink.txt");
        outputs
    };
    for output in outputs {
        let result = run_in(
            &directory,
            &["compile", "--dictionary", "words.txt", "-o", output],
        );
        assert!(!result.status.success(), "{output} must be rejected");
        assert!(String::from_utf8_lossy(&result.stderr).contains("refers to source dictionary"));
        assert_eq!(fs::read(directory.join("words.txt")).unwrap(), words);
    }
    let args = [
        "compile",
        "--dictionary",
        "words.txt",
        "-o",
        "words.flexdic",
    ];
    assert!(run_in(&directory, &args).status.success());
    fs::remove_dir_all(directory).unwrap();
}

#[cfg(unix)]
#[test]
fn compile_replaces_an_existing_write_only_artifact() {
    use std::os::unix::fs::PermissionsExt as _;

    let directory = temporary_directory("compile-write-only-output");
    let output = directory.join("existing.flexdic");
    fs::write(directory.join("words.txt"), "alpha\nbeta\n").unwrap();
    let args = [
        "compile",
        "--dictionary",
        "words.txt",
        "-o",
        "existing.flexdic",
    ];
    assert!(run_in(&directory, &args).status.success());
    let expected = fs::read(&output).unwrap();

    fs::write(&output, vec![0; expected.len() + 100]).unwrap();
    fs::set_permissions(&output, fs::Permissions::from_mode(0o200)).unwrap();
    let result = run_in(&directory, &args);
    fs::set_permissions(&output, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(fs::read(output).unwrap(), expected);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn check_accepts_stdin_and_reports_its_source() {
    let directory = temporary_directory("check-stdin");
    fs::write(directory.join("words.txt"), "correct\n").expect("dictionary fixture is written");

    let output = run_with_stdin(
        &directory,
        &["check", "--dictionary", "words.txt", "--file", "-"],
        "correct mispelt\n",
    );

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        "-:1:9: misspelled: mispelt\n"
    );
    assert_eq!(output.stderr, b"");

    fs::remove_dir_all(directory).expect("temporary fixture is removed");
}

#[test]
fn malformed_compiled_files_are_findings() {
    let directory = temporary_directory("malformed-compiled");
    fs::write(directory.join("words.flex"), "not compiled").expect("fixture is written");

    let validated = run_in(
        &directory,
        &["validate", "--format", "json", "--compiled", "words.flex"],
    );
    assert_eq!(validated.status.code(), Some(1));
    assert_eq!(
        json_lines(&validated),
        [
            serde_json::json!({
                "type": "diagnostic",
                "command": "validate",
                "path": "words.flex",
                "line": null,
                "message": "compiled dictionary header is truncated (12 bytes)",
                "tolerable": false,
            }),
            serde_json::json!({
                "type": "validation",
                "path": "words.flex",
                "status": "invalid",
            }),
        ]
    );
    let missing = run_in(&directory, &["validate", "--compiled", "missing.flex"]);
    assert_eq!(missing.status.code(), Some(3));

    fs::remove_dir_all(directory).expect("temporary fixture is removed");
}

#[test]
fn check_reuses_one_dictionary_for_multiple_files() {
    let directory = temporary_directory("check-multiple-files");
    fs::write(directory.join("words.txt"), "correct\n").expect("dictionary fixture is written");
    fs::write(directory.join("first.txt"), "correct\n").expect("first input is written");
    fs::write(directory.join("second.txt"), "mispelt\n").expect("second input is written");
    fs::write(directory.join("third.txt"), "correct\n").expect("third input is written");

    let output = run_in(
        &directory,
        &[
            "check",
            "--dictionary",
            "words.txt",
            "--file",
            "first.txt",
            "--file",
            "second.txt",
            "third.txt",
        ],
    );

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        "second.txt:1:1: misspelled: mispelt\n"
    );
    assert_eq!(output.stderr, b"");

    fs::remove_dir_all(directory).expect("temporary fixture is removed");
}

#[test]
fn check_accepts_option_shaped_words_after_the_option_separator() {
    let directory = temporary_directory("check-option-separator");
    fs::write(directory.join("words.txt"), "-ish\n--file=x\n")
        .expect("dictionary fixture is written");

    for word in ["-ish", "--file=x"] {
        let output = run_in(
            &directory,
            &["check", "--dictionary", "words.txt", "--", word],
        );

        assert!(output.status.success());
        assert_eq!(
            String::from_utf8(output.stdout).expect("stdout is UTF-8"),
            format!("accepted: {word}\n")
        );
        assert_eq!(output.stderr, b"");
    }

    fs::remove_dir_all(directory).expect("temporary fixture is removed");
}

#[test]
fn machine_readable_check_and_suggest_emit_json_lines() {
    let directory = temporary_directory("json-output");
    fs::write(
        directory.join("words.txt"),
        "correct\nreceive\nrecipe\nquo\"te\n",
    )
    .expect("dictionary fixture is written");
    let checked = run_in(
        &directory,
        &[
            "check",
            "--format=json",
            "--dictionary",
            "words.txt",
            "quo\"te",
        ],
    );
    assert!(checked.status.success());
    assert_eq!(
        json_lines(&checked),
        vec![serde_json::json!({
            "type": "word",
            "command": "check",
            "word": "quo\"te",
            "status": "accepted",
        })]
    );

    let suggested = run_in(
        &directory,
        &[
            "suggest",
            "--format",
            "json",
            "--dictionary",
            "words.txt",
            "recieve",
        ],
    );
    assert!(suggested.status.success());
    let suggestions = json_lines(&suggested);
    assert!(suggestions.iter().any(|record| {
        *record == serde_json::json!({ "type": "suggestion", "word": "receive" })
    }));
    assert_eq!(
        suggestions.last().expect("summary exists"),
        &serde_json::json!({
            "type": "suggestion-summary",
            "word": "recieve",
            "completeness": "complete",
            "complete": true,
        })
    );

    fs::remove_dir_all(directory).expect("temporary fixture is removed");
}

#[test]
fn machine_readable_analyze_and_validate_emit_json_lines() {
    let directory = temporary_directory("json-analysis-validation");
    fs::write(directory.join("words.txt"), "correct\n").expect("dictionary fixture is written");
    fs::write(directory.join("source.txt"), "mispelt\n").expect("source fixture is written");
    fs::write(
        directory.join("invalid.aff"),
        "SET UTF-8\nICONV 1\nICONV only-source\n",
    )
    .expect("affix fixture is written");
    fs::write(directory.join("invalid.dic"), "1\ncorrect\n")
        .expect("Hunspell dictionary fixture is written");

    let analyzed = run_in(
        &directory,
        &[
            "analyze",
            "--format",
            "json",
            "--dictionary",
            "words.txt",
            "source.txt",
        ],
    );
    assert_eq!(analyzed.status.code(), Some(1));
    assert_eq!(
        json_lines(&analyzed),
        vec![serde_json::json!({
            "type": "finding",
            "kind": "spelling",
            "command": "analyze",
            "path": "source.txt",
            "line": 1,
            "column": 1,
            "word": "mispelt",
            "suggestions": [],
        })]
    );

    let suggested = run_in(
        &directory,
        &[
            "analyze",
            "--suggest",
            "--format",
            "json",
            "--dictionary",
            "words.txt",
            "source.txt",
        ],
    );
    assert_eq!(json_lines(&suggested)[0]["completeness"], "complete");

    let validated = run_in(
        &directory,
        &["validate", "--format", "json", "invalid.aff", "invalid.dic"],
    );
    assert_eq!(validated.status.code(), Some(1));
    let validation = json_lines(&validated);
    let diagnostic = validation.first().expect("diagnostic exists");
    assert_eq!(diagnostic["type"], "diagnostic");
    assert_eq!(diagnostic["path"], "invalid.aff");
    assert_eq!(diagnostic["line"], 3);
    assert_eq!(diagnostic["tolerable"], false);
    assert_eq!(
        validation.last().expect("validation result exists"),
        &serde_json::json!({
            "type": "validation",
            "path": "invalid.dic",
            "status": "invalid",
        })
    );

    fs::remove_dir_all(directory).expect("temporary fixture is removed");
}

#[test]
fn workspace_user_words_round_trip_across_cli_processes() {
    let directory = temporary_directory("workspace-user-dictionary");
    fs::write(directory.join("source.txt"), "projectterm\n").expect("source fixture is written");

    let added = run_in(&directory, &["dictionary", "add-word", "projectterm"]);
    assert!(added.status.success());
    let added_stdout = String::from_utf8(added.stdout).expect("stdout is UTF-8");
    let added_path = added_stdout
        .strip_prefix("added: ")
        .expect("the add command reports its path")
        .trim();
    assert_eq!(
        std::path::Path::new(added_path).file_name(),
        Some(std::ffi::OsStr::new("words.txt"))
    );
    assert!(added_path.contains(".ferrolex"));

    let checked = run_in(&directory, &["check", "projectterm"]);
    assert!(checked.status.success());
    assert_eq!(
        String::from_utf8(checked.stdout).expect("stdout is UTF-8"),
        "accepted: projectterm\n"
    );

    let suggested = run_in(&directory, &["suggest", "projecttrm"]);
    assert!(suggested.status.success());
    assert!(
        String::from_utf8(suggested.stdout)
            .expect("stdout is UTF-8")
            .contains("suggestion: projectterm")
    );

    let analyzed = run_in(&directory, &["analyze", "source.txt"]);
    assert!(analyzed.status.success());
    assert_eq!(analyzed.stdout, b"");

    fs::remove_dir_all(directory).expect("temporary fixture is removed");
}

#[test]
fn global_user_words_are_loaded_outside_the_creating_workspace() {
    let config_home = temporary_directory("global-user-config");
    let first_workspace = temporary_directory("global-user-first-workspace");
    let second_workspace = temporary_directory("global-user-second-workspace");

    let added = run_with_config_home(
        &first_workspace,
        &config_home,
        &["dictionary", "add-word", "--global", "globalterm"],
    );
    assert!(added.status.success());

    let checked = run_with_config_home(&second_workspace, &config_home, &["check", "globalterm"]);
    assert!(checked.status.success());
    assert_eq!(
        String::from_utf8(checked.stdout).expect("stdout is UTF-8"),
        "accepted: globalterm\n"
    );

    fs::remove_dir_all(config_home).expect("temporary fixture is removed");
    fs::remove_dir_all(first_workspace).expect("temporary fixture is removed");
    fs::remove_dir_all(second_workspace).expect("temporary fixture is removed");
}

#[test]
fn hunspell_dictionaries_are_loaded_from_their_files() {
    let directory = temporary_directory("hunspell");
    let affix = "SET UTF-8\nTRY o\nSFX S N 1\nSFX S 0 s .\n";
    fs::write(directory.join("en.aff"), affix).expect("affix fixture is written");
    fs::write(directory.join("en.dic"), "1\nword/S\n").expect("dictionary fixture is written");
    let stdout = |arguments: &[&str]| {
        let output = run_in(&directory, arguments);
        assert!(output.status.success());
        assert_eq!(output.stderr, b"");
        String::from_utf8(output.stdout).expect("stdout is UTF-8")
    };

    assert_eq!(
        stdout(&["check", "--hunspell", "en.aff", "words"]),
        "accepted: words\n"
    );
    assert_eq!(
        stdout(&["suggest", "--hunspell", "en.aff", "wrods"]),
        "suggestion: words\n"
    );
    assert_eq!(
        stdout(&["explain", "--hunspell", "en.aff", "words"]),
        "status: accepted\nword: words\n  stem: word\n  suffix: flag=S strip=\"\" add=\"s\"\n"
    );
    assert_eq!(stdout(&["validate", "en.aff", "en.dic"]), "valid: en.dic\n");

    fs::remove_dir_all(directory).expect("temporary fixture is removed");
}

#[test]
fn malformed_hunspell_files_are_an_operational_failure() {
    let directory = temporary_directory("strict-import");
    let aff_path = directory.join("invalid.aff");
    let dic_path = directory.join("invalid.dic");
    fs::write(&aff_path, "SET UTF-8\nICONV 1\nICONV only-source\n")
        .expect("affix fixture is written");
    fs::write(&dic_path, "1\nword\n").expect("dictionary fixture is written");

    let output = run(&[
        "check",
        "--hunspell",
        aff_path.to_str().expect("temporary path is UTF-8"),
        "word",
    ]);

    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty(), "no partial dictionary is queried");
    let stderr = String::from_utf8(output.stderr).expect("stderr is UTF-8");
    assert!(stderr.contains("could not load Hunspell dictionary"));
    assert!(stderr.contains("affix file, line 3"));

    fs::remove_dir_all(directory).expect("temporary fixture is removed");
}
