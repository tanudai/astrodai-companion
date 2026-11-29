//! Resilient filesystem helpers: atomic temp-file writes and brief retries for transient
//! Windows sharing/antivirus locks (Obsidian, OneDrive, Defender).

use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

fn transient(e: &io::Error) -> bool {
    cfg!(windows) && e.kind() == io::ErrorKind::PermissionDenied
}

/// Renames `from` to `to`, retrying briefly on Windows if a file watcher holds a transient lock.
pub(crate) fn rename_retry(from: &Path, to: &Path) -> io::Result<()> {
    let mut last = None;
    for attempt in 0..6 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if transient(&e) && attempt < 5 => {
                last = Some(e);
                std::thread::sleep(Duration::from_millis(25 * (attempt + 1)));
            }
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| io::Error::new(io::ErrorKind::PermissionDenied, "rename failed")))
}

/// Writes `bytes` to a sibling temp file and renames it into place.
pub(crate) fn write_atomic(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = parent.join(format!(".{name}.tmp"));
    fs::write(&tmp, bytes.as_ref())?;
    if let Err(e) = rename_retry(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}
