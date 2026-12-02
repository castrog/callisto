//! Callisto's single disk-write primitive.
//!
//! This lives in Layer 1 (`callisto-model`) rather than alongside the manifest
//! editors because durable file replacement is not a manifest concern: the
//! changelog writer, the pre-mode state file, and the config scaffolder all
//! need it too. Hosting it here means those callers do not have to take a
//! dependency on `callisto-manifests` purely to reach the filesystem.

use std::io::{self, Write};
use std::path::Path;

use crate::ApplyPermit;
use tempfile::NamedTempFile;

/// Durably replaces `path`'s contents with `content`.
///
/// The [`ApplyPermit`] is unused at runtime and exists purely as a compile-time
/// obligation: this is callisto's single disk-write primitive, so requiring a
/// permit here means no code path can reach the filesystem without having first
/// consulted the dry-run flag. See [`crate::permit`].
///
/// # Errors
///
/// Returns the first I/O error encountered: creating parent directories, writing the temp file,
/// flushing, fsyncing, persisting (renaming) to `path`, or syncing the directory that holds it.
pub fn atomic_write(path: &Path, content: &str, permit: &ApplyPermit) -> io::Result<()> {
    write_durably(path, content, true, permit)
}

/// [`atomic_write`] that never replaces: it fails with `AlreadyExists` if anything is at `path` when the file is put in
/// place, including a file created by another process after this call began. The content is durable before it appears.
///
/// # Errors
///
/// `AlreadyExists` when `path` is taken, otherwise the same errors as [`atomic_write`].
pub fn atomic_write_new(path: &Path, content: &str, permit: &ApplyPermit) -> io::Result<()> {
    write_durably(path, content, false, permit)
}

fn write_durably(path: &Path, content: &str, replace: bool, permit: &ApplyPermit) -> io::Result<()> {
    let _permit = permit;
    let raw_parent = path.parent().unwrap_or_else(|| Path::new("."));
    let parent = if raw_parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        raw_parent
    };
    let created_parent = !parent.try_exists()?;
    std::fs::create_dir_all(parent)?;

    let mut temp = temp_file_in(parent)?;
    if replace {
        match_existing_mode(temp.as_file(), path)?;
    }
    temp.write_all(content.as_bytes())?;
    temp.flush()?;
    temp.as_file().sync_all()?;
    if replace {
        temp.persist(path).map_err(|e| e.error)?;
    } else {
        temp.persist_noclobber(path).map_err(|e| e.error)?;
    }

    sync_directory(parent)?;
    // A directory this call created is itself a new entry in its parent.
    if created_parent && let Some(grandparent) = parent.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        sync_directory(grandparent)?;
    }
    Ok(())
}

/// A temp file whose mode follows the process umask like any new file, instead of `tempfile`'s owner-only `0600`.
fn temp_file_in(dir: &Path) -> io::Result<NamedTempFile> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o666))
            .tempfile_in(dir)
    }
    #[cfg(not(unix))]
    {
        NamedTempFile::new_in(dir)
    }
}

/// Gives the temp file the mode of the file it replaces; a new file keeps the umask-derived mode.
fn match_existing_mode(temp: &std::fs::File, target: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match std::fs::metadata(target) {
            Ok(existing) => {
                temp.set_permissions(std::fs::Permissions::from_mode(existing.permissions().mode() & 0o7777))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (temp, target);
        Ok(())
    }
}

/// Flushes `dir`'s entries so a rename survives power loss. A directory that may not be opened for reading (a `-wx`
/// mode, `PermissionDenied`) or a filesystem that cannot sync one (`Unsupported`, `InvalidInput`, macOS `ENOTSUP`) is
/// skipped: the file is already in place and failing the command now would misreport a write that happened. Any other
/// failure, whether opening or syncing, an I/O error above all, means the rename may not be durable and is reported.
fn sync_directory(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        let handle = match std::fs::File::open(dir) {
            Ok(handle) => handle,
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied || sync_unsupported(&error) => {
                return Ok(());
            }
            Err(error) => return Err(error),
        };
        match handle.sync_all() {
            Err(error) if sync_unsupported(&error) => Ok(()),
            result => result,
        }
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Ok(())
    }
}

/// Fails now if [`atomic_write`] to `path` could not succeed, leaving nothing behind: no file and no directory.
/// A pre-existing regular file at `path` is accepted because the write replaces it. When the parent directory does not
/// exist yet, the nearest one that does must take a new file, which is what creating the missing ones needs.
///
/// # Errors
///
/// Returns the I/O error creating a temp file beside `path` (or in its nearest existing parent), or
/// `IsADirectory`-style `InvalidInput` when `path` is a directory or a parent is not.
pub fn probe_atomic_write(path: &Path, permit: &ApplyPermit) -> io::Result<()> {
    let _permit = permit;
    if path.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "destination is a directory",
        ));
    }
    let raw_parent = path.parent().unwrap_or_else(|| Path::new("."));
    let parent = if raw_parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        raw_parent
    };
    let existing = parent
        .ancestors()
        .find(|ancestor| ancestor.try_exists().unwrap_or(false))
        .unwrap_or_else(|| Path::new("."));
    if !existing.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a parent of the destination is not a directory",
        ));
    }
    NamedTempFile::new_in(existing)?;
    sync_directory(existing)
}

/// `std` maps `EOPNOTSUPP` to `Unsupported` but leaves macOS's distinct `ENOTSUP` (45) uncategorized.
#[cfg(unix)]
fn sync_unsupported(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput)
        || (cfg!(target_os = "macos") && error.raw_os_error() == Some(45))
}

#[cfg(test)]
mod tests;
