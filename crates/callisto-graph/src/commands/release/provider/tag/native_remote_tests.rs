//! `origin` on real git: `ssh://git@<any host>/<any path>` URLs reach the bare repository of the same file name beside
//! the work repository through the SSH command, so every git command reads the URLs exactly as configured.

use std::path::{Path, PathBuf};

use callisto_fixtures::git::{configure_repo, init_repo, run_git, GitRunner};
use callisto_model::{
    CommandError, CommandOutput, CommandRunner, CommitSha, ProviderEvidenceV1, ProviderObservationV1,
};

use super::*;
use crate::commands::release::binding::{Origin, PreparedGitRemote};
use crate::commands::release::provider::policy::tests::RecordingSleeper;
use crate::commands::release::provider::ProviderContext;

/// `origin` as a real release prepares it.
pub(crate) fn prepared_git_remote(
    root: &Path,
    runner: &dyn CommandRunner,
) -> Result<PreparedGitRemote, crate::GraphError> {
    Origin::read(root, runner)?.required()
}

pub(crate) const HOST: &str = "ssh://git@fixture/team/";

/// Real git whose SSH transport is the fixture's route script.
pub(crate) struct Routed {
    ssh: String,
}

impl CommandRunner for Routed {
    fn run(&self, program: &str, args: &[&str], cwd: &Path) -> Result<CommandOutput, CommandError> {
        GitRunner.run_with_env(program, args, cwd, &[("GIT_SSH_COMMAND", self.ssh.as_str())])
    }

    fn run_with_stdin(
        &self,
        program: &str,
        args: &[&str],
        cwd: &std::path::Path,
        stdin: &[u8],
    ) -> Result<callisto_model::CommandOutput, callisto_model::CommandError> {
        if program == "git" && matches!(args.first(), Some(&("push" | "ls-remote"))) {
            return self.run(program, args, cwd);
        }
        callisto_fixtures::git::GitRunner.run_with_stdin(program, args, cwd, stdin)
    }
}

/// A work repository with two commits and the bare repositories `fetch.git`, `push.git` and `wrong.git` beside it.
pub(crate) struct Fixture {
    pub(crate) dir: tempfile::TempDir,
}

impl Fixture {
    pub(crate) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        for bare in ["fetch.git", "push.git", "wrong.git"] {
            run_git(dir.path(), &["init", "-q", "--bare", bare]);
        }
        let fixture = Self { dir };
        std::fs::create_dir(fixture.work()).unwrap();
        init_repo(&fixture.work());
        for message in ["older", "release"] {
            run_git(&fixture.work(), &["commit", "-q", "--allow-empty", "-m", message]);
        }
        let route = fixture.dir.path().join("route.sh");
        std::fs::write(
            &route,
            format!(
                "for last do :; done\neval \"set -- $last\"\nexec git \"${{1#git-}}\" '{}'/\"$(basename \"$2\")\"\n",
                fixture.dir.path().display()
            ),
        )
        .unwrap();
        fixture.config("ssh.variant", "ssh");
        fixture
    }

    pub(crate) fn runner(&self) -> Routed {
        Routed {
            ssh: format!("sh '{}'", self.dir.path().join("route.sh").display()),
        }
    }

    pub(crate) fn work(&self) -> PathBuf {
        self.dir.path().join("work")
    }

    pub(crate) fn bare(&self, name: &str) {
        run_git(self.dir.path(), &["init", "-q", "--bare", name]);
    }

    pub(crate) fn config(&self, key: &str, value: &str) {
        run_git(&self.work(), &["config", key, value]);
    }

    pub(crate) fn add_config(&self, key: &str, value: &str) {
        run_git(&self.work(), &["config", "--add", key, value]);
    }

    pub(crate) fn origin(&self, url: &str) {
        run_git(&self.work(), &["remote", "add", "origin", url]);
    }

    pub(crate) fn commit(&self, revision: &str) -> CommitSha {
        let output = GitRunner.run("git", &["rev-parse", revision], &self.work()).unwrap();
        CommitSha::parse(output.stdout.trim()).unwrap()
    }

    /// Puts an annotated `v1` on `revision` into `bare` only; the work repository keeps no `v1`.
    pub(crate) fn land(&self, bare: &str, revision: &str) {
        run_git(&self.work(), &["tag", "-a", "v1", "-m", "Release v1", revision]);
        let url = format!("file://{}/{bare}", self.dir.path().display());
        run_git(&self.work(), &["push", "-q", &url, "refs/tags/v1:refs/tags/v1"]);
        run_git(&self.work(), &["tag", "-d", "v1"]);
    }

    pub(crate) fn tags(&self, bare: &str) -> String {
        let output = GitRunner
            .run("git", &["tag", "--list"], &self.dir.path().join(bare))
            .unwrap();
        output.stdout.trim().to_owned()
    }

    fn operation(&self) -> TagOperation {
        TagOperation {
            name: TagName::new_unchecked("v1".to_owned()),
            target: self.commit("HEAD"),
            annotation: "Release v1".to_owned(),
        }
    }

    fn prepare(&self) -> Result<PreparedGitRemote, GraphError> {
        prepared_git_remote(&self.work(), &self.runner())
    }

    fn observe_with(&self, remote: &PreparedGitRemote) -> Result<ProviderObservationV1, GraphError> {
        let sleeper = RecordingSleeper::new();
        let runner = self.runner();
        tag_observation(
            &ProviderContext::new(&self.work(), &runner, Some(remote)).with_sleeper(&sleeper),
            &self.operation(),
        )
    }

    fn observe(&self) -> Result<ProviderObservationV1, GraphError> {
        self.observe_with(&self.prepare()?)
    }

    /// Creates the local `v1` and pushes it the way a release does.
    fn push(&self) -> Result<(), GraphError> {
        run_git(&self.work(), &["tag", "-a", "v1", "-m", "Release v1"]);
        self.prepare()?;
        push_tag(&self.runner(), &self.work(), &self.operation())
    }

    fn exact(&self) -> ProviderObservationV1 {
        ProviderObservationV1::Exact {
            evidence: ProviderEvidenceV1::GitTag {
                peeled_commit: self.commit("HEAD"),
            },
        }
    }

    fn split_origin(&self) {
        self.origin(&format!("{HOST}fetch.git"));
        self.config("remote.origin.pushurl", &format!("{HOST}push.git"));
    }
}

#[test]
fn a_tag_only_the_fetch_url_holds_does_not_satisfy_the_release() {
    let fixture = Fixture::new();
    fixture.split_origin();
    fixture.land("fetch.git", "HEAD");
    assert_eq!(fixture.observe().unwrap(), ProviderObservationV1::Absent);
}

#[test]
fn a_tag_the_push_url_holds_is_adopted() {
    let fixture = Fixture::new();
    fixture.split_origin();
    fixture.land("push.git", "HEAD");
    assert_eq!(fixture.observe().unwrap(), fixture.exact());
}

/// `git remote -v` prints a partial clone's fetch URL as `<url> (fetch) [blob:none]`.
#[test]
fn a_partial_clone_fetch_url_changed_after_preparation_is_never_read() {
    let fixture = Fixture::new();
    fixture.split_origin();
    fixture.config("remote.origin.promisor", "true");
    fixture.config("remote.origin.partialclonefilter", "blob:none");
    let remote = fixture.prepare().unwrap();
    fixture.land("wrong.git", "HEAD~1");
    fixture.config("remote.origin.url", &format!("{HOST}wrong.git"));
    let observed = fixture.observe_with(&remote);
    assert!(
        matches!(
            observed,
            Ok(ProviderObservationV1::Absent) | Err(GraphError::ReleaseIntentStale { .. })
        ),
        "{observed:?}"
    );
}

#[test]
fn an_origin_without_a_url_is_refused() {
    let fixture = Fixture::new();
    fixture.config("remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*");
    let prepared = fixture.prepare();
    assert!(
        matches!(prepared, Err(GraphError::UnsafeGitRemote { .. })),
        "{prepared:?}"
    );
}

#[test]
fn a_remote_url_with_a_line_break_or_other_control_character_is_refused() {
    let fixture = Fixture::new();
    fixture.split_origin();
    let local = fixture.dir.path().join("line\nbreak.git");
    for url in [
        format!("{HOST}pu\nsh.git"),
        format!("{HOST}pu\rsh.git"),
        format!("{HOST}push.git\n{HOST}push.git"),
        format!("{HOST}pu\tsh.git"),
        format!("{HOST}push.git "),
        format!("{HOST}pu\u{00a0}sh.git"),
        local.to_str().unwrap().to_owned(),
    ] {
        fixture.config("remote.origin.pushurl", &url);
        let prepared = fixture.prepare();
        assert!(
            matches!(prepared, Err(GraphError::UnsafeGitRemote { .. })),
            "{url:?}: {prepared:?}"
        );
    }
}

#[test]
fn a_mirror_origin_still_takes_the_tag_push() {
    let fixture = Fixture::new();
    fixture.origin(&format!("{HOST}push.git"));
    fixture.config("remote.origin.mirror", "true");
    fixture.push().unwrap();
    assert_eq!(fixture.tags("push.git"), "v1");
}

/// Git rewrites `origin`'s URL once; a URL it already rewrote is the destination, not an input to rewrite again.
#[test]
fn a_rewritten_push_url_is_not_rewritten_again() {
    let fixture = Fixture::new();
    let raw = format!("{HOST}fetch.git");
    let first = format!("{HOST}push.git");
    fixture.origin(&raw);
    fixture.config(&format!("url.{first}.insteadOf"), &raw);
    fixture.config(&format!("url.{HOST}wrong.git.insteadOf"), &first);
    fixture.land("push.git", "HEAD");
    assert_eq!(fixture.observe().unwrap(), fixture.exact());

    let fixture = Fixture::new();
    fixture.origin(&raw);
    fixture.config(&format!("url.{first}.insteadOf"), &raw);
    fixture.config(&format!("url.{HOST}wrong.git.insteadOf"), &first);
    fixture.push().unwrap();
    assert_eq!(
        (fixture.tags("push.git").as_str(), fixture.tags("wrong.git").as_str()),
        ("v1", "")
    );
}

#[test]
fn every_push_destination_must_hold_the_tag() {
    let fixture = Fixture::new();
    fixture.origin(&format!("{HOST}fetch.git"));
    fixture.add_config("remote.origin.pushurl", &format!("{HOST}push.git"));
    fixture.add_config("remote.origin.pushurl", &format!("{HOST}wrong.git"));
    fixture.land("push.git", "HEAD");
    assert_eq!(fixture.observe().unwrap(), ProviderObservationV1::Absent);
}

#[test]
fn the_tag_push_reaches_every_push_destination() {
    let fixture = Fixture::new();
    fixture.origin(&format!("{HOST}fetch.git"));
    fixture.add_config("remote.origin.pushurl", &format!("{HOST}push.git"));
    fixture.add_config("remote.origin.pushurl", &format!("{HOST}wrong.git"));
    fixture.push().unwrap();
    assert_eq!(
        (fixture.tags("push.git").as_str(), fixture.tags("wrong.git").as_str()),
        ("v1", "v1")
    );
    assert_eq!(fixture.observe().unwrap(), fixture.exact());
}

/// An unread destination is unknown, never absent, whatever the others hold.
#[test]
fn an_unreadable_push_destination_leaves_the_tag_unknown() {
    let fixture = Fixture::new();
    fixture.origin(&format!("{HOST}fetch.git"));
    fixture.add_config("remote.origin.pushurl", &format!("{HOST}push.git"));
    fixture.add_config("remote.origin.pushurl", &format!("{HOST}missing.git"));
    assert!(
        matches!(fixture.observe().unwrap(), ProviderObservationV1::Indeterminate { .. }),
        "an unreadable destination must not read as absent"
    );
}

/// `repo` and `repo.git` are different repositories on a plain SSH host.
#[test]
fn a_remote_without_a_git_suffix_keeps_its_exact_path() {
    let fixture = Fixture::new();
    fixture.bare("plain");
    fixture.bare("plain.git");
    fixture.origin(&format!("{HOST}plain"));
    fixture.land("plain", "HEAD");
    assert_eq!(fixture.observe().unwrap(), fixture.exact());

    let fixture = Fixture::new();
    fixture.bare("plain");
    fixture.bare("plain.git");
    fixture.origin("git@fixture:team/plain");
    fixture.push().unwrap();
    assert_eq!(
        (fixture.tags("plain").as_str(), fixture.tags("plain.git").as_str()),
        ("v1", "")
    );
}

#[test]
fn the_tag_push_publishes_no_other_tag() {
    let fixture = Fixture::new();
    fixture.origin(&format!("{HOST}push.git"));
    fixture.config("push.followTags", "true");
    run_git(
        &fixture.work(),
        &["tag", "-a", "unrelated", "-m", "Unrelated", "HEAD~1"],
    );
    fixture.push().unwrap();
    assert_eq!(fixture.tags("push.git"), "v1");
}

/// `submodule.recurse` makes a plain `git push` push unpushed submodule commits first, to the submodule's own remote.
#[test]
fn the_tag_push_pushes_no_submodule() {
    let fixture = Fixture::new();
    run_git(fixture.dir.path(), &["init", "-q", "--bare", "-b", "main", "sub.git"]);
    let sub = fixture.dir.path().join("sub.git");
    let sub_url = format!("file://{}", sub.display());
    let seed = fixture.dir.path().join("seed");
    std::fs::create_dir(&seed).unwrap();
    init_repo(&seed);
    run_git(&seed, &["commit", "-q", "--allow-empty", "-m", "sub"]);
    run_git(&seed, &["push", "-q", &sub_url, "HEAD:refs/heads/main"]);
    run_git(
        &fixture.work(),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            &sub_url,
            "sub",
        ],
    );
    let checkout = fixture.work().join("sub");
    configure_repo(&checkout);
    run_git(&checkout, &["commit", "-q", "--allow-empty", "-m", "unpushed"]);
    run_git(&fixture.work(), &["commit", "-q", "-am", "bump sub"]);
    fixture.origin(&format!("{HOST}push.git"));
    fixture.config("submodule.recurse", "true");
    fixture.push().unwrap();
    let branches = GitRunner.run("git", &["rev-list", "--count", "--all"], &sub).unwrap();
    assert_eq!(
        branches.stdout.trim(),
        "1",
        "the submodule's remote must not receive its unpushed commit"
    );
}

#[test]
fn push_destinations_naming_different_github_repositories_are_refused() {
    let fixture = Fixture::new();
    fixture.origin("ssh://git@github.com/example/push.git");
    fixture.add_config("remote.origin.pushurl", "ssh://git@github.com/example/push.git");
    fixture.add_config("remote.origin.pushurl", "ssh://git@github.com/example/wrong.git");
    let prepared = fixture.prepare();
    assert!(
        matches!(prepared, Err(GraphError::UnsafeGitRemote { .. })),
        "{prepared:?}"
    );
}

/// A fetch-only setting such as `uploadpack` never sends the read somewhere `git push origin` does not go.
#[test]
fn a_fetch_setting_never_redirects_the_read() {
    let fixture = Fixture::new();
    fixture.origin(&format!("{HOST}push.git"));
    fixture.land("wrong.git", "HEAD");
    fixture.config("remote.origin.uploadpack", "git-upload-pack /team/wrong.git #");
    assert_eq!(fixture.observe().unwrap(), ProviderObservationV1::Absent);
}

/// A rewrite of exactly origin's fetch URL does not stand between the read and a push URL.
#[test]
fn a_rewrite_of_the_fetch_url_does_not_block_reading_the_push_url() {
    let fixture = Fixture::new();
    fixture.origin("shortcut:repo");
    fixture.config(&format!("url.{HOST}fetch.git.insteadOf"), "shortcut:repo");
    fixture.config("remote.origin.pushurl", &format!("{HOST}push.git"));
    fixture.land("push.git", "HEAD");
    assert_eq!(fixture.observe().unwrap(), fixture.exact());
}

/// Git reads `https:host/path` as SSH host `https`, so it names no HTTPS repository.
#[test]
fn a_url_git_reads_as_ssh_shorthand_is_refused() {
    let fixture = Fixture::new();
    fixture.origin("https:github.com/example/push.git");
    let prepared = fixture.prepare();
    assert!(
        matches!(prepared, Err(GraphError::UnsafeGitRemote { .. })),
        "{prepared:?}"
    );
}

/// A configured remote that happens to share Callisto's read address cannot lend the read its own settings.
#[test]
fn a_remote_named_like_the_read_address_never_redirects_the_read() {
    let fixture = Fixture::new();
    fixture.origin(&format!("{HOST}push.git"));
    fixture.land("wrong.git", "HEAD");
    fixture.config("remote.callisto-read:.url", &format!("{HOST}push.git"));
    fixture.config("remote.callisto-read:.uploadpack", "git-upload-pack /team/wrong.git #");
    assert!(
        matches!(fixture.observe().unwrap(), ProviderObservationV1::Indeterminate { .. }),
        "a read that may be redirected is unknown, never the redirected answer"
    );
}
