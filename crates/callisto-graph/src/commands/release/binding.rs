//! Canonical, credential-free registry and Git destinations.
//!
//! Every release effect is routed through a binding produced here, so no
//! caller-supplied endpoint or credential can reach a provider.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use callisto_model::{
    CanonicalTranscript, CommandError, CommandRunner, Ecosystem, GitHubRepository, GitHubRepositoryParseError,
    PackageId, PublishTarget, RegistryBindingDigest, RegistryKey, SemanticInputDigest,
};

use crate::error::{OriginRefusal, ShownRegistry};
use crate::registry_endpoint::{
    canonical_registry_url, split_routes_digest, url_parse_error_reason, RegistryBindingV1,
};
use crate::{DependencyResolver, GraphError, Workspace};

use super::provider::policy::{programs, run_observation, timeouts};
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

/// Where `git push origin` sends a release tag: every push URL Git resolves for `origin`, exactly as Git rewrote it.
/// The URLs stay in this non-serializable capability; only their digest enters each tag-producing package fingerprint.
#[derive(Clone, Debug)]
pub(crate) struct PreparedGitRemote {
    destinations: Vec<String>,
    /// `origin`'s URLs and every URL rewrite, as read when the destinations were resolved.
    resolved_from: OriginConfig,
    pub(crate) identity: SemanticInputDigest,
    /// The forge repository the destinations name, kept apart from the transport URLs.
    pub(crate) github_repository: Option<GitHubRepository>,
    routes: Arc<OnceLock<ReadRoutes>>,
}

impl PartialEq for PreparedGitRemote {
    fn eq(&self, other: &Self) -> bool {
        self.destinations == other.destinations && self.resolved_from == other.resolved_from
    }
}

impl Eq for PreparedGitRemote {}

/// The `remote.origin.url`/`pushurl` and `url.*.insteadOf`/`pushInsteadOf` entries, plus any remote named like
/// [`READ_TOKEN`], in Git's order.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OriginConfig(Vec<(String, Option<String>)>);

impl OriginConfig {
    fn urls(&self) -> impl Iterator<Item = &str> {
        let url = format!("remote.{}.url", programs::GIT_REMOTE);
        let pushurl = format!("remote.{}.pushurl", programs::GIT_REMOTE);
        self.0
            .iter()
            .filter(move |(key, _)| *key == url || *key == pushurl)
            .filter_map(|(_, value)| value.as_deref())
    }
}

/// The address a read names; each read's scratch config rewrites it, once, to one push destination.
const READ_TOKEN: &str = "callisto-read:";

/// Per destination, the `include.path=<file>` under which `git ls-remote` of [`READ_TOKEN`] reads exactly that
/// destination.
#[derive(Debug)]
struct ReadRoutes {
    _scratch: tempfile::TempDir,
    includes: Vec<Option<String>>,
}

impl PreparedGitRemote {
    /// The push URLs, in the order `git push origin` contacts them.
    pub(crate) fn destinations(&self) -> &[String] {
        &self.destinations
    }

    /// `git push origin <refspec>` with the remote's own transport settings, but only `refspec`: no mirror, followed
    /// tags or submodule pushes.
    pub(crate) fn push_args(refspec: &str) -> [&str; 7] {
        [
            "-c",
            programs::GIT_REMOTE_NOT_MIRROR,
            "push",
            "--no-follow-tags",
            "--recurse-submodules=no",
            programs::GIT_REMOTE,
            refspec,
        ]
    }

    /// `git ls-remote <references>` against each destination, through an address Git rewrites once to exactly that
    /// destination. `None` is a destination that could not be read.
    pub(crate) fn read_each(
        &self,
        root: &Path,
        runner: &dyn CommandRunner,
        references: &[&str],
    ) -> Result<Vec<Option<String>>, GraphError> {
        let routes = self.routes(root, runner)?;
        let mut read = Vec::with_capacity(routes.includes.len());
        for include in &routes.includes {
            let Some(include) = include else {
                read.push(None);
                continue;
            };
            let mut args = vec!["-c", include.as_str(), "ls-remote", READ_TOKEN];
            args.extend_from_slice(references);
            let observed = run_observation(runner, programs::GIT, &args, root, timeouts::GIT_LS_REMOTE, true)?;
            // A timed-out, unavailable or failed read leaves that destination unknown.
            read.push(
                observed
                    .ok()
                    .filter(|output| output.exit_code == Some(0))
                    .map(|output| output.stdout),
            );
        }
        Ok(read)
    }

    fn routes(&self, root: &Path, runner: &dyn CommandRunner) -> Result<&ReadRoutes, GraphError> {
        if let Some(routes) = self.routes.get() {
            return Ok(routes);
        }
        let built = self.build_routes(root, runner)?;
        Ok(self.routes.get_or_init(|| built))
    }

    /// One Git-written config per destination that rewrites [`READ_TOKEN`] to it, kept only when Git confirms the
    /// token then names that destination. Nothing of `origin`'s own config applies, so no fetch-only setting such as
    /// `uploadpack` can send the read where `git push origin` does not go.
    fn build_routes(&self, root: &Path, runner: &dyn CommandRunner) -> Result<ReadRoutes, GraphError> {
        let scratch = tempfile::Builder::new()
            .prefix("callisto-origin-")
            .tempdir()
            .map_err(|error| CommandError::Io {
                program: programs::GIT.to_owned(),
                message: format!("cannot create a scratch directory for reading origin: {error}"),
            })?;
        let mut includes = Vec::with_capacity(self.destinations.len());
        // A configured remote of that name would lend the read its own settings, so no read is routed at all.
        let shadowed = format!("remote.{READ_TOKEN}.");
        if self.resolved_from.0.iter().any(|(key, _)| key.starts_with(&shadowed)) {
            includes.resize(self.destinations.len(), None);
            return Ok(ReadRoutes {
                _scratch: scratch,
                includes,
            });
        }
        for (index, destination) in self.destinations.iter().enumerate() {
            let file = scratch.path().join(format!("route-{index}"));
            let Some(file_text) = file.to_str() else {
                includes.push(None);
                continue;
            };
            let key = format!("url.{destination}.insteadOf");
            let written = runner.run_quiet(
                programs::GIT,
                &["config", "-f", file_text, &key, READ_TOKEN],
                root,
                timeouts::LOCAL_GIT,
            )?;
            if !written.success() {
                includes.push(None);
                continue;
            }
            let include = format!("include.path={file_text}");
            let routed = runner.run_quiet(
                programs::GIT,
                &["-c", &include, "ls-remote", "--get-url", READ_TOKEN],
                root,
                timeouts::LOCAL_GIT,
            )?;
            let reaches = routed.success() && routed.stdout.strip_suffix('\n') == Some(destination.as_str());
            includes.push(reaches.then_some(include));
        }
        Ok(ReadRoutes {
            _scratch: scratch,
            includes,
        })
    }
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

/// `origin`'s push destinations, read and checked once: every release, preview and `init` decision reads this value.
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
    /// Every URL `git push origin` would push to, as Git rewrites them, each checked as a hosted destination.
    pub(crate) fn read(root: &Path, runner: &dyn CommandRunner) -> Result<Self, GraphError> {
        let Some(resolved_from) = read_origin_config(root, runner)? else {
            return Ok(Self::Missing);
        };
        // Git keeps a line break as part of the URL, and `get-url` would print it as two destinations.
        if resolved_from.urls().any(|url| url.contains(['\r', '\n'])) {
            return Ok(Self::NotHosted("URL contains a line break"));
        }
        // A missing `origin` is an answer, not a failure: probe quietly so git's "No such remote" never prints.
        let output = runner.run_quiet(
            programs::GIT,
            &["remote", "get-url", "--push", "--all", programs::GIT_REMOTE],
            root,
            timeouts::LOCAL_GIT,
        )?;
        if !output.success() {
            return Ok(Self::Missing);
        }
        let printed = output.stdout.strip_suffix('\n').unwrap_or(&output.stdout);
        // A rewrite base can hold a carriage return, which then reaches the rewritten URL.
        if printed.contains('\r') {
            return Ok(Self::NotHosted("URL contains a line break"));
        }
        if printed.is_empty() {
            return Ok(Self::Missing);
        }
        let destinations: Vec<String> = printed.split('\n').map(str::to_owned).collect();
        let mut github_repository: Option<GitHubRepository> = None;
        let mut transcript = CanonicalTranscript::semantic_input_v1();
        for destination in &destinations {
            match checked_destination(destination) {
                Err(reason) => return Ok(Self::NotHosted(reason)),
                Ok(Some(repository)) if github_repository.as_ref().is_some_and(|known| *known != repository) => {
                    return Ok(Self::NotHosted("push URLs name different GitHub repositories"));
                }
                Ok(Some(repository)) => github_repository = Some(repository),
                Ok(None) => {}
            }
            transcript.push_str("gitRemote.destination", destination);
        }
        Ok(Self::Hosted(PreparedGitRemote {
            destinations,
            resolved_from,
            identity: SemanticInputDigest::from_transcript(&transcript),
            github_repository,
            routes: Arc::default(),
        }))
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

/// `origin`'s URLs and every URL rewrite, or `None` when `origin` has neither a `url` nor a `pushurl` (Git would then
/// use the name `origin` as a path).
fn read_origin_config(root: &Path, runner: &dyn CommandRunner) -> Result<Option<OriginConfig>, GraphError> {
    let pattern = format!(
        r"^remote\.{}\.(url|pushurl)$|^url\..*\.(insteadof|pushinsteadof)$|^remote\.{READ_TOKEN}\.",
        programs::GIT_REMOTE
    );
    let output = runner.run_quiet(
        programs::GIT,
        &["config", "-z", "--get-regexp", &pattern],
        root,
        timeouts::LOCAL_GIT,
    )?;
    if !output.success() {
        return Ok(None);
    }
    let entries: Vec<(String, Option<String>)> = output
        .stdout
        .split('\0')
        .filter(|entry| !entry.is_empty())
        .map(|entry| match entry.split_once('\n') {
            Some((key, value)) => (key.to_owned(), Some(value.to_owned())),
            None => (entry.to_owned(), None),
        })
        .collect();
    let config = OriginConfig(entries);
    let has_url = config.urls().next().is_some();
    Ok(has_url.then_some(config))
}

/// Refuses unless `origin`'s URLs and rewrites are still exactly those the intent was resolved from.
pub(crate) fn recheck_git_remote(
    root: &Path,
    runner: &dyn CommandRunner,
    expected: &PreparedGitRemote,
) -> Result<(), GraphError> {
    let Some(current) = read_origin_config(root, runner)? else {
        return Err(GraphError::UnsafeGitRemote {
            refusal: OriginRefusal::NoPushUrl,
        });
    };
    if current != expected.resolved_from {
        return Err(GraphError::ReleaseIntentStale {
            reason: StaleReason::git_remote_changed(),
        });
    }
    Ok(())
}

/// The strict check behind [`Origin::Hosted`]: a credential-free `https://` or `ssh://git@` URL with an owner and
/// repository, or `git@host:owner/repo`. Returns the GitHub repository it names, if any; the URL itself is never
/// rewritten, since it is the destination.
fn checked_destination(raw: &str) -> Result<Option<GitHubRepository>, &'static str> {
    // URL parsing drops tabs and trims spaces that Git keeps, so the parsed repository would not be the destination.
    if raw.contains(|character: char| character.is_control() || character.is_whitespace()) {
        return Err("URL contains whitespace or a control character");
    }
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
    // Git reads `https:host/path` as SSH shorthand for the host `https`, so only the literal forms name the parsed URL.
    if !matches!(parsed.scheme(), "https" | "ssh")
        || !(raw.starts_with("git@") || raw.starts_with(&format!("{}://", parsed.scheme())))
    {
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
    if repository.strip_suffix(".git").unwrap_or(repository).is_empty() {
        return Err("repository name is empty");
    }
    if !parsed
        .host_str()
        .expect("validated authority")
        .eq_ignore_ascii_case("github.com")
    {
        return Ok(None);
    }
    GitHubRepository::parse(&format!("{owner}/{repository}"))
        .map(Some)
        .map_err(|error| github_repository_parse_error_reason(&error))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_binding_rejects_credentials_and_ambiguous_routing() {
        for value in [
            "https://token@registry.example.test/index",
            "https://registry.example.test/index?token=secret",
            "https://registry.example.test/index#fragment",
        ] {
            assert!(
                canonical_registry_binding("test", value).is_err(),
                "{value} must be rejected"
            );
        }
    }

    #[test]
    fn registry_binding_normalizes_host_and_default_port_without_retaining_url() {
        let explicit = canonical_registry_binding("test", "HTTPS://Registry.Example.Test:443/a/../index").unwrap();
        let implicit = canonical_registry_binding("test", "https://registry.example.test/index").unwrap();
        assert_eq!(explicit, implicit);
        assert_eq!(explicit.host, "registry.example.test");
        assert_eq!(explicit.effective_port, Some(443));
        assert_eq!(explicit.path, "/index");
    }

    /// Answers `git remote get-url` with a failure (no `origin`) and records
    /// whether the probe went through the live-echoing `run_with_timeout` path
    /// or the quiet one -- `Origin::read` must never let git's own
    /// "No such remote" reach the terminal for this expected, common case.
    struct NoRemote {
        used_live_echo: std::sync::atomic::AtomicBool,
    }

    impl NoRemote {
        fn new() -> Self {
            Self {
                used_live_echo: std::sync::atomic::AtomicBool::new(false),
            }
        }

        fn failing_output() -> callisto_model::CommandOutput {
            callisto_model::CommandOutput {
                exit_code: Some(2),
                stdout: String::new(),
                stderr: "error: No such remote 'origin'".to_string(),
            }
        }
    }

    impl callisto_model::CommandRunner for NoRemote {
        fn run(
            &self,
            _program: &str,
            _args: &[&str],
            _cwd: &Path,
        ) -> Result<callisto_model::CommandOutput, callisto_model::CommandError> {
            Ok(Self::failing_output())
        }

        fn run_with_timeout(
            &self,
            _program: &str,
            _args: &[&str],
            _cwd: &Path,
            _timeout: std::time::Duration,
        ) -> Result<callisto_model::CommandOutput, callisto_model::CommandError> {
            self.used_live_echo.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(Self::failing_output())
        }

        fn run_quiet(
            &self,
            _program: &str,
            _args: &[&str],
            _cwd: &Path,
            _timeout: std::time::Duration,
        ) -> Result<callisto_model::CommandOutput, callisto_model::CommandError> {
            Ok(Self::failing_output())
        }
    }

    #[test]
    fn origin_probes_quietly_when_origin_is_missing() {
        let runner = NoRemote::new();
        let origin = Origin::read(Path::new("."), &runner).unwrap();
        assert_eq!(origin, Origin::Missing);
        assert!(matches!(origin.required(), Err(GraphError::UnsafeGitRemote { .. })));
        assert!(
            !runner.used_live_echo.load(std::sync::atomic::Ordering::SeqCst),
            "Origin::read must probe via run_quiet, not the live-echoing run_with_timeout"
        );
    }

    fn repository_with_origin(url: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        callisto_fixtures::git::init_repo(dir.path());
        callisto_fixtures::git::run_git(dir.path(), &["remote", "add", "origin", url]);
        dir
    }

    /// `origin` as read from a real repository whose only URL is `url`.
    fn origin_of(url: &str) -> Origin {
        Origin::read(repository_with_origin(url).path(), &callisto_fixtures::git::GitRunner).unwrap()
    }

    fn prepared_git_remote(root: &Path, runner: &dyn CommandRunner) -> Result<PreparedGitRemote, GraphError> {
        Origin::read(root, runner)?.required()
    }

    #[test]
    fn a_refused_origin_never_echoes_the_remote() {
        for raw in [
            "https://user:pw@github.com/o/r.git?token=t#f",
            "ssh://deploy@example.test/o/r.git",
            "http://github.com/o/r.git",
            "remotes/origin.git",
            "https://user:secret@host:99999/x.git",
        ] {
            let error = origin_of(raw).optional().unwrap_err();
            assert!(
                error.to_string().contains("`origin` is not a hosted remote: "),
                "{error}"
            );
            assert!(error.to_string().contains("(use an https://"), "{error}");
            for text in [error.to_string(), format!("{error:?}")] {
                for leak in ["secret", "pw", "deploy", "example.test", "github.com", "remotes/origin"] {
                    assert!(!text.contains(leak), "{text}");
                }
            }
        }
    }

    #[test]
    fn an_untrusted_registry_shows_only_its_scheme_and_host() {
        let shown = |raw: &str| {
            ShownRegistry::of(&canonical_registry_binding("test", raw).expect("an accepted registry URL")).to_string()
        };
        assert_eq!(shown("https://Registry.Example.com"), "`https://registry.example.com`");
        assert_eq!(
            shown("https://registry.example.com/private/team-path"),
            "`https://registry.example.com`"
        );
        // A spelling the binding check accepts but a plain URL parse would read differently never panics.
        if let Ok(binding) = canonical_registry_binding("test", "sparse+https:registry.example.com") {
            assert!(ShownRegistry::of(&binding).to_string().starts_with('`'));
        }
        // Credentials, a query and a fragment never reach this type: the binding check refuses them first.
        for secret in [
            "https://u:pw@r.example.test/",
            "https://r.example.test/?token=pw",
            "https://r.example.test/#pw",
        ] {
            assert!(canonical_registry_binding("corp", secret).is_err(), "{secret}");
        }
    }

    #[test]
    fn a_refused_origin_says_why_in_fixed_words() {
        for (raw, reason) in [
            ("https://token@github.com/o/r.git", "HTTPS userinfo is forbidden"),
            ("http://github.com/o/r.git", "URL scheme must be HTTPS or SSH"),
            ("remotes/origin.git", "URL has no scheme"),
        ] {
            let error = origin_of(raw).optional().unwrap_err();
            assert!(error.to_string().contains(reason), "{raw}: {error}");
        }
    }

    #[test]
    fn recheck_reports_a_unreadable_remote_as_itself_and_a_moved_remote_as_stale() {
        let runner = callisto_fixtures::git::GitRunner;
        let dir = repository_with_origin("https://github.com/example/release-fixture.git");
        let expected = prepared_git_remote(dir.path(), &runner).unwrap();
        recheck_git_remote(dir.path(), &runner, &expected).unwrap();
        callisto_fixtures::git::run_git(
            dir.path(),
            &[
                "config",
                "url.https://github.com/example/other.git.insteadOf",
                "https://github.com/example/release-fixture.git",
            ],
        );
        assert!(matches!(
            recheck_git_remote(dir.path(), &runner, &expected),
            Err(GraphError::ReleaseIntentStale { .. })
        ));
        callisto_fixtures::git::run_git(dir.path(), &["remote", "remove", "origin"]);
        assert!(matches!(
            recheck_git_remote(dir.path(), &runner, &expected),
            Err(GraphError::UnsafeGitRemote { .. })
        ));
    }

    /// The push URL is kept exactly as Git resolves it; only the forge identity is normalized.
    #[test]
    fn git_remote_binding_keeps_the_exact_ssh_url_and_rejects_credentialed_https() {
        let runner = callisto_fixtures::git::GitRunner;
        let dir = repository_with_origin("git@GitHub.com:Example/release-fixture");
        let ssh = prepared_git_remote(dir.path(), &runner).unwrap();
        assert_eq!(ssh.destinations(), ["git@GitHub.com:Example/release-fixture"]);
        assert_eq!(
            ssh.github_repository.as_ref().map(GitHubRepository::as_slug),
            Some("example/release-fixture".to_string())
        );
        let dir = repository_with_origin("https://token@github.com/example/release-fixture.git");
        assert!(prepared_git_remote(dir.path(), &runner).is_err());
    }

    #[test]
    fn a_target_binds_its_own_configured_registry_key() {
        let (dir, runner) = super::super::tests::fixture();
        std::fs::write(
            dir.path().join("callisto.toml"),
            "[registries.crates-io]\nkind = \"cargo\"\nconfirm-timeout = \"3m\"\n\n[[package]]\nmatch = \"cargo/release-fixture\"\npublish-to = [\"crates-io\"]\n",
        )
        .unwrap();
        let locator = crate::IgnoreWalkLocator::new(dir.path());
        let workspace = Workspace::load(dir.path().to_path_buf(), &locator, &runner).unwrap();
        let package = PackageId::parse("release-fixture").unwrap();
        let binding = prepared_registry_binding(&workspace, &PublishTarget::CratesIo, &package).unwrap();
        assert_eq!(binding.key.as_str(), "crates-io");
        assert_eq!(binding.endpoint, None);
        assert_eq!(binding.confirm_timeout, Some(std::time::Duration::from_secs(180)));
    }

    /// A cargo registry has no endpoint override: cargo takes its destination from `.cargo/config.toml`, so a `url`
    /// that nothing would route to is an error, not a silent pin.
    #[test]
    fn a_cargo_registry_url_is_rejected_not_ignored() {
        let (dir, runner) = super::super::tests::fixture();
        std::fs::write(
            dir.path().join("callisto.toml"),
            "[registries.crates-io]\nkind = \"cargo\"\nurl = \"https://registry.example.test/index\"\n",
        )
        .unwrap();
        let locator = crate::IgnoreWalkLocator::new(dir.path());
        let error = Workspace::load(dir.path().to_path_buf(), &locator, &runner)
            .err()
            .expect("a cargo registry url must be rejected");
        assert!(
            matches!(&error, GraphError::Config(crate::error::ConfigError::CargoRegistryUrl { registry, .. }) if registry == "crates-io"),
            "{error}"
        );
    }

    /// A predeclared registry with no entry binds its own default.
    #[test]
    fn an_unconfigured_builtin_key_binds_itself() {
        let (dir, runner) = super::super::tests::fixture();
        let locator = crate::IgnoreWalkLocator::new(dir.path());
        let workspace = Workspace::load(dir.path().to_path_buf(), &locator, &runner).unwrap();
        let package = PackageId::parse("release-fixture").unwrap();
        let binding = prepared_registry_binding(&workspace, &PublishTarget::Pypi { index: None }, &package).unwrap();
        assert_eq!(binding.key.as_str(), RegistryKey::PYPI);
        assert_eq!(binding.endpoint, None);
    }

    fn bind_pypi(config: &str, target: &PublishTarget) -> Result<PreparedRegistryBinding, GraphError> {
        let (dir, runner) = super::super::tests::fixture();
        std::fs::write(dir.path().join("callisto.toml"), config).unwrap();
        let locator = crate::IgnoreWalkLocator::new(dir.path());
        let workspace = Workspace::load(dir.path().to_path_buf(), &locator, &runner).unwrap();
        let package = PackageId::parse("release-fixture").unwrap();
        prepared_registry_binding(&workspace, target, &package)
    }

    const PYPI_INDEX: &str = "[registries.pypi]\nkind = \"pypi\"\nurl = \"https://index.example.test/simple\"\n";
    const PYPI_SPLIT: &str = "[registries.pypi]\nkind = \"pypi\"\nurl = \"https://index.example.test/simple\"\npublish-url = \"https://upload.example.test/legacy/\"\n";

    #[test]
    fn a_pypi_registry_without_an_upload_route_uploads_to_its_index() {
        let binding = bind_pypi(PYPI_INDEX, &PublishTarget::Pypi { index: None }).unwrap();
        assert_eq!(binding.endpoint.as_deref(), Some("https://index.example.test/simple"));
        assert_eq!(binding.publish_endpoint, None);
        assert_eq!(binding.upload_endpoint(), binding.endpoint.as_deref());
        let digest = canonical_registry_binding("pypi", "https://index.example.test/simple")
            .unwrap()
            .digest();
        assert_eq!(binding.identity, digest, "an index-only binding keeps its digest");
    }

    #[test]
    fn a_pypi_registry_binds_its_index_and_its_upload_route_separately() {
        let binding = bind_pypi(PYPI_SPLIT, &PublishTarget::Pypi { index: None }).unwrap();
        assert_eq!(binding.endpoint.as_deref(), Some("https://index.example.test/simple"));
        assert_eq!(binding.upload_endpoint(), Some("https://upload.example.test/legacy/"));
        let index_only = bind_pypi(PYPI_INDEX, &PublishTarget::Pypi { index: None }).unwrap();
        assert_ne!(
            binding.identity, index_only.identity,
            "the upload route is part of the binding"
        );
        let moved = PYPI_SPLIT.replace("upload.example.test", "other.example.test");
        let moved = bind_pypi(&moved, &PublishTarget::Pypi { index: None }).unwrap();
        assert_ne!(binding.identity, moved.identity);
    }

    #[test]
    fn an_upload_route_without_an_index_leaves_reads_on_the_default() {
        let config = "[registries.pypi]\nkind = \"pypi\"\npublish-url = \"https://upload.example.test/legacy/\"\n";
        let binding = bind_pypi(config, &PublishTarget::Pypi { index: None }).unwrap();
        assert_eq!(binding.endpoint, None);
        assert_eq!(binding.upload_endpoint(), Some("https://upload.example.test/legacy/"));
    }

    #[test]
    fn an_explicit_index_on_a_package_names_both_routes() {
        let target = PublishTarget::Pypi {
            index: Some("https://own.example.test/simple".to_owned()),
        };
        let binding = bind_pypi(PYPI_SPLIT, &target).unwrap();
        assert_eq!(binding.endpoint.as_deref(), Some("https://own.example.test/simple"));
        assert_eq!(binding.publish_endpoint, None);
        assert_eq!(binding.upload_endpoint(), Some("https://own.example.test/simple"));
    }

    #[test]
    fn an_unsafe_upload_route_is_refused_like_an_unsafe_index() {
        for unsafe_url in [
            "http://upload.example.test/legacy/",
            "https://user:pass@upload.example.test/legacy/",
            "https://upload.example.test/legacy/?token=1",
        ] {
            let config = format!("[registries.pypi]\nkind = \"pypi\"\npublish-url = \"{unsafe_url}\"\n");
            let error = bind_pypi(&config, &PublishTarget::Pypi { index: None }).unwrap_err();
            assert!(
                matches!(error, GraphError::UnsafeRegistryBinding { .. }),
                "{unsafe_url}: {error:?}"
            );
        }
    }

    fn npm_workspace(registries: &str) -> (tempfile::TempDir, super::super::tests::RealGitRunner) {
        let (dir, runner) = super::super::tests::fixture();
        std::fs::write(dir.path().join("callisto.toml"), registries).unwrap();
        (dir, runner)
    }

    fn npm_binding(registries: &str, url: &str) -> Result<PreparedRegistryBinding, GraphError> {
        let (dir, runner) = npm_workspace(registries);
        let locator = crate::IgnoreWalkLocator::new(dir.path());
        let workspace = Workspace::load(dir.path().to_path_buf(), &locator, &runner).unwrap();
        let target = PublishTarget::Npm {
            registry: Some(url.to_owned()),
            access: None,
        };
        prepared_registry_binding(&workspace, &target, &PackageId::parse("lib").unwrap())
    }

    const CORP: &str = "[registries.corp]\nkind = \"npm\"\nurl = \"https://npm.corp.example/\"\n";

    /// Only an npm override matching a configured npm registry is trusted.
    #[test]
    fn npm_override_must_match_a_configured_npm_registry() {
        assert!(npm_binding(CORP, "https://npm.corp.example/").is_ok());
        for untrusted in ["https://npm.evil.example/", "https://npm.corp.example/other/token-abc/"] {
            let error = npm_binding(CORP, untrusted).err();
            assert!(
                matches!(error, Some(GraphError::UntrustedNpmRegistry { .. })),
                "{untrusted}"
            );
            let message = error.expect("checked above").to_string();
            // A path can carry a token, so only scheme and host show; the text still says what must match.
            assert!(
                !message.contains("token-abc") && !message.contains("/other"),
                "{message}"
            );
            assert!(
                message.contains("publishConfig.registry")
                    && message.contains("package.json")
                    && message.contains("is not one of the approved `[registries]` entries")
                    && message.contains("only the scheme and host are shown, compare the full URL in package.json"),
                "{message}"
            );
        }
        let cargo_kind = "[registries.corp]\nkind = \"cargo\"\n";
        assert!(matches!(
            npm_binding(cargo_kind, "https://npm.corp.example/"),
            Err(GraphError::UntrustedNpmRegistry { .. })
        ));
    }

    /// The scheme check runs first, so a cleartext approved host is unsafe, not untrusted.
    #[test]
    fn non_https_npm_override_is_unsafe_before_host_matching() {
        assert!(matches!(
            npm_binding(CORP, "http://npm.corp.example/"),
            Err(GraphError::UnsafeRegistryBinding { .. })
        ));
    }
}
