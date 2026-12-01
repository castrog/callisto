use super::*;

#[test]
fn passes_when_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "hello").unwrap();

    let out = assert_no_disk_mutation(dir.path(), || 42);
    assert_eq!(out, 42);
}

#[test]
#[should_panic(expected = "created: new.txt")]
fn detects_a_created_file() {
    let dir = tempfile::tempdir().unwrap();
    assert_no_disk_mutation(dir.path(), || {
        std::fs::write(dir.path().join("new.txt"), "surprise").unwrap();
    });
}

#[test]
#[should_panic(expected = "modified: a.txt")]
fn detects_a_modified_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "before").unwrap();
    assert_no_disk_mutation(dir.path(), || {
        std::fs::write(dir.path().join("a.txt"), "after").unwrap();
    });
}

#[test]
#[should_panic(expected = "deleted: a.txt")]
fn detects_a_deleted_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "gone soon").unwrap();
    assert_no_disk_mutation(dir.path(), || {
        std::fs::remove_file(dir.path().join("a.txt")).unwrap();
    });
}

/// A rewrite of byte-identical content is not a semantic mutation and must
/// not trip the assertion -- this is why the snapshot hashes contents
/// instead of comparing mtimes.
#[test]
fn ignores_a_rewrite_of_identical_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "same").unwrap();
    assert_no_disk_mutation(dir.path(), || {
        std::fs::write(&path, "same").unwrap();
    });
}

#[test]
fn walks_nested_directories() {
    let dir = tempfile::tempdir().unwrap();
    let nested = dir.path().join("a/b/c");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(nested.join("deep.txt"), "x").unwrap();

    let snap = TreeSnapshot::capture(dir.path());
    assert!(snap.entries.contains_key(Path::new("a/b/c/deep.txt")));
}
