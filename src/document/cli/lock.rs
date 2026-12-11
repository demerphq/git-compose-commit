//! Locks that make commands editing the same file take turns.
//!
//! The lock spans reading the file, working out the change and writing it,
//! so no command writes over a change it has not seen. The system drops it
//! when the process ends, however it ends.

use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// How long to wait for other commands before giving up.
const PATIENCE: Duration = Duration::from_secs(30);
const PAUSE: Duration = Duration::from_millis(5);

/// A lock on one file, held until dropped.
pub(super) struct Lock {
    _file: File,
}

/// Wait for a file's lock. None when its file system has no locks.
pub(super) fn lock(path: &Path, name: &str) -> Result<Option<Lock>, String> {
    let failed = |error: io::Error| format!("could not lock {name}: {error}");
    let target =
        fs::canonicalize(path).map_err(|error| format!("could not read {name}: {error}"))?;
    let deadline = Instant::now() + PATIENCE;
    loop {
        match try_lock(&target) {
            Ok(Some(file)) => return Ok(Some(Lock { _file: file })),
            Ok(None) => {}
            Err(error) if error.kind() == io::ErrorKind::Unsupported => {
                eprintln!(
                    "cli-compose-text: {name} is on a file system without locks, so another command could change it at the same time"
                );
                return Ok(None);
            }
            Err(error) => return Err(failed(error)),
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "{name} is still locked by another command after {} seconds; nothing was written",
                PATIENCE.as_secs()
            ));
        }
        sleep(PAUSE);
    }
}

/// Lock the file itself, which leaves nothing behind and works between
/// processes that share no temporary directory.
#[cfg(unix)]
fn try_lock(target: &Path) -> io::Result<Option<File>> {
    use std::os::unix::fs::MetadataExt;
    let file = File::open(target)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => return Ok(None),
        Err(fs::TryLockError::Error(error)) => return Err(error),
    }
    // A write puts a new file in place of the old. A lock on the old one,
    // got after that, guards nothing.
    let (held, there) = (file.metadata()?, fs::metadata(target)?);
    Ok((held.dev() == there.dev() && held.ino() == there.ino()).then_some(file))
}

/// Windows locks keep others from reading a file too, so lock by having
/// sole use of a file beside it, which goes when it is closed.
#[cfg(windows)]
fn try_lock(target: &Path) -> io::Result<Option<File>> {
    use std::os::windows::fs::OpenOptionsExt;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const DELETE: u32 = 0x0001_0000;
    const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
    const ERROR_ACCESS_DENIED: i32 = 5;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let opened = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .access_mode(GENERIC_WRITE | DELETE)
        .share_mode(0)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(target.with_file_name(format!(".{name}.lock")));
    match opened {
        Ok(file) => Ok(Some(file)),
        // Access is denied while the last holder's file is being deleted.
        Err(error)
            if matches!(
                error.raw_os_error(),
                Some(ERROR_SHARING_VIOLATION | ERROR_ACCESS_DENIED)
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

#[cfg(not(any(unix, windows)))]
fn try_lock(_: &Path) -> io::Result<Option<File>> {
    Err(io::ErrorKind::Unsupported.into())
}
