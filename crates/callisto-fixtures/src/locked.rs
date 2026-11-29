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
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
    }

    #[test]
    fn each_lock_denies_its_access_and_restores_the_original_mode() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        std::fs::write(&file, "x").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
        let sub = dir.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o750)).unwrap();

        if let Some(locked) = Locked::unreadable(&file) {
            assert!(std::fs::read(&file).is_err());
            drop(locked);
        }
        if let Some(locked) = Locked::read_only_dir(&sub) {
            assert!(std::fs::write(sub.join("new"), "x").is_err());
            assert_eq!(
                std::fs::read_dir(&sub).unwrap().count(),
                0,
                "the probe leaves nothing behind"
            );
            drop(locked);
        }
        assert_eq!(mode(&file), 0o640);
        assert_eq!(mode(&sub), 0o750);
    }
}
