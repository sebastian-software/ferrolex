//! Writes files of the cache completely or not at all.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use crate::FetchError;
use crate::manifest::sha256;

pub(crate) const STALE_TEMPORARY_FILE_AGE: Duration = Duration::from_hours(1);

static TEMPORARY_FILE_COUNTER: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn cache_matches(
    destination: &Path,
    expected_sha256: [u8; 32],
) -> Result<bool, FetchError> {
    let existing = fs::read(destination).map_err(|source| FetchError::ReadCache {
        path: destination.to_path_buf(),
        source,
    })?;
    Ok(sha256(&existing) == expected_sha256)
}

pub(crate) fn atomic_write_new(
    destination: &Path,
    bytes: &[u8],
    expected_sha256: [u8; 32],
) -> Result<(), FetchError> {
    atomic_write_new_with_hard_link(destination, bytes, expected_sha256, |source, target| {
        fs::hard_link(source, target)
    })
}

pub(crate) fn atomic_write_new_with_hard_link(
    destination: &Path,
    bytes: &[u8],
    expected_sha256: [u8; 32],
    hard_link: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> Result<(), FetchError> {
    sweep_stale_temporary_siblings(destination);
    let temporary = temporary_sibling(destination);
    let parent = destination.parent().unwrap_or(Path::new("."));
    let mut created = false;
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(write_error(&temporary))?;
        created = true;
        file.write_all(bytes).map_err(write_error(&temporary))?;
        file.sync_all().map_err(write_error(&temporary))?;
        match hard_link(&temporary, destination) {
            Ok(()) => {
                fs::remove_file(&temporary).map_err(write_error(&temporary))?;
                sync_parent_directory(parent).map_err(write_error(parent))
            }
            Err(source) if source.kind() == io::ErrorKind::AlreadyExists => {
                if cache_matches(destination, expected_sha256)? {
                    fs::remove_file(&temporary).map_err(write_error(&temporary))?;
                    sync_parent_directory(parent).map_err(write_error(parent))
                } else {
                    Err(FetchError::CacheConflict(destination.to_path_buf()))
                }
            }
            Err(_) => rename_without_hard_links(&temporary, destination, expected_sha256, parent),
        }
    })();
    if result.is_err() && created {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn rename_without_hard_links(
    temporary: &Path,
    destination: &Path,
    expected_sha256: [u8; 32],
    parent: &Path,
) -> Result<(), FetchError> {
    let _lock = lock(destination)?;
    if destination.exists() {
        if cache_matches(destination, expected_sha256)? {
            fs::remove_file(temporary).map_err(write_error(temporary))?;
            return sync_parent_directory(parent).map_err(write_error(parent));
        }
        return Err(FetchError::CacheConflict(destination.to_path_buf()));
    }
    fs::rename(temporary, destination).map_err(write_error(destination))?;
    if !cache_matches(destination, expected_sha256)? {
        return Err(FetchError::CacheConflict(destination.to_path_buf()));
    }
    sync_parent_directory(parent).map_err(write_error(parent))
}

/// Waits until no other process installs this file. The lock ends with the returned file.
fn lock(destination: &Path) -> Result<File, FetchError> {
    let path = hidden_sibling(destination, "install-lock");
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .and_then(|file| file.lock().map(|()| file))
        .map_err(write_error(&path))
}

/// Adds the path to an error of the file system.
fn write_error(path: &Path) -> impl FnOnce(io::Error) -> FetchError {
    let path = path.to_path_buf();
    move |source| FetchError::WriteCache { path, source }
}

fn hidden_sibling(path: &Path, suffix: &str) -> PathBuf {
    let parent = path.parent().unwrap_or(Path::new("."));
    let mut name = OsString::from(".");
    name.push(path.file_name().unwrap_or(OsStr::new("dictionary")));
    name.push(".");
    name.push(suffix);
    parent.join(name)
}

fn temporary_sibling(destination: &Path) -> PathBuf {
    hidden_sibling(
        destination,
        &format!(
            "tmp-{}-{}",
            std::process::id(),
            TEMPORARY_FILE_COUNTER.fetch_add(1, Ordering::Relaxed)
        ),
    )
}

fn sweep_stale_temporary_siblings(destination: &Path) {
    let parent = destination.parent().unwrap_or(Path::new("."));
    let Some(name) = destination.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    let prefix = format!(".{name}.tmp-");
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let is_temporary = entry
            .file_name()
            .to_str()
            .and_then(|file_name| file_name.strip_prefix(&prefix))
            .is_some_and(is_temporary_suffix)
            && entry.file_type().is_ok_and(|kind| kind.is_file());
        if is_temporary && file_is_stale(&entry.path(), STALE_TEMPORARY_FILE_AGE) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Whether [`temporary_sibling`] gives out names with this end, so `backup` is safe.
fn is_temporary_suffix(suffix: &str) -> bool {
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    suffix
        .split_once('-')
        .is_some_and(|(process, counter)| is_number(process) && is_number(counter))
}

fn file_is_stale(path: &Path, maximum_age: Duration) -> bool {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age >= maximum_age)
}

#[cfg(unix)]
fn sync_parent_directory(parent: &Path) -> io::Result<()> {
    File::open(parent)?.sync_all()
}

#[cfg(not(unix))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "all platforms share one fallible directory-sync call site"
)]
fn sync_parent_directory(_parent: &Path) -> io::Result<()> {
    Ok(())
}
