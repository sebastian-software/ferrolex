//! Run each search benchmark in its own process and measure peak RSS.
use super::{Command, Result, env, fs};
use std::path::PathBuf;

pub fn measure(dict: &str, freq: &str) -> Result {
    let flag = match env::consts::OS {
        "macos" => "-l",
        "linux" => "-v",
        _ => return Err("requires macOS or Linux".into()),
    };
    let root =
        env::var_os("CARGO_TARGET_DIR").map_or_else(|| PathBuf::from("target"), PathBuf::from);
    let binary = root.join("release/examples/frequency_rank");
    let rows = fs::read_to_string("tests/data/misspellings-blind.tsv")?;
    let temp = tempfile::tempdir()?;
    let modes = [
        "default", "roots", "forms", "ranked", "expanded", "geometry",
    ];
    for locale in ["en_US", "de_DE", "de_AT"] {
        let lines: Vec<_> = rows
            .lines()
            .filter(|s| s.split_once('\t').is_some_and(|(l, _)| l == locale))
            .collect();
        if lines.len() != 360 {
            return Err(format!("expected 360 cases for {locale}").into());
        }
        let input = temp.path().join(format!("{locale}.tsv"));
        fs::write(&input, lines.join("\n") + "\n")?;
        for mode in modes.into_iter().chain(modes.into_iter().rev()) {
            let out = Command::new("/usr/bin/time")
                .env("LC_ALL", "C")
                .env("FERROLEX_BENCH_MODE", mode)
                .arg(flag)
                .arg(&binary)
                .args([dict, freq])
                .arg(&input)
                .stdout(std::process::Stdio::inherit())
                .output()?;
            let report = String::from_utf8(out.stderr)?;
            if !out.status.success() {
                return Err(report.into());
            }
            let mib = if flag == "-l" {
                report
                    .lines()
                    .find(|line| line.contains("maximum resident set size"))
                    .and_then(|line| line.split_whitespace().next())
                    .ok_or("missing peak RSS")?
                    .parse::<f64>()?
                    / 1048576.
            } else {
                report
                    .lines()
                    .find_map(|line| {
                        line.trim()
                            .strip_prefix("Maximum resident set size (kbytes):")
                    })
                    .ok_or("missing peak RSS")?
                    .trim()
                    .parse::<f64>()?
                    / 1024.
            };
            println!("{locale} {mode} peak RSS {mib:.1} MiB");
        }
    }
    Ok(())
}
