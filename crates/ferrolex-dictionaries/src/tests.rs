use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::Barrier;
use std::thread;
use std::time::{Duration, SystemTime};

use tempfile::TempDir;

use crate::cache::hex_sha256;
use crate::cache_file::{STALE_TEMPORARY_FILE_AGE, write_new_with_link};
use crate::{CATALOG, CacheError, CatalogDictionary, DictionaryCache, MAX_FILE_BYTES, find_locale};

/// The SHA-256 digests of `aff` and `dic`.
const AFF_SHA256: &str = "543b4bb6a59be2120f339bc9963f7a5917a919a90c1d47a5a72fdaa88cb71bb2";
const DIC_SHA256: &str = "f6f8057c7a9964f94fdd4a62ba70ff351ecb7411952760f549d8897b9c4fb201";

/// An entry of the catalog with other files.
fn dictionary() -> CatalogDictionary {
    let mut dictionary = find_locale("en_US").expect("English exists");
    dictionary.aff_sha256 = AFF_SHA256;
    dictionary.dic_sha256 = DIC_SHA256;
    dictionary
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

#[test]
fn catalog_pins_all_requested_locales_and_exact_upstream_paths() {
    assert_eq!(CATALOG.len(), 39);
    for locale in [
        "de_AT", "de_CH", "en_GB", "en_US", "de_DE", "hu_HU", "es_ES", "fr_FR", "it_IT", "pt_BR",
        "pt_PT", "nl_NL", "pl_PL", "ru_RU", "tr_TR", "ar", "uk_UA", "id_ID", "hi_IN", "bn_BD",
        "cs_CZ", "da_DK", "el_GR", "fa_IR", "ko_KR", "ro_RO", "vi_VN", "lb_LU", "nb_NO", "nn_NO",
        "sk_SK", "sv_SE", "bg_BG", "hr_HR", "lt_LT", "lv_LV", "sl_SI", "et_EE", "fi_FI",
    ] {
        let dictionary = find_locale(locale).expect("catalog contains requested locale");
        assert!(dictionary.is_ferrolex_words());
        assert_eq!(dictionary.revision(), crate::WORDS_RELEASE);
        assert!(
            dictionary
                .upstream_archive_url()
                .unwrap()
                .ends_with(&format!("/{locale}.zip"))
        );
        assert_eq!(dictionary.aff_url(), None);
        assert_eq!(dictionary.dic_url(), None);
        assert_eq!(dictionary.aff_file_name(), format!("{locale}.aff"));
        assert_eq!(dictionary.dic_file_name(), format!("{locale}.dic"));
        assert!(dictionary.license_notice_url().starts_with("https://"));
        assert_ne!(dictionary.license_spdx_expression(), "");
        assert!(is_sha256(dictionary.aff_sha256()));
        assert!(is_sha256(dictionary.dic_sha256()));
        let archive = dictionary.archive();
        assert!(is_sha256(archive.sha256()));
        assert!(archive.bytes() > 0);
        assert_eq!(
            archive.url(),
            format!(
                "https://assets.ferrolex.dev/dictionaries/{locale}/{}/{locale}.zip",
                &archive.sha256()[..16]
            )
        );
        for source in dictionary.sources() {
            assert!(source.origin().starts_with("https://"));
            assert!(is_sha256(source.sha256()));
            assert!(source.bytes() > 0);
            assert_eq!(
                source.url(),
                format!(
                    "https://assets.ferrolex.dev/dictionaries/{locale}/{}/{}",
                    &source.sha256()[..16],
                    source.file_name()
                )
            );
        }
    }
    let has_sources = |locale| !find_locale(locale).expect("it exists").sources().is_empty();
    assert!(has_sources("ko_KR"));
    assert!(!has_sources("fr_FR"));

    let tolerant: Vec<_> = CATALOG
        .iter()
        .filter(|dictionary| dictionary.requires_tolerant_import())
        .map(|dictionary| dictionary.locale())
        .collect();
    assert_eq!(tolerant, ["bn_BD"]);
}

#[test]
fn catalog_exposes_reviewed_spdx_expressions_for_each_locale() {
    for (locale, expected) in [
        ("pt_BR", "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1"),
        (
            "pl_PL",
            "Apache-2.0 OR CC-BY-4.0 OR MPL-1.1 OR LGPL-2.1-only OR GPL-2.0-only",
        ),
        ("nl_NL", "BSD-3-Clause OR CC-BY-3.0"),
        ("it_IT", "GPL-3.0-only"),
        ("fr_FR", "MPL-2.0"),
        ("es_ES", "GPL-3.0-or-later OR LGPL-3.0-or-later OR MPL-1.1+"),
        ("en_US", "LicenseRef-SCOWL"),
        ("en_GB", "LGPL-3.0-or-later AND LGPL-2.1-only"),
        ("de_DE", "GPL-2.0-only OR GPL-3.0-only"),
        ("de_CH", "GPL-2.0-only OR GPL-3.0-only"),
        ("de_AT", "GPL-2.0-only OR GPL-3.0-only"),
        ("hu_HU", "MPL-2.0 OR LGPL-3.0-or-later"),
        ("pt_PT", "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1"),
        ("ru_RU", "BSD-3-Clause"),
        ("tr_TR", "MPL-2.0"),
        ("ar", "GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1"),
        ("uk_UA", "MPL-1.1"),
        ("id_ID", "LGPL-3.0-only"),
        ("hi_IN", "GPL-2.0-only"),
        ("bn_BD", "GPL-2.0-only"),
        ("lb_LU", "EUPL-1.1"),
        (
            "nb_NO",
            "GPL-2.0-only AND CC-BY-4.0 AND LicenseRef-CLARIN-PUB-BY",
        ),
        (
            "nn_NO",
            "GPL-2.0-only AND CC-BY-4.0 AND LicenseRef-CLARIN-PUB-BY",
        ),
        ("sk_SK", "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1"),
        ("sv_SE", "CC-BY-4.0"),
        ("cs_CZ", "GPL-2.0-only"),
        ("da_DK", "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1"),
        ("el_GR", "GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1"),
        ("fa_IR", "Apache-2.0"),
        ("ko_KR", "GPL-3.0-or-later"),
        ("ro_RO", "GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1"),
        ("bg_BG", "GPL-2.0-only"),
        ("hr_HR", "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1"),
        ("lt_LT", "BSD-3-Clause"),
        ("lv_LV", "LGPL-2.1-or-later"),
        ("sl_SI", "LGPL-2.1-only"),
        ("et_EE", "LGPL-2.1-only AND LicenseRef-EKI"),
        ("fi_FI", "CC0-1.0"),
        ("vi_VN", "GPL-2.0-only"),
    ] {
        assert_eq!(
            find_locale(locale)
                .expect("catalogued locale")
                .license_spdx_expression(),
            expected
        );
    }
}

#[test]
fn stored_dictionaries_are_found() {
    let directory = TempDir::new().expect("a temporary directory");
    let cache = DictionaryCache::new(directory.path().join("cache"));
    assert_eq!(cache.find(dictionary()).expect("no error"), None);

    let stored = cache
        .store(dictionary(), b"aff", b"dic")
        .expect("the files are the right ones");
    let folder = directory.path().join("cache/en_US");
    assert_eq!(stored.aff_path(), folder.join("en_US.aff"));
    assert_eq!(stored.dic_path(), folder.join("en_US.dic"));
    assert_eq!(fs::read(stored.aff_path()).expect("it exists"), b"aff");
    assert_eq!(fs::read(stored.dic_path()).expect("it exists"), b"dic");
    assert_eq!(names(&folder), ["en_US.aff", "en_US.dic"]);

    assert_eq!(
        cache.find(dictionary()).expect("no error"),
        Some(stored.clone())
    );
    let again = cache.store(dictionary(), b"aff", b"dic");
    assert_eq!(again.expect("the files are the same"), stored);

    fs::remove_file(stored.aff_path()).expect("it exists");
    assert_eq!(cache.find(dictionary()).expect("no error"), None);
}

#[test]
fn files_that_differ_from_the_catalog_are_not_stored() {
    let directory = TempDir::new().expect("a temporary directory");
    let cache = DictionaryCache::new(directory.path());
    for (aff, dic, wrong) in [("aff", "other", "en_US.dic"), ("other", "dic", "en_US.aff")] {
        let error = cache
            .store(dictionary(), aff.as_bytes(), dic.as_bytes())
            .expect_err("a file is wrong");
        assert!(matches!(
            error,
            CacheError::WrongContents { file_name, ref actual, .. }
                if file_name == wrong && *actual == hex_sha256(b"other")
        ));
    }
    assert_eq!(names(directory.path()), [""; 0]);
}

#[test]
fn replacement_checks_both_files_before_updating() {
    let directory = TempDir::new().unwrap();
    let cache = DictionaryCache::new(directory.path());
    let locale = directory.path().join("en_US");
    fs::create_dir(&locale).unwrap();
    let aff = locale.join("en_US.aff");
    let dic = locale.join("en_US.dic");
    fs::write(&aff, "old aff").unwrap();
    fs::create_dir(&dic).unwrap();
    assert!(matches!(
        cache.replace(dictionary(), b"aff", b"dic"),
        Err(CacheError::WrongKind { .. })
    ));
    assert_eq!(fs::read(&aff).unwrap(), b"old aff");
    fs::remove_dir(&dic).unwrap();
    fs::write(&dic, "old dic").unwrap();
    assert!(matches!(
        cache.replace(dictionary(), b"aff", b"wrong"),
        Err(CacheError::WrongContents { .. })
    ));
    assert_eq!(fs::read(&aff).unwrap(), b"old aff");
    assert_eq!(fs::read(&dic).unwrap(), b"old dic");
    let installed = cache.replace(dictionary(), b"aff", b"dic").unwrap();
    assert_eq!(cache.find(dictionary()).unwrap(), Some(installed));
}

#[test]
fn other_files_in_the_cache_are_never_replaced() {
    let directory = TempDir::new().expect("a temporary directory");
    let cache = DictionaryCache::new(directory.path());
    let path = directory.path().join("en_US/en_US.dic");
    fs::create_dir(directory.path().join("en_US")).expect("the directory is new");
    fs::write(&path, "my own words").expect("the file is written");

    let is_conflict =
        |error| matches!(error, CacheError::Conflict { path: other } if other == path);
    let stored = cache.store(dictionary(), b"aff", b"dic");
    assert!(is_conflict(stored.expect_err("the path is taken")));
    // Nobody should have to download the files to learn that.
    let found = cache.find(dictionary());
    assert!(is_conflict(found.expect_err("it is another file")));
    assert_eq!(fs::read(&path).expect("it still exists"), b"my own words");
    assert_eq!(names(&directory.path().join("en_US")), ["en_US.dic"]);

    let file = fs::File::create(&path).expect("the file is writable");
    file.set_len(MAX_FILE_BYTES + 1).expect("it can grow");
    let found = cache.find(dictionary());
    assert!(is_conflict(found.expect_err("it is too large")));
}

#[cfg(unix)]
#[test]
fn links_and_pipes_in_the_cache_are_not_used() {
    use std::os::unix::fs::symlink;
    use std::process::Command;

    let directory = TempDir::new().expect("a temporary directory");
    let outside = directory.path().join("outside");
    fs::create_dir(&outside).expect("the directory is new");
    let root = directory.path().join("cache");
    let cache = DictionaryCache::new(&root);
    let assert_refused = |path: &Path| {
        for result in [
            cache.find(dictionary()).map(|_| ()),
            cache.store(dictionary(), b"aff", b"dic").map(|_| ()),
            cache.replace(dictionary(), b"aff", b"dic").map(|_| ()),
        ] {
            let error = result.expect_err("the path is not usable");
            assert!(
                matches!(error, CacheError::WrongKind { path: ref other, .. } if other == path),
                "{error}"
            );
        }
    };

    fs::create_dir(&root).expect("the directory is new");
    let locale = root.join("en_US");
    symlink(&outside, &locale).expect("links are supported");
    assert_refused(&locale);
    assert_eq!(names(&outside), [""; 0]);

    fs::remove_file(&locale).expect("the link exists");
    fs::create_dir(&locale).expect("the directory is new");
    let aff = locale.join("en_US.aff");
    symlink(outside.join("missing"), &aff).expect("links are supported");
    assert_refused(&aff);

    fs::remove_file(&aff).expect("the link exists");
    let made = Command::new("mkfifo").arg(&aff).status();
    assert!(made.expect("the program exists").success());
    assert_refused(&aff);
}

#[test]
fn problems_of_the_file_system_name_the_path() {
    let directory = TempDir::new().expect("a temporary directory");
    let root = directory.path().join("file");
    fs::write(&root, "").expect("the file is written");
    let error = DictionaryCache::new(&root)
        .store(dictionary(), b"aff", b"dic")
        .expect_err("the cache is a file");
    // Windows only notices it when it creates the directory.
    assert!(matches!(
        error,
        CacheError::Read { path, .. } | CacheError::Write { path, .. } if path == root.join("en_US")
    ));

    let path = directory.path().join("en_US/en_US.aff");
    fs::create_dir_all(&path).expect("the directory is new");
    let error = DictionaryCache::new(directory.path())
        .find(dictionary())
        .expect_err("the affix file is a directory");
    assert!(matches!(error, CacheError::WrongKind { path: other, .. } if other == path));
}

#[test]
fn several_programs_can_store_the_same_dictionary() {
    let directory = TempDir::new().expect("a temporary directory");
    let cache = DictionaryCache::new(directory.path());
    let barrier = Barrier::new(8);
    thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                barrier.wait();
                cache
                    .store(dictionary(), b"aff", b"dic")
                    .expect("all of them have the same files");
            });
        }
    });
    let names = names(&directory.path().join("en_US"));
    assert_eq!(names, ["en_US.aff", "en_US.dic"]);
}

/// Another program stores the file after this one has looked for it.
#[test]
fn a_file_that_appears_in_the_meantime_is_kept() {
    let no_links = || io::Error::from(io::ErrorKind::Unsupported);
    let exists = || io::Error::from(io::ErrorKind::AlreadyExists);
    for link_error in [&no_links as &dyn Fn() -> io::Error, &exists] {
        for (contents, is_same) in [("aff", true), ("other", false)] {
            let directory = TempDir::new().expect("a temporary directory");
            let path = directory.path().join("en_US.aff");
            let result = write_new_with_link(&path, b"aff", AFF_SHA256, |_, path| {
                fs::write(path, contents).expect("the file is written");
                Err(link_error())
            });
            match result {
                Ok(()) => assert!(is_same),
                Err(error) => {
                    assert!(!is_same);
                    assert!(matches!(error, CacheError::Conflict { path: other } if other == path));
                }
            }
            assert_eq!(
                fs::read(&path).expect("it still exists"),
                contents.as_bytes()
            );
            let is_temporary = |name: &String| name.contains(".tmp-");
            assert!(!names(directory.path()).iter().any(is_temporary));
        }
    }
}

#[test]
fn file_systems_without_hard_links_are_supported() {
    let directory = TempDir::new().expect("a temporary directory");
    let path = directory.path().join("en_US.aff");
    write_new_with_link(&path, b"aff", AFF_SHA256, |_, _| {
        Err(io::ErrorKind::Unsupported.into())
    })
    .expect("the file is renamed");
    assert_eq!(fs::read(&path).expect("it exists"), b"aff");
    assert_eq!(
        names(directory.path()),
        [".en_US.aff.install-lock", "en_US.aff"]
    );
}

#[test]
fn only_old_temporary_files_are_removed() {
    let directory = TempDir::new().expect("a temporary directory");
    let old = SystemTime::now()
        .checked_sub(STALE_TEMPORARY_FILE_AGE + Duration::from_secs(1))
        .expect("the clock is right");
    for (name, modified) in [
        (".en_US.aff.tmp-41-0", old),
        (".en_US.aff.tmp-42-0", SystemTime::now()),
        (".en_US.aff.tmp-backup", old),
    ] {
        fs::File::create(directory.path().join(name))
            .and_then(|file| file.set_modified(modified))
            .expect("the file is written");
    }
    write_new_with_link(
        &directory.path().join("en_US.aff"),
        b"aff",
        AFF_SHA256,
        |source, target| fs::hard_link(source, target),
    )
    .expect("the file is written");
    assert_eq!(
        names(directory.path()),
        [".en_US.aff.tmp-42-0", ".en_US.aff.tmp-backup", "en_US.aff"]
    );
}

/// The names of the files in a directory.
fn names(directory: &Path) -> Vec<String> {
    let names: BTreeSet<_> = fs::read_dir(directory)
        .expect("the directory is readable")
        .map(|entry| {
            let name = entry.expect("the entry is readable").file_name();
            name.into_string().expect("the names are UTF-8")
        })
        .collect();
    names.into_iter().collect()
}

#[test]
fn ranking_files_follow_cache_conflict_policy() {
    let dir = TempDir::new().unwrap();
    let cache = DictionaryCache::new(dir.path());
    let installed = cache.store(dictionary(), b"aff", b"dic").unwrap();
    let store =
        |weights: &[u8], replace| installed.store_ranking(b"freq", weights, b"notice", replace);
    store(b"model", false).unwrap();
    store(b"model", false).unwrap();
    let path = installed.aff_path().with_file_name("en.errors.tsv");
    assert!(matches!(
        store(b"new", false),
        Err(CacheError::Conflict { .. })
    ));
    assert_eq!(fs::read(&path).unwrap(), b"model");
    store(b"new", true).unwrap();
    let v2 = b"ferrolex-errors-v2\ten";
    store(v2, false).unwrap();
    assert_eq!(
        fs::read(path.with_file_name("en.errors-v2.tsv")).unwrap(),
        v2
    );
    assert_eq!(fs::read(path).unwrap(), b"new");
}

#[test]
fn caches_only_the_tables_used_by_each_locale() {
    let dir = TempDir::new().unwrap();
    let cache = DictionaryCache::new(dir.path());
    for locale in [
        "de_AT", "en_US", "es_ES", "fr_FR", "pl_PL", "ru_RU", "tr_TR", "it_IT",
    ] {
        let mut source = find_locale(locale).unwrap();
        source.aff_sha256 = AFF_SHA256;
        source.dic_sha256 = DIC_SHA256;
        let installed = cache.store(source, b"aff", b"dic").unwrap();
        let code = &locale[..2];
        let weights = format!("ferrolex-errors-v2\t{code}");
        installed
            .store_ranking_with_pairs(
                b"freq",
                weights.as_bytes(),
                b"notice",
                Some(b"pairs"),
                false,
            )
            .unwrap();
        let path = installed.aff_path();
        assert_eq!(
            path.with_file_name(format!("{code}.pairs.tsv")).exists(),
            matches!(code, "en" | "de")
        );
        assert_eq!(
            path.with_file_name(format!("{code}.errors-v2.tsv"))
                .exists(),
            code != "it"
        );
    }
}
