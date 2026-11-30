//! The tag role: a local annotated tag plus the push that makes it remote.

use std::path::Path;

use callisto_model::vcs::{GitAccess, TagSignPolicy};
use callisto_model::{
    CommandRunner, CommitSha, ExactEvidence, ProviderConflictReason, ProviderEvidenceV1, ProviderIndeterminateCause,
    ProviderObservationV1, TagName,
};

use crate::commands::release::binding::PreparedGitRemote;
use crate::error::{CommandFailure, RemoteConflict};
use crate::GraphError;

use super::policy::{self, programs, timeouts, Attempt};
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
        context.checked_git_remote()?;
        push_tag(context.runner(), context.root(), operation)?;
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

/// Pushes the tag by remote name, so it reaches every destination `git push origin` would, rewritten once by Git.
fn push_tag(runner: &dyn CommandRunner, root: &Path, operation: &TagOperation) -> Result<(), GraphError> {
    // A bare name is ambiguous when a branch shares it.
    let refspec = format!("refs/tags/{0}:refs/tags/{0}", operation.name.as_str());
    let push_args = PreparedGitRemote::push_args(&refspec);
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
        failure: CommandFailure::NonZeroExit { output: pushed },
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
    policy::retry_observation(context.sleeper(), || observed_remote_tag(context, operation))
}

/// What one destination's tag means for `operation`.
fn destination_observation(remote: RemoteTagObservation, operation: &TagOperation) -> ProviderObservationV1 {
    match remote {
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
    }
}

/// Observes `refs/tags/<name>` on every push destination. A conflict anywhere is a conflict; otherwise one unread
/// destination leaves the tag unknown, never absent; the tag is exact only when every destination holds it. A failed
/// read is transient: `ls-remote` is a read, so retrying it cannot have an effect.
fn observed_remote_tag(
    context: &ProviderContext<'_>,
    operation: &TagOperation,
) -> Result<Attempt<ProviderObservationV1>, GraphError> {
    let remote = context.checked_git_remote()?;
    let reference = format!("refs/tags/{}", operation.name);
    // The peeled ref resolves an annotated tag to its commit; a lightweight
    // tag has no peeled line at all.
    let peeled = format!("{reference}^{{}}");
    let args = ["ls-remote", programs::GIT_REMOTE, reference.as_str(), peeled.as_str()];
    let mut observations = Vec::new();
    for read in remote.read_each(context.root(), context.runner(), &[&reference, &peeled])? {
        let observed = match read {
            Some(stdout) => classify_ls_remote(&stdout, &reference, &peeled, &args)?,
            None => RemoteTagObservation::Indeterminate,
        };
        observations.push(destination_observation(observed, operation));
    }
    let conflict = observations
        .iter()
        .find(|observation| matches!(observation, ProviderObservationV1::Conflict { .. }));
    let unknown = observations
        .iter()
        .find(|observation| matches!(observation, ProviderObservationV1::Indeterminate { .. }));
    let absent = observations
        .iter()
        .find(|observation| matches!(observation, ProviderObservationV1::Absent));
    Ok(match (conflict, unknown, absent) {
        (Some(conflict), _, _) => Attempt::Settled(conflict.clone()),
        (None, Some(unknown), _) => Attempt::Transient {
            value: unknown.clone(),
            retry_after: None,
        },
        (None, None, Some(absent)) => Attempt::Settled(absent.clone()),
        (None, None, None) => Attempt::Settled(
            observations
                .into_iter()
                .next()
                .expect("a prepared remote has at least one push destination"),
        ),
    })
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
            failure: CommandFailure::NonZeroExit { output: observed },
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
            failure: CommandFailure::NonZeroExit { output: details },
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
pub(crate) mod native_remote_tests;

#[cfg(test)]
mod tests;
