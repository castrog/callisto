use std::path::Path;

use callisto_fixtures::git::{init_repo, GitRunner};
use callisto_model::vcs::GitAccess;
use callisto_model::Package;

use super::*;
use crate::resolver::DependencyResolver;

fn git(root: &Path, args: &[&str]) {
    let output = callisto_fixtures::git::git_command()
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}");
}

fn write(root: &Path, rel: &str, text: &str) {
    std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
    std::fs::write(root.join(rel), text).unwrap();
}

fn commit(root: &Path, message: &str) {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", message]);
}

fn pyproject(name: &str) -> String {
    format!("[project]\nname = \"{name}\"\nversion = \"0.1.0\"\n")
}

fn cargo_toml(name: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")
}

/// `a/` holds PyPI `my_pkg` and `c/` holds Cargo `foo_bar` at the first commit; at the second the PyPI manifest
/// has moved to `b/`.
fn repository() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    init_repo(root);
    write(root, "a/pyproject.toml", &pyproject("my_pkg"));
    write(root, "c/Cargo.toml", &cargo_toml("foo_bar"));
    commit(root, "first");
    git(root, &["mv", "a", "b"]);
    commit(root, "move");
    dir
}

#[test]
fn a_manifest_declares_only_the_literal_name() {
    let dir = repository();
    let git = GitAccess::new(dir.path(), &GitRunner);
    let declares = |name, format, file| declares(&git, "HEAD~1", name, format, file).unwrap();
    assert!(declares("my_pkg", ManifestFormat::PyprojectToml, "pyproject.toml"));
    assert!(!declares("my-pkg", ManifestFormat::PyprojectToml, "pyproject.toml"));
    assert!(declares("foo_bar", ManifestFormat::CargoToml, "Cargo.toml"));
    assert!(!declares("foo-bar", ManifestFormat::CargoToml, "Cargo.toml"));
}

#[test]
fn ownership_of_a_bare_name_follows_the_literal_spelling() {
    let dir = repository();
    let locator = crate::locate::IgnoreWalkLocator::new(dir.path());
    let ws = crate::Workspace::load(dir.path().to_path_buf(), &locator, &GitRunner).expect("load");
    let git = GitAccess::new(dir.path(), &GitRunner);
    let packages: Vec<&Package> = ws.graph.packages().collect();
    let python = *packages.iter().find(|p| p.id.name() == "my_pkg").expect("pypi package");
    let cargo = *packages
        .iter()
        .find(|p| p.id.name() == "foo_bar")
        .expect("cargo package");
    let mut rosters = Rosters::default();

    // The package's own manifest path held the name at the second commit.
    assert!(first_manifest_declares_at(&git, "HEAD", python, "my_pkg", &mut rosters).unwrap());
    assert!(!first_manifest_declares_at(&git, "HEAD", python, "my-pkg", &mut rosters).unwrap());
    assert!(first_manifest_declares_at(&git, "HEAD", cargo, "foo_bar", &mut rosters).unwrap());
    assert!(!first_manifest_declares_at(&git, "HEAD", cargo, "foo-bar", &mut rosters).unwrap());

    // At the first commit the PyPI manifest sat elsewhere, so ownership falls back to the declaring roster.
    let both = [python, cargo];
    let owner = sole_owner_at(&git, "HEAD~1", "my_pkg", &both, &ws.identity, &mut rosters).unwrap();
    assert_eq!(owner.map(|p| p.id.clone()), Some(python.id.clone()));
    let owner = sole_owner_at(&git, "HEAD~1", "foo_bar", &both, &ws.identity, &mut rosters).unwrap();
    assert_eq!(owner.map(|p| p.id.clone()), Some(cargo.id.clone()));

    assert!(may_have_held_name_at(&git, "HEAD~1", "my_pkg", python, &ws.identity, &mut rosters).unwrap());
    assert!(!may_have_held_name_at(&git, "HEAD~1", "my_pkg", cargo, &ws.identity, &mut rosters).unwrap());
    assert!(may_have_held_name_at(&git, "HEAD~1", "nobody", python, &ws.identity, &mut rosters).unwrap());
}

/// A default tag `foo-bar@` names the literal spelling: a commit holding a package `foo_bar` beside npm `foo-bar`
/// made that tag for npm, so a package later renamed `foo-bar` does not inherit it, whatever its ecosystem.
#[test]
fn a_name_that_differs_only_by_separator_does_not_own_a_tag_of_the_literal_name() {
    for (manifest, earlier, later) in [
        ("c/Cargo.toml", cargo_toml("foo_bar"), cargo_toml("foo-bar")),
        ("c/pyproject.toml", pyproject("foo_bar"), pyproject("foo-bar")),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        init_repo(root);
        write(root, manifest, &earlier);
        write(root, "n/package.json", r#"{"name":"foo-bar","version":"1.0.0"}"#);
        commit(root, "both");
        git(root, &["rm", "-rq", "n"]);
        write(root, manifest, &later);
        commit(root, "npm removed, package renamed");
        let locator = crate::locate::IgnoreWalkLocator::new(root);
        let ws = crate::Workspace::load(root.to_path_buf(), &locator, &GitRunner).expect("load");
        let git = GitAccess::new(root, &GitRunner);
        let package = ws.graph.packages().next().expect("one package");
        let mut rosters = Rosters::default();

        let held = may_have_held_name_at(&git, "HEAD~1", "foo-bar", package, &ws.identity, &mut rosters).unwrap();
        assert!(!held, "{manifest}: the earlier commit's `foo-bar` was npm");
    }
}
