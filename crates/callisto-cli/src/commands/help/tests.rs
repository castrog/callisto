use super::*;

fn global() -> GlobalArgs {
    GlobalArgs {
        format: crate::cli::OutputFormat::Text,
        cwd: std::path::PathBuf::from("."),
        dry_run: false,
    }
}

#[test]
fn handle_prints_root_help_with_no_command() {
    let result = handle(HelpArgs { command: vec![] }, &global());
    assert!(result.is_ok());
    assert_eq!(result.unwrap(), ExitCode::SUCCESS);
}

#[test]
fn handle_prints_subcommand_help() {
    let result = handle(
        HelpArgs {
            command: vec!["status".to_string()],
        },
        &global(),
    );
    assert!(result.is_ok());
    assert_eq!(result.unwrap(), ExitCode::SUCCESS);
}

#[test]
fn handle_prints_nested_subcommand_help() {
    let result = handle(
        HelpArgs {
            command: vec!["pre".to_string(), "enter".to_string()],
        },
        &global(),
    );
    assert!(result.is_ok());
    assert_eq!(result.unwrap(), ExitCode::SUCCESS);
}

#[test]
fn handle_names_unknown_subcommand() {
    let err = handle(
        HelpArgs {
            command: vec!["bogus".to_string()],
        },
        &global(),
    )
    .unwrap_err();
    match err {
        CliError::HelpUnknownCommand { name } => assert_eq!(name, "bogus"),
        other => panic!("expected CliError::HelpUnknownCommand, got: {other:?}"),
    }
}
