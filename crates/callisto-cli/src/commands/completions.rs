use std::process::ExitCode;

use clap::{Command, CommandFactory};
use clap_complete::generate;

use crate::cli::{Cli, CompletionsArgs, GlobalArgs};
use crate::error::CliError;
use crate::output::write_stdout;

pub fn handle(args: CompletionsArgs, _global: &GlobalArgs) -> Result<ExitCode, CliError> {
    let mut source = Cli::command();
    source.build();
    let mut cmd = visible_only(&source);
    // Generated into a buffer, then written through the one fallible sink --
    // `generate` writing straight to stdout would panic on a closed pipe
    // (e.g. `callisto completions bash | head`) instead of exiting quietly.
    let mut buf = Vec::new();
    generate(args.shell, &mut cmd, "callisto", &mut buf);
    write_stdout(&buf)?;
    Ok(ExitCode::SUCCESS)
}

/// Rebuilds `cmd` without its hidden subcommands, recursively -- `clap_complete`'s
/// generators walk `Command::get_subcommands()` unconditionally and do not
/// consult `is_hide_set()`, so a plumbing subcommand hidden from `--help`
/// would otherwise still be offered in shell completions.
fn visible_only(cmd: &Command) -> Command {
    // Auto-injected --help/--version would duplicate the cloned args and make clap's `build()` panic.
    // `Command::new` forgets `disable_help_subcommand`, and clap would add `help` back to every level.
    let mut out = Command::new(cmd.get_name().to_owned())
        .disable_help_flag(true)
        .disable_version_flag(true)
        .disable_help_subcommand(true)
        .args(cmd.get_arguments().cloned());
    if let Some(about) = cmd.get_about() {
        out = out.about(about.clone());
    }
    if let Some(version) = cmd.get_version() {
        out = out.version(version.to_owned());
    }
    let visible_subcommands: Vec<Command> = cmd
        .get_subcommands()
        .filter(|sub| !sub.is_hide_set())
        .map(visible_only)
        .collect();
    if !visible_subcommands.is_empty() {
        out = out.subcommands(visible_subcommands);
    }
    out
}

#[cfg(test)]
mod tests;
