use std::path::PathBuf;

use clap::ValueEnum;

use super::*;

#[test]
fn handle_succeeds_for_every_supported_shell() {
    let global = GlobalArgs {
        format: crate::cli::OutputFormat::Text,
        cwd: PathBuf::from("."),
        dry_run: false,
    };
    for shell in clap_complete::Shell::value_variants() {
        let result = handle(CompletionsArgs { shell: *shell }, &global);
        assert!(result.is_ok(), "shell={shell:?}");
        assert_eq!(result.unwrap(), ExitCode::SUCCESS);
    }
}

#[test]
fn handle_generates_the_binary_name_into_the_completion_script() {
    let mut cmd = Cli::command();
    let mut buf = Vec::new();
    generate(clap_complete::Shell::Bash, &mut cmd, "callisto", &mut buf);
    let script = String::from_utf8(buf).unwrap();
    assert!(script.contains("callisto"), "got:\n{script}");
}

fn names_a_help_subcommand(cmd: &Command) -> bool {
    cmd.get_subcommands()
        .any(|sub| sub.get_name() == "help" || names_a_help_subcommand(sub))
}

/// `callisto pre help` and `callisto release help` do not parse, so completions must not offer `help` either.
#[test]
fn completions_offer_no_help_subcommand_at_any_depth() {
    let mut source = Cli::command();
    source.build();
    let mut cmd = visible_only(&source);
    cmd.build();
    assert!(!names_a_help_subcommand(&cmd));
}

/// Completions must not offer hidden plumbing subcommands, at any nesting
/// depth -- `clap_complete`'s bash generator walks every subcommand
/// unconditionally, ignoring `#[command(hide = true)]`, so this exercises
/// `visible_only`'s own recursive filter rather than clap's generator.
#[test]
fn completions_omit_hidden_subcommands_at_every_depth() {
    let mut source = Cli::command();
    source.build();
    let mut cmd = visible_only(&source);
    let mut buf = Vec::new();
    generate(clap_complete::Shell::Bash, &mut cmd, "callisto", &mut buf);
    let script = String::from_utf8(buf).unwrap();
    for hidden in ["matrix", "schema", "compose-pr-body", "release-pr", "artifact-manifest"] {
        assert!(
            !script.contains(hidden),
            "completion script must not mention hidden subcommand {hidden:?}:\n{script}"
        );
    }
    for visible in [
        "add",
        "status",
        "version",
        "pre",
        "snapshot",
        "init",
        "release",
        "completions",
    ] {
        assert!(
            script.contains(visible),
            "completion script must still mention visible subcommand {visible:?}:\n{script}"
        );
    }
}
