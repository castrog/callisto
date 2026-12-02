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
