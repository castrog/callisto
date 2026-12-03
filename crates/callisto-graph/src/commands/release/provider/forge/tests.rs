use std::path::Path;

use callisto_model::{CommandError, CommandOutput, CommandRunner};

use super::super::loopback::fixtures;
use super::super::policy::tests::RecordingSleeper;
use super::*;

/// Answers the GraphQL lookup by tag and the release by ID with captured `gh api --include` output.
struct ScriptedGh {
    release: Option<String>,
    graphql: Option<&'static str>,
    rest_calls: std::sync::atomic::AtomicUsize,
}

impl ScriptedGh {
    fn serving(release: Option<String>) -> Self {
        let graphql = release.as_ref().map(|_| fixtures::GITHUB_GRAPHQL_RELEASE_FOUND);
        Self {
            release,
            graphql,
            rest_calls: std::sync::atomic::AtomicUsize::new(0),
        }
    }
}

impl CommandRunner for ScriptedGh {
    fn run(&self, program: &str, args: &[&str], _cwd: &Path) -> Result<CommandOutput, CommandError> {
        assert_eq!(program, "gh");
        assert!(!args.contains(&"--repo"), "`gh api` defines no --repo: {args:?}");
        if args.get(2) == Some(&"graphql") {
            assert!(
                args.contains(&"owner=example") && args.contains(&"name=core-crate"),
                "{args:?}"
            );
            let stdout = self.graphql.unwrap_or(fixtures::GITHUB_GRAPHQL_RELEASE_ABSENT);
            let exit_code = if stdout.contains("\"errors\"") { 1 } else { 0 };
            return Ok(CommandOutput {
                exit_code: Some(exit_code),
                stdout: stdout.to_owned(),
                stderr: String::new(),
            });
        }
        self.rest_calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        assert!(
            args.last().is_some_and(|endpoint| endpoint.contains("/releases/")),
            "{args:?}"
        );
        Ok(match &self.release {
            Some(stdout) => CommandOutput {
                exit_code: Some(0),
                stdout: stdout.clone(),
                stderr: String::new(),
            },
            None => CommandOutput {
                exit_code: Some(1),
                stdout: fixtures::GITHUB_RELEASE_404.to_owned(),
                stderr: "gh: Not Found (HTTP 404)".to_owned(),
            },
        })
    }

    fn run_with_stdin(
        &self,
        program: &str,
        args: &[&str],
        cwd: &std::path::Path,
        _stdin: &[u8],
    ) -> Result<callisto_model::CommandOutput, callisto_model::CommandError> {
        self.run(program, args, cwd)
    }
}

fn release_json(tag: &str, draft: bool, prerelease: bool) -> String {
    fixtures::github_release(tag, draft, prerelease, "main", &[]).to_string()
}

fn served(body: &str) -> ScriptedGh {
    ScriptedGh::serving(Some(fixtures::gh_api_stdout(body)))
}

fn observe_tag(runner: &ScriptedGh, tag: &str, prerelease: bool, policy: Draft) -> ProviderObservationV1 {
    let sleeper = RecordingSleeper::new();
    let root = std::env::temp_dir();
    let context = ProviderContext::new(&root, runner, None).with_sleeper(&sleeper);
    let tag = TagName::new_unchecked(tag.to_owned());
    observed_forge_release(&context, &tag, prerelease, "example/core-crate", policy).unwrap()
}

fn observe(runner: &ScriptedGh, prerelease: bool, policy: Draft) -> ProviderObservationV1 {
    observe_tag(runner, "callisto@0.2.0", prerelease, policy)
}

#[test]
fn a_draft_is_found_by_tag_and_is_not_yet_published() {
    let runner = served(&release_json("callisto@0.2.0", true, false));
    assert!(matches!(
        observe(&runner, false, Draft::Either),
        ProviderObservationV1::Exact {
            evidence: ProviderEvidenceV1::ForgeRelease { draft: true, .. }
        }
    ));
    assert!(
        matches!(
            observe(&runner, false, Draft::PublishedOnly),
            ProviderObservationV1::Absent
        ),
        "a draft must leave the publish operation eligible, never satisfied"
    );
}

#[test]
fn a_published_release_satisfies_both_forge_roles() {
    let runner = served(&release_json("callisto@0.2.0", false, false));
    for policy in [Draft::Either, Draft::PublishedOnly] {
        assert!(matches!(
            observe(&runner, false, policy),
            ProviderObservationV1::Exact {
                evidence: ProviderEvidenceV1::ForgeRelease { draft: false, .. }
            }
        ));
    }
}

#[test]
fn a_release_whose_prerelease_flag_disagrees_with_the_version_is_a_conflict() {
    let runner = served(&release_json("callisto@0.2.0", false, false));
    assert!(matches!(
        observe(&runner, true, Draft::Either),
        ProviderObservationV1::Conflict {
            reason: ProviderConflictReason::ForgeReleasePrereleaseDiffers
        }
    ));
}

#[test]
fn a_tag_with_no_release_is_absent_without_reading_any_release() {
    let runner = ScriptedGh::serving(None);
    assert!(matches!(
        observe(&runner, false, Draft::Either),
        ProviderObservationV1::Absent
    ));
    assert_eq!(runner.rest_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[test]
fn a_graphql_error_leaves_the_release_unknown_rather_than_absent() {
    let runner = ScriptedGh {
        graphql: Some(fixtures::GITHUB_GRAPHQL_REPOSITORY_ERROR),
        ..ScriptedGh::serving(None)
    };
    assert!(matches!(
        observe(&runner, false, Draft::Either),
        ProviderObservationV1::Indeterminate {
            cause: ProviderIndeterminateCause::CommandFailed
        }
    ));
}

#[test]
fn a_release_deleted_between_the_two_reads_is_absent() {
    let runner = ScriptedGh {
        graphql: Some(fixtures::GITHUB_GRAPHQL_RELEASE_FOUND),
        ..ScriptedGh::serving(None)
    };
    assert!(matches!(
        observe(&runner, false, Draft::Either),
        ProviderObservationV1::Absent
    ));
}

fn forge_operation_with(notes: ReleaseNotes) -> ForgeReleaseOperation {
    ForgeReleaseOperation {
        tag: TagName::new_unchecked("core@1.0.0".to_owned()),
        prerelease: false,
        notes,
    }
}

/// A changelog section is passed as `--notes-file`, never with `--generate-notes`.
#[test]
fn changelog_section_is_passed_as_a_notes_file() {
    let operation = forge_operation_with(ReleaseNotes::Section("- fix".to_owned()));
    let args = release_create_args(&operation, "example/core", Some("/tmp/notes.md"));
    assert!(
        args.windows(2).any(|pair| pair == ["--notes-file", "/tmp/notes.md"]),
        "{args:?}"
    );
    assert!(!args.contains(&"--generate-notes"), "{args:?}");
}

/// Without a usable section the release falls back to generated notes and says why.
#[test]
fn generated_notes_fallback_names_the_package_and_reason() {
    let operation = forge_operation_with(ReleaseNotes::Generated {
        reason: NotesFallback::SectionMissing,
    });
    let args = release_create_args(&operation, "example/core", None);
    assert!(args.contains(&"--generate-notes"), "{args:?}");
    assert!(!args.contains(&"--notes-file"), "{args:?}");
    let package = ReleasePackageId::new(callisto_model::Ecosystem::Cargo, "core").unwrap();
    let mut reasons = std::collections::BTreeSet::new();
    for reason in [
        NotesFallback::FileMissing,
        NotesFallback::SectionMissing,
        NotesFallback::SectionEmpty,
        NotesFallback::NotConfigured,
    ] {
        let notice = generated_notes_notice(&package, reason);
        assert!(notice.starts_with("notes: using generated notes ("), "{notice}");
        assert!(notice.ends_with(&format!(") for {package}")), "{notice}");
        reasons.insert(notice);
    }
    assert_eq!(reasons.len(), 4, "each fallback reason must be distinguishable");
}

// Raw captured GitHub responses, headers included (testing/fixtures/providers/github).

const CAPTURED_TAG: &str = "v2.101.0";

#[test]
fn the_captured_published_release_is_exact_and_not_a_draft() {
    let runner = ScriptedGh::serving(Some(fixtures::GITHUB_RELEASE_PUBLISHED.to_owned()));
    for policy in [Draft::Either, Draft::PublishedOnly] {
        assert!(matches!(
            observe_tag(&runner, CAPTURED_TAG, false, policy),
            ProviderObservationV1::Exact {
                evidence: ProviderEvidenceV1::ForgeRelease { draft: false, .. }
            }
        ));
    }
}

#[test]
fn the_captured_release_shape_under_a_draft_flag_is_a_draft() {
    let runner = ScriptedGh::serving(Some(fixtures::GITHUB_RELEASE_DRAFT.to_owned()));
    assert!(matches!(
        observe_tag(&runner, CAPTURED_TAG, false, Draft::Either),
        ProviderObservationV1::Exact {
            evidence: ProviderEvidenceV1::ForgeRelease { draft: true, .. }
        }
    ));
    assert!(matches!(
        observe_tag(&runner, CAPTURED_TAG, false, Draft::PublishedOnly),
        ProviderObservationV1::Absent
    ));
}

#[test]
fn the_captured_release_shape_under_a_prerelease_flag_conflicts_with_a_stable_version() {
    let runner = ScriptedGh::serving(Some(fixtures::GITHUB_RELEASE_PRERELEASE.to_owned()));
    assert!(matches!(
        observe_tag(&runner, CAPTURED_TAG, false, Draft::Either),
        ProviderObservationV1::Conflict {
            reason: ProviderConflictReason::ForgeReleasePrereleaseDiffers
        }
    ));
    assert!(matches!(
        observe_tag(&runner, CAPTURED_TAG, true, Draft::Either),
        ProviderObservationV1::Exact { .. }
    ));
}
