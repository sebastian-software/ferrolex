//! Repository maintenance commands, independent of the published workspace.
use serde_json::Value;
use std::{env, fs, io, process::Command};

mod bench;
mod compare;
mod corpus;
mod learn;
mod random;
mod release;
mod report;
mod samples;
mod wordfreq;
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn manifest(path: &str) -> Result<toml::Value> {
    Ok(toml::from_str(&fs::read_to_string(path)?)?)
}

fn main() -> Result {
    env::set_current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))?;
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["coverage-report", dir] => report::coverage(dir),
        ["report", dir] => report::report(dir),
        ["compare-ranking", old, new, bundles, files @ ..] => {
            compare::run(old, new, bundles, files)
        }
        #[cfg(feature = "datasets")]
        ["github", path] => corpus::datasets::github(path),
        #[cfg(feature = "datasets")]
        ["wiki", root] => corpus::datasets::wiki(root),
        ["wordfreq", root] => wordfreq::extract(root),
        ["reserve", root, words] => corpus::reserve::run(root, words, false),
        ["external-pairs", snapshots, bundles, output, training @ ..] => {
            corpus::reserve::pairs(snapshots, bundles, output, training)
        }
        ["reserve-context", root, tables] => corpus::reserve::run(root, tables, true),
        ["flores", archive, dir, prior] => samples::flores(archive, dir, prior),
        ["catalog", "prepare", words, output, options @ ..] => {
            samples::catalog(words, output, options)
        }
        ["catalog", mode @ ("fit" | "calibrate" | "grid"), dir] => learn::catalog::run(dir, mode),
        ["context", archive, input, options @ ..] => learn::context::run(archive, input, options),
        ["augment", p] => learn::augment(p),
        ["learn", input, options @ ..] => learn::run(input, options),
        ["prepare", kind @ ("choice-test" | "domain-test"), root] => corpus::english(root, kind),
        ["prepare", "core", root, prior] => corpus::core(root, prior),
        ["measure-search", dict, freq] => bench::measure(dict, freq),
        ["observed", a, b, d] | ["observed", a, b, d, "--score"] => {
            corpus::observed(a, b, d, args.len() == 5)
        }
        ["pilot", a, b, d] => corpus::pilot(a, b, d),
        [
            "prepare",
            kind @ ("first-holdout" | "inflection" | "reserve-run"),
            root,
        ] => corpus::prepare(root, kind),
        ["random", dir, count] => random::write(dir, count, 1),
        ["random", dir, count, seed] => random::write(dir, count, seed.parse()?),
        ["msrv"] | ["msrv", "--check" | "--sync"] => msrv(args.get(1).copied()),
        ["fuzz-toolchain"] => {
            let doc = manifest("fuzz/rust-toolchain.toml")?;
            let pin = doc["toolchain"]["channel"]
                .as_str()
                .filter(|v| v.starts_with("nightly-"))
                .ok_or("expected pinned nightly")?;
            println!("{pin}");
            Ok(())
        }
        ["footer"] | ["footer", "--check"] => footer(args.len() == 2),
        ["coverage"] => {
            let report: Value = serde_json::from_reader(io::stdin().lock())?;
            println!(
                "{:.2}",
                report["data"][0]["totals"]["lines"]["percent"]
                    .as_f64()
                    .ok_or("missing line coverage")?
            );
            Ok(())
        }
        ["release-check"] => release::contract(),
        ["publish", "--check"] => release::publish(false),
        ["publish", "--execute"] => release::publish(true),
        _ => Err("invalid xtask command or options".into()),
    }
}

fn msrv(mode: Option<&str>) -> Result {
    let doc = manifest("Cargo.toml")?;
    let v = doc["workspace"]["package"]["rust-version"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or("invalid MSRV")?;
    if mode.is_none() {
        println!("{v}");
        return Ok(());
    }
    let mut changes = Vec::new();
    for path in ["rust-toolchain.toml", "README.md.src", "README.md"] {
        let text = fs::read_to_string(path)?;
        let (prefix, line) = if path.ends_with("toml") {
            ("channel =", format!("channel = \"{v}\""))
        } else {
            (
                "[![MSRV:",
                format!(
                    "[![MSRV: {v}](https://img.shields.io/badge/MSRV-{v}-blue.svg)](CONTRIBUTING.md#rust-toolchain-and-msrv)"
                ),
            )
        };
        let matches: Vec<_> = text.lines().filter(|l| l.starts_with(prefix)).collect();
        let [old] = matches.as_slice() else {
            return Err(format!("{path}: expected one MSRV reference").into());
        };
        if *old != line {
            changes.push((path, text.replacen(old, &line, 1)));
        }
    }
    sync(changes, mode == Some("--check"))
}

fn sync(
    changes: Vec<(impl AsRef<std::path::Path> + std::fmt::Debug, String)>,
    check: bool,
) -> Result {
    if check && !changes.is_empty() {
        return Err(format!(
            "stale files: {:?}",
            changes.iter().map(|x| &x.0).collect::<Vec<_>>()
        )
        .into());
    }
    for (path, text) in changes {
        fs::write(path, text)?;
    }
    Ok(())
}

fn footer(check: bool) -> Result {
    let source = fs::read_to_string("README.md")?.replace("\r\n", "\n");
    if !source
        .starts_with("<!-- This file is generated by mdtheme. Edit README.md.src instead. -->")
    {
        return Err("regenerate README with mdtheme".into());
    }
    let body = source
        .rsplit_once("\n---\n")
        .filter(|(_, body)| body.contains("logo-software.svg"))
        .ok_or("missing company footer")?
        .1
        .trim();
    let mut changes = Vec::new();
    let start = "<!-- sebastian-software-branding:start -->";
    let end = "<!-- sebastian-software-branding:end -->";
    for name in release::ORDER.iter().filter(|&&n| n != "ferrolex") {
        let path = format!("crates/{name}/README.md");
        let text = fs::read_to_string(&path)?.replace("\r\n", "\n");
        if text.matches(start).count() != 1 || text.matches(end).count() != 1 {
            return Err(format!("{path}: invalid footer markers").into());
        }
        let (before, tail) = text.split_once(start).unwrap();
        let (_, after) = tail.split_once(end).ok_or("reversed footer markers")?;
        let rendered = format!("{before}{start}\n\n{body}\n\n{end}{after}");
        if rendered != text {
            changes.push((path, rendered));
        }
    }
    sync(changes, check)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_does_not_rewrite_stale_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("README.md");
        fs::write(&file, "old").unwrap();
        assert!(sync(vec![(&file, "new".into())], true).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "old");
        sync(vec![(&file, "new".into())], false).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "new");
    }
}
