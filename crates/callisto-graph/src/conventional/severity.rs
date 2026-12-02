use callisto_model::Severity;

use crate::conventional::{ConventionalCommit, ParsedCommit};

pub fn raw_severity(commit: &ConventionalCommit) -> Severity {
    if commit.breaking {
        return Severity::Major;
    }
    match commit.commit_type.as_str() {
        "feat" => Severity::Minor,
        "fix" | "perf" | "revert" => Severity::Patch,
        _ => Severity::None,
    }
}

pub fn raw_severity_of(commit: &ParsedCommit) -> Severity {
    match commit {
        ParsedCommit::Conventional(c) => raw_severity(c),
        ParsedCommit::NonConventional { .. } => Severity::None,
    }
}

#[cfg(test)]
mod tests;
