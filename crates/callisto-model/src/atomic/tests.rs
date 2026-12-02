use super::*;
use crate::ApplyPermit;
use tempfile::tempdir;

#[cfg(unix)]
#[test]
fn a_rewritten_file_keeps_its_mode_and_a_new_file_follows_the_umask() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let permit = ApplyPermit::force_for_tests();
    let mode_of = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o7777;

    for mode in [0o755, 0o640, 0o600] {
        let existing = dir.path().join(format!("existing-{mode:o}"));
        std::fs::write(&existing, "old").unwrap();
        std::fs::set_permissions(&existing, std::fs::Permissions::from_mode(mode)).unwrap();
        atomic_write(&existing, "new", &permit).unwrap();
        assert_eq!(std::fs::read_to_string(&existing).unwrap(), "new");
        assert_eq!(mode_of(&existing), mode);
    }

    let created = dir.path().join("nested/created");
    atomic_write(&created, "x", &permit).unwrap();
    let plain = dir.path().join("plain");
    std::fs::write(&plain, "x").unwrap();
    assert_eq!(mode_of(&created), mode_of(&plain));
}

#[test]
fn atomic_write_new_never_replaces_what_is_there() {
    let dir = tempdir().unwrap();
    let permit = ApplyPermit::force_for_tests();
    let target = dir.path().join("changeset.md");
    atomic_write_new(&target, "first", &permit).unwrap();
    let error = atomic_write_new(&target, "second", &permit).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "first");
    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        1,
        "a refused write leaves no temp file behind"
    );
}

/// Many writers choosing the same name at once: exactly one wins, the rest are told, and nobody is overwritten.
#[test]
fn concurrent_exclusive_writes_to_one_name_have_one_winner() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("changeset.md");
    let outcomes: Vec<_> = std::thread::scope(|scope| {
        (0..16)
            .map(|writer| {
                let target = &target;
                scope.spawn(move || {
                    atomic_write_new(target, &format!("writer {writer}"), &ApplyPermit::force_for_tests())
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect()
    });
    assert_eq!(outcomes.iter().filter(|outcome| outcome.is_ok()).count(), 1);
    assert!(outcomes
        .iter()
        .filter_map(|outcome| outcome.as_ref().err())
        .all(|error| error.kind() == io::ErrorKind::AlreadyExists));
    assert!(std::fs::read_to_string(&target).unwrap().starts_with("writer "));
}

/// Concurrent replacing writes leave exactly one complete write, never an interleaved mix.
#[test]
fn concurrent_atomic_write_to_same_path_does_not_corrupt_file() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("shared.txt");
    let permit = ApplyPermit::force_for_tests();
    std::thread::scope(|scope| {
        for i in 0..10 {
            let (target, permit) = (&target, &permit);
            scope.spawn(move || atomic_write(target, &format!("thread-{i}\n"), permit).unwrap());
        }
    });
    let content = std::fs::read_to_string(&target).unwrap();
    assert!((0..10).any(|i| content == format!("thread-{i}\n")), "got {content:?}");
}

#[test]
fn probe_leaves_no_file_or_directory_and_accepts_existing_target() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("new/receipt.json");
    let permit = ApplyPermit::force_for_tests();
    probe_atomic_write(&target, &permit).unwrap();
    assert!(
        !target.parent().unwrap().exists(),
        "the probe must not create directories"
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, "x").unwrap();
    probe_atomic_write(&target, &permit).unwrap();
    assert!(probe_atomic_write(dir.path(), &permit).is_err());
}

#[cfg(unix)]
#[test]
fn a_directory_that_cannot_be_opened_or_synced_is_skipped_but_an_io_failure_is_reported() {
    let dir = tempdir().unwrap();
    assert!(sync_directory(dir.path()).is_ok());
    // A directory that should hold the file and cannot be found is not a skippable limitation.
    assert!(sync_directory(&dir.path().join("gone")).is_err());
    assert!(sync_unsupported(&io::Error::from(io::ErrorKind::Unsupported)));
    assert!(sync_unsupported(&io::Error::from(io::ErrorKind::InvalidInput)));
    #[cfg(target_os = "macos")]
    assert!(sync_unsupported(&io::Error::from_raw_os_error(45)));
    // EIO: the rename may not be durable, so it is reported.
    assert!(!sync_unsupported(&io::Error::from_raw_os_error(5)));
}

/// A directory the process may write to but not read (`-wx`) is skipped, as the file is in place regardless.
#[cfg(unix)]
#[test]
fn a_write_only_directory_is_skipped_not_reported() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let write_only = dir.path().join("wx");
    std::fs::create_dir(&write_only).unwrap();
    std::fs::set_permissions(&write_only, std::fs::Permissions::from_mode(0o300)).unwrap();
    if std::fs::File::open(&write_only).is_ok() {
        std::fs::set_permissions(&write_only, std::fs::Permissions::from_mode(0o755)).unwrap();
        eprintln!("skipping: mode 300 does not stop this process reading a directory (likely root)");
        return;
    }
    let result = sync_directory(&write_only);
    std::fs::set_permissions(&write_only, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn atomic_write_creates_file_with_correct_content() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("output.txt");
    let content = "callisto atomic write test payload\n";

    atomic_write(&target, content, &ApplyPermit::force_for_tests()).unwrap();

    assert!(target.exists());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), content);
}

#[test]
fn atomic_write_over_existing_file_replaces_content() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("Cargo.toml");
    let permit = ApplyPermit::force_for_tests();

    atomic_write(&target, "[package]\nname = \"foo\"\nversion = \"1.0.0\"\n", &permit).unwrap();
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "[package]\nname = \"foo\"\nversion = \"1.0.0\"\n"
    );

    atomic_write(&target, "[package]\nname = \"foo\"\nversion = \"1.0.1\"\n", &permit).unwrap();
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "[package]\nname = \"foo\"\nversion = \"1.0.1\"\n"
    );
}

#[test]
fn atomic_write_creates_missing_parent_directories() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("deep/nested/dir/file.txt");

    atomic_write(&target, "content\n", &ApplyPermit::force_for_tests()).unwrap();

    assert!(target.exists());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "content\n");
}

/// The temp file is created inside the destination directory and consumed
/// by `persist`, so a completed write must leave the directory holding
/// exactly the target file — no `.tmpXXXXXX` siblings.
#[test]
fn atomic_write_leaves_no_temp_files_behind() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("nested/report.json");

    atomic_write(&target, "{}\n", &ApplyPermit::force_for_tests()).unwrap();

    let entries: Vec<_> = std::fs::read_dir(target.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(entries, vec![std::ffi::OsString::from("report.json")]);
}
