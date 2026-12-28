//! Writes files of the cache completely or not at all.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use crate::CacheError;
use crate::cache::is_cached;

pub(crate) const STALE_TEMPORARY_FILE_AGE: Duration = Duration::from_hours(1);

static TEMPORARY_FILE_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Writes a file that is not there yet. Another program can do the same at any time.
pub(crate) fn write_new(destination: &Path, bytes: &[u8], sha256: &str) -> Result<(), CacheError> {
    write_new_with_link(destination, bytes, sha256, |source, target| {
        fs::hard_link(source, target)
    })
}

/// A link to a complete temporary file cannot replace the file of another program.
pub(crate) fn write_new_with_link(
    destination: &Path,
    bytes: &[u8],
    sha256: &str,
    hard_link: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> Result<(), CacheError> {
    write_complete(destination, bytes, |temporary| {
        match hard_link(temporary, destination) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                check_existing(destination, sha256)
            }
            Err(_) => rename_new(temporary, destination, sha256),
        }
    })
}

pub(crate) fn replace(destination: &Path, bytes: &[u8]) -> Result<(), CacheError> {
    write_complete(destination, bytes, |temporary| {
        let _lock = lock(destination)?;
        fs::rename(temporary, destination).map_err(CacheError::write(destination))
    })
}

fn write_complete(
    destination: &Path,
    bytes: &[u8],
    publish: impl FnOnce(&Path) -> Result<(), CacheError>,
) -> Result<(), CacheError> {
    sweep_stale_temporary_siblings(destination);
    let temporary = temporary_sibling(destination);
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(CacheError::write(&temporary))?;
    let result = write_and_close(file, bytes)
        .map_err(CacheError::write(&temporary))
        .and_then(|()| publish(&temporary));
    // After a rename, it is not there any more.
    let removed = match fs::remove_file(&temporary) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    };
    result?;
    removed.map_err(CacheError::write(&temporary))?;
    let parent = destination.parent().unwrap_or(Path::new("."));
    sync_directory(parent).map_err(CacheError::write(parent))
}

fn write_and_close(mut file: File, bytes: &[u8]) -> io::Result<()> {
    file.write_all(bytes)?;
    file.sync_all()
}

/// Does the same for file systems without hard links. Only programs that also use this lock
/// are safe from being overwritten.
fn rename_new(temporary: &Path, destination: &Path, sha256: &str) -> Result<(), CacheError> {
    let _lock = lock(destination)?;
    if is_cached(destination, sha256)? {
        return Ok(());
    }
    fs::rename(temporary, destination).map_err(CacheError::write(destination))?;
    check_existing(destination, sha256)
}

fn check_existing(destination: &Path, sha256: &str) -> Result<(), CacheError> {
    if is_cached(destination, sha256)? {
        return Ok(());
    }
    Err(CacheError::Conflict {
        path: destination.to_path_buf(),
    })
}

/// Waits until no other process installs this file. The lock ends with the returned file.
fn lock(destination: &Path) -> Result<File, CacheError> {
    let path = hidden_sibling(destination, "install-lock");
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .and_then(|file| file.lock().map(|()| file))
        .map_err(CacheError::write(&path))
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
fn sync_directory(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

#[cfg(not(unix))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "all platforms share one call site"
)]
fn sync_directory(_path: &Path) -> io::Result<()> {
    Ok(())
}
