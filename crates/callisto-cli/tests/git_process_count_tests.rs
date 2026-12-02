//! The commands that read a whole workspace start the same git processes however many packages it has.

use callisto_fixtures::perf::{PackageKind, ScaledWorkspace};

/// Runs `callisto` over a workspace of `packages` and returns how many git processes it started.
fn git_starts(kind: PackageKind, packages: usize, args: &[&str]) -> Vec<String> {
    let repository = tempfile::tempdir().unwrap();
    ScaledWorkspace {
        kind,
        packages,
        extra_commits: packages,
    }
    .build(repository.path());
    let trace_dir = tempfile::tempdir().unwrap();
    let trace = trace_dir.path().join("trace.json");
    let output = callisto_fixtures::git::fixture_command(env!("CARGO_BIN_EXE_callisto"))
        .arg("--cwd")
        .arg(repository.path())
        .args(args)
        .env("GIT_TRACE2_EVENT", &trace)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "callisto {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::read_to_string(&trace)
        .unwrap()
        .lines()
        .filter(|line| line.contains("\"event\":\"start\""))
        .map(str::to_owned)
        .collect()
}

fn git_processes(kind: PackageKind, packages: usize, args: &[&str]) -> usize {
    git_starts(kind, packages, args).len()
}

fn assert_independent_of_package_count(args: &[&str]) {
    let few = git_processes(PackageKind::Cargo, 6, args);
    let many = git_processes(PackageKind::Cargo, 30, args);
    assert_eq!(
        few, many,
        "`callisto {args:?}` started {few} git processes for 6 packages and {many} for 30: a git process per package"
    );
}

#[test]
fn status_starts_no_git_process_per_package() {
    assert_independent_of_package_count(&["status"]);
}

#[test]
fn version_dry_run_starts_no_git_process_per_package() {
    assert_independent_of_package_count(&["--dry-run", "version"]);
}

#[test]
fn release_dry_run_starts_no_git_process_per_package() {
    assert_independent_of_package_count(&["--dry-run", "release"]);
}

/// Tags made on one commit by another package that held the package's name share that commit's history probes.
#[test]
fn foreign_tags_of_one_commit_start_no_git_process_per_tag() {
    for args in [&["status"][..], &["--dry-run", "version"][..]] {
        let few = git_processes(PackageKind::ForeignTags, 6, args);
        let many = git_processes(PackageKind::ForeignTags, 30, args);
        assert_eq!(
            few, many,
            "`callisto {args:?}` started {few} git processes for 6 foreign tags and {many} for 30: a git process per tag"
        );
    }
}

/// Names and commits of every tag come from one process, not a `tag --list` and a `for-each-ref`.
#[test]
fn status_and_version_enumerate_tags_in_one_git_process() {
    for args in [&["status"][..], &["--dry-run", "version"][..]] {
        let starts = git_starts(PackageKind::Cargo, 6, args);
        let listings = starts
            .iter()
            .filter(|line| line.contains("\"--list\"") || line.contains("refname:strip=2"))
            .count();
        assert_eq!(listings, 1, "`callisto {args:?}`: {starts:#?}");
    }
}

/// The tag probe runs `ls-remote` against the HTTPS origin, and no credential helper adds a process when it is refused.
#[test]
fn release_dry_run_probes_origin_once_and_starts_no_credential_helper() {
    let starts = git_starts(PackageKind::Cargo, 6, &["--dry-run", "release"]);
    let count = |needle: &str| starts.iter().filter(|line| line.contains(needle)).count();
    assert_eq!(count("\"ls-remote\""), 1, "{starts:#?}");
    assert_eq!(count("credential"), 0, "{starts:#?}");
}

/// How many git processes `callisto args` started in `repository`.
fn git_processes_in(repository: &std::path::Path, args: &[&str]) -> usize {
    let trace_dir = tempfile::tempdir().unwrap();
    let trace = trace_dir.path().join("trace.json");
    let output = callisto_fixtures::git::fixture_command(env!("CARGO_BIN_EXE_callisto"))
        .arg("--cwd")
        .arg(repository)
        .args(args)
        .env("GIT_TRACE2_EVENT", &trace)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    std::fs::read_to_string(&trace)
        .unwrap()
        .lines()
        .filter(|line| line.contains("\"event\":\"start\""))
        .count()
}

fn write(root: &std::path::Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn commit_all(root: &std::path::Path, message: &str) {
    callisto_fixtures::git::run_git(root, &["add", "-A"]);
    callisto_fixtures::git::run_git(root, &["commit", "-q", "-m", message]);
}

/// A Changesets v2 pre cycle over `pre.json` baselines `keys`, with a changeset for `changed`.
fn enter_pre(root: &std::path::Path, keys: &[String], changed: &str) {
    let initial: Vec<String> = keys.iter().map(|key| format!("\"{key}\":\"1.0.0\"")).collect();
    write(root, "callisto.toml", "# pre\n");
    write(
        root,
        ".changeset/pre.json",
        &format!(
            "{{\"mode\":\"pre\",\"tag\":\"alpha\",\"initialVersions\":{{{}}},\"changesets\":[]}}\n",
            initial.join(",")
        ),
    );
    write(
        root,
        ".changeset/fix.md",
        &format!("---\n\"{changed}\": patch\n---\n\nFix it.\n"),
    );
    commit_all(root, "enter pre");
}

fn crate_manifest(name: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \"2021\"\ndescription = \"c\"\nlicense = \"MIT\"\n")
}

/// `crates` crates in a pre cycle keyed by their bare names.
fn crates_in_v2_pre_mode(crates: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    callisto_fixtures::git::init_repo(root);
    let members: Vec<String> = (0..crates).map(|i| format!("\"c{i}\"")).collect();
    write(
        root,
        "Cargo.toml",
        &format!("[workspace]\nmembers = [{}]\nresolver = \"2\"\n", members.join(", ")),
    );
    for i in 0..crates {
        write(root, &format!("c{i}/Cargo.toml"), &crate_manifest(&format!("c{i}")));
        write(root, &format!("c{i}/src/lib.rs"), "");
    }
    let keys: Vec<String> = (0..crates).map(|i| format!("c{i}")).collect();
    enter_pre(root, &keys, "c0");
    dir
}

/// [`crates_in_v2_pre_mode`] after every crate moved to `crates/`, so the commit that added `pre.json` holds no
/// manifest at any crate's current path.
fn moved_crates_in_v2_pre_mode(crates: usize) -> tempfile::TempDir {
    let dir = crates_in_v2_pre_mode(crates);
    let root = dir.path();
    std::fs::create_dir_all(root.join("crates")).unwrap();
    for i in 0..crates {
        callisto_fixtures::git::run_git(root, &["mv", &format!("c{i}"), &format!("crates/c{i}")]);
    }
    write(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n",
    );
    commit_all(root, "move crates");
    dir
}

/// [`moved_crates_in_v2_pre_mode`] with every crate tagged at the commit that added `pre.json`, before the move.
fn moved_crates_tagged_at_one_commit(crates: usize) -> tempfile::TempDir {
    let dir = moved_crates_in_v2_pre_mode(crates);
    for i in 0..crates {
        callisto_fixtures::git::run_git(dir.path(), &["tag", &format!("c{i}@1.0.0"), "HEAD~1"]);
    }
    dir
}

/// `packages` dual Cargo and npm packages whose names differ, in a pre cycle keyed by the npm names, so no key names a
/// package's first manifest.
fn dual_packages_in_v2_pre_mode_keyed_by_npm(packages: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    callisto_fixtures::git::init_repo(root);
    let members: Vec<String> = (0..packages).map(|i| format!("\"d{i}\"")).collect();
    write(
        root,
        "Cargo.toml",
        &format!("[workspace]\nmembers = [{}]\nresolver = \"2\"\n", members.join(", ")),
    );
    write(
        root,
        "package.json",
        &format!(
            "{{\"name\":\"root\",\"private\":true,\"workspaces\":[{}]}}\n",
            members.join(",")
        ),
    );
    for i in 0..packages {
        write(root, &format!("d{i}/Cargo.toml"), &crate_manifest(&format!("d{i}-rs")));
        write(root, &format!("d{i}/src/lib.rs"), "");
        write(
            root,
            &format!("d{i}/package.json"),
            &format!("{{\"name\":\"d{i}-js\",\"version\":\"1.0.0\"}}\n"),
        );
    }
    let keys: Vec<String> = (0..packages).map(|i| format!("d{i}-js")).collect();
    enter_pre(root, &keys, "d0-js");
    dir
}

/// A prerelease cycle reads history with one read of a commit's manifests and, for names a package's first manifest did
/// not hold there (it moved, or a `pre.json` key is another ecosystem's name), one search: not one per package. Tags
/// made on one commit share that commit's reads.
#[test]
fn prerelease_history_starts_no_git_process_per_package() {
    type Fixture = fn(usize) -> tempfile::TempDir;
    let fixtures: [(&str, Fixture); 4] = [
        ("bare keys", crates_in_v2_pre_mode),
        ("moved manifests", moved_crates_in_v2_pre_mode),
        (
            "moved manifests tagged at one commit",
            moved_crates_tagged_at_one_commit,
        ),
        ("npm keys of dual packages", dual_packages_in_v2_pre_mode_keyed_by_npm),
    ];
    let mut counts = Vec::new();
    for (shape, fixture) in fixtures {
        for args in [
            &["--dry-run", "version"][..],
            &["--dry-run", "release"][..],
            &["status"][..],
        ] {
            let few = git_processes_in(fixture(2).path(), args);
            let many = git_processes_in(fixture(6).path(), args);
            counts.push((shape, args, few, many));
        }
    }
    assert!(
        counts.iter().all(|(_, _, few, many)| few == many),
        "git processes for 2 packages and for 6: {counts:#?}"
    );
}
