use super::*;

#[test]
fn builds_a_tagged_repository_with_the_requested_shape() {
    let dir = tempfile::tempdir().unwrap();
    ScaledWorkspace {
        kind: PackageKind::Cargo,
        packages: 12,
        extra_commits: 5,
    }
    .build(dir.path());
    let tags = git_command()
        .args(["tag", "--list"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&tags.stdout).lines().count(), 12);
    let commits = git_command()
        .args(["rev-list", "--count", "HEAD"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&commits.stdout).trim(), "7");
    assert!(dir.path().join("crates/pkg-11/Cargo.toml").is_file());
    assert!(dir.path().join(".changeset/bench-10.md").is_file());
}

#[test]
fn a_pnpm_workspace_names_the_previous_package_by_relative_path() {
    let dir = tempfile::tempdir().unwrap();
    ScaledWorkspace {
        kind: PackageKind::PnpmRelative,
        packages: 6,
        extra_commits: 2,
    }
    .build(dir.path());
    let manifest = std::fs::read_to_string(dir.path().join("packages/pkg-5/package.json")).unwrap();
    assert!(manifest.contains("\"pkg-4\":\"workspace:../pkg-4\""), "{manifest}");
    let changeset = std::fs::read_to_string(dir.path().join(".changeset/bench-0.md")).unwrap();
    assert!(changeset.contains("\"npm/pkg-0\""), "{changeset}");
}
