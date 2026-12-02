//! Permission bits that make a read or write fail, for tests that inject that failure.
//!
//! Root and non-Unix systems do not enforce the bits, so each constructor probes that the failure really happens and
//! returns `None` (after saying so on stderr) when it does not: the caller skips instead of failing or passing vacuously.

use std::path::{Path, PathBuf};

/// Restores the path's original permissions on drop.
pub struct Locked {
    path: PathBuf,
    #[cfg(unix)]
    mode: u32,
}

impl Locked {
    /// Makes `path` (a file or directory) unreadable: mode 000.
    pub fn unreadable(path: &Path) -> Option<Self> {
        Self::apply(path, 0o000, || std::fs::File::open(path).is_err())
    }

    /// Makes the directory `path` read-only: mode 555.
    pub fn read_only_dir(path: &Path) -> Option<Self> {
        let probe = path.join(".callisto-write-probe");
        Self::apply(path, 0o555, || {
            let written = std::fs::write(&probe, b"probe").is_ok();
            if written {
                std::fs::remove_file(&probe).unwrap();
            }
            !written
        })
    }

    #[cfg(unix)]
    fn apply(path: &Path, mode: u32, denied: impl FnOnce() -> bool) -> Option<Self> {
        use std::os::unix::fs::PermissionsExt;

        let original = std::fs::metadata(path).unwrap().permissions().mode() & 0o7777;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        let guard = Self {
            path: path.to_path_buf(),
            mode: original,
        };
        if denied() {
            return Some(guard);
        }
        eprintln!(
            "skipping: mode {mode:o} does not stop this process at {} (likely root)",
            path.display()
        );
        None
    }

    #[cfg(not(unix))]
    fn apply(path: &Path, _mode: u32, _denied: impl FnOnce() -> bool) -> Option<Self> {
        eprintln!("skipping: permission bits are Unix-only ({})", path.display());
        None
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            // Best effort: a panic in drop while a failed test unwinds would abort the whole test binary.
            drop(std::fs::set_permissions(
                &self.path,
                std::fs::Permissions::from_mode(self.mode),
            ));
        }
        #[cfg(not(unix))]
        {
            let _ = &self.path;
        }
    }
}

#[cfg(all(test, unix))]
mod tests;
