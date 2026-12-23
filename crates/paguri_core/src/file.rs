//! The lock and the atomic replace that the AWS files and the workspace file share.

use std::fs::{self, File, TryLockError};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tempfile::NamedTempFile;

use crate::{Error, Result};

const PREFIX: &str = ".paguri-";
const SUFFIX: &str = ".tmp";
const LOCK_WAIT: Duration = Duration::from_secs(5);
/// On Windows a file that another program has open cannot be replaced.
const REPLACE_WAIT: Duration = Duration::from_secs(if cfg!(windows) { 2 } else { 0 });
/// Short, because whoever holds the lock may take it again at once.
const STEP: Duration = Duration::from_millis(1);

/// Held until dropped. Only Paguri follows it.
pub(crate) struct Lock {
    _file: File,
}

impl Lock {
    pub(crate) fn take(path: &Path) -> Result<Self> {
        Self::take_within(path, LOCK_WAIT)
    }

    fn take_within(path: &Path, wait: Duration) -> Result<Self> {
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .map_err(|e| Error::not_writable(path, &e))?;
        let start = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Self { _file: file }),
                Err(TryLockError::WouldBlock) if start.elapsed() < wait => {
                    std::thread::sleep(STEP);
                }
                Err(TryLockError::WouldBlock) => return Err(Error::InUse { path: path.into() }),
                Err(TryLockError::Error(e)) => return Err(Error::not_writable(path, &e)),
            }
        }
    }
}

/// The content, or none if there is no file.
pub(crate) fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(content) => Ok(Some(content)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::not_readable(path, &e)),
    }
}

/// Where a write has to go: behind every link, also one whose target does not exist yet.
pub(crate) fn resolve(path: &Path) -> Result<PathBuf> {
    let mut path = path.to_path_buf();
    // As many links as Linux follows.
    for _ in 0..40 {
        match fs::canonicalize(&path) {
            Ok(real) => return Ok(real),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(Error::not_readable(&path, &e)),
        }
        match fs::read_link(&path) {
            Ok(target) => path = parent(&path).join(target),
            // No file and no link: the folder may still be reached through one.
            Err(_) => {
                return Ok(match (fs::canonicalize(parent(&path)), path.file_name()) {
                    (Ok(folder), Some(name)) => folder.join(name),
                    _ => path,
                });
            }
        }
    }
    Err(Error::NotReadable {
        path,
        kind: io::ErrorKind::NotFound,
    })
}

pub(crate) fn parent(path: &Path) -> &Path {
    match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    }
}

/// Makes a folder that is missing, open only to the user.
pub(crate) fn make_folder(folder: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
        .create(folder)
        .map_err(|e| Error::not_writable(folder, &e))
}

/// A synced file beside `path`, readable only by the user (`tempfile` makes it so).
fn written_beside(path: &Path, content: &[u8]) -> Result<NamedTempFile> {
    let write = || {
        let mut file = tempfile::Builder::new()
            .prefix(PREFIX)
            .suffix(SUFFIX)
            .tempfile_in(parent(path))?;
        file.write_all(content)?;
        file.as_file().sync_all()?;
        Ok(file)
    };
    write().map_err(|e| Error::not_writable(path, &e))
}

/// Replaces `path`, which must be resolved, unless its content is no longer `before`. Whoever reads
/// it sees the old or the new content, never a part.
pub(crate) fn replace(path: &Path, before: Option<&[u8]>, content: &[u8]) -> Result<bool> {
    let read_only = fs::metadata(path).is_ok_and(|m| m.permissions().readonly());
    if read_only {
        return Err(Error::NotWritable {
            path: path.into(),
            kind: io::ErrorKind::PermissionDenied,
        });
    }
    let mut file = written_beside(path, content)?;
    // As late as possible: a program that does not know the lock may have written.
    if read(path)?.as_deref() != before {
        return Ok(false);
    }
    let start = Instant::now();
    loop {
        match file.persist(path) {
            Ok(_) => break,
            Err(failed) if start.elapsed() < REPLACE_WAIT => {
                file = failed.file;
                std::thread::sleep(STEP);
            }
            Err(failed) => return Err(Error::not_writable(path, &failed.error)),
        }
    }
    sync_folder(path);
    Ok(true)
}

/// Writes a new file; false if there is one already.
pub(crate) fn create(path: &Path, content: &[u8]) -> Result<bool> {
    match written_beside(path, content)?.persist_noclobber(path) {
        Ok(_) => {
            sync_folder(path);
            Ok(true)
        }
        Err(failed) if failed.error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(failed) => Err(Error::not_writable(path, &failed.error)),
    }
}

/// Makes the new name last through a power cut. The content is already safe, so a file system that
/// cannot do it is no failure.
fn sync_folder(path: &Path) {
    #[cfg(unix)]
    if let Ok(folder) = File::open(parent(path)) {
        let _ = folder.sync_all();
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Deletes the files a killed Paguri left in a folder: they can hold keys. Call it under the lock.
pub(crate) fn remove_leftovers(folder: &Path) -> Result<()> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(Error::not_readable(folder, &e)),
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let ours = name
            .to_str()
            .is_some_and(|n| n.starts_with(PREFIX) && n.ends_with(SUFFIX));
        if ours {
            let path = entry.path();
            fs::remove_file(&path).map_err(|e| Error::not_writable(&path, &e))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn replaces_and_leaves_nothing_else() {
        let folder = folder();
        let path = folder.path().join("file");
        assert!(replace(&path, None, b"one").unwrap());
        assert!(replace(&path, Some(b"one"), b"two").unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert_eq!(names(folder.path()), ["file"]);
    }

    #[test]
    fn a_change_in_between_is_not_overwritten() {
        let folder = folder();
        let path = folder.path().join("file");
        fs::write(&path, "theirs").unwrap();
        assert!(!replace(&path, Some(b"before"), b"ours").unwrap());
        assert!(!replace(&path, None, b"ours").unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"theirs");
        assert_eq!(names(folder.path()), ["file"]);
    }

    #[test]
    fn creates_only_what_is_not_there() {
        let folder = folder();
        let path = folder.path().join("file");
        assert!(create(&path, b"one").unwrap());
        assert!(!create(&path, b"two").unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"one");
    }

    #[test]
    fn a_read_only_file_stays() {
        let folder = folder();
        let path = folder.path().join("file");
        fs::write(&path, "theirs").unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions.clone()).unwrap();
        let result = replace(&path, Some(b"theirs"), b"ours");
        assert!(matches!(result, Err(Error::NotWritable { .. })));
        assert_eq!(fs::read(&path).unwrap(), b"theirs");
        // Windows does not delete a read-only file with its folder.
        #[cfg(windows)]
        {
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            fs::set_permissions(&path, permissions).unwrap();
        }
    }

    #[test]
    fn a_second_lock_waits_and_gives_up() {
        let folder = folder();
        let path = folder.path().join("lock");
        let first = Lock::take(&path).unwrap();
        let second = Lock::take_within(&path, Duration::from_millis(20));
        assert!(matches!(second, Err(Error::InUse { .. })));
        drop(first);
        assert!(Lock::take(&path).is_ok());
    }

    #[test]
    fn removes_only_its_own_leftovers() {
        let folder = folder();
        for name in [".paguri-Ab12.tmp", ".credentials.Ab12Cd", "credentials"] {
            fs::write(folder.path().join(name), "x").unwrap();
        }
        remove_leftovers(folder.path()).unwrap();
        assert_eq!(names(folder.path()), [".credentials.Ab12Cd", "credentials"]);
        remove_leftovers(&folder.path().join("missing")).unwrap();
    }

    #[cfg(unix)]
    mod unix {
        use super::*;
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        fn mode(path: &Path) -> u32 {
            fs::metadata(path).unwrap().permissions().mode() & 0o777
        }

        #[test]
        fn only_the_user_can_read_it() {
            let folder = folder();
            let inner = folder.path().join("a/b");
            make_folder(&inner).unwrap();
            assert_eq!(mode(&inner), 0o700);
            let path = inner.join("file");
            fs::write(&path, "one").unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
            replace(&path, Some(b"one"), b"two").unwrap();
            assert_eq!(mode(&path), 0o600);
        }

        #[test]
        fn follows_links_also_to_a_file_that_is_not_there() {
            let folder = folder();
            let base = fs::canonicalize(folder.path()).unwrap();
            fs::create_dir(base.join("real")).unwrap();
            symlink("real/file", base.join("two")).unwrap();
            symlink("two", base.join("one")).unwrap();
            assert_eq!(resolve(&base.join("one")).unwrap(), base.join("real/file"));
            fs::write(base.join("real/file"), "x").unwrap();
            assert_eq!(resolve(&base.join("one")).unwrap(), base.join("real/file"));
        }

        #[test]
        fn a_circle_of_links_is_an_error() {
            let folder = folder();
            symlink("b", folder.path().join("a")).unwrap();
            symlink("a", folder.path().join("b")).unwrap();
            assert!(resolve(&folder.path().join("a")).is_err());
        }
    }
}
