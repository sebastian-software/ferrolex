//! The behavior when nobody reads the output any more.

use std::fs;
use std::process::{Child, Command, Stdio};

/// This has to be the only test in its program: processes that other tests start at the
/// same time could keep the pipe open for a moment.
#[test]
fn commands_end_quietly_when_nobody_reads_the_output() {
    let directory =
        std::env::temp_dir().join(format!("ferrolex-cli-closed-output-{}", std::process::id()));
    fs::create_dir(&directory).expect("temporary directory is created");
    fs::write(directory.join("words.txt"), "correct\n").expect("dictionary fixture is written");
    fs::write(directory.join("source.txt"), "mispelt\n").expect("source fixture is written");

    let words = ["--dictionary", "words.txt"];
    let commands: [&[&str]; 8] = [
        &["--version"],
        &["check", words[0], words[1], "correct"],
        &["check", words[0], words[1], "--format", "json", "wrong"],
        &["check", words[0], words[1], "--file", "source.txt"],
        &["analyze", words[0], words[1], "source.txt"],
        &["suggest", words[0], words[1], "corect"],
        &["dictionary", "list"],
        &["telemetry"],
    ];
    for arguments in commands {
        let (reader, writer) = std::io::pipe().expect("a pipe is available");
        drop(reader);
        let output = Command::new(env!("CARGO_BIN_EXE_ferrolex"))
            .current_dir(&directory)
            .env("DO_NOT_TRACK", "1")
            .env("APP_TRACKING_STATE_DIR", directory.join("no-state"))
            .args(arguments)
            .stdout(writer)
            .stderr(Stdio::piped())
            .spawn()
            .and_then(Child::wait_with_output)
            .expect("CLI binary runs");
        assert_eq!(output.status.code(), Some(3), "{arguments:?}");
        assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{arguments:?}");
    }

    fs::remove_dir_all(directory).expect("temporary fixture is removed");
}
