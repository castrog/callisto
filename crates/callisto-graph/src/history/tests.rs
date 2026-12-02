use std::path::Path;

use callisto_fixtures::git::{init_repo, GitRunner};
use callisto_model::vcs::GitAccess;
use callisto_model::{CommandError, CommandOutput, CommandRunner, Package};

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
    let locator = crate::locate::IgnoreWalkLocator::new(dir.path());
    let ws = crate::Workspace::load(dir.path().to_path_buf(), &locator, &GitRunner).expect("load");
    let git = GitAccess::new(dir.path(), &GitRunner);
    let mut rosters = Rosters::new(&ws.graph, &ws.identity);
    let mut declaring = |name| rosters.declaring_at(&git, "HEAD~1", name).unwrap();
    assert_eq!(declaring("my_pkg"), BTreeSet::from([Ecosystem::Pypi]));
    assert_eq!(declaring("my-pkg"), BTreeSet::new());
    assert_eq!(declaring("foo_bar"), BTreeSet::from([Ecosystem::Cargo]));
    assert_eq!(declaring("foo-bar"), BTreeSet::new());
}

/// The search covers the workspace's names, and a name no package carries now is still found where it was declared.
#[test]
fn a_name_no_package_carries_now_is_found_in_history() {
    let dir = repository();
    let root = dir.path();
    write(root, "gone/package.json", r#"{"name":"gone","version":"1.0.0"}"#);
    commit(root, "add gone");
    git(root, &["rm", "-rq", "gone"]);
    commit(root, "remove gone");
    let locator = crate::locate::IgnoreWalkLocator::new(root);
    let ws = crate::Workspace::load(root.to_path_buf(), &locator, &GitRunner).expect("load");
    let git = GitAccess::new(root, &GitRunner);
    let mut rosters = Rosters::new(&ws.graph, &ws.identity);
    assert_eq!(
        rosters.declaring_at(&git, "HEAD~1", "gone").unwrap(),
        BTreeSet::from([Ecosystem::Npm])
    );
    assert_eq!(
        rosters.declaring_at(&git, "HEAD~1", "my_pkg").unwrap(),
        BTreeSet::from([Ecosystem::Pypi])
    );
}

/// A manifest counts for a name only when its text spells that name, however many other names the search covers.
#[test]
fn a_manifest_that_does_not_spell_a_name_does_not_declare_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    init_repo(root);
    write(
        root,
        "n/package.json",
        "{\"name\":\"f\\u006fo\",\"version\":\"1.0.0\"}\n",
    );
    commit(root, "escaped npm name");
    git(root, &["rm", "-rq", "n"]);
    write(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"foo\", \"version\"]\nresolver = \"2\"\n",
    );
    write(root, "foo/Cargo.toml", &cargo_toml("foo"));
    write(root, "version/Cargo.toml", &cargo_toml("version"));
    commit(root, "cargo");
    let locator = crate::locate::IgnoreWalkLocator::new(root);
    let ws = crate::Workspace::load(root.to_path_buf(), &locator, &GitRunner).expect("load");
    let git = GitAccess::new(root, &GitRunner);
    let mut rosters = Rosters::new(&ws.graph, &ws.identity);
    assert_eq!(rosters.declaring_at(&git, "HEAD~1", "foo").unwrap(), BTreeSet::new());
}

/// Real `git`, except that every `cat-file --batch` fails; counts the batches.
#[derive(Default)]
struct FailingBatches(std::sync::atomic::AtomicUsize);

impl CommandRunner for FailingBatches {
    fn run(&self, program: &str, args: &[&str], cwd: &Path) -> Result<CommandOutput, CommandError> {
        GitRunner.run(program, args, cwd)
    }

    fn run_with_stdin(
        &self,
        program: &str,
        args: &[&str],
        cwd: &Path,
        stdin: &[u8],
    ) -> Result<CommandOutput, CommandError> {
        if args.first() == Some(&"cat-file") {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            return Ok(CommandOutput {
                exit_code: Some(128),
                stdout: String::new(),
                stderr: String::new(),
            });
        }
        GitRunner.run_with_stdin(program, args, cwd, stdin)
    }
}

/// A revision whose manifests cannot be read in one batch is read a file at a time, not batched again per lookup.
#[test]
fn a_revision_whose_batch_failed_is_not_batched_again() {
    let dir = repository();
    let locator = crate::locate::IgnoreWalkLocator::new(dir.path());
    let ws = crate::Workspace::load(dir.path().to_path_buf(), &locator, &GitRunner).expect("load");
    let runner = FailingBatches::default();
    let git = GitAccess::new(dir.path(), &runner);
    let packages: Vec<&Package> = ws.graph.packages().collect();
    let mut rosters = Rosters::new(&ws.graph, &ws.identity);
    let held: Vec<bool> = packages
        .iter()
        .map(|p| first_manifest_declares_at(&git, "HEAD~1", p, p.id.name(), &mut rosters).unwrap())
        .collect();
    // The PyPI manifest moved since, so only the Cargo one sat at its current path.
    let expected: Vec<bool> = packages.iter().map(|p| p.id.name() == "foo_bar").collect();
    assert_eq!(held, expected);
    assert_eq!(runner.0.load(std::sync::atomic::Ordering::SeqCst), 1);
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
    let mut rosters = Rosters::new(&ws.graph, &ws.identity);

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
        let mut rosters = Rosters::new(&ws.graph, &ws.identity);

        let held = may_have_held_name_at(&git, "HEAD~1", "foo-bar", package, &ws.identity, &mut rosters).unwrap();
        assert!(!held, "{manifest}: the earlier commit's `foo-bar` was npm");
    }
}
