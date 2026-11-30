use std::io::Write as _;
use std::process::ExitCode;

use clap::CommandFactory;

use crate::cli::{Cli, GlobalArgs, HelpArgs};
use crate::error::CliError;

/// Prints the root help, or one subcommand's help when `args.command` names a
/// path -- clap's own `disable_help_subcommand` only removes its automatic
/// `help` subcommand (kept off so `--help`'s eight-command listing stays
/// exactly that); this hidden subcommand fills the same role explicitly.
pub fn handle(args: HelpArgs, _global: &GlobalArgs) -> Result<ExitCode, CliError> {
    let mut cmd = Cli::command();
    cmd.build();

    let mut target = &mut cmd;
    for name in &args.command {
        target = target
            .find_subcommand_mut(name)
            .ok_or_else(|| CliError::HelpUnknownCommand { name: name.clone() })?;
    }

    write!(crate::color::stdout(), "{}", target.render_help().ansi())?;
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests;
