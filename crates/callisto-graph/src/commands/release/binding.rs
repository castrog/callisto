//! Canonical, credential-free registry and Git destinations.
//!
//! Every release effect is routed through a binding produced here, so no
//! caller-supplied endpoint or credential can reach a provider.

use std::path::Path;

use callisto_model::{
    CanonicalTranscript, CommandRunner, Ecosystem, GitHubRepository, GitHubRepositoryParseError, PackageId,
    PublishTarget, RegistryBindingDigest, RegistryKey, SemanticInputDigest,
};

use crate::error::{OriginRefusal, ShownRegistry};
use crate::registry_endpoint::{
    canonical_registry_url, split_routes_digest, url_parse_error_reason, RegistryBindingV1,
};
use crate::{DependencyResolver, GraphError, Workspace};

use super::provider::policy::{programs, timeouts};
use super::StaleReason;

/// Credential-free, canonical registry routing. `endpoint` is populated only
/// after parsing rejects userinfo, query, and fragments, so a later executor
/// cannot recover credentials from this capability.
#[derive(Debug)]
pub(crate) struct PreparedRegistryBinding {
    pub(crate) key: RegistryKey,
    pub(crate) endpoint: Option<String>,
    /// Where uploads go when that differs from `endpoint` (a PyPI index that is not also its upload route).
    pub(crate) publish_endpoint: Option<String>,
    pub(crate) identity: RegistryBindingDigest,
    /// How long a version this run published may take to appear; execution policy, so not part of `identity`.
    pub(crate) confirm_timeout: Option<std::time::Duration>,
    /// The longest one publish command may run; execution policy, so not part of `identity`.
    pub(crate) publish_timeout: Option<std::time::Duration>,
}

impl PreparedRegistryBinding {
    /// The endpoint an upload is sent to: the separate upload route if one is bound, else the index.
    pub(crate) fn upload_endpoint(&self) -> Option<&str> {
        self.publish_endpoint.as_deref().or(self.endpoint.as_deref())
    }
}

/// Immutable, credential-free destination for Git effects. Its canonical
/// digest is included in each tag-producing package fingerprint; the URL is
/// retained only in the validated, non-serializable capability.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PreparedGitRemote {
    pub(crate) endpoint: String,
    pub(crate) identity: SemanticInputDigest,
    pub(crate) github_repository: Option<GitHubRepository>,
}

/// The single registry-trust validator: resolves `target`'s own registry key, rejects a
/// non-https or credentialed URL, and rejects an npm `publishConfig.registry` override (package-
/// controlled data) unless it matches a `url` on an npm-kind `[registries]` entry.
pub(crate) fn prepared_registry_binding<R: CommandRunner, D: DependencyResolver>(
    workspace: &Workspace<'_, R, D>,
    target: &PublishTarget,
    package: &PackageId,
) -> Result<PreparedRegistryBinding, GraphError> {
    let key = target.registry_key().ok_or_else(|| GraphError::ReleaseInvariant {
        detail: format!("publish target `{}` has no registry key", target.config_str()),
    })?;
    let registry = workspace
        .config
        .registries
        .get(&key)
        .ok_or_else(|| GraphError::ReleaseInvariant {
            detail: format!("unknown registry `{}`", key.as_str()),
        })?;
    let explicit = target.registry_override();
    // An explicit per-package index names both routes, so the registry entry's upload route does not apply.
    let publish_raw = match explicit {
        Some(_) => None,
        None => registry.publish_url.as_deref(),
    };
    let raw = explicit.or(registry.url.as_deref());
    let index = raw
        .map(|raw| canonical_registry_binding(key.as_str(), raw))
        .transpose()?;
    let publish = publish_raw
        .map(|raw| canonical_registry_binding(key.as_str(), raw))
        .transpose()?;
    if let (Some(_), Some(binding)) = (explicit, &index)
        && matches!(target, PublishTarget::Npm { .. })
        && !is_approved_npm_registry(workspace, binding)
    {
        return Err(GraphError::UntrustedNpmRegistry {
            package: package.clone(),
            registry: ShownRegistry::of(binding),
        });
    }
    let identity = match (&index, &publish) {
        (_, Some(publish)) => split_routes_digest(index.as_ref(), publish),
        (Some(index), None) => index.digest(),
        (None, None) => RegistryBindingDigest::from_normalized_binding(key.as_str().as_bytes()),
    };
    Ok(PreparedRegistryBinding {
        key,
        endpoint: index.as_ref().map(RegistryBindingV1::endpoint),
        publish_endpoint: publish.as_ref().map(RegistryBindingV1::endpoint),
        identity,
        confirm_timeout: registry.confirm_timeout,
        publish_timeout: registry.publish_timeout,
    })
}

fn is_approved_npm_registry<R: CommandRunner, D: DependencyResolver>(
    workspace: &Workspace<'_, R, D>,
    binding: &RegistryBindingV1,
) -> bool {
    workspace.config.registries.values().any(|registry| {
        registry.kind == Ecosystem::Npm
            && registry
                .url
                .as_deref()
                .and_then(|url| canonical_registry_url(url).ok())
                .is_some_and(|approved| approved == *binding)
    })
}

pub(crate) fn canonical_registry_binding(registry: &str, raw: &str) -> Result<RegistryBindingV1, GraphError> {
    canonical_registry_url(raw).map_err(|reason| GraphError::UnsafeRegistryBinding {
        registry: registry.to_string(),
        reason,
    })
}

/// Maps a [`GitHubRepositoryParseError`] to a specific, static reason `origin` is not hosted, shown in
/// [`GraphError::UnsafeGitRemote`], rather than discarding it behind one generic message.
fn github_repository_parse_error_reason(error: &GitHubRepositoryParseError) -> &'static str {
    match error {
        GitHubRepositoryParseError::MissingSeparator { .. } => "GitHub remote path must be in owner/repo form",
        GitHubRepositoryParseError::TooManyParts { .. } => "GitHub remote path has more than one `/`",
        GitHubRepositoryParseError::InvalidOwner { .. } => "GitHub owner name is invalid",
        GitHubRepositoryParseError::InvalidRepo { .. } => "GitHub repository name is invalid",
        GitHubRepositoryParseError::DotComponent { .. } => "GitHub owner or repository is a dot component",
        #[allow(unreachable_patterns)]
        _ => "GitHub owner or repository name is invalid",
    }
}

/// `origin`'s push URL, read and parsed once: every release, preview and `init` decision reads this value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    /// No `origin`, or one without a push URL.
    Missing,
    /// A remote tags and the forge repository can bind to.
    Hosted(PreparedGitRemote),
    /// Anything else, such as a local path: only the fixed reason is kept, never the text, so no diagnostic can echo it.
    NotHosted(&'static str),
}

impl Origin {
    pub(crate) fn read(root: &Path, runner: &dyn CommandRunner) -> Result<Self, GraphError> {
        Ok(Self::parse_push_url(Self::read_push_url(root, runner)?.as_deref()))
    }

    /// `origin`'s push URL, or `None` when there is no such remote.
    pub(crate) fn read_push_url(root: &Path, runner: &dyn CommandRunner) -> Result<Option<String>, GraphError> {
        // A missing `origin` is an answer, not a failure: probe quietly so git's "No such remote" never prints.
        let output = runner.run_quiet(
            programs::GIT,
            &["remote", "get-url", "--push", programs::GIT_REMOTE],
            root,
            timeouts::LOCAL_GIT,
        )?;
        Ok((output.exit_code == Some(0)).then(|| printed_url(&output.stdout).to_owned()))
    }

    pub(crate) fn parse_push_url(raw: Option<&str>) -> Self {
        raw.map_or(Self::Missing, Self::parse)
    }

    fn parse(raw: &str) -> Self {
        match canonical_git_remote(raw) {
            Ok(remote) => Self::Hosted(remote),
            Err(reason) => Self::NotHosted(reason),
        }
    }

    /// A real release: only a hosted remote.
    pub(crate) fn required(self) -> Result<PreparedGitRemote, GraphError> {
        self.optional()?.ok_or(GraphError::UnsafeGitRemote {
            refusal: OriginRefusal::NoPushUrl,
        })
    }

    /// A real run that works without a remote: none, or a hosted one.
    pub(crate) fn optional(self) -> Result<Option<PreparedGitRemote>, GraphError> {
        match self {
            Self::Missing => Ok(None),
            Self::Hosted(remote) => Ok(Some(remote)),
            Self::NotHosted(reason) => Err(GraphError::UnsafeGitRemote {
                refusal: OriginRefusal::NotHosted { reason },
            }),
        }
    }

    /// Why a preview cannot bind tags: `None` for a hosted remote.
    pub(crate) fn refusal(&self) -> Option<OriginRefusal> {
        match self {
            Self::Hosted(_) => None,
            Self::Missing => Some(OriginRefusal::NoPushUrl),
            Self::NotHosted(reason) => Some(OriginRefusal::NotHosted { reason }),
        }
    }

    /// A preview: a remote that is not hosted reads exactly like no remote.
    pub(crate) fn preview(self) -> Option<PreparedGitRemote> {
        match self {
            Self::Hosted(remote) => Some(remote),
            Self::Missing | Self::NotHosted(_) => None,
        }
    }
}

/// Re-reads `origin`'s push URL and refuses unless it is still exactly the
/// remote the intent was validated against.
pub(crate) fn recheck_git_remote(
    root: &Path,
    runner: &dyn CommandRunner,
    expected: &PreparedGitRemote,
) -> Result<(), GraphError> {
    if Origin::read(root, runner)?.required()? != *expected {
        return Err(GraphError::ReleaseIntentStale {
            reason: StaleReason::git_remote_changed(),
        });
    }
    Ok(())
}

/// The strict parser behind [`Origin::Hosted`]: `https://` or `ssh://git@` with an owner and repository, or
/// `git@host:owner/repo`.
/// The URL `git remote get-url` printed, without the newline that ends it.
fn printed_url(stdout: &str) -> &str {
    stdout.strip_suffix('\n').unwrap_or(stdout)
}

pub(crate) fn canonical_git_remote(raw: &str) -> Result<PreparedGitRemote, &'static str> {
    // Git keeps a line break as part of the URL, where `url::Url` would drop it.
    if raw.contains(['\r', '\n']) {
        return Err("URL contains a line break");
    }
    let raw = raw.trim();
    let ssh_url = if raw.starts_with("git@") && !raw.contains("//") {
        let (host, path) = raw
            .strip_prefix("git@")
            .and_then(|value| value.split_once(':'))
            .ok_or("invalid SSH remote syntax")?;
        format!("ssh://git@{host}/{path}")
    } else {
        raw.to_string()
    };
    let parsed = url::Url::parse(&ssh_url).map_err(url_parse_error_reason)?;
    if parsed.cannot_be_a_base() || parsed.host_str().is_none() {
        return Err("URL must have an authority");
    }
    if !matches!(parsed.scheme(), "https" | "ssh") {
        return Err("URL scheme must be HTTPS or SSH");
    }
    if parsed.password().is_some() || parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("credentials, query strings, and fragments are forbidden");
    }
    if parsed.scheme() == "https" && !parsed.username().is_empty() {
        return Err("HTTPS userinfo is forbidden");
    }
    if parsed.scheme() == "ssh" && parsed.username() != "git" {
        return Err("SSH remotes must use the git account");
    }
    let host = parsed.host_str().expect("validated authority").to_ascii_lowercase();
    let mut components = parsed.path_segments().ok_or("remote path is invalid")?;
    let owner = components
        .next()
        .filter(|value| !value.is_empty())
        .ok_or("remote path must name an owner and repository")?;
    let repository = components
        .next()
        .filter(|value| !value.is_empty())
        .ok_or("remote path must name an owner and repository")?;
    if components.next().is_some() || owner == "." || owner == ".." || repository == "." || repository == ".." {
        return Err("remote path must contain exactly an owner and repository");
    }
    let repository = repository.strip_suffix(".git").unwrap_or(repository);
    if repository.is_empty() {
        return Err("repository name is empty");
    }
    let port = parsed.port_or_known_default();
    let port_text = match (parsed.scheme(), port) {
        ("https", Some(443)) | ("ssh", Some(22)) | (_, None) => String::new(),
        (_, Some(port)) => format!(":{port}"),
    };
    let endpoint = match parsed.scheme() {
        "https" => format!("https://{host}{port_text}/{owner}/{repository}.git"),
        "ssh" => format!("ssh://git@{host}{port_text}/{owner}/{repository}.git"),
        _ => unreachable!("scheme checked above"),
    };
    let mut transcript = CanonicalTranscript::semantic_input_v1();
    transcript.push_str("gitRemote.scheme", parsed.scheme());
    transcript.push_str("gitRemote.host", &host);
    transcript.push_str(
        "gitRemote.port",
        &port.map_or_else(String::new, |port| port.to_string()),
    );
    transcript.push_str("gitRemote.owner", owner);
    transcript.push_str("gitRemote.repository", repository);
    let github_repository = if host == "github.com" {
        Some(
            GitHubRepository::parse(&format!("{owner}/{repository}"))
                .map_err(|error| github_repository_parse_error_reason(&error))?,
        )
    } else {
        None
    };
    Ok(PreparedGitRemote {
        endpoint,
        identity: SemanticInputDigest::from_transcript(&transcript),
        github_repository,
    })
}

#[cfg(test)]
mod tests;
