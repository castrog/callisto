use std::path::{Path, PathBuf};

use callisto_graph::locate::{find_workspace_root, IgnoreWalkLocator};
use callisto_graph::resolver::ManifestWalkResolver;
use callisto_graph::Workspace;
use callisto_model::{check_git_version, CommandRunner};

use crate::cli::GlobalArgs;
use crate::error::CliError;
use crate::runner::CliCommandRunner;

/// Rejects an unsupported `git` version before any git-dependent operation runs.
fn ensure_git_supported(runner: &dyn CommandRunner, cwd: &Path) -> Result<(), CliError> {
    let output = runner.run("git", &["--version"], cwd)?;
    check_git_version(&output.stdout)?;
    Ok(())
}

pub fn load_workspace<'a>(
    global: &GlobalArgs,
    runner: &'a CliCommandRunner,
) -> Result<Workspace<'a, CliCommandRunner, ManifestWalkResolver>, CliError> {
    let root = workspace_root(global, runner)?;
    let locator = IgnoreWalkLocator::new(&root);
    Ok(Workspace::load(root, &locator, runner)?)
}

/// The workspace root above `--cwd`, after checking `git` is supported.
pub fn workspace_root(global: &GlobalArgs, runner: &dyn CommandRunner) -> Result<PathBuf, CliError> {
    let start = dunce::canonicalize(&global.cwd).map_err(|source| CliError::Io {
        source,
        path: Some(global.cwd.clone()),
    })?;
    ensure_git_supported(runner, &start)?;
    Ok(find_workspace_root(&start, runner)?)
}

#[cfg(test)]
mod tests;
