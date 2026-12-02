//! Git-backed test doubles and repo-setup helpers shared across crates'
//! test suites.

use std::io::Write;
use std::path::Path;

use callisto_model::{CommandError, CommandOutput, CommandRunner};

/// A `git` child that ignores the machine's global, system and command-line config, so a developer's `insteadOf`,
/// signing or hooks never reach a fixture; repository config and the caller's own environment still apply.
pub fn git_command() -> std::process::Command {
    fixture_command("git")
}

/// `program` as a fixture child, such as the `callisto` binary under test: every `git` it or its descendants start
/// ignores the machine's global, system and command-line config, as [`git_command`] does.
pub fn fixture_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    command.envs(MACHINE_GIT_CONFIG_OFF);
    command
}

/// The environment that makes `git` ignore global, system and command-line config; an empty parameter list and a
/// count of our own replace inherited `-c` and `GIT_CONFIG_KEY_<n>` values, so a runner that can only set variables can
/// use it. `user.useConfigOnly` stops Git guessing an identity from the host name, which macOS allows and CI does not.
pub const MACHINE_GIT_CONFIG_OFF: [(&str, &str); 6] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_CONFIG_PARAMETERS", ""),
    ("GIT_CONFIG_COUNT", "1"),
    ("GIT_CONFIG_KEY_0", "user.useConfigOnly"),
    ("GIT_CONFIG_VALUE_0", "true"),
];

/// A [`CommandRunner`] that runs the real `git`, for tests that read a
/// fixture repository through `callisto_model::vcs::GitAccess`. Every other program
/// succeeds with no output.
pub struct GitRunner;

impl CommandRunner for GitRunner {
    fn run(&self, program: &str, args: &[&str], cwd: &Path) -> Result<CommandOutput, CommandError> {
        self.run_with_env(program, args, cwd, &[])
    }

    fn run_with_env(
        &self,
        program: &str,
        args: &[&str],
        cwd: &Path,
        env: &[(&str, &str)],
    ) -> Result<CommandOutput, CommandError> {
        if program != "git" {
            return Ok(CommandOutput {
                exit_code: Some(0),
                stdout: String::new(),
                stderr: String::new(),
            });
        }
        let output = git_command()
            .args(args)
            .current_dir(cwd)
            .envs(env.iter().copied())
            .output()
            .map_err(|e| CommandError::Io {
                program: program.to_string(),
                message: e.to_string(),
            })?;
        Ok(CommandOutput {
            exit_code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    fn run_with_stdin(
        &self,
        program: &str,
        args: &[&str],
        cwd: &Path,
        stdin: &[u8],
    ) -> Result<CommandOutput, CommandError> {
        if program != "git" {
            return Err(CommandError::Unsupported {
                program: program.to_string(),
                reason: "the fixture runner only pipes input to git".to_string(),
            });
        }
        let mut child = git_command()
            .args(args)
            .current_dir(cwd)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|error| CommandError::Io {
                program: program.to_string(),
                message: error.to_string(),
            })?;
        child
            .stdin
            .take()
            .expect("piped stdin exists")
            .write_all(stdin)
            .map_err(|error| CommandError::Io {
                program: program.to_string(),
                message: error.to_string(),
            })?;
        let output = child.wait_with_output().map_err(|error| CommandError::Io {
            program: program.to_string(),
            message: error.to_string(),
        })?;
        Ok(CommandOutput {
            exit_code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

/// The git subcommand `args` run, past any leading `-c <name>=<value>` pairs.
pub fn subcommand<'a>(args: &[&'a str]) -> Option<&'a str> {
    let mut rest = args;
    while let ["-c", _, tail @ ..] = rest {
        rest = tail;
    }
    rest.first().copied()
}

/// Runs `git` with `args` in `dir`, panicking if `git` is unavailable or the
/// invocation fails. Test-only helper for building fixture repos.
pub fn run_git(dir: &Path, args: &[&str]) {
    let status = git_command()
        .args(args)
        .current_dir(dir)
        .status()
        .expect("git must be installed to run this test");
    assert!(status.success(), "git {args:?} failed in {dir:?}");
}

/// Initializes `root` as a git repo with a fixed test identity
/// (`test@example.com` / `Test`), suitable for building fixture repos across
/// test suites.
///
/// Hermetic against the ambient machine's global git config: pins the
/// initial branch name (a developer machine's `init.defaultBranch` may not
/// be `main`) and disables commit/tag signing locally (a developer machine
/// may have `commit.gpgsign`/`tag.gpgsign` set globally -- under a test
/// runner that gives child processes no controlling TTY, like `cargo
/// nextest`, a real signing attempt can't prompt `pinentry` and hangs for
/// minutes instead of failing fast, or fails outright).
pub fn init_repo(root: &Path) {
    run_git(root, &["init", "-q", "-b", "main"]);
    configure_repo(root);
}

/// Gives an existing repository, such as a clone or a submodule checkout, [`init_repo`]'s identity and settings.
pub fn configure_repo(root: &Path) {
    run_git(root, &["config", "user.email", "test@example.com"]);
    run_git(root, &["config", "user.name", "Test"]);
    run_git(root, &["config", "commit.gpgsign", "false"]);
    run_git(root, &["config", "tag.gpgsign", "false"]);
    run_git(root, &["config", "gc.auto", "0"]);
    run_git(root, &["config", "maintenance.auto", "false"]);
}

/// Relative paths, each about 700 bytes, whose total exceeds every platform's `ARG_MAX`; none of them exists.
pub fn paths_over_arg_max() -> Vec<std::path::PathBuf> {
    let dir = "d".repeat(199);
    (0..5000)
        .map(|i| std::path::PathBuf::from(format!("{dir}/{dir}/{dir}/{i:0>99}")))
        .collect()
}

#[cfg(test)]
mod tests;
