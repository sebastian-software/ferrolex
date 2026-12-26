//! The behavior when nobody reads the output any more.

use std::fs;
use std::process::{Child, Command, Stdio};

use tempfile::TempDir;

/// This has to be the only test in its program: processes that other tests start at the
/// same time could keep the pipe open for a moment.
#[test]
fn commands_end_quietly_when_nobody_reads_the_output() {
    let directory = TempDir::new().expect("the directory is created");
    for (name, contents) in [("words.txt", "correct\n"), ("source.txt", "mispelt\n")] {
        fs::write(directory.path().join(name), contents).expect("the file is written");
    }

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
            .env("APP_TRACKING_STATE_DIR", directory.path().join("tracking"))
            .env("XDG_CONFIG_HOME", directory.path().join("config"))
            .args(arguments)
            .stdout(writer)
            .stderr(Stdio::piped())
            .spawn()
            .and_then(Child::wait_with_output)
            .expect("CLI binary runs");
        assert_eq!(output.status.code(), Some(3), "{arguments:?}");
        assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{arguments:?}");
    }
}
