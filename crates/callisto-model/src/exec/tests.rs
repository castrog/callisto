use super::*;

/// A list that fits is one run; a longer one is split in order into runs within the budget, the head counted in
/// each, and an item longer than the budget runs alone.
#[test]
fn command_line_chunks_split_only_what_does_not_fit() {
    let head = ["log", "--"];
    let short = ["a".to_owned(), "b".to_owned()];
    assert_eq!(command_line_chunks(&head, &short, String::as_str), [&short[..]]);
    assert_eq!(
        command_line_chunks(&head, &[] as &[String], String::as_str),
        [&[] as &[String]]
    );

    let mut long: Vec<String> = (0..1000).map(|i| format!("{i:0>500}")).collect();
    long.insert(500, "x".repeat(COMMAND_LINE_BUDGET));
    let chunks = command_line_chunks(&head, &long, String::as_str);
    assert!(chunks.len() > 2, "{}", chunks.len());
    assert_eq!(chunks.concat(), long);
    for chunk in &chunks {
        let bytes: usize = head
            .iter()
            .copied()
            .chain(chunk.iter().map(String::as_str))
            .map(|a| a.len() + 1 + std::mem::size_of::<usize>())
            .sum();
        assert!(bytes <= COMMAND_LINE_BUDGET || chunk.len() == 1, "{bytes}");
    }
}
#[test]
fn parses_git_version() {
    assert!(check_git_version("git version 2.39.5").is_ok());
    assert!(check_git_version("git version 2.20.0").is_ok());
    assert!(check_git_version("git version 1.8.5").is_err());
}

/// Boundary check: REQUIRED_GIT's floor is exactly 2.20 -- one patch
/// below and one minor below must both be rejected, matching the
/// version-requirement string itself rather than a separately
/// hand-maintained numeric comparison that could silently drift from it.
#[test]
fn rejects_versions_just_below_the_required_floor() {
    assert!(check_git_version("git version 2.19.9").is_err());
    assert!(check_git_version("git version 1.99.99").is_err());
}

/// `semver::VersionReq`'s `>=2.20` never matches a pre-release version unless the requirement carries a
/// matching pre-release tag, so a hyphenated git build tag like `-rc1` must be stripped before
/// `semver::Version::parse`. A pre-release build well above the floor is accepted.
#[test]
fn accepts_hyphenated_prerelease_suffix_above_the_floor() {
    assert!(check_git_version("git version 2.39.5-rc1").is_ok());
    assert!(check_git_version("git version 2.19.9-rc1").is_err());
}

/// Git for Windows appends a non-semver `.windows.N` suffix onto the
/// real version (e.g. `2.39.5.windows.1`). Only the leading
/// major.minor.patch triple must be parsed; the suffix must not cause a
/// spurious parse failure.
#[test]
fn ignores_trailing_windows_suffix() {
    assert!(check_git_version("git version 2.39.5.windows.1").is_ok());
    assert!(check_git_version("git version 2.19.9.windows.1").is_err());
}

/// A truncated report (major.minor with no patch) must not be rejected
/// outright -- the missing patch is treated as 0, same as the original
/// hand-rolled comparison's behavior.
#[test]
fn treats_missing_patch_as_zero() {
    assert!(check_git_version("git version 2.20").is_ok());
    assert!(check_git_version("git version 2.19").is_err());
}

/// Garbage input must be rejected as incompatible, not silently
/// defaulted to 0 and evaluated as if it were a real (if very old)
/// version -- there is a real difference between "we don't know what
/// version this is" and "this version is definitely too old", even
/// though both currently produce the same IncompatibleVersion error.
#[test]
fn rejects_unparseable_version_string() {
    assert!(check_git_version("git version unknown").is_err());
    assert!(check_git_version("").is_err());
}

/// A leaking authenticated remote URL in a subprocess's stderr (the
/// realistic GitHub Actions shape: `https://x-access-token:TOKEN@github.com/...`)
/// must not survive `CommandOutput::redacted_stderr` -- this is the
/// single shared implementation every crate-level `redact_*_stderr`
/// call site now delegates to instead of reimplementing.
#[test]
fn redacted_stderr_strips_authenticated_remote_url_userinfo() {
    let output = CommandOutput {
        exit_code: Some(128),
        stdout: String::new(),
        stderr: "fatal: unable to access 'https://x-access-token:ghs_leaked_secret@github.com/org/repo.git/': The requested URL returned error: 403".to_string(),
    };
    let redacted = output.redacted_stderr();
    assert!(!redacted.contains("ghs_leaked_secret"), "got: {redacted}");
    assert!(redacted.contains("[REDACTED]"), "got: {redacted}");
}

fn failed(exit_code: Option<i32>, stdout: &str, stderr: &str) -> CommandOutput {
    CommandOutput {
        exit_code,
        stdout: stdout.to_owned(),
        stderr: stderr.to_owned(),
    }
}

/// Every site that builds `CommandError::Failed` is covered by its message, not by each caller.
#[test]
fn a_failed_command_error_message_hides_credentials_in_both_streams() {
    let error = CommandError::Failed {
        program: "git".to_string(),
        output: failed(
            Some(128),
            "remote https://u:ghs_stdout_secret@github.com/o/r.git",
            "fatal: could not read from https://u:ghs_leaked_secret@github.com/o/r.git, header Bearer abcdefghij0123456789xyz",
        ),
    };
    let message = error.to_string();
    assert!(!message.contains("ghs_leaked_secret"), "got: {message}");
    assert!(!message.contains("ghs_stdout_secret"), "got: {message}");
    assert!(!message.contains("abcdefghij0123456789xyz"), "got: {message}");
    assert!(
        message.starts_with("`git` failed: exited with status 128: fatal:"),
        "got: {message}"
    );
}

#[test]
fn a_failure_summary_names_the_exit_and_what_the_tool_printed_on_either_stream() {
    assert_eq!(failed(Some(1), "", "").failure_summary(), "exited with status 1");
    assert_eq!(failed(None, "", "").failure_summary(), "was killed by a signal");
    assert_eq!(
        failed(Some(1), "ERR_PNPM_X  failed\n", "").failure_summary(),
        "exited with status 1: ERR_PNPM_X  failed"
    );
    assert_eq!(
        failed(Some(2), "ERR_PNPM_X\n", "(node) DeprecationWarning\n").failure_summary(),
        "exited with status 2: (node) DeprecationWarning\nERR_PNPM_X"
    );
}

#[test]
fn a_failure_summary_keeps_the_end_of_each_stream_within_the_line_and_byte_caps() {
    let lines = (1..=50).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
    let summary = failed(Some(1), "", &lines).failure_summary();
    assert!(
        summary.ends_with("line 50") && summary.contains(": line 31\n"),
        "{summary}"
    );
    assert!(!summary.contains("line 30\n"), "{summary}");

    let wide = "é".repeat(5000);
    let summary = failed(None, &wide, "").failure_summary();
    let tail = summary.trim_start_matches("was killed by a signal: ");
    assert!(
        tail.len() <= FAILURE_TAIL_BYTES && tail.chars().all(|c| c == 'é'),
        "{summary}"
    );
}
