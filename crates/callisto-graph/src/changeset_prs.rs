//! Which pull request added each changeset, read from the merge commits on the current branch.

use std::collections::BTreeMap;
use std::path::Path;

use callisto_model::vcs::{GitAccess, GitStdout, LogEntry, Pathspec, VcsError};

use crate::error::GraphError;

/// Changeset file name to the number of the pull request that added it. One `git log`, however many changesets there
/// are. A changeset whose commit subject names no pull request is left out.
pub fn changeset_pull_requests(
    git: &GitAccess<'_>,
    changesets_dir: &Path,
) -> Result<BTreeMap<String, u64>, GraphError> {
    let dir = Pathspec::literal(changesets_dir);
    // A Changesets v3 pre cycle's archive gains notes in version commits; their pull request is not the author's.
    let archive = Pathspec::excluded(&changesets_dir.join("pre"));
    let format = LogEntry::format("%s");
    // Pinned, so `log.diffMerges`, `log.showRoot` and `diff.renames` cannot hide a merge's or the first commit's files or
    // turn an addition into a rename; Git before 2.31 ignores the `log.diffMerges` key and reads `-m` as it always did.
    let args = [
        "-c",
        "log.diffMerges=first-parent",
        "log",
        "--no-show-signature",
        "--first-parent",
        "--root",
        "-m",
        "--no-renames",
        "--diff-filter=A",
        "-z",
        "--name-only",
        format.as_str(),
        "--",
        dir.as_str(),
        archive.as_str(),
    ];
    let output = git.runner().run("git", &args, git.root()).map_err(VcsError::from)?;
    // A repository with no commit has no history to read; every other failure stays an error.
    if !output.success() && output.stderr.contains("does not have any commits yet") {
        return Ok(BTreeMap::new());
    }
    let log = GitStdout::of(output).map_err(|output| {
        VcsError::Git(format!(
            "`git log` failed in `{}`: {}",
            git.root().display(),
            output.redacted_stderr()
        ))
    })?;
    Ok(changeset_prs(&log.log_entries()?))
}

/// The pull request number in a commit subject: `Merge pull request #12 from ...` or `Title (#12)`.
fn pull_request_of(subject: &str) -> Option<u64> {
    if let Some(rest) = subject.strip_prefix("Merge pull request #") {
        return rest.split_whitespace().next()?.parse().ok();
    }
    let tail = subject.trim_end().strip_suffix(')')?;
    tail.rsplit_once("(#")?.1.parse().ok()
}

fn changeset_prs(log: &[LogEntry<'_>]) -> BTreeMap<String, u64> {
    let mut found = BTreeMap::new();
    for entry in log {
        let Some(pr) = pull_request_of(entry.header) else {
            continue;
        };
        for path in &entry.files {
            // A changeset is known by its id, the file name without `.md`. The log is newest first and a released
            // changeset's name can be reused, so the first addition seen is the file that exists now.
            if let Some(id) = Path::new(path).file_stem().and_then(|stem| stem.to_str()) {
                found.entry(id.to_owned()).or_insert(pr);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests;
