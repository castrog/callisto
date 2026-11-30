//! Whether a version already on a registry names this repository, so adopting it can be flagged when it does not.

/// `host/owner/repo` for a repository URL in any form a registry records, lowercased and without a `.git` suffix.
///
/// Reads `https://`, `git+https://`, `ssh://`, `git://`, `git@host:owner/repo`, `github:owner/repo` and npm's bare
/// `owner/repo` shorthand. Only the first two path segments count, so a `/tree/main` or `#readme` tail is ignored.
pub(crate) fn repository_identity(url: &str) -> Option<String> {
    let url = url.trim();
    let url = url.strip_prefix("git+").unwrap_or(url);
    let (host, path) = if let Some(rest) = url.strip_prefix("github:") {
        ("github.com", rest)
    } else if let Some((_, rest)) = url.split_once("://") {
        let rest = rest.rsplit_once('@').map_or(rest, |(_, after)| after);
        rest.split_once('/')?
    } else if let Some((front, path)) = url.split_once(':') {
        (front.rsplit_once('@').map_or(front, |(_, host)| host), path)
    } else if url.matches('/').count() == 1 && !url.contains('.') {
        ("github.com", url)
    } else {
        return None;
    };
    let host = host.split(':').next().unwrap_or(host);
    let path = path.split(['#', '?']).next().unwrap_or(path);
    let mut segments = path.split('/').filter(|segment| !segment.is_empty());
    let owner = segments.next()?;
    let repo = segments.next()?;
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    (!host.is_empty() && !repo.is_empty()).then(|| format!("{host}/{owner}/{repo}").to_ascii_lowercase())
}

/// The repository a registry entry names and this repository, as `host/owner/repo`, when it names none of `origin`'s
/// push destinations.
///
/// `None` when the registry names no repository, when either side cannot be read as a repository, and when it names
/// any destination: a missing or unreadable value proves nothing about who owns the name.
pub(crate) fn differing_repositories(registry_repository: Option<&str>, origin: &[String]) -> Option<(String, String)> {
    let registry = repository_identity(registry_repository?)?;
    let ours: Vec<String> = origin.iter().filter_map(|url| repository_identity(url)).collect();
    let first = ours.first()?.clone();
    (!ours.contains(&registry)).then_some((registry, first))
}

/// The warning for adopting a published version whose registry entry names another repository, if it does.
pub(crate) fn foreign_repository_warning(
    package: &str,
    version: &str,
    registry_repository: Option<&str>,
    origin: &[String],
) -> Option<String> {
    differing_repositories(registry_repository, origin).map(|(registry, ours)| {
        format!(
            "warning: {package} {version} is already published, and its registry entry names {registry}, not this \
             repository ({ours}). Callisto adopts the published version and tags this commit; check that the name is \
             yours."
        )
    })
}

#[cfg(test)]
mod tests;
