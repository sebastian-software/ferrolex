//! Compares the documented dictionaries with the catalog.

use std::fmt::Write as _;
use std::fs;

use ferrolex::{LIBREOFFICE_CATALOG, LIBREOFFICE_REVISION, LibreOfficeDictionary};

/// "1.2 MB", or "212 KB" for less than a megabyte, without a line break.
fn size(bytes: u64) -> String {
    if bytes < 950_000 {
        format!("{}&nbsp;KB", (bytes + 500) / 1000)
    } else {
        let tenths = (bytes + 50_000) / 100_000;
        format!("{}.{}&nbsp;MB", tenths / 10, tenths % 10)
    }
}

/// The end of the table row, after the name of the language.
fn row_end(source: LibreOfficeDictionary) -> String {
    let archive = source.archive();
    let notice = source.license_notice_url().replace(
        &format!(
            "https://raw.githubusercontent.com/LibreOffice/dictionaries/{LIBREOFFICE_REVISION}"
        ),
        &format!("https://github.com/LibreOffice/dictionaries/blob/{LIBREOFFICE_REVISION}"),
    );
    format!(
        "| [{}.zip]({}), {} | `{}` | [notice]({notice}) |",
        source.locale(),
        archive.url(),
        size(archive.bytes()),
        source.license_spdx_expression(),
    )
}

#[test]
fn the_documented_catalog_is_the_catalog() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/dictionary-fetching.md");
    let page = fs::read_to_string(path).expect("the page exists");
    let rows: Vec<&str> = page
        .lines()
        .filter(|line| line.starts_with("| `"))
        .collect();
    let mut wrong = String::new();
    for source in LIBREOFFICE_CATALOG {
        let start = format!("| `{}` | ", source.locale());
        let end = row_end(source);
        if !rows
            .iter()
            .any(|row| row.starts_with(&start) && row.ends_with(&end))
        {
            writeln!(wrong, "{start}<language> {end}").expect("writing to a string works");
        }
    }
    assert!(
        wrong.is_empty(),
        "these rows are missing in {path}:\n{wrong}"
    );
    assert_eq!(rows.len(), LIBREOFFICE_CATALOG.len());
}
