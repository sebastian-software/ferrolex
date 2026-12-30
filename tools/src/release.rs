//! Coordinated Cargo and npm release checks.
use super::{Command, Result, Value, fs, manifest};
use std::{
    collections::BTreeSet,
    io::Read,
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};
pub const ORDER: [&str; 9] = [
    "ferrolex-core",
    "ferrolex-dictionaries",
    "ferrolex-code",
    "ferrolex-suggest",
    "ferrolex-text",
    "ferrolex-compiler",
    "ferrolex-hunspell",
    "ferrolex",
    "ferrolex-cli",
];

fn json(path: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
fn metadata() -> Result<Value> {
    let out = Command::new("cargo")
        .args(["metadata", "--locked", "--no-deps", "--format-version", "1"])
        .stderr(Stdio::inherit())
        .output()?;
    if !out.status.success() {
        return Err("cargo metadata failed".into());
    }
    Ok(serde_json::from_slice(&out.stdout)?)
}
fn name(v: &Value) -> &str {
    v["name"].as_str().expect("Cargo package name")
}
fn dependencies(p: &Value) -> impl Iterator<Item = &Value> {
    p["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| !d["path"].is_null())
}
pub fn contract() -> Result {
    let root = manifest("Cargo.toml")?;
    let version = root["package"]["version"]
        .as_str()
        .ok_or("missing version")?;
    let config = json("release-please-config.json")?;
    if config["release-type"] != "rust"
        || config["packages"]
            .as_object()
            .is_none_or(|m| m.len() != 1 || !m.contains_key("."))
        || !(config["plugins"].is_null() || config["plugins"] == serde_json::json!([]))
    {
        return Err("expected one Rust root release without workspace plugins".into());
    }
    let mut expected = BTreeSet::new();
    for file in ["package.json", "package-lock.json"] {
        expected.insert((
            format!("crates/ferrolex-node/{file}"),
            "$.version".to_owned(),
        ));
    }
    expected.insert((
        "crates/ferrolex-node/package-lock.json".into(),
        "$['packages']['']['version']".into(),
    ));
    for (n, d) in root["workspace"]["dependencies"].as_table().unwrap() {
        if d.get("path").is_some() {
            expected.insert((
                "Cargo.toml".into(),
                format!("$['workspace']['dependencies']['{n}']['version']"),
            ));
        }
    }
    let mut actual = BTreeSet::new();
    for file in config["packages"]["."]["extra-files"]
        .as_array()
        .ok_or("missing extra-files")?
    {
        if file.is_object() {
            actual.insert((
                file["path"].as_str().ok_or("path")?.to_owned(),
                file["jsonpath"].as_str().ok_or("jsonpath")?.to_owned(),
            ));
        }
    }
    if expected != actual {
        return Err(
            "release-please extra-files do not match workspace dependencies and Node versions"
                .into(),
        );
    }
    if json(".release-please-manifest.json")? != serde_json::json!({".":version}) {
        return Err("release manifest version mismatch".into());
    }
    let node = json("crates/ferrolex-node/package.json")?;
    let lock = json("crates/ferrolex-node/package-lock.json")?;
    for package in [&node, &lock, &lock["packages"][""]] {
        if package["name"] != "@ferrolex/node" || package["version"] != version {
            return Err("Node manifest or lockfile mismatch".into());
        }
    }
    let loader = fs::read_to_string("crates/ferrolex-node/index.js")?;
    if node.get("optionalDependencies").is_some()
        || loader.contains(version)
        || !loader.contains("const packageVersion = require('./package.json').version")
    {
        return Err("invalid Node staging or dynamic version".into());
    }
    let locked = manifest("Cargo.lock")?;
    let metadata = metadata()?;
    for p in metadata["packages"].as_array().unwrap() {
        let n = name(p);
        if p["version"] != version
            || !locked["package"].as_array().unwrap().iter().any(|entry| {
                entry["name"].as_str() == Some(n)
                    && entry["version"].as_str() == Some(version)
                    && entry.get("source").is_none()
            })
        {
            return Err(format!("{n}: manifest or lockfile differs from {version}").into());
        }
        for d in dependencies(p) {
            if d["req"] != format!("^{version}") {
                return Err(format!("{n}: wrong requirement for {}", name(d)).into());
            }
        }
    }
    Ok(())
}

pub fn publish(execute: bool) -> Result {
    contract()?;
    let data = metadata()?;
    let packages: Vec<_> = data["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["publish"] != serde_json::json!([]))
        .collect();
    if packages.iter().map(|p| name(p)).collect::<BTreeSet<_>>() != BTreeSet::from(ORDER) {
        return Err("public package set differs from publish order".into());
    }
    for p in &packages {
        let earlier = &ORDER[..ORDER.iter().position(|&n| n == name(p)).unwrap()];
        for d in dependencies(p).filter(|d| d["kind"] != "dev") {
            if !earlier.contains(&name(d)) {
                return Err(format!("{} must precede {}", name(d), name(p)).into());
            }
        }
    }
    let version = packages[0]["version"].as_str().unwrap();
    let mut cmd = Command::new("cargo");
    cmd.args(["package", "--quiet", "--locked", "--allow-dirty"]);
    for n in ORDER {
        cmd.args(["--package", n]);
    }
    if !cmd.status()?.success() {
        return Err("cargo package failed".into());
    }
    let dir = Path::new(data["target_directory"].as_str().unwrap()).join("package");
    for n in ORDER {
        let package = format!("{n}-{version}");
        let file = fs::File::open(dir.join(format!("{package}.crate")))?;
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(file));
        let mut required = vec!["LICENSE"];
        if matches!(n, "ferrolex" | "ferrolex-hunspell") {
            required.push("NOTICE");
        }
        for entry in archive.entries()? {
            let mut entry = entry?;
            for file in required.clone() {
                if entry.path()?.as_ref() == Path::new(&package).join(file) {
                    let mut contents = Vec::new();
                    entry.read_to_end(&mut contents)?;
                    if contents != fs::read(file)? {
                        return Err(format!("{n}: wrong {file}").into());
                    }
                    required.retain(|&f| f != file);
                }
            }
        }
        if !required.is_empty() {
            return Err(format!("{n} missing {required:?}").into());
        }
    }
    if execute {
        for n in ORDER {
            upload(n, version)?;
        }
    }
    Ok(())
}

fn published(n: &str, v: &str) -> Result<bool> {
    let out = Command::new("curl")
        .args([
            "-sS",
            "--max-time",
            "30",
            "-A",
            "ferrolex-release-workflow",
            "-o",
            "/dev/null",
            "-w",
            "%{http_code}",
            &format!("https://crates.io/api/v1/crates/{n}/{v}"),
        ])
        .output()?;
    match (out.status.success(), out.stdout.as_slice()) {
        (true, b"200") => Ok(true),
        (true, b"404") => Ok(false),
        _ => Err(format!("cannot verify publication of {n} {v}").into()),
    }
}
fn upload(n: &str, v: &str) -> Result {
    if !published(n, v)?
        && !Command::new("cargo")
            .args([
                "publish",
                "--locked",
                "--registry",
                "crates-io",
                "--package",
                n,
            ])
            .status()?
            .success()
        && !published(n, v)?
    {
        return Err(format!("publishing {n} failed").into());
    }
    let start = Instant::now();
    while !Command::new("cargo")
        .args(["info", &format!("{n}@{v}"), "--registry", "crates-io"])
        .stdout(Stdio::null())
        .status()?
        .success()
    {
        if start.elapsed() > Duration::from_secs(300) {
            return Err(format!("index timeout for {n}").into());
        }
        std::thread::sleep(Duration::from_secs(10));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_contract_is_coordinated() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let data: Value =
            serde_json::from_slice(&fs::read(root.join("release-please-config.json")).unwrap())
                .unwrap();
        assert_eq!(data["release-type"], "rust");
        assert_eq!(data["packages"].as_object().unwrap().len(), 1);
    }
}
