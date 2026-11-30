//! The two forge roles: one draft GitHub release per prepared tag, and the
//! publication that closes it once every asset has been uploaded.

use callisto_model::{
    ExactEvidence, ProviderConflictReason, ProviderEvidenceV1, ProviderIndeterminateCause, ProviderObservationV1,
    ReleasePackageId, TagName,
};

use crate::error::{CommandFailure, RemoteConflict};
use crate::GraphError;

use super::super::github::{github_release_for_tag, GitHubReleaseLookup};
use super::policy::{observe_until_visible, programs, timeouts};
use super::{
    confirmed_evidence, wrong_role, EffectAuthorization, ForgePublishOperation, ForgeReleaseOperation, NotesFallback,
    PreparedOperation, ProviderContext, ProviderRequest, ReleaseNotes, ReleaseProvider,
};

pub(crate) struct ForgeReleaseProvider;

impl ReleaseProvider for ForgeReleaseProvider {
    fn preflight_conflict(&self) -> RemoteConflict {
        RemoteConflict::ForgeReleaseDiffers
    }

    fn observe(
        &self,
        context: &ProviderContext<'_>,
        request: &ProviderRequest<'_>,
    ) -> Result<ProviderObservationV1, GraphError> {
        let operation = forge_operation(request)?;
        let repository = context.github_repository_slug()?;
        observed_forge_release(
            context,
            &operation.tag,
            operation.prerelease,
            &repository,
            Draft::Either,
        )
    }

    fn publish(
        &self,
        context: &ProviderContext<'_>,
        request: &ProviderRequest<'_>,
        effect: &EffectAuthorization<'_>,
    ) -> Result<ExactEvidence, GraphError> {
        let operation = forge_operation(request)?;
        let repository = context.github_repository_slug()?;
        // Held until `gh` has read the file.
        let notes_dir;
        let notes_file = match &operation.notes {
            ReleaseNotes::Section(section) => {
                notes_dir = tempfile::tempdir().map_err(notes_file_error)?;
                let path = notes_dir.path().join("notes.md");
                callisto_model::atomic::atomic_write(&path, section, effect.permit).map_err(notes_file_error)?;
                Some(path.to_string_lossy().into_owned())
            }
            ReleaseNotes::Generated { reason } => {
                crate::note::advise(
                    &mut std::io::stderr(),
                    format_args!("{}\n", generated_notes_notice(&request.id.package, *reason)),
                );
                None
            }
        };
        let create_args = release_create_args(operation, &repository, notes_file.as_deref());
        run_gh(context, &create_args, timeouts::FORGE_RELEASE_CREATE)?;
        confirmed_evidence(
            observe_until_visible(context.sleeper(), || {
                observed_forge_release(
                    context,
                    &operation.tag,
                    operation.prerelease,
                    &repository,
                    Draft::Either,
                )
            })?,
            request.id,
            RemoteConflict::ForgeReleaseNotObservedAfterCreate,
        )
    }
}

/// `gh release create` for a draft: the changelog section when `notes_file` is set, else generated notes.
fn release_create_args<'a>(
    operation: &'a ForgeReleaseOperation,
    repository: &'a str,
    notes_file: Option<&'a str>,
) -> Vec<&'a str> {
    let mut args = vec![
        "release",
        "create",
        operation.tag.as_str(),
        "--repo",
        repository,
        "--verify-tag",
        "--draft",
    ];
    match notes_file {
        Some(path) => args.extend(["--notes-file", path]),
        None => args.push("--generate-notes"),
    }
    if operation.prerelease {
        args.push("--prerelease");
    }
    args
}

fn generated_notes_notice(package: &ReleasePackageId, reason: NotesFallback) -> String {
    format!("notes: using generated notes ({reason}) for {package}")
}

fn notes_file_error(error: std::io::Error) -> GraphError {
    GraphError::ReleaseInputRead {
        path: "notes.md".into(),
        message: error.to_string(),
    }
}

pub(crate) struct ForgePublishProvider;

impl ReleaseProvider for ForgePublishProvider {
    fn preflight_conflict(&self) -> RemoteConflict {
        RemoteConflict::ForgeReleaseDiffers
    }

    fn observe(
        &self,
        context: &ProviderContext<'_>,
        request: &ProviderRequest<'_>,
    ) -> Result<ProviderObservationV1, GraphError> {
        let operation = publish_operation(request)?;
        let repository = context.github_repository_slug()?;
        observed_forge_release(
            context,
            &operation.tag,
            operation.prerelease,
            &repository,
            Draft::PublishedOnly,
        )
    }

    fn publish(
        &self,
        context: &ProviderContext<'_>,
        request: &ProviderRequest<'_>,
        _effect: &EffectAuthorization<'_>,
    ) -> Result<ExactEvidence, GraphError> {
        let operation = publish_operation(request)?;
        let repository = context.github_repository_slug()?;
        // `gh release edit` looks the draft up the same way.
        confirmed_evidence(
            observe_until_visible(context.sleeper(), || {
                observed_forge_release(
                    context,
                    &operation.tag,
                    operation.prerelease,
                    &repository,
                    Draft::Either,
                )
            })?,
            request.id,
            RemoteConflict::ForgeReleaseNotObservedAfterCreate,
        )?;
        run_gh(
            context,
            &[
                "release",
                "edit",
                operation.tag.as_str(),
                "--repo",
                repository.as_str(),
                "--draft=false",
            ],
            timeouts::FORGE_RELEASE_CREATE,
        )?;
        confirmed_evidence(
            observe_until_visible(context.sleeper(), || {
                observed_forge_release(
                    context,
                    &operation.tag,
                    operation.prerelease,
                    &repository,
                    Draft::PublishedOnly,
                )
            })?,
            request.id,
            RemoteConflict::ForgeReleaseNotObservedAfterPublish,
        )
    }
}

/// Whether a still-draft release satisfies the observing role.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Draft {
    Either,
    PublishedOnly,
}

fn run_gh(context: &ProviderContext<'_>, args: &[&str], timeout: std::time::Duration) -> Result<(), GraphError> {
    let output = context
        .runner()
        .run_with_timeout(programs::GH, args, context.root(), timeout)?;
    if output.success() {
        return Ok(());
    }
    Err(GraphError::ReleaseCommand {
        program: programs::GH.to_owned(),
        args: args.iter().map(ToString::to_string).collect(),
        failure: CommandFailure::NonZeroExit {
            exit_code: output.exit_code,
            stderr: output.stderr,
        },
    })
}

fn forge_operation<'a>(request: &ProviderRequest<'a>) -> Result<&'a ForgeReleaseOperation, GraphError> {
    match request.operation {
        PreparedOperation::ForgeRelease(operation) => Ok(operation),
        _ => Err(wrong_role(request.id, "forge release")),
    }
}

fn publish_operation<'a>(request: &ProviderRequest<'a>) -> Result<&'a ForgePublishOperation, GraphError> {
    match request.operation {
        PreparedOperation::ForgePublish(operation) => Ok(operation),
        _ => Err(wrong_role(request.id, "forge publish")),
    }
}

/// A release created for an existing tag reports the repository's default
/// branch as `target_commitish`, so that field proves nothing about the
/// released commit. The tag operation is a DAG prerequisite of the forge
/// release, so the tag already binds this release's name to its commit.
fn observed_forge_release(
    context: &ProviderContext<'_>,
    tag: &TagName,
    prerelease: bool,
    repository: &str,
    draft_policy: Draft,
) -> Result<ProviderObservationV1, GraphError> {
    let value = match github_release_for_tag(context.root(), context.runner(), context.sleeper(), repository, tag)? {
        GitHubReleaseLookup::Absent => return Ok(ProviderObservationV1::Absent),
        GitHubReleaseLookup::Indeterminate { status } => {
            return Ok(ProviderObservationV1::Indeterminate {
                cause: ProviderIndeterminateCause::ProviderStatus { status },
            })
        }
        GitHubReleaseLookup::CommandFailed => {
            return Ok(ProviderObservationV1::Indeterminate {
                cause: ProviderIndeterminateCause::CommandFailed,
            })
        }
        GitHubReleaseLookup::Found(value) => value,
    };
    if value.get("tag_name").and_then(serde_json::Value::as_str) != Some(tag.as_str()) {
        return Ok(ProviderObservationV1::Conflict {
            reason: ProviderConflictReason::ForgeReleaseDiffers,
        });
    }
    if value
        .get("prerelease")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
        != prerelease
    {
        return Ok(ProviderObservationV1::Conflict {
            reason: ProviderConflictReason::ForgeReleasePrereleaseDiffers,
        });
    }
    let draft = value.get("draft").and_then(serde_json::Value::as_bool).unwrap_or(false);
    if draft && draft_policy == Draft::PublishedOnly {
        return Ok(ProviderObservationV1::Absent);
    }
    Ok(ProviderObservationV1::Exact {
        evidence: ProviderEvidenceV1::ForgeRelease {
            tag_name: tag.clone(),
            draft,
        },
    })
}

/// The existence check every artifact upload makes against the draft it
/// attaches to; the upload role owns no forge-release identity of its own.
pub(crate) fn observed_draft_or_published_release(
    context: &ProviderContext<'_>,
    tag: &TagName,
    prerelease: bool,
    repository: &str,
) -> Result<ProviderObservationV1, GraphError> {
    observed_forge_release(context, tag, prerelease, repository, Draft::Either)
}

#[cfg(test)]
mod tests;
