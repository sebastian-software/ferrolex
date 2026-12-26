//! The user's own words, for a project or for all of them.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::iter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use ferrolex_core::{Dictionary as _, Normalization, UserDictionary, WordList};

use crate::error::CliError;
use crate::output::{RunOutcome, print_line};

const STALE_TEMPORARY_FILE_AGE: Duration = Duration::from_hours(1);

const NORMALIZATION: Normalization = Normalization::Nfc;

/// More links in a row are probably a circle.
const MAX_LINKS: usize = 40;

static TEMPORARY_FILE_COUNTER: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn workspace_dictionary_path(workspace: &Path) -> PathBuf {
    workspace.join(".ferrolex/words.txt")
}

/// The path is unknown without a home directory.
pub(crate) fn global_user_dictionary_path() -> Option<PathBuf> {
    let directory = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let directory = directory.or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".config")));
    Some(directory?.join("ferrolex/words.txt"))
}

pub(crate) fn load_user_dictionaries() -> Result<Vec<WordList>, CliError> {
    let workspace_path = workspace_dictionary_path(Path::new(""));
    let global_path = global_user_dictionary_path().filter(|path| *path != workspace_path);

    let mut dictionaries = Vec::new();
    for path in iter::once(workspace_path).chain(global_path) {
        match fs::read_to_string(&path) {
            Ok(text) => dictionaries.push(parse(&path, &text)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(CliError::read(&path)(error)),
        }
    }
    Ok(dictionaries)
}

fn parse(path: &Path, text: &str) -> Result<WordList, CliError> {
    WordList::from_text(NORMALIZATION, text).map_err(|source| CliError::WordList {
        path: path.to_path_buf(),
        source,
    })
}

/// Adds a word at the end of the file. Everything else in it stays as it is.
pub(crate) fn add_word(word: &str, path: &Path) -> Result<RunOutcome, CliError> {
    let parent = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(CliError::write(path))?;
    // Replacing a link would separate the dictionary from the file it stands for.
    let target = follow_links(path).map_err(CliError::write(path))?;
    let _lock = lock(&target)?;
    let mut text = match fs::read_to_string(&target) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(CliError::read(path)(error)),
    };
    let addition = UserDictionary::new(NORMALIZATION);
    addition.insert(word).map_err(CliError::UserWord)?;
    let addition = addition.to_text();
    let is_new = !parse(path, &text)?.contains(addition.trim_end());
    if is_new {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&addition);
        atomic_write(&target, &text)?;
    }
    print_line(format_args!(
        "{}: {}",
        if is_new { "added" } else { "already present" },
        path.display()
    ))?;
    Ok(RunOutcome::Success)
}

/// The file that a link stands for, even if it does not exist yet.
fn follow_links(path: &Path) -> io::Result<PathBuf> {
    let mut target = path.to_path_buf();
    for _ in 0..MAX_LINKS {
        if !target.is_symlink() {
            return Ok(target);
        }
        let link = fs::read_link(&target)?;
        target = target.parent().unwrap_or(Path::new("")).join(link);
    }
    Err(io::Error::other("too many levels of symbolic links"))
}

/// Replaces a file completely or not at all. The new file has the same permissions.
fn atomic_write(path: &Path, text: &str) -> Result<(), CliError> {
    let parent = path.parent().unwrap_or(Path::new("."));
    sweep_stale_temporary_siblings(path);
    let permissions = match fs::metadata(path) {
        Ok(metadata) => Some(metadata.permissions()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(source) => return Err(CliError::write(path)(source)),
    };
    let temporary = temporary_sibling(path);
    let mut created = false;
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(CliError::write(&temporary))?;
        created = true;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)
                .map_err(CliError::write(&temporary))?;
        }
        file.write_all(text.as_bytes())
            .map_err(CliError::write(&temporary))?;
        file.sync_all().map_err(CliError::write(&temporary))?;
        fs::rename(&temporary, path).map_err(CliError::write(path))?;
        sync_parent_directory(parent).map_err(CliError::write(parent))
    })();
    if result.is_err() && created {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Waits until no other process changes this file. The lock ends with the returned file.
fn lock(dictionary_path: &Path) -> Result<File, CliError> {
    let path = hidden_sibling(dictionary_path, "lock");
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .and_then(|file| file.lock().map(|()| file))
        .map_err(CliError::write(&path))
}

fn hidden_sibling(path: &Path, suffix: &str) -> PathBuf {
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

#[cfg(test)]
mod tests {
    use std::thread;

    use ferrolex_core::UserWordError;
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn add_word_serializes_updates_and_sweeps_only_stale_temporary_files() {
        let directory = TempDir::new().expect("the directory is created");
        let dictionary_path = directory.path().join("words.txt");
        let stale_temporary = directory.path().join(".words.txt.tmp-41-0");
        let fresh_temporary = directory.path().join(".words.txt.tmp-42-0");
        let backup = directory.path().join(".words.txt.tmp-backup");
        let stale_time = SystemTime::now()
            .checked_sub(STALE_TEMPORARY_FILE_AGE + Duration::from_secs(1))
            .expect("fixture timestamp remains representable");
        for (path, modified) in [
            (&stale_temporary, stale_time),
            (&fresh_temporary, SystemTime::now()),
            (&backup, stale_time),
        ] {
            fs::File::create(path)
                .expect("fixture is writable")
                .set_times(fs::FileTimes::new().set_modified(modified))
                .expect("fixture timestamp is writable");
        }

        let lock_path = hidden_sibling(&dictionary_path, "lock");
        fs::write(&lock_path, "persistent lock fixture").expect("lock fixture is writable");
        let old_lock_time = SystemTime::now()
            .checked_sub(Duration::from_secs(60))
            .expect("fixture timestamp remains representable");
        fs::File::options()
            .write(true)
            .open(lock_path)
            .expect("lock fixture opens")
            .set_times(fs::FileTimes::new().set_modified(old_lock_time))
            .expect("lock fixture timestamp is writable");
        let held = lock(&dictionary_path).expect("test holds the lock");
        let concurrent_path = dictionary_path.clone();
        let writer = thread::spawn(move || {
            add_word("second", &concurrent_path).expect("concurrent word is eventually added");
        });
        thread::sleep(Duration::from_millis(50));
        fs::write(&dictionary_path, "first\n").expect("first writer commits while holding lock");
        drop(held);
        writer.join().expect("concurrent writer does not panic");

        assert_eq!(
            fs::read_to_string(&dictionary_path).expect("dictionary remains readable"),
            "first\nsecond\n"
        );
        assert!(!stale_temporary.exists());
        assert!(fresh_temporary.exists());
        assert!(backup.exists());
    }

    #[test]
    fn add_word_keeps_everything_else_in_the_file() {
        let directory = TempDir::new().expect("the directory is created");
        let path = directory.path().join("words.txt");
        fs::write(&path, "# Names\nZoe\n\n# Terms\ncafé").expect("the dictionary is written");
        let read = || fs::read_to_string(&path).expect("the dictionary is readable");

        // With another form of the last letter.
        add_word("cafe\u{301}", &path).expect("the word is valid");
        assert_eq!(read(), "# Names\nZoe\n\n# Terms\ncafé");
        add_word("Adele\u{301}", &path).expect("the word is valid");
        assert_eq!(read(), "# Names\nZoe\n\n# Terms\ncafé\nAdelé\n");
    }

    #[test]
    fn add_word_refuses_words_that_would_be_lost() {
        let directory = TempDir::new().expect("the directory is created");
        let path = directory.path().join("words.txt");
        fs::write(&path, "normal\n").expect("the dictionary is written");

        assert!(matches!(
            add_word("#tag", &path),
            Err(CliError::UserWord(UserWordError::NotStorable))
        ));
        assert_eq!(
            fs::read_to_string(&path).expect("the dictionary is readable"),
            "normal\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn add_word_keeps_permissions_and_links() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let directory = TempDir::new().expect("the directory is created");
        let dictionary = directory.path().join("shared.txt");
        let link = directory.path().join("words.txt");
        fs::write(&dictionary, "first\n").expect("dictionary is writable");
        fs::set_permissions(&dictionary, fs::Permissions::from_mode(0o600))
            .expect("permissions can change");
        symlink(&dictionary, &link).expect("links are supported");

        add_word("second", &link).expect("the word is valid");

        let link_type = fs::symlink_metadata(&link).expect("the link exists");
        assert!(link_type.is_symlink());
        assert_eq!(
            fs::read_to_string(&dictionary).expect("dictionary is readable"),
            "first\nsecond\n"
        );
        let metadata = fs::metadata(&dictionary).expect("dictionary exists");
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
    }

    #[cfg(unix)]
    #[test]
    fn add_word_creates_the_file_behind_a_link() {
        use std::os::unix::fs::symlink;

        let directory = TempDir::new().expect("the directory is created");
        let shared = directory.path().join("shared");
        fs::create_dir(&shared).expect("the directory is writable");
        symlink("words.txt", shared.join("current.txt")).expect("links are supported");
        let link = directory.path().join("words.txt");
        symlink("shared/current.txt", &link).expect("links are supported");

        add_word("first", &link).expect("the word is valid");
        add_word("second", &link).expect("the word is valid");

        assert!(link.is_symlink());
        assert!(shared.join("current.txt").is_symlink());
        assert_eq!(
            fs::read_to_string(shared.join("words.txt")).expect("dictionary is readable"),
            "first\nsecond\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn add_word_reports_links_that_lead_nowhere() {
        use std::os::unix::fs::symlink;

        let directory = TempDir::new().expect("the directory is created");
        let circle = directory.path().join("circle.txt");
        symlink("circle.txt", &circle).expect("links are supported");
        let missing = directory.path().join("missing.txt");
        symlink("missing/words.txt", &missing).expect("links are supported");

        for link in [&circle, &missing] {
            assert!(matches!(
                add_word("first", link),
                Err(CliError::Write { .. })
            ));
            assert!(link.is_symlink());
        }
    }
}
