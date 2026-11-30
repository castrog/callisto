//! The tag role: a local annotated tag plus the push that makes it remote.

use std::path::Path;

use callisto_model::vcs::{GitAccess, TagSignPolicy};
use callisto_model::{
    CommandRunner, CommitSha, ExactEvidence, ProviderConflictReason, ProviderEvidenceV1, ProviderIndeterminateCause,
    ProviderObservationV1, TagName,
};

use crate::error::{CommandFailure, RemoteConflict};
use crate::GraphError;

use super::policy::{self, programs, run_observation, timeouts, Attempt};
use super::{
    confirmed_evidence, wrong_role, EffectAuthorization, PreparedOperation, ProviderContext, ProviderRequest,
    ReleaseProvider, TagOperation,
};

/// What the local repository holds at `refs/tags/<name>`; identity is the target commit plus being annotated.
#[derive(Debug, PartialEq, Eq)]
enum LocalTagObservation {
    Absent,
    Annotated {
        target: CommitSha,
    },
    /// A lightweight tag, or any other object this adapter did not write.
    Unannotated,
}

/// What the prepared remote holds at `refs/tags/<name>`. `ls-remote` cannot
/// read annotation text, so only the tagged commit is comparable.
#[derive(Debug, PartialEq, Eq)]
enum RemoteTagObservation {
    Absent,
    Annotated { target: CommitSha },
    Unannotated,
    Indeterminate,
}

pub(crate) struct TagProvider;

impl ReleaseProvider for TagProvider {
    fn preflight_conflict(&self) -> RemoteConflict {
        RemoteConflict::TagTargetDiffers
    }

    fn observe(
        &self,
        context: &ProviderContext<'_>,
        request: &ProviderRequest<'_>,
    ) -> Result<ProviderObservationV1, GraphError> {
        tag_observation(context, tag_operation(request)?)
    }

    fn publish(
        &self,
        context: &ProviderContext<'_>,
        request: &ProviderRequest<'_>,
        effect: &EffectAuthorization<'_>,
    ) -> Result<ExactEvidence, GraphError> {
        let operation = tag_operation(request)?;
        // The preflight observation already proved the remote absent. It leaves
        // exactly as prepared by a run whose push failed; only the push remains.
        if observed_local_tag(context, &operation.name)? == LocalTagObservation::Absent {
            // `GitAccess::create_tag` supplies the `--` separator and `--no-sign`, which CI's global gpgSign settings require.
            let git = GitAccess::new(context.root(), context.runner());
            git.create_tag(
                operation.name.as_str(),
                &operation.target,
                Some(&operation.annotation),
                TagSignPolicy::ForceUnsigned,
                effect.permit,
            )?;
        }
        let remote_endpoint = context.checked_git_remote()?.endpoint.clone();
        push_tag(context.runner(), context.root(), &remote_endpoint, operation)?;
        confirmed_evidence(
            tag_observation(context, operation)?,
            request.id,
            RemoteConflict::TagNotObservedAfterPush,
        )
    }
}

/// GitHub's refusal when an App token pushes a ref whose tree's workflows
/// differ from every branch tip.
const WORKFLOW_GUARD_REFUSAL: &str = "refusing to allow a GitHub App to create or update workflow";

fn push_tag(
    runner: &dyn CommandRunner,
    root: &Path,
    endpoint: &str,
    operation: &TagOperation,
) -> Result<(), GraphError> {
    // A bare name is ambiguous when a branch shares it.
    let refspec = format!("refs/tags/{0}:refs/tags/{0}", operation.name.as_str());
    let push_args = ["push", endpoint, refspec.as_str()];
    let pushed = runner.run_with_timeout(programs::GIT, &push_args, root, timeouts::GIT_PUSH)?;
    if pushed.exit_code == Some(0) {
        return Ok(());
    }
    if pushed.stderr.contains(WORKFLOW_GUARD_REFUSAL) {
        return Err(GraphError::ReleaseTagPushRefusedWorkflowGuard {
            tag: operation.name.as_str().to_owned(),
            target: operation.target.as_str().to_owned(),
        });
    }
    Err(GraphError::ReleaseCommand {
        program: programs::GIT.to_string(),
        args: push_args.iter().map(ToString::to_string).collect(),
        failure: CommandFailure::NonZeroExit {
            exit_code: pushed.exit_code,
            stderr: pushed.stderr,
        },
    })
}

fn tag_operation<'a>(request: &ProviderRequest<'a>) -> Result<&'a TagOperation, GraphError> {
    match request.operation {
        PreparedOperation::Tag(operation) => Ok(operation),
        _ => Err(wrong_role(request.id, "tag")),
    }
}

/// The remote decides whether the tag operation is satisfied, but a local
/// ref that contradicts the prepared tag is still a conflict: the next push
/// would carry it.
fn tag_observation(
    context: &ProviderContext<'_>,
    operation: &TagOperation,
) -> Result<ProviderObservationV1, GraphError> {
    match observed_local_tag(context, &operation.name)? {
        LocalTagObservation::Absent => {}
        LocalTagObservation::Annotated { target: observed } if observed == operation.target => {}
        _ => {
            return Ok(ProviderObservationV1::Conflict {
                reason: ProviderConflictReason::LocalTagDiffers,
            })
        }
    }
    let remote = policy::retry_observation(context.sleeper(), || observed_remote_tag(context, &operation.name))?;
    Ok(match remote {
        RemoteTagObservation::Absent => ProviderObservationV1::Absent,
        RemoteTagObservation::Annotated { target: observed } if observed == operation.target => {
            ProviderObservationV1::Exact {
                evidence: ProviderEvidenceV1::GitTag {
                    peeled_commit: observed,
                },
            }
        }
        RemoteTagObservation::Annotated { .. } => ProviderObservationV1::Conflict {
            reason: ProviderConflictReason::RemoteTagTargetDiffers,
        },
        RemoteTagObservation::Unannotated => ProviderObservationV1::Conflict {
            reason: ProviderConflictReason::UnannotatedTag,
        },
        RemoteTagObservation::Indeterminate => ProviderObservationV1::Indeterminate {
            cause: ProviderIndeterminateCause::CommandFailed,
        },
    })
}

/// Observes `refs/tags/<name>` on the prepared remote. A git failure leaves
/// the remote unknown; absence must be proved by a successful query. The
/// failure is transient: `ls-remote` is a read, so retrying it cannot have an
/// effect.
fn observed_remote_tag(
    context: &ProviderContext<'_>,
    name: &TagName,
) -> Result<Attempt<RemoteTagObservation>, GraphError> {
    let endpoint = context.checked_git_remote()?.endpoint.clone();
    let reference = format!("refs/tags/{name}");
    // The peeled ref resolves an annotated tag to its commit; a lightweight
    // tag has no peeled line at all.
    let peeled = format!("{reference}^{{}}");
    let args = ["ls-remote", endpoint.as_str(), reference.as_str(), peeled.as_str()];
    let observed = match run_observation(
        context.runner(),
        programs::GIT,
        &args,
        context.root(),
        timeouts::GIT_LS_REMOTE,
        true,
    )? {
        Ok(observed) => observed,
        Err(_unavailable) => {
            return Ok(Attempt::Transient {
                value: RemoteTagObservation::Indeterminate,
                retry_after: None,
            })
        }
    };
    if observed.exit_code != Some(0) {
        return Ok(Attempt::Transient {
            value: RemoteTagObservation::Indeterminate,
            retry_after: None,
        });
    }
    classify_ls_remote(&observed.stdout, &reference, &peeled, &args).map(Attempt::Settled)
}

/// Reads `ls-remote` output for `reference` and its peeled `^{}` form.
fn classify_ls_remote(
    stdout: &str,
    reference: &str,
    peeled: &str,
    args: &[&str],
) -> Result<RemoteTagObservation, GraphError> {
    let mut tag_object = None;
    let mut peeled_commit = None;
    for line in stdout.lines() {
        let Some((sha, found)) = line.split_once('\t') else {
            continue;
        };
        match found.trim() {
            found if found == peeled => peeled_commit = Some(sha),
            found if found == reference => tag_object = Some(sha),
            _ => {}
        }
    }
    let Some(sha) = peeled_commit.or(tag_object) else {
        return Ok(RemoteTagObservation::Absent);
    };
    if peeled_commit.is_none() {
        return Ok(RemoteTagObservation::Unannotated);
    }
    let target = CommitSha::parse(sha.trim()).map_err(|error| GraphError::ReleaseCommand {
        program: programs::GIT.to_string(),
        args: args.iter().map(ToString::to_string).collect(),
        failure: CommandFailure::MalformedOutput {
            detail: error.to_string(),
        },
    })?;
    Ok(RemoteTagObservation::Annotated { target })
}

fn observed_local_tag(context: &ProviderContext<'_>, name: &TagName) -> Result<LocalTagObservation, GraphError> {
    let reference = format!("refs/tags/{name}^{{commit}}");
    let rev_parse_args = ["rev-parse", "--verify", "--quiet", reference.as_str()];
    let observed =
        context
            .runner()
            .run_with_timeout(programs::GIT, &rev_parse_args, context.root(), timeouts::LOCAL_GIT)?;
    // Exit 1 with no output is a missing ref; any other failure, such as 128, proves nothing.
    if observed.exit_code == Some(1) && observed.stdout.trim().is_empty() {
        return Ok(LocalTagObservation::Absent);
    }
    if observed.exit_code != Some(0) {
        return Err(GraphError::ReleaseCommand {
            program: programs::GIT.to_string(),
            args: rev_parse_args.iter().map(ToString::to_string).collect(),
            failure: CommandFailure::NonZeroExit {
                exit_code: observed.exit_code,
                stderr: observed.stderr,
            },
        });
    }
    let target = CommitSha::parse(observed.stdout.trim()).map_err(|error| GraphError::ReleaseCommand {
        program: programs::GIT.to_string(),
        args: rev_parse_args.iter().map(ToString::to_string).collect(),
        failure: CommandFailure::MalformedOutput {
            detail: error.to_string(),
        },
    })?;
    let for_each_ref_target = format!("refs/tags/{name}");
    let for_each_ref_args = ["for-each-ref", "--format=%(objecttype)", for_each_ref_target.as_str()];
    let details =
        context
            .runner()
            .run_with_timeout(programs::GIT, &for_each_ref_args, context.root(), timeouts::LOCAL_GIT)?;
    if details.exit_code != Some(0) {
        return Err(GraphError::ReleaseCommand {
            program: programs::GIT.to_string(),
            args: for_each_ref_args.iter().map(ToString::to_string).collect(),
            failure: CommandFailure::NonZeroExit {
                exit_code: details.exit_code,
                stderr: details.stderr,
            },
        });
    }
    // Only the object type is read: annotation text, however many paragraphs or a signature, is never part of tag
    // identity, and a lightweight tag is a conflicting ref, not malformed git output.
    if details.stdout.trim_end_matches(['\r', '\n']) != "tag" {
        return Ok(LocalTagObservation::Unannotated);
    }
    Ok(LocalTagObservation::Annotated { target })
}

#[cfg(test)]
mod native_remote_tests;

#[cfg(test)]
mod tests;
