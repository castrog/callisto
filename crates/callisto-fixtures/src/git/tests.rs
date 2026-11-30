use super::*;

/// Writes a `GIT_CONFIG_GLOBAL`-overriding config file that pins
/// `commit.gpgsign`/`tag.gpgsign` to `true` and points `gpg.program` at a
/// path that doesn't exist. This "poisons" whatever git command it's
/// applied to as if it were running on a developer machine with commit
/// signing enabled globally, without ever touching the real
/// `~/.gitconfig` -- and because the fake gpg binary doesn't exist, a
/// poisoned command fails immediately (`cannot exec`) rather than
/// hanging on a real `pinentry` prompt, keeping this test fast.
fn write_poisoned_global_config(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("poisoned.gitconfig");
    std::fs::write(
        &path,
        "[commit]\n\tgpgsign = true\n[tag]\n\tgpgsign = true\n[gpg]\n\tprogram = /nonexistent-gpg-xyz-binary\n",
    )
    .unwrap();
    path
}

/// Spec: `init_repo` must make the fixture repo hermetic against the
/// *ambient* global git config -- specifically `commit.gpgsign` -- not
/// just set up an identity. Reproduces the real bug directly: a `git
/// commit` run against an `init_repo`-created repo, with
/// `GIT_CONFIG_GLOBAL` pointed at a config that forces `commit.gpgsign =
/// true` and an unusable `gpg.program`, must still succeed, because
/// `init_repo`'s own local `commit.gpgsign = false` must take precedence
/// over the poisoned global.
#[test]
fn init_repo_is_hermetic_against_ambient_commit_signing_config() {
    let workdir = tempfile::tempdir().unwrap();
    let repo_root = workdir.path().join("repo");
    std::fs::create_dir_all(&repo_root).unwrap();
    init_repo(&repo_root);

    std::fs::write(repo_root.join("f.txt"), "hello\n").unwrap();
    run_git(&repo_root, &["add", "."]);

    let poisoned_config = write_poisoned_global_config(workdir.path());
    let status = git_command()
        .args(["commit", "-q", "-m", "test"])
        .current_dir(&repo_root)
        .env("GIT_CONFIG_GLOBAL", &poisoned_config)
        .status()
        .expect("git must be installed to run this test");

    assert!(
        status.success(),
        "init_repo-created repos must commit successfully even when the ambient global git \
             config forces commit signing on -- init_repo must set commit.gpgsign=false locally"
    );
}
