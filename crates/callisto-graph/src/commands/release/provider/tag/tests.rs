use super::super::loopback::fixtures;
use super::*;

/// Delegates local git plumbing to a real repo at `root`, but scripts `remote`/`ls-remote` for test control.
struct LocalRepoRemoteScript {
    url: &'static str,
    ls_remote_stdout: &'static str,
}

impl CommandRunner for LocalRepoRemoteScript {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        cwd: &Path,
    ) -> Result<callisto_model::CommandOutput, callisto_model::CommandError> {
        assert_eq!(program, "git");
        match args.first() {
            Some(&"remote") => Ok(callisto_model::CommandOutput {
                exit_code: Some(0),
                stdout: self.url.to_owned(),
                stderr: String::new(),
            }),
            Some(&"ls-remote") => Ok(callisto_model::CommandOutput {
                exit_code: Some(0),
                stdout: self.ls_remote_stdout.to_owned(),
                stderr: String::new(),
            }),
            _ => callisto_fixtures::git::GitRunner.run(program, args, cwd),
        }
    }
}

/// `git rev-parse HEAD` against the real repo at `root`, via the same runner `LocalRepoRemoteScript` delegates to.
fn head_sha(root: &Path) -> CommitSha {
    let output = callisto_fixtures::git::GitRunner
        .run("git", &["rev-parse", "HEAD"], root)
        .unwrap();
    CommitSha::parse(output.stdout.trim()).unwrap()
}

fn local_annotated_tag_operation(root: &Path, name: &str, message: &str) -> TagOperation {
    let target = head_sha(root);
    let git = GitAccess::new(root, &callisto_fixtures::git::GitRunner);
    git.create_tag(
        name,
        &target,
        Some(message),
        TagSignPolicy::ForceUnsigned,
        &callisto_model::ApplyPermit::force_for_tests(),
    )
    .unwrap();
    TagOperation {
        name: TagName::new_unchecked(name.to_owned()),
        target,
        annotation: message.to_owned(),
    }
}

/// A local annotated tag naming the prepared commit with different annotation text is the same landed effect,
/// not a conflict: annotation text is never part of tag identity.
#[test]
fn local_tag_with_matching_target_and_different_annotation_text_is_not_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    callisto_fixtures::git::init_repo(dir.path());
    callisto_fixtures::git::run_git(dir.path(), &["commit", "--allow-empty", "-q", "-m", "root"]);
    let mut operation = local_annotated_tag_operation(dir.path(), "callisto@0.8.0", "operation's own message");
    operation.annotation = "a completely different message than the local tag carries".to_owned();

    let remote =
        crate::commands::release::binding::canonical_git_remote("https://github.com/orin-dx/callisto").unwrap();
    let runner = LocalRepoRemoteScript {
        url: "https://github.com/orin-dx/callisto",
        ls_remote_stdout: fixtures::LS_REMOTE_ABSENT,
    };
    let context = ProviderContext::new(dir.path(), &runner, Some(&remote));

    assert_eq!(
        tag_observation(&context, &operation).unwrap(),
        ProviderObservationV1::Absent
    );
}

/// A local annotated tag whose message has a body (several paragraphs, or a signature block) is the same landed
/// effect: the annotation text is not read at all.
#[test]
fn local_tag_with_a_multi_paragraph_message_is_not_malformed() {
    let dir = tempfile::tempdir().unwrap();
    callisto_fixtures::git::init_repo(dir.path());
    callisto_fixtures::git::run_git(dir.path(), &["commit", "--allow-empty", "-q", "-m", "root"]);
    let operation = local_annotated_tag_operation(
        dir.path(),
        "callisto@0.8.0",
        "Release callisto@0.8.0\n\nhand-written notes\n\n-----BEGIN PGP SIGNATURE-----\nAAAA\n-----END PGP SIGNATURE-----",
    );

    let remote =
        crate::commands::release::binding::canonical_git_remote("https://github.com/orin-dx/callisto").unwrap();
    let runner = LocalRepoRemoteScript {
        url: "https://github.com/orin-dx/callisto",
        ls_remote_stdout: fixtures::LS_REMOTE_ABSENT,
    };
    let context = ProviderContext::new(dir.path(), &runner, Some(&remote));

    assert_eq!(
        tag_observation(&context, &operation).unwrap(),
        ProviderObservationV1::Absent
    );
}

/// A local lightweight tag at the right commit still conflicts: only annotation text stopped mattering, not
/// whether the tag is annotated at all.
#[test]
fn local_lightweight_tag_at_the_right_commit_still_conflicts() {
    let dir = tempfile::tempdir().unwrap();
    callisto_fixtures::git::init_repo(dir.path());
    callisto_fixtures::git::run_git(dir.path(), &["commit", "--allow-empty", "-q", "-m", "root"]);
    let target = head_sha(dir.path());
    callisto_fixtures::git::run_git(dir.path(), &["tag", "callisto@0.8.0", target.as_str()]);
    let operation = TagOperation {
        name: TagName::new_unchecked("callisto@0.8.0".to_owned()),
        target,
        annotation: "Release callisto@0.8.0".to_owned(),
    };

    let remote =
        crate::commands::release::binding::canonical_git_remote("https://github.com/orin-dx/callisto").unwrap();
    let runner = LocalRepoRemoteScript {
        url: "https://github.com/orin-dx/callisto",
        ls_remote_stdout: fixtures::LS_REMOTE_ABSENT,
    };
    let context = ProviderContext::new(dir.path(), &runner, Some(&remote));

    assert_eq!(
        tag_observation(&context, &operation).unwrap(),
        ProviderObservationV1::Conflict {
            reason: ProviderConflictReason::LocalTagDiffers,
        }
    );
}

/// `ls-remote` only ever compares the peeled commit, so an annotated remote tag on the right commit is adopted
/// regardless of the prepared operation's own annotation text.
#[test]
fn remote_tag_on_the_right_commit_is_adopted_regardless_of_annotation_text() {
    let dir = tempfile::tempdir().unwrap();
    callisto_fixtures::git::init_repo(dir.path());
    let operation = TagOperation {
        name: TagName::new_unchecked("callisto-changelog@0.3.1".to_owned()),
        target: CommitSha::parse("caf945cc9d5a11a71c57f419d1a73d0627c1756b").unwrap(),
        annotation: "a message that has nothing to do with the remote tag's own message".to_owned(),
    };
    let remote =
        crate::commands::release::binding::canonical_git_remote("https://github.com/orin-dx/callisto").unwrap();
    let runner = LocalRepoRemoteScript {
        url: "https://github.com/orin-dx/callisto",
        ls_remote_stdout: fixtures::LS_REMOTE_ANNOTATED,
    };
    let context = ProviderContext::new(dir.path(), &runner, Some(&remote));

    assert_eq!(
        tag_observation(&context, &operation).unwrap(),
        ProviderObservationV1::Exact {
            evidence: ProviderEvidenceV1::GitTag {
                peeled_commit: CommitSha::parse("caf945cc9d5a11a71c57f419d1a73d0627c1756b").unwrap(),
            },
        }
    );
}

fn classify(captured: &str, tag: &str) -> Result<RemoteTagObservation, GraphError> {
    let reference = format!("refs/tags/{tag}");
    let peeled = format!("{reference}^{{}}");
    classify_ls_remote(captured, &reference, &peeled, &["ls-remote"])
}

#[test]
fn a_captured_annotated_tag_resolves_to_its_peeled_commit() {
    assert_eq!(
        classify(fixtures::LS_REMOTE_ANNOTATED, "callisto-changelog@0.3.1").unwrap(),
        RemoteTagObservation::Annotated {
            target: CommitSha::parse("caf945cc9d5a11a71c57f419d1a73d0627c1756b").unwrap()
        }
    );
}

#[test]
fn a_captured_lightweight_tag_is_unannotated() {
    assert_eq!(
        classify(fixtures::LS_REMOTE_LIGHTWEIGHT, "callisto-vcs@0.2.0").unwrap(),
        RemoteTagObservation::Unannotated
    );
}

#[test]
fn captured_empty_output_is_an_absent_tag_and_garbled_output_is_not() {
    assert_eq!(
        classify(fixtures::LS_REMOTE_ABSENT, "callisto-no-such-tag").unwrap(),
        RemoteTagObservation::Absent
    );
    let garbled = fixtures::LS_REMOTE_ANNOTATED.replace("caf945cc9d5a11a71c57f419d1a73d0627c1756b", "not-a-sha");
    assert!(matches!(
        classify(&garbled, "callisto-changelog@0.3.1"),
        Err(GraphError::ReleaseCommand {
            failure: CommandFailure::MalformedOutput { .. },
            ..
        })
    ));
}

/// Answers `git remote get-url` deterministically, then hands back one scripted `ls-remote` result per call.
struct FlakyLsRemote {
    url: &'static str,
    results: std::sync::Mutex<
        std::collections::VecDeque<Result<callisto_model::CommandOutput, callisto_model::CommandError>>,
    >,
}

impl CommandRunner for FlakyLsRemote {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        _cwd: &Path,
    ) -> Result<callisto_model::CommandOutput, callisto_model::CommandError> {
        assert_eq!(program, "git");
        if args.first() == Some(&"remote") {
            return Ok(callisto_model::CommandOutput {
                exit_code: Some(0),
                stdout: self.url.to_owned(),
                stderr: String::new(),
            });
        }
        assert_eq!(args.first(), Some(&"ls-remote"));
        self.results.lock().unwrap().pop_front().expect("script exhausted")
    }
}

/// A `git ls-remote` that times out once must retry and settle, not abort the whole observation with a hard error.
#[test]
fn observed_remote_tag_retries_past_a_timed_out_ls_remote() {
    let remote =
        crate::commands::release::binding::canonical_git_remote("https://github.com/orin-dx/callisto").unwrap();
    let runner = FlakyLsRemote {
        url: "https://github.com/orin-dx/callisto",
        results: std::sync::Mutex::new(
            vec![
                Err(callisto_model::CommandError::TimedOut {
                    program: "git".to_owned(),
                    seconds: 60,
                }),
                Ok(callisto_model::CommandOutput {
                    exit_code: Some(0),
                    stdout: fixtures::LS_REMOTE_ABSENT.to_owned(),
                    stderr: String::new(),
                }),
            ]
            .into(),
        ),
    };
    let sleeper = policy::tests::RecordingSleeper::new();
    let root = std::env::temp_dir();
    let context = ProviderContext::new(&root, &runner, Some(&remote)).with_sleeper(&sleeper);
    let name = TagName::new_unchecked("callisto-no-such-tag".to_owned());
    let result = policy::retry_observation(context.sleeper(), || observed_remote_tag(&context, &name));
    assert_eq!(result, Ok(RemoteTagObservation::Absent));
    assert_eq!(sleeper.waits(), vec![std::time::Duration::from_secs(2)]);
}

/// Scripts the local `rev-parse` answer; the remote reads as a clean absence and any other git call is a failure.
struct ScriptedRevParse {
    exit_code: Option<i32>,
    stdout: &'static str,
    stderr: &'static str,
}

impl CommandRunner for ScriptedRevParse {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        _cwd: &Path,
    ) -> Result<callisto_model::CommandOutput, callisto_model::CommandError> {
        assert_eq!(program, "git");
        let ok = |stdout: &str| callisto_model::CommandOutput {
            exit_code: Some(0),
            stdout: stdout.to_owned(),
            stderr: String::new(),
        };
        match args.first() {
            Some(&"remote") => Ok(ok("https://github.com/orin-dx/callisto")),
            Some(&"ls-remote") => Ok(ok(fixtures::LS_REMOTE_ABSENT)),
            Some(&"rev-parse") => Ok(callisto_model::CommandOutput {
                exit_code: self.exit_code,
                stdout: self.stdout.to_owned(),
                stderr: self.stderr.to_owned(),
            }),
            other => panic!("unscripted git call {other:?}"),
        }
    }
}

fn tag_operation_at_target() -> TagOperation {
    TagOperation {
        name: TagName::new_unchecked("callisto@0.8.0".to_owned()),
        target: CommitSha::parse(TARGET).unwrap(),
        annotation: "callisto@0.8.0".to_owned(),
    }
}

fn observe_with_rev_parse(script: &ScriptedRevParse) -> Result<ProviderObservationV1, GraphError> {
    let remote =
        crate::commands::release::binding::canonical_git_remote("https://github.com/orin-dx/callisto").unwrap();
    let root = std::env::temp_dir();
    let context = ProviderContext::new(&root, script, Some(&remote));
    tag_observation(&context, &tag_operation_at_target())
}

/// `rev-parse --verify --quiet` exits 1 and prints nothing for a ref that does not exist: the only absence.
#[test]
fn a_local_rev_parse_that_exits_one_with_no_output_is_an_absent_tag() {
    let script = ScriptedRevParse {
        exit_code: Some(1),
        stdout: "",
        stderr: "",
    };
    assert_eq!(observe_with_rev_parse(&script), Ok(ProviderObservationV1::Absent));
}

/// Exit 128 is a fatal git error (not a repository, a corrupt object database, a permission problem), not a
/// missing ref: reading it as absent would authorize the publish and tag effects.
#[test]
fn a_local_rev_parse_fatal_error_is_a_command_failure_not_an_absent_tag() {
    let script = ScriptedRevParse {
        exit_code: Some(128),
        stdout: "",
        stderr: "fatal: not a git repository (or any of the parent directories): .git\n",
    };
    assert!(
        matches!(
            observe_with_rev_parse(&script),
            Err(GraphError::ReleaseCommand {
                failure: CommandFailure::NonZeroExit {
                    exit_code: Some(128),
                    ..
                },
                ..
            })
        ),
        "{:?}",
        observe_with_rev_parse(&script)
    );
}

/// A signal-killed git has no exit code; a missing ref is exit 1 only, and exit 1 with output is not that answer.
#[test]
fn a_local_rev_parse_without_an_exit_code_or_with_output_on_failure_is_not_an_absent_tag() {
    for script in [
        ScriptedRevParse {
            exit_code: None,
            stdout: "",
            stderr: "",
        },
        ScriptedRevParse {
            exit_code: Some(1),
            stdout: "unexpected\n",
            stderr: "",
        },
        ScriptedRevParse {
            exit_code: Some(2),
            stdout: "",
            stderr: "",
        },
    ] {
        assert!(
            matches!(
                observe_with_rev_parse(&script),
                Err(GraphError::ReleaseCommand {
                    failure: CommandFailure::NonZeroExit { .. },
                    ..
                })
            ),
            "exit {:?} stdout {:?} must not be absent",
            script.exit_code,
            script.stdout
        );
    }
}

/// The real git answer to a broken repository, not a scripted one.
#[test]
fn a_repository_git_cannot_read_is_a_command_failure_not_an_absent_tag() {
    let dir = tempfile::tempdir().unwrap();
    callisto_fixtures::git::init_repo(dir.path());
    std::fs::write(dir.path().join(".git").join("HEAD"), "garbage\n").unwrap();
    let operation = tag_operation_at_target();
    let remote =
        crate::commands::release::binding::canonical_git_remote("https://github.com/orin-dx/callisto").unwrap();
    let context = ProviderContext::new(dir.path(), &callisto_fixtures::git::GitRunner, Some(&remote));
    let observed = observed_local_tag(&context, &operation.name);
    assert!(
        matches!(
            observed,
            Err(GraphError::ReleaseCommand {
                failure: CommandFailure::NonZeroExit {
                    exit_code: Some(128),
                    ..
                },
                ..
            })
        ),
        "{observed:?}"
    );
}

/// A real repository with no such tag still reads as absent.
#[test]
fn a_real_repository_without_the_tag_is_absent() {
    let dir = tempfile::tempdir().unwrap();
    callisto_fixtures::git::init_repo(dir.path());
    callisto_fixtures::git::run_git(dir.path(), &["commit", "--allow-empty", "-q", "-m", "root"]);
    let operation = tag_operation_at_target();
    let remote =
        crate::commands::release::binding::canonical_git_remote("https://github.com/orin-dx/callisto").unwrap();
    let context = ProviderContext::new(dir.path(), &callisto_fixtures::git::GitRunner, Some(&remote));
    assert_eq!(
        observed_local_tag(&context, &operation.name).unwrap(),
        LocalTagObservation::Absent
    );
}

struct FailedPush(&'static str);

impl CommandRunner for FailedPush {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        _cwd: &Path,
    ) -> Result<callisto_model::CommandOutput, callisto_model::CommandError> {
        assert_eq!((program, args.first().copied()), ("git", Some("push")));
        Ok(callisto_model::CommandOutput {
            exit_code: Some(1),
            stdout: String::new(),
            stderr: self.0.to_owned(),
        })
    }
}

const TARGET: &str = "caf945cc9d5a11a71c57f419d1a73d0627c1756b";

/// A branch named like the tag makes a bare `git push origin v1` ambiguous.
#[test]
fn a_tag_pushes_when_a_branch_has_the_same_name() {
    let remote = tempfile::tempdir().unwrap();
    callisto_fixtures::git::run_git(remote.path(), &["init", "-q", "--bare"]);
    let dir = tempfile::tempdir().unwrap();
    callisto_fixtures::git::init_repo(dir.path());
    callisto_fixtures::git::run_git(dir.path(), &["commit", "--allow-empty", "-q", "-m", "root"]);
    callisto_fixtures::git::run_git(dir.path(), &["branch", "v1"]);
    callisto_fixtures::git::run_git(dir.path(), &["tag", "-a", "-m", "v1", "--no-sign", "v1"]);
    let head = callisto_fixtures::git::git_command()
        .args(["rev-parse", "HEAD"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let operation = TagOperation {
        name: TagName::new_unchecked("v1".to_owned()),
        target: CommitSha::parse(String::from_utf8(head.stdout).unwrap().trim()).unwrap(),
        annotation: "v1".to_owned(),
    };
    let endpoint = remote.path().to_str().unwrap();
    push_tag(&callisto_fixtures::git::GitRunner, dir.path(), endpoint, &operation).unwrap();

    let refs = callisto_fixtures::git::git_command()
        .args(["for-each-ref", "--format=%(refname)"])
        .current_dir(remote.path())
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&refs.stdout).trim(), "refs/tags/v1");
}

fn push(stderr: &'static str) -> GraphError {
    let operation = TagOperation {
        name: TagName::new_unchecked("callisto@0.8.0".to_owned()),
        target: CommitSha::parse(TARGET).unwrap(),
        annotation: "callisto@0.8.0".to_owned(),
    };
    push_tag(
        &FailedPush(stderr),
        &std::env::temp_dir(),
        "https://github.com/orin-dx/callisto",
        &operation,
    )
    .unwrap_err()
}

#[test]
fn the_github_app_workflow_guard_refusal_is_its_own_diagnostic() {
    let error = push(
        "To https://github.com/orin-dx/callisto\n \
             ! [remote rejected] callisto@0.8.0 -> callisto@0.8.0 (refusing to allow a GitHub App to create \
             or update workflow `.github/workflows/release.yml` without `workflows` permission)\n\
             error: failed to push some refs to 'https://github.com/orin-dx/callisto'\n",
    );
    assert_eq!(
        error,
        GraphError::ReleaseTagPushRefusedWorkflowGuard {
            tag: "callisto@0.8.0".to_owned(),
            target: TARGET.to_owned(),
        }
    );
    assert_eq!(
        miette::Diagnostic::code(&error).map(|code| code.to_string()).as_deref(),
        Some("E180")
    );
    let help = miette::Diagnostic::help(&error).unwrap().to_string();
    assert!(help.contains("callisto@0.8.0") && help.contains(TARGET), "{help}");
}

#[test]
fn any_other_push_failure_stays_a_release_command_failure() {
    assert!(matches!(
        push("fatal: unable to access 'https://github.com/orin-dx/callisto/': Could not resolve host\n"),
        GraphError::ReleaseCommand {
            failure: CommandFailure::NonZeroExit { .. },
            ..
        }
    ));
}
