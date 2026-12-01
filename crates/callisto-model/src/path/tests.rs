use super::*;

#[test]
fn normalizes_relative_paths_lexically() {
    let p = workspace_relative("a/b/../c/./d").unwrap();
    assert_eq!(p, PathBuf::from("a/c/d"));
}

#[test]
fn rejects_absolute_path() {
    let err = workspace_relative("/usr/bin").unwrap_err();
    assert!(matches!(err, ModelError::AbsolutePath { .. }));
}

#[test]
fn rejects_path_traversal_outside_workspace() {
    let err = workspace_relative("../secret").unwrap_err();
    assert!(matches!(err, ModelError::PathTraversal { .. }));
}

/// On Windows, `\` is the native path separator, so `path_slash::to_slash`
/// converts it -- a path authored with Windows-style separators still
/// normalizes to POSIX-style output.
#[cfg(target_os = "windows")]
#[test]
fn normalizes_windows_backslashes_to_posix_slashes() {
    let p = workspace_relative("crates\\callisto-cli\\src\\lib.rs").unwrap();
    assert_eq!(p, PathBuf::from("crates/callisto-cli/src/lib.rs"));
}

/// On POSIX, `\` is a legal filename character, not a path separator: `path_slash::to_slash` is a no-op
/// there, so a literal backslash in a filename (e.g. `weird\file.txt`) survives.
#[cfg(not(target_os = "windows"))]
#[test]
fn preserves_literal_backslash_in_posix_filename() {
    let p = workspace_relative("a/weird\\file.txt").unwrap();
    assert_eq!(p, PathBuf::from("a/weird\\file.txt"));
}
