use std::path::Path;

use crate::locate::IgnoreWalkLocator;
use crate::{GraphError, Workspace};
use callisto_model::{CommandError, CommandOutput, CommandRunner};

use super::{plan_snapshot, validate_tag};

struct FailingTagsRunner;

impl CommandRunner for FailingTagsRunner {
    fn run(&self, program: &str, args: &[&str], _cwd: &Path) -> Result<CommandOutput, CommandError> {
        if program == "git" && args.first() == Some(&"for-each-ref") {
            return Err(CommandError::NotFound {
                program: "git".to_string(),
            });
        }
        Ok(CommandOutput {
            exit_code: Some(0),
            stdout: String::new(),
            stderr: String::new(),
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

fn git_init_with_commit(root: &Path) {
    callisto_fixtures::git::init_repo(root);
    std::fs::write(root.join(".gitkeep"), "").unwrap();
    for args in [vec!["add", "."], vec!["commit", "-q", "-m", "init"]] {
        callisto_fixtures::git::git_command()
            .args(&args)
            .current_dir(root)
            .output()
            .expect("git must be installed");
    }
}

/// When ws.tags() (TagIndex::build) fails, plan_snapshot must
/// propagate that Err rather than silently proceeding with an
/// empty/partial TagIndex.
#[test]
fn plan_snapshot_propagates_tags_build_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::create_dir_all(root.join("pkg-alpha")).unwrap();
    std::fs::write(
        root.join("pkg-alpha/Cargo.toml"),
        "[package]\nname = \"pkg-alpha\"\nversion = \"1.0.0\"\n",
    )
    .unwrap();

    let locator = IgnoreWalkLocator::new(root);
    let runner = FailingTagsRunner;
    let ws = Workspace::load(root.to_path_buf(), &locator, &runner)
        .expect("workspace must load even though git tags will later fail");

    let result = plan_snapshot(&ws, "canary");

    assert!(
        result.is_err(),
        "plan_snapshot must propagate a tags-build failure as Err, not silently proceed"
    );
}

#[test]
fn plan_snapshot_rejects_a_tag_that_cannot_be_part_of_a_version() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    git_init_with_commit(root);
    std::fs::create_dir_all(root.join("pkg-a")).unwrap();
    std::fs::write(
        root.join("pkg-a/Cargo.toml"),
        "[package]\nname = \"pkg-a\"\nversion = \"1.0.0\"\n",
    )
    .unwrap();
    let locator = IgnoreWalkLocator::new(root);
    let runner = callisto_fixtures::git::GitRunner;
    let ws = Workspace::load(root.to_path_buf(), &locator, &runner).expect("workspace must load");

    for tag in ["", "bad tag", "x/y", "ünï", "a.b"] {
        let error = plan_snapshot(&ws, tag).expect_err(tag);
        assert!(matches!(error, GraphError::TagInvalid { .. }), "{tag}: {error}");
    }
    assert!(plan_snapshot(&ws, "pr-42").is_ok());
}

#[rstest::rstest]
#[case("beta.1", true)]
#[case("rc.2", true)]
#[case("alpha", true)]
#[case("01", false)]
#[case("beta.01", false)]
#[case("", false)]
#[case("a..b", false)]
#[case("a b", false)]
fn a_dotted_tag_must_be_a_valid_prerelease(#[case] tag: &str, #[case] valid: bool) {
    assert_eq!(validate_tag(tag, true).is_ok(), valid, "{tag}");
}

/// Plan_snapshot's synthetic snapshot version overwrites every
/// PlannedBump.to and BumpRecord.to unconditionally, even for members of
/// a Fixed group -- the cascade-stage target the new Fixed-group
/// convergence block computes internally is discarded.
#[test]
fn plan_snapshot_overwrites_fixed_group_targets_with_synthetic_version() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    git_init_with_commit(root);

    std::fs::create_dir_all(root.join("pkg-a")).unwrap();
    std::fs::write(
        root.join("pkg-a/Cargo.toml"),
        "[package]\nname = \"pkg-a\"\nversion = \"2.0.0\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("pkg-b")).unwrap();
    std::fs::write(
        root.join("pkg-b/Cargo.toml"),
        "[package]\nname = \"pkg-b\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("callisto.toml"),
        "[[fixed-group]]\nname = \"ab\"\nmembers = [\"cargo/pkg-a\", \"cargo/pkg-b\"]\n",
    )
    .unwrap();

    let locator = IgnoreWalkLocator::new(root);
    let runner = callisto_fixtures::git::GitRunner;
    let ws = Workspace::load(root.to_path_buf(), &locator, &runner).expect("workspace must load");

    let (plan, report) = plan_snapshot(&ws, "canary").expect("plan_snapshot must succeed");

    let expected_prefix = "0.0.0-canary-";
    for bump in &plan.bumps {
        assert!(
            bump.to.render().starts_with(expected_prefix),
            "PlannedBump.to for {:?} must be the synthetic snapshot version, got {}",
            bump.package,
            bump.to.render()
        );
    }
    for bump in &report.bumps {
        assert!(
            bump.to.render().starts_with(expected_prefix),
            "BumpRecord.to for {:?} must be the synthetic snapshot version, got {}",
            bump.package,
            bump.to.render()
        );
    }
}

/// `core = "1.0.0"` covers the patch-bumped 1.0.1 but not the snapshot pre-release.
#[test]
fn plan_snapshot_rewrites_spec_that_only_the_snapshot_version_leaves_out_of_range() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    git_init_with_commit(root);

    std::fs::create_dir_all(root.join("crates/core/src")).unwrap();
    std::fs::write(
        root.join("crates/core/Cargo.toml"),
        "[package]\nname = \"core\"\nversion = \"1.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(root.join("crates/core/src/lib.rs"), "").unwrap();

    std::fs::create_dir_all(root.join("crates/app/src")).unwrap();
    std::fs::write(
        root.join("crates/app/Cargo.toml"),
        "[package]\nname = \"app\"\nversion = \"1.0.0\"\nedition = \"2021\"\n\n[dependencies]\ncore = { path = \"../core\", version = \"1.0.0\" }\n",
    )
    .unwrap();
    std::fs::write(root.join("crates/app/src/lib.rs"), "").unwrap();

    std::fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/core\", \"crates/app\"]\nresolver = \"2\"\n",
    )
    .unwrap();

    let locator = IgnoreWalkLocator::new(root);
    let runner = callisto_fixtures::git::GitRunner;
    let ws = Workspace::load(root.to_path_buf(), &locator, &runner).expect("workspace must load");

    let (plan, _report) = plan_snapshot(&ws, "canary").expect("plan_snapshot must succeed");

    let app_core_rewrite = plan
        .rewrites
        .iter()
        .find(|r| r.dependency.name() == "core")
        .expect("the out-of-range `core = \"1.0.0\"` spec on app must be rewritten");

    assert_ne!(
        app_core_rewrite.from, app_core_rewrite.to,
        "the spec must actually change, not be left at the stale `1.0.0` bare requirement"
    );
}

/// `0.0.0-canary-<sha>` is not valid PEP 440, so a Pypi package needs its own snapshot form.
#[test]
fn plan_snapshot_builds_pep440_version_for_a_pypi_package() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    git_init_with_commit(root);

    std::fs::write(
        root.join("pyproject.toml"),
        "[tool.uv.workspace]\nmembers = [\"py/core\", \"py/app\"]\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("py/core")).unwrap();
    std::fs::write(
        root.join("py/core/pyproject.toml"),
        "[project]\nname = \"core-py\"\nversion = \"1.0.0\"\nrequires-python = \">=3.9\"\ndependencies = []\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("py/app")).unwrap();
    std::fs::write(
        root.join("py/app/pyproject.toml"),
        "[project]\nname = \"app-py\"\nversion = \"1.0.0\"\nrequires-python = \">=3.9\"\n\
             dependencies = [\"core-py>=1.0.0,<2.0.0\"]\n\n\
             [tool.uv.sources]\ncore-py = { workspace = true }\n",
    )
    .unwrap();

    let locator = IgnoreWalkLocator::new(root);
    let runner = callisto_fixtures::git::GitRunner;
    let ws = Workspace::load(root.to_path_buf(), &locator, &runner).expect("workspace must load");

    let (plan, report) = plan_snapshot(&ws, "canary").expect("plan_snapshot must succeed for a Pypi package");

    for bump in &report.bumps {
        assert!(
            bump.to.grammar() == callisto_model::VersionGrammar::Pep440,
            "package {:?}'s snapshot version must parse as PEP 440, got {}",
            bump.package,
            bump.to.render()
        );
        assert!(
            bump.to.render().starts_with("0.0.0.dev0+canary."),
            "expected the PEP 440 dev/local snapshot form, got {}",
            bump.to.render()
        );
    }

    let dep_rewrite = plan
        .rewrites
        .iter()
        .find(|r| r.dependency.name() == "core-py")
        .expect("the out-of-range `core-py>=1.0.0,<2.0.0` spec on app-py must be rewritten");
    assert_ne!(
        dep_rewrite.from, dep_rewrite.to,
        "the PEP 440 spec must actually change to cover the snapshot's dev/local version"
    );
}

/// Same scenario as above, but applied to disk: `cargo metadata` must resolve once the rewritten spec lands.
#[test]
fn plan_snapshot_apply_then_cargo_metadata_succeeds() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    git_init_with_commit(root);

    std::fs::create_dir_all(root.join("crates/core/src")).unwrap();
    std::fs::write(
        root.join("crates/core/Cargo.toml"),
        "[package]\nname = \"core\"\nversion = \"1.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(root.join("crates/core/src/lib.rs"), "").unwrap();

    std::fs::create_dir_all(root.join("crates/app/src")).unwrap();
    std::fs::write(
        root.join("crates/app/Cargo.toml"),
        "[package]\nname = \"app\"\nversion = \"1.0.0\"\nedition = \"2021\"\n\n\
             [dependencies]\ncore = { path = \"../core\", version = \"1.0.0\" }\n",
    )
    .unwrap();
    std::fs::write(root.join("crates/app/src/lib.rs"), "").unwrap();

    std::fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/core\", \"crates/app\"]\nresolver = \"2\"\n",
    )
    .unwrap();

    let locator = IgnoreWalkLocator::new(root);
    let runner = callisto_fixtures::git::GitRunner;
    let ws = Workspace::load(root.to_path_buf(), &locator, &runner).expect("workspace must load");

    let (plan, _report) = plan_snapshot(&ws, "canary").expect("plan_snapshot must succeed");

    let permit = callisto_model::ApplyPermit::force_for_tests();
    let opts = crate::apply::ApplyOptions::default();
    crate::apply::apply_version_plan(root, &plan, &runner, &opts, &permit).expect("apply must succeed");

    let target_dir = tmp.path().join("target");
    let output = std::process::Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .env("CARGO_TARGET_DIR", &target_dir)
        .current_dir(root)
        .output()
        .expect("cargo must be installed");

    assert!(
        output.status.success(),
        "cargo metadata must succeed after snapshot rewrites `core`'s spec; stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
