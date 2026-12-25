use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use crate::cache_file::{STALE_TEMPORARY_FILE_AGE, atomic_write_new_with_hard_link};
use crate::fetch::{
    CONNECT_TIMEOUT, DEFAULT_MAX_FILE_BYTES, REQUEST_TIMEOUT, RESPONSE_BODY_TIMEOUT,
    RESPONSE_HEADER_TIMEOUT, enforce_response_limit, map_response_read_error, map_ureq_error,
    read_response_with_limit, reject_redirect,
};
use crate::manifest::sha256;
use crate::{
    DictionaryInstaller, FetchError, Fetcher, LIBREOFFICE_CATALOG, LIBREOFFICE_REVISION,
    LibreOfficeDictionary, ManifestError, UreqFetcher, VerifiedDictionary, VerifiedFile,
    find_locale,
};

const SHA256_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
static NEXT_CACHE: AtomicUsize = AtomicUsize::new(0);

#[test]
fn catalog_pins_all_requested_locales_and_exact_upstream_paths() {
    assert_eq!(LIBREOFFICE_CATALOG.len(), 23);
    for locale in [
        "en_US", "de_DE", "hu_HU", "es_ES", "fr_FR", "it_IT", "pt_BR", "pt_PT", "nl_NL", "pl_PL",
        "ru_RU", "tr_TR", "ar", "uk_UA", "id_ID", "hi_IN", "bn_BD", "cs_CZ", "el_GR", "fa_IR",
        "ko_KR", "ro_RO", "vi_VN",
    ] {
        let dictionary = find_locale(locale).expect("catalog contains requested locale");
        assert_eq!(dictionary.revision(), LIBREOFFICE_REVISION);
        assert!(dictionary.aff_url().starts_with("https://"));
        assert!(dictionary.dic_url().starts_with("https://"));
        assert!(dictionary.license_notice_url().starts_with("https://"));
        assert_ne!(dictionary.license_spdx_expression(), "");
        assert_ne!(dictionary.license_label(), "");
        let manifest = dictionary.manifest().expect("catalog digest is valid");
        assert_eq!(manifest.locale(), locale);
        assert_eq!(manifest.revision(), LIBREOFFICE_REVISION);
        assert_eq!(
            manifest.license_spdx_expression(),
            dictionary.license_spdx_expression()
        );
        assert_eq!(manifest.aff().sha256_hex().len(), 64);
        assert_eq!(manifest.dic().sha256_hex().len(), 64);
        let archive = dictionary.archive();
        assert_eq!(archive.sha256().len(), 64);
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
            assert_eq!(source.sha256().len(), 64);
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
    assert!(["en_US", "de_DE", "ko_KR"].into_iter().all(has_sources));
    assert!(!has_sources("fr_FR"));
    assert!(find_locale("en_GB").is_none());
    // Its license asks for source files, and nobody offers them any more.
    assert!(find_locale("sv_SE").is_none());
    assert!(
        find_locale("de_DE")
            .expect("German exists")
            .aff_url()
            .ends_with("/de/de_DE_frami.aff")
    );
    assert!(
        find_locale("fr_FR")
            .expect("French exists")
            .dic_url()
            .ends_with("/fr_FR/dictionaries/fr.dic")
    );
    let tolerant: Vec<_> = LIBREOFFICE_CATALOG
        .iter()
        .filter(|dictionary| dictionary.requires_tolerant_import())
        .map(|dictionary| dictionary.locale())
        .collect();
    assert_eq!(tolerant, ["bn_BD"]);
}

#[test]
fn catalog_exposes_reviewed_spdx_expressions_for_each_locale() {
    for (locale, expected) in [
        ("en_US", "GPL-2.0-only"),
        ("de_DE", "GPL-2.0-only OR GPL-3.0-only"),
        ("hu_HU", "MPL-2.0 OR LGPL-3.0-or-later"),
        ("es_ES", "GPL-3.0-or-later OR LGPL-3.0-or-later OR MPL-1.1"),
        ("fr_FR", "MPL-2.0"),
        ("it_IT", "GPL-3.0-only"),
        ("pt_BR", "LGPL-3.0-only OR MPL-1.1"),
        ("pt_PT", "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1"),
        ("nl_NL", "BSD-3-Clause OR CC-BY-3.0"),
        (
            "pl_PL",
            "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1 OR Apache-2.0 OR CC-BY-4.0",
        ),
        ("ru_RU", "BSD-3-Clause"),
        ("tr_TR", "MPL-2.0"),
        ("ar", "GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1"),
        ("uk_UA", "MPL-1.1"),
        ("id_ID", "LGPL-3.0-only"),
        ("hi_IN", "GPL-2.0-only"),
        ("bn_BD", "GPL-2.0-only"),
        ("cs_CZ", "GPL-2.0-only"),
        ("el_GR", "GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1"),
        ("fa_IR", "Apache-2.0"),
        ("ko_KR", "GPL-3.0-or-later"),
        ("ro_RO", "GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1"),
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
fn source_catalog_exposes_reviewed_digests_without_caller_input() {
    let source = find_locale("en_US").expect("English exists");
    let manifest = source
        .manifest()
        .expect("catalog creates a verified manifest");
    assert_eq!(manifest.locale(), "en_US");
    assert_eq!(manifest.revision(), LIBREOFFICE_REVISION);
    assert_eq!(
        manifest.aff().sha256_hex(),
        "e746c882dd6f303c2c46e7452804b9201115a6942cfeb15f18f8edf774d2e24e"
    );
    assert!(matches!(
        source.verify("not-a-digest", SHA256_ABC),
        Err(ManifestError::InvalidSha256(_))
    ));
}

#[test]
fn installer_verifies_then_atomically_writes_only_checked_bytes() {
    let manifest = manifest();
    let fetcher = FixtureFetcher::from([
        (manifest.aff().url().to_owned(), Ok(b"abc".to_vec())),
        (manifest.dic().url().to_owned(), Ok(b"abc".to_vec())),
    ]);
    let cache = Cache::new();

    let installed = DictionaryInstaller::new(fetcher)
        .install(&manifest, cache.path())
        .expect("checked fixture bytes install");

    assert_eq!(fs::read(installed.aff_path()).expect("aff exists"), b"abc");
    assert_eq!(fs::read(installed.dic_path()).expect("dic exists"), b"abc");
    assert_eq!(installed.aff_path(), cache.path().join("en_US/sample.aff"));
}

#[test]
fn unsupported_hard_links_fall_back_to_verified_rename_and_sweep_stale_temps() {
    let cache = Cache::new();
    let directory = cache.path().join("en_US");
    fs::create_dir_all(&directory).expect("cache directory is writable");
    let destination = directory.join("sample.aff");
    let stale_temporary = directory.join(".sample.aff.tmp-41-0");
    let fresh_temporary = directory.join(".sample.aff.tmp-42-0");
    fs::write(&stale_temporary, b"stale").expect("stale fixture is writable");
    fs::write(&fresh_temporary, b"active").expect("active fixture is writable");
    let stale_time = SystemTime::now()
        .checked_sub(STALE_TEMPORARY_FILE_AGE + Duration::from_secs(1))
        .expect("fixture timestamp remains representable");
    fs::File::options()
        .write(true)
        .open(&stale_temporary)
        .expect("stale fixture opens")
        .set_times(fs::FileTimes::new().set_modified(stale_time))
        .expect("stale fixture timestamp is writable");
    let bytes = b"abc";

    atomic_write_new_with_hard_link(&destination, bytes, sha256(bytes), |_, _| {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "fixture filesystem has no hard links",
        ))
    })
    .expect("verified rename fallback installs the cache entry");

    assert_eq!(
        fs::read(destination).expect("fallback output is readable"),
        bytes
    );
    assert!(!stale_temporary.exists());
    assert!(fresh_temporary.exists());
    assert!(directory.join(".sample.aff.install-lock").exists());
}

#[test]
fn rename_fallback_preserves_a_conflicting_cache_entry() {
    let cache = Cache::new();
    let directory = cache.path().join("en_US");
    fs::create_dir_all(&directory).expect("cache directory is writable");
    let destination = directory.join("sample.aff");
    fs::write(&destination, b"different").expect("conflicting fixture is writable");
    let bytes = b"abc";

    let error = atomic_write_new_with_hard_link(&destination, bytes, sha256(bytes), |_, _| {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "fixture filesystem has no hard links",
        ))
    })
    .expect_err("rename fallback refuses a conflicting cache entry");

    assert!(matches!(error, FetchError::CacheConflict(path) if path == destination));
    assert_eq!(
        fs::read(&destination).expect("conflicting bytes remain readable"),
        b"different"
    );
    assert!(directory.join(".sample.aff.install-lock").exists());
}

#[test]
fn failed_digest_never_creates_a_target_file() {
    let manifest = manifest();
    let fetcher = FixtureFetcher::from([(
        manifest.aff().url().to_owned(),
        Ok(b"not-the-expected-bytes".to_vec()),
    )]);
    let cache = Cache::new();

    let error = DictionaryInstaller::new(fetcher)
        .install(&manifest, cache.path())
        .expect_err("mismatched bytes are rejected");

    assert!(matches!(error, FetchError::ChecksumMismatch { .. }));
    assert!(!cache.path().join("en_US/sample.aff").exists());
}

#[test]
fn cache_root_is_caller_controlled_and_conflicts_are_not_overwritten() {
    let manifest = manifest();
    let fetcher = FixtureFetcher::from([(manifest.aff().url().to_owned(), Ok(b"abc".to_vec()))]);
    let cache = Cache::new();
    let directory = cache.path().join("en_US");
    fs::create_dir_all(&directory).expect("cache directory is writable");
    fs::write(directory.join("sample.aff"), b"different").expect("conflict can be prepared");

    let error = DictionaryInstaller::new(fetcher)
        .install(&manifest, cache.path())
        .expect_err("existing different bytes are preserved");

    assert!(matches!(error, FetchError::CacheConflict(_)));
    assert_eq!(
        fs::read(directory.join("sample.aff")).expect("conflict remains"),
        b"different"
    );
}

#[test]
fn concurrent_cache_creation_returns_conflict_without_replacing_bytes() {
    let manifest = manifest();
    let cache = Cache::new();
    let directory = cache.path().join("en_US");
    let destination = directory.join("sample.aff");

    let error = DictionaryInstaller::new(RacingFetcher {
        destination: destination.clone(),
        competing_bytes: b"different".to_vec(),
    })
    .install(&manifest, cache.path())
    .expect_err("a file created after the cache check is not overwritten");

    assert!(matches!(error, FetchError::CacheConflict(path) if path == destination));
    assert_eq!(
        fs::read(destination).expect("concurrent cache bytes remain"),
        b"different"
    );
}

#[test]
fn concurrent_cache_creation_accepts_identical_verified_bytes() {
    let manifest = manifest();
    let cache = Cache::new();
    let directory = cache.path().join("en_US");
    let destination = directory.join("sample.aff");

    let installed = DictionaryInstaller::new(RacingFetcher {
        destination: destination.clone(),
        competing_bytes: b"abc".to_vec(),
    })
    .install(&manifest, cache.path())
    .expect("an identical concurrent cache entry is reusable");

    assert_eq!(installed.aff_path(), destination);
    assert_eq!(
        fs::read(installed.aff_path()).expect("verified concurrent bytes remain"),
        b"abc"
    );
    assert_eq!(
        fs::read(installed.dic_path()).expect("second cache file is installed"),
        b"abc"
    );
    let mut cached_names = fs::read_dir(directory)
        .expect("cache directory is readable")
        .map(|entry| {
            entry
                .expect("cache entry is readable")
                .file_name()
                .into_string()
                .expect("fixture names are UTF-8")
        })
        .collect::<Vec<_>>();
    cached_names.sort();
    assert_eq!(cached_names, ["sample.aff", "sample.dic"]);
}

#[test]
fn ureq_fetcher_uses_documented_timeouts_and_reports_the_timeout_stage() {
    let timeouts = UreqFetcher::agent().config().timeouts();
    assert_eq!(timeouts.connect, Some(CONNECT_TIMEOUT));
    assert_eq!(timeouts.recv_response, Some(RESPONSE_HEADER_TIMEOUT));
    assert_eq!(timeouts.recv_body, Some(RESPONSE_BODY_TIMEOUT));
    assert_eq!(timeouts.global, Some(REQUEST_TIMEOUT));
    assert!(CONNECT_TIMEOUT < RESPONSE_BODY_TIMEOUT);
    assert_eq!(REQUEST_TIMEOUT, Duration::from_secs(75));

    let url = "https://example.test/source.dic";
    let connect_error = map_ureq_error(url, ureq::Error::Timeout(ureq::Timeout::Connect));
    assert!(matches!(
        connect_error,
        FetchError::Timeout { url: timeout_url, stage }
            if timeout_url == url && stage == "connect"
    ));

    let read_error =
        map_response_read_error(url, ureq::Error::Timeout(ureq::Timeout::RecvBody).into_io());
    assert!(matches!(
        read_error,
        FetchError::Timeout { url: timeout_url, stage }
            if timeout_url == url && stage == "receive body"
    ));
}

#[test]
fn redirect_statuses_are_refused_with_the_original_url() {
    let url = "https://example.test/source.dic";
    let error = reject_redirect(url, ureq::http::StatusCode::TEMPORARY_REDIRECT)
        .expect_err("redirects are rejected before their response body is read");
    let message = error.to_string();

    assert!(matches!(
        error,
        FetchError::Redirect {
            url: redirect_url,
            status: 307
        } if redirect_url == url
    ));
    assert_eq!(
        message,
        "refusing HTTP redirect 307 from `https://example.test/source.dic`"
    );
    reject_redirect(url, ureq::http::StatusCode::OK)
        .expect("successful statuses continue to body processing");
}

#[test]
fn verified_cache_entries_are_reused_without_a_fetch() {
    let manifest = manifest();
    let cache = Cache::new();
    let directory = cache.path().join("en_US");
    fs::create_dir_all(&directory).expect("cache directory is writable");
    fs::write(directory.join("sample.aff"), b"abc").expect("aff cache can be prepared");
    fs::write(directory.join("sample.dic"), b"abc").expect("dic cache can be prepared");

    let installed = DictionaryInstaller::new(FixtureFetcher::from([]))
        .install(&manifest, cache.path())
        .expect("verified cache needs no network response");

    assert_eq!(installed.aff_path(), directory.join("sample.aff"));
    assert_eq!(installed.dic_path(), directory.join("sample.dic"));
}

#[test]
fn manifest_rejects_path_escapes_and_non_https_sources() {
    assert!(matches!(
        VerifiedFile::new("../escape", "https://example.test/file", SHA256_ABC),
        Err(ManifestError::UnsafeFileName(_))
    ));
    assert!(matches!(
        VerifiedFile::new("file.aff", "http://example.test/file", SHA256_ABC),
        Err(ManifestError::InsecureUrl)
    ));
    let file = VerifiedFile::new("file.aff", "https://example.test/file", SHA256_ABC)
        .expect("file is valid");
    assert!(matches!(
        VerifiedDictionary::new(
            "../en_US",
            "revision",
            "GPL-2.0-only",
            "notice",
            "https://example.test/license",
            file.clone(),
            file.clone(),
        ),
        Err(ManifestError::UnsafeLocale(_))
    ));
    assert!(matches!(
        VerifiedDictionary::new(
            "en_US",
            "revision",
            " ",
            "notice",
            "https://example.test/license",
            file.clone(),
            file,
        ),
        Err(ManifestError::MissingLicenseExpression)
    ));
}

#[test]
fn caller_file_limit_is_checked_before_writing() {
    let manifest = manifest();
    let fetcher = FixtureFetcher::from([(manifest.aff().url().to_owned(), Ok(b"abc".to_vec()))]);
    let cache = Cache::new();

    let error = DictionaryInstaller::new(fetcher)
        .with_maximum_file_bytes(2)
        .install(&manifest, cache.path())
        .expect_err("response above policy is rejected");

    assert!(matches!(error, FetchError::FileTooLarge { limit: 2, .. }));
    assert!(!cache.path().join("en_US/sample.aff").exists());
}

#[test]
fn installer_threads_raised_and_lowered_limits_into_the_fetcher() {
    let manifest = manifest();
    let fetcher = LimitRecordingFetcher {
        requested_limit: Cell::new(None),
    };
    let raised_limit = DEFAULT_MAX_FILE_BYTES * 4;
    let installer = DictionaryInstaller::new(fetcher).with_maximum_file_bytes(raised_limit);
    let cache = Cache::new();

    installer
        .install(&manifest, cache.path())
        .expect("the raised caller limit reaches both fixture fetches");
    assert_eq!(installer.fetcher.requested_limit.get(), Some(raised_limit));

    let fetcher = LimitRecordingFetcher {
        requested_limit: Cell::new(None),
    };
    let installer = DictionaryInstaller::new(fetcher).with_maximum_file_bytes(2);
    let cache = Cache::new();
    let error = installer
        .install(&manifest, cache.path())
        .expect_err("the lowered caller limit rejects the fixture response");
    assert!(matches!(
        error,
        FetchError::FileTooLarge {
            limit: 2,
            actual: 3,
            ..
        }
    ));
    assert_eq!(installer.fetcher.requested_limit.get(), Some(2));
}

#[test]
fn streaming_response_reader_stops_after_limit_plus_one_bytes() {
    let url = "https://example.test/source.dic";
    let mut oversized = Cursor::new(b"abcdef");

    let error = read_response_with_limit(url, &mut oversized, 2)
        .expect_err("the third byte proves that the two-byte limit was exceeded");

    assert!(matches!(
        error,
        FetchError::FileTooLarge {
            limit: 2,
            actual: 3,
            ..
        }
    ));
    assert_eq!(oversized.position(), 3);

    let mut accepted = Cursor::new(b"abcdef");
    assert_eq!(
        read_response_with_limit(url, &mut accepted, 6)
            .expect("a response exactly at the limit is accepted"),
        b"abcdef"
    );
}

fn manifest() -> VerifiedDictionary {
    let aff = VerifiedFile::new("sample.aff", "https://example.test/sample.aff", SHA256_ABC)
        .expect("fixture aff is valid");
    let dic = VerifiedFile::new("sample.dic", "https://example.test/sample.dic", SHA256_ABC)
        .expect("fixture dic is valid");
    VerifiedDictionary::new(
        "en_US",
        "fixture-revision",
        "GPL-2.0-only",
        "fixture license",
        "https://example.test/license",
        aff,
        dic,
    )
    .expect("fixture manifest is valid")
}

#[derive(Debug)]
struct FixtureFetcher {
    responses: BTreeMap<String, Result<Vec<u8>, String>>,
}

impl FixtureFetcher {
    fn from(items: impl IntoIterator<Item = (String, Result<Vec<u8>, String>)>) -> Self {
        Self {
            responses: items.into_iter().collect(),
        }
    }
}

impl Fetcher for FixtureFetcher {
    fn fetch(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        self.responses
            .get(url)
            .ok_or_else(|| FetchError::Transport(format!("no fixture for {url}")))?
            .clone()
            .map_err(FetchError::Transport)
    }
}

struct LimitRecordingFetcher {
    requested_limit: Cell<Option<usize>>,
}

impl Fetcher for LimitRecordingFetcher {
    fn fetch(&self, _url: &str) -> Result<Vec<u8>, FetchError> {
        Ok(b"abc".to_vec())
    }

    fn fetch_with_limit(
        &self,
        url: &str,
        maximum_file_bytes: usize,
    ) -> Result<Vec<u8>, FetchError> {
        self.requested_limit.set(Some(maximum_file_bytes));
        enforce_response_limit(url, self.fetch(url)?, maximum_file_bytes)
    }
}

struct RacingFetcher {
    destination: PathBuf,
    competing_bytes: Vec<u8>,
}

impl Fetcher for RacingFetcher {
    fn fetch(&self, _url: &str) -> Result<Vec<u8>, FetchError> {
        fs::write(&self.destination, &self.competing_bytes).map_err(|source| {
            FetchError::WriteCache {
                path: self.destination.clone(),
                source,
            }
        })?;
        Ok(b"abc".to_vec())
    }
}

struct Cache(PathBuf);

impl Cache {
    fn new() -> Self {
        let sequence = NEXT_CACHE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ferrolex-dictionaries-test-{}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&path).expect("temporary cache root is writable");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Cache {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn public_catalog_entries_remain_copyable() {
    let _: LibreOfficeDictionary = LIBREOFFICE_CATALOG[0];
}
