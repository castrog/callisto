use super::*;

#[test]
fn handle_json_format_succeeds_with_a_pending_changeset() {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();

    callisto_fixtures::git::init_repo(root);

    std::fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/pkg-a\"]\nresolver = \"2\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("crates/pkg-a")).unwrap();
    std::fs::write(
        root.join("crates/pkg-a/Cargo.toml"),
        "[package]\nname = \"pkg-a\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();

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
                summary: Some("Fix a bug".to_string()),
            },
            &global,
        )
        .unwrap(),
        std::process::ExitCode::SUCCESS
    );

    let result = handle(
        ComposePrBodyArgs {
            existing_body: None,
            branch: None,
            preview: None,
            publish_plan: false,
        },
        &global,
    );
    assert!(result.is_ok(), "expected Ok, got: {result:?}");
    assert_eq!(result.unwrap(), ExitCode::SUCCESS);
}
