use super::*;

/// A real (non-dry-run) snapshot must actually apply the version plan to
/// disk, not just compute and report it.
#[test]
fn handle_without_dry_run_applies_the_snapshot_for_real() {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();

    callisto_fixtures::git::init_repo(root);

    std::fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/pkg-a\"]\nresolver = \"2\"\n",
    )
    .unwrap();
    let pkg = root.join("crates/pkg-a");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(
        pkg.join("Cargo.toml"),
        "[package]\nname = \"pkg-a\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    // A real target so `cargo update --workspace` (now run in snapshot's transient apply too)
    // can load the manifest.
    std::fs::write(pkg.join("src/lib.rs"), "").unwrap();

    let global = GlobalArgs {
        format: OutputFormat::Json,
        cwd: root.to_path_buf(),
        dry_run: false,
    };

    callisto_fixtures::scaffold_callisto(&global.cwd);
    assert_eq!(
        crate::commands::add::handle(
            crate::cli::AddArgs {
                packages: vec!["cargo/pkg-a:patch".to_string()],
                summary: Some("Seed a changeset".to_string()),
            },
            &global,
        )
        .unwrap(),
        std::process::ExitCode::SUCCESS
    );

    assert!(callisto_fixtures::git::git_command()
        .args(["add", "."])
        .current_dir(root)
        .status()
        .unwrap()
        .success());
    assert!(callisto_fixtures::git::git_command()
        .args(["-c", "commit.gpgSign=false", "commit", "-m", "seed", "--allow-empty"])
        .current_dir(root)
        .status()
        .unwrap()
        .success());
    assert!(callisto_fixtures::git::git_command()
        .args(["rev-parse", "--verify", "HEAD"])
        .current_dir(root)
        .status()
        .unwrap()
        .success());

    let result = handle(
        SnapshotArgs {
            tag: "canary".to_string(),
            strict: false,
        },
        &global,
    );
    assert!(result.is_ok(), "expected Ok, got: {result:?}");
    assert_eq!(result.unwrap(), ExitCode::SUCCESS);

    let cargo_toml = std::fs::read_to_string(pkg.join("Cargo.toml")).unwrap();
    assert!(
        cargo_toml.contains("-canary"),
        "a real snapshot apply must write the snapshot version to disk, got:\n{cargo_toml}"
    );
}
