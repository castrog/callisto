use super::*;
use crate::cli::MatrixArgs;

/// An empty workspace produces exit code 0.
/// Bare invocation (global.format default = Text) does not error.
#[test]
fn handle_empty_workspace_succeeds() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    callisto_fixtures::git::init_repo(root);
    std::fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = []\nresolver = \"2\"\n").unwrap();
    std::fs::write(root.join("callisto.toml"), "").unwrap();

    let global = crate::cli::GlobalArgs {
        format: crate::cli::OutputFormat::Text,
        cwd: root.to_path_buf(),
        dry_run: false,
    };
    let args = MatrixArgs { package: None };

    let result = handle(args, &global);
    assert!(result.is_ok(), "expected Ok(ExitCode), got {result:?}");
    assert_eq!(result.unwrap(), std::process::ExitCode::SUCCESS);
}
