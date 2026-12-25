//! The user's own words, for a project or for all of them.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use ferrolex_core::{Normalization, UserDictionary, WordList};

use crate::error::CliError;
use crate::output::RunOutcome;

pub(crate) const STALE_TEMPORARY_FILE_AGE: Duration = Duration::from_hours(1);

static TEMPORARY_FILE_COUNTER: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn global_user_dictionary_path() -> Result<PathBuf, CliError> {
    if let Some(directory) = env::var_os("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(directory).join("ferrolex/words.txt"));
    }
    env::var_os("HOME")
        .map(|directory| PathBuf::from(directory).join(".config/ferrolex/words.txt"))
        .ok_or_else(|| CliError::Usage("`--global` requires HOME or XDG_CONFIG_HOME".to_owned()))
}

pub(crate) fn load_user_dictionaries() -> Result<Vec<WordList>, CliError> {
    let mut paths = vec![PathBuf::from(".ferrolex/words.txt")];
    if let Ok(global_path) = global_user_dictionary_path()
        && global_path != paths[0]
    {
        paths.push(global_path);
    }

    let mut dictionaries = Vec::new();
    for path in paths {
        match fs::read_to_string(&path) {
            Ok(text) => dictionaries.push(WordList::from_text(Normalization::Nfc, &text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(source) => return Err(CliError::ReadDictionary { path, source }),
        }
    }
    Ok(dictionaries)
}

pub(crate) fn add_word(word: &str, path: &Path) -> Result<RunOutcome, CliError> {
    let parent = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(write_error(path))?;
    let _lock = lock(path)?;
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(source) => {
            return Err(CliError::ReadDictionary {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let dictionary = UserDictionary::from_text(Normalization::Nfc, &text);
    let added = dictionary.insert(word).map_err(CliError::InvalidUserWord)?;
    atomic_write(path, &dictionary.to_text())?;
    println!(
        "{}: {}",
        if added { "added" } else { "already present" },
        path.display()
    );
    Ok(RunOutcome::Success)
}

fn atomic_write(path: &Path, text: &str) -> Result<(), CliError> {
    let parent = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(write_error(path))?;
    sweep_stale_temporary_siblings(path);
    let temporary = temporary_sibling(path);
    let mut created = false;
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(write_error(&temporary))?;
        created = true;
        file.write_all(text.as_bytes())
            .map_err(write_error(&temporary))?;
        file.sync_all().map_err(write_error(&temporary))?;
        fs::rename(&temporary, path).map_err(write_error(path))?;
        sync_parent_directory(parent).map_err(write_error(parent))
    })();
    if result.is_err() && created {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Waits until no other process changes this file. The lock ends with the returned file.
pub(crate) fn lock(dictionary_path: &Path) -> Result<File, CliError> {
    let path = hidden_sibling(dictionary_path, "lock");
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .and_then(|file| file.lock().map(|()| file))
        .map_err(write_error(&path))
}

/// Adds the path to an error of the file system.
fn write_error(path: &Path) -> impl FnOnce(io::Error) -> CliError {
    let path = path.to_path_buf();
    move |source| CliError::WriteUserDictionary { path, source }
}

pub(crate) fn hidden_sibling(path: &Path, suffix: &str) -> PathBuf {
    let parent = path.parent().unwrap_or(Path::new("."));
    let mut name = OsString::from(".");
    name.push(path.file_name().unwrap_or(OsStr::new("words")));
    name.push(".");
    name.push(suffix);
    parent.join(name)
}

fn temporary_sibling(path: &Path) -> PathBuf {
    hidden_sibling(
        path,
        &format!(
            "tmp-{}-{}",
            std::process::id(),
            TEMPORARY_FILE_COUNTER.fetch_add(1, Ordering::Relaxed)
        ),
    )
}

fn sweep_stale_temporary_siblings(path: &Path) {
    let parent = path.parent().unwrap_or(Path::new("."));
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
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
            .is_some_and(|file_name| file_name.starts_with(&prefix));
        if is_temporary && file_is_stale(&entry.path(), STALE_TEMPORARY_FILE_AGE) {
            let _ = fs::remove_file(entry.path());
        }
    }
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
