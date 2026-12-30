//! Read the wordfreq 3.1.1 data files without installing its runtime.
use crate::{Result, Value, corpus::verify};
use flate2::read::GzDecoder;
use std::{collections::BTreeSet, fs, path::Path};

fn words(data: impl std::io::Read) -> Result<String> {
    let bins: Vec<Value> = rmp_serde::from_read(GzDecoder::new(data))?;
    if !bins
        .first()
        .is_some_and(|v| v["format"] == "cB" && v["version"] == 1)
    {
        return Err("unexpected frequency header".into());
    }
    let mut out = String::new();
    let mut count = 0;
    for bin in bins.iter().skip(1) {
        for word in bin.as_array().ok_or("invalid frequency bucket")? {
            out.push_str(word.as_str().ok_or("invalid frequency word")?);
            out.push('\n');
            count += 1;
            if count == 50_000 {
                return Ok(out);
            }
        }
    }
    Ok(out)
}

pub fn extract(root: &str) -> Result {
    let root = Path::new(root);
    let bytes = verify(
        &root.join("wordfreq-3.1.1.tar.gz"),
        "7943098975f25c2a70e1151ee5a62083b14a5f86f6cc5703cc9526f716ceb408",
    )?;
    let mut codes = BTreeSet::new();
    for f in fs::read_dir(root.join("bench39"))? {
        let path = f?.path();
        if path.extension().is_some_and(|s| s == "cases") {
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or("invalid filename")?;
            codes.insert(name.chars().take(2).collect::<String>());
        }
    }
    let out = root.join("wf39");
    fs::create_dir_all(&out)?;
    let mut large = BTreeSet::new();
    for entry in tar::Archive::new(GzDecoder::new(&bytes[..])).entries()? {
        let e = entry?;
        let path = e.path()?;
        let Some((size, lang)) = path
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_suffix(".msgpack.gz"))
            .and_then(|s| s.split_once('_'))
        else {
            continue;
        };
        if !codes.contains(lang) || !matches!(size, "large" | "small") || large.contains(lang) {
            continue;
        }
        if size == "large" {
            large.insert(lang.to_owned());
        }
        let file = out.join(format!("{lang}.txt"));
        fs::write(file, words(e)?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordered_buckets() -> Result {
        use std::io::Write;
        let bins = serde_json::json!([{"format":"cB","version":1},[],["eins","zwei"],["drei"]]);
        let mut file = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        file.write_all(&rmp_serde::to_vec(&bins)?)?;
        assert_eq!(words(&file.finish()?[..])?, "eins\nzwei\ndrei\n");
        Ok(())
    }
}
