use serde::{Deserialize, Serialize};

use super::{ArtifactManifestV1, ReleaseIntentV1, ReleaseReceiptV1};

/// `callisto release --format json` report: flattens [`ReleaseReceiptV1`] so its own
/// fields reach stdout unchanged, through the one envelope every command shares.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseReport {
    #[serde(flatten)]
    pub receipt: ReleaseReceiptV1,
}

impl crate::report::Report for ReleaseReport {
    const COMMAND: &'static str = "release";

    fn schema_version(&self) -> u32 {
        u32::from(ReleaseReceiptV1::SCHEMA_VERSION)
    }

    fn diagnostics(&self) -> &[crate::Diagnostic] {
        &[]
    }
}

/// `callisto release`/`callisto release --dry-run --format json` report when no package
/// has an unreleased version.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseNothingReport {
    pub nothing_to_release: bool,
}

impl crate::report::Report for ReleaseNothingReport {
    const COMMAND: &'static str = "release";

    fn schema_version(&self) -> u32 {
        crate::report::SCHEMA_VERSION
    }

    fn diagnostics(&self) -> &[crate::Diagnostic] {
        &[]
    }
}

/// `callisto release --dry-run --format json` report when a release is planned: same
/// intent-plus-diagnostics shape as [`ReleasePlanReport`], under `release`'s own `command`.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseDryRunReport {
    #[serde(flatten)]
    pub intent: ReleaseIntentV1,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<crate::Diagnostic>,
}

impl crate::report::Report for ReleaseDryRunReport {
    const COMMAND: &'static str = "release";

    fn schema_version(&self) -> u32 {
        u32::from(ReleaseIntentV1::SCHEMA_VERSION)
    }

    fn diagnostics(&self) -> &[crate::Diagnostic] {
        &self.diagnostics
    }
}

/// `callisto release execute --format json` report: same payload shape as
/// [`ReleaseReport`], under `release execute`'s own `command` value.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseExecuteReport {
    #[serde(flatten)]
    pub receipt: ReleaseReceiptV1,
}

impl crate::report::Report for ReleaseExecuteReport {
    const COMMAND: &'static str = "release execute";

    fn schema_version(&self) -> u32 {
        u32::from(ReleaseReceiptV1::SCHEMA_VERSION)
    }

    fn diagnostics(&self) -> &[crate::Diagnostic] {
        &[]
    }
}

/// `release plan` JSON report: the intent plus derivation diagnostics, which the intent file never carries.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleasePlanReport {
    #[serde(flatten)]
    pub intent: ReleaseIntentV1,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<crate::Diagnostic>,
}

impl crate::report::Report for ReleasePlanReport {
    const COMMAND: &'static str = "release plan";

    fn schema_version(&self) -> u32 {
        u32::from(ReleaseIntentV1::SCHEMA_VERSION)
    }

    fn diagnostics(&self) -> &[crate::Diagnostic] {
        &self.diagnostics
    }
}

/// `callisto release artifact-manifest --format json` report: flattens [`ArtifactManifestV1`].
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseArtifactManifestReport {
    #[serde(flatten)]
    pub manifest: ArtifactManifestV1,
}

impl crate::report::Report for ReleaseArtifactManifestReport {
    const COMMAND: &'static str = "release artifact-manifest";

    fn schema_version(&self) -> u32 {
        u32::from(ArtifactManifestV1::SCHEMA_VERSION)
    }

    fn diagnostics(&self) -> &[crate::Diagnostic] {
        &[]
    }
}

/// `callisto release pending --format json` report: merged release commits whose release did not finish.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleasePendingReport {
    pub pending: Vec<serde_json::Value>,
}

impl crate::report::Report for ReleasePendingReport {
    const COMMAND: &'static str = "release pending";

    fn schema_version(&self) -> u32 {
        crate::SCHEMA_VERSION
    }

    fn diagnostics(&self) -> &[crate::Diagnostic] {
        &[]
    }
}

/// `callisto release build-python --format json` report: the distributions built.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseBuildPythonReport {
    pub built: Vec<String>,
}

impl crate::report::Report for ReleaseBuildPythonReport {
    const COMMAND: &'static str = "release build-python";

    fn schema_version(&self) -> u32 {
        crate::SCHEMA_VERSION
    }

    fn diagnostics(&self) -> &[crate::Diagnostic] {
        &[]
    }
}

/// `callisto release package-cargo --format json` report: the crates packaged.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleasePackageCargoReport {
    pub built: Vec<String>,
}

impl crate::report::Report for ReleasePackageCargoReport {
    const COMMAND: &'static str = "release package-cargo";

    fn schema_version(&self) -> u32 {
        crate::SCHEMA_VERSION
    }

    fn diagnostics(&self) -> &[crate::Diagnostic] {
        &[]
    }
}

/// `callisto release pack-npm --format json` report: the npm packages packed.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleasePackNpmReport {
    pub built: Vec<String>,
}

impl crate::report::Report for ReleasePackNpmReport {
    const COMMAND: &'static str = "release pack-npm";

    fn schema_version(&self) -> u32 {
        crate::SCHEMA_VERSION
    }

    fn diagnostics(&self) -> &[crate::Diagnostic] {
        &[]
    }
}

#[cfg(test)]
mod tests;
