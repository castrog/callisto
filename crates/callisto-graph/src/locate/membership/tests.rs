use super::*;

#[test]
fn a_leading_dot_slash_or_trailing_slash_names_the_same_directories() {
    for entry in ["packages/*", "./packages/*", "packages/*/", "././packages/*/"] {
        let set = build_globset(&[entry.to_string()]).unwrap();
        assert!(set.is_match(Path::new("packages/a")), "{entry}");
        assert!(!set.is_match(Path::new("other/a")), "{entry}");
    }
    let excluded = build_globset(&["packages/*".to_string(), "!./packages/skip/".to_string()]).unwrap();
    assert!(excluded.is_match(Path::new("packages/a")));
    assert!(!excluded.is_match(Path::new("packages/skip")));
    assert!(build_globset(&["./".to_string()]).unwrap().is_match(Path::new(".")));
}

#[test]
fn yaml_rust2_smoke_test_parses_a_trivial_mapping() {
    let docs = yaml_rust2::YamlLoader::load_from_str("packages:\n  - \"a\"\n").unwrap();
    assert_eq!(docs.len(), 1);
}

mod cargo_membership_tests {
    use super::super::*;
    use std::path::Path;
    use tempfile::tempdir;

    #[test]
    fn read_cargo_membership_admits_all_when_no_cargo_toml_file_exists() {
        let dir = tempdir().unwrap();
        let m = read_cargo_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("crates/anything"), false));
    }

    #[test]
    fn read_cargo_membership_honors_well_formed_members_and_exclude() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"crates/scratch-example\"]\n",
        )
        .unwrap();
        let m = read_cargo_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("crates/kept-example"), false));
        assert!(!m.admits(Path::new("crates/scratch-example"), false));
        assert!(!m.admits(Path::new("tools/outside"), false));
    }

    #[test]
    fn read_cargo_membership_rejects_members_that_is_a_bare_string() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("Cargo.toml"), "[workspace]\nmembers = \"crates/*\"\n").unwrap();
        let err = read_cargo_membership(dir.path()).err().unwrap();
        assert!(
            matches!(&err, LocateError::InvalidMembership { path, message } if path.ends_with("Cargo.toml") && message.contains("workspace.members")),
            "{err:?}"
        );
    }

    #[test]
    fn read_cargo_membership_rejects_exclude_that_is_a_bare_string() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/*\"]\nexclude = \"crates/scratch-example\"\n",
        )
        .unwrap();
        let err = read_cargo_membership(dir.path()).err().unwrap();
        assert!(
            matches!(&err, LocateError::InvalidMembership { message, .. } if message.contains("workspace.exclude")),
            "{err:?}"
        );
    }

    #[test]
    fn read_cargo_membership_rejects_a_non_string_entry_and_an_uncompilable_glob() {
        let dir = tempdir().unwrap();
        for members in ["[\"crates/*\", 42]", "[\"crates/[unterminated\"]"] {
            std::fs::write(
                dir.path().join("Cargo.toml"),
                format!("[workspace]\nmembers = {members}\n"),
            )
            .unwrap();
            let err = read_cargo_membership(dir.path()).err().unwrap();
            assert!(
                matches!(err, LocateError::InvalidMembership { .. }),
                "{members}: {err:?}"
            );
        }
    }

    #[test]
    fn read_cargo_membership_rejects_a_workspace_that_is_not_a_table() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("Cargo.toml"), "workspace = \"crates/*\"\n").unwrap();
        let err = read_cargo_membership(dir.path()).err().unwrap();
        assert!(matches!(err, LocateError::InvalidMembership { .. }), "{err:?}");
    }

    #[test]
    fn read_cargo_membership_reports_a_manifest_that_cannot_be_read() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("Cargo.toml"), b"[workspace]\nmembers = [\"caf\xe9\"]\n").unwrap();
        let err = read_cargo_membership(dir.path()).err().unwrap();
        assert!(matches!(err, LocateError::ManifestReadError { .. }), "{err:?}");
    }

    #[test]
    fn read_cargo_membership_detects_hybrid_root_and_exempts_it_from_exclude() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"root-crate\"\nversion = \"0.1.0\"\n\n[workspace]\nmembers = [\"crates/*\"]\nexclude = [\".\"]\n",
        )
        .unwrap();
        let m = read_cargo_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("."), true));
    }

    #[test]
    fn read_cargo_membership_admits_all_when_workspace_table_absent_but_file_exists() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"solo\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        let m = read_cargo_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("crates/anything"), false));
    }

    #[test]
    fn read_cargo_membership_rejects_a_root_toml_that_is_unparseable() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("Cargo.toml"), "[workspace\nmembers = [\n").unwrap();
        let err = read_cargo_membership(dir.path()).err().unwrap();
        assert!(
            matches!(&err, LocateError::ManifestParseError { path, .. } if path.ends_with("Cargo.toml")),
            "{err:?}"
        );
    }

    #[test]
    fn read_cargo_membership_honors_exclude_when_no_members_key_present() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[workspace]\nexclude = [\"crates/foo\"]\n",
        )
        .unwrap();
        let m = read_cargo_membership(dir.path()).unwrap();
        assert!(!m.admits(Path::new("crates/foo"), false));
        assert!(m.admits(Path::new("crates/kept"), false));
    }

    #[test]
    fn read_cargo_membership_members_array_honors_negated_pattern() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/*\", \"!crates/excluded-one\"]\n",
        )
        .unwrap();
        let m = read_cargo_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("crates/kept"), false));
        assert!(!m.admits(Path::new("crates/excluded-one"), false));
    }

    #[test]
    fn read_cargo_membership_empty_members_array_admits_nothing() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("Cargo.toml"), "[workspace]\nmembers = []\n").unwrap();
        let m = read_cargo_membership(dir.path()).unwrap();
        assert!(!m.admits(Path::new("crates/anything"), false));
    }
}

mod npm_membership_tests {
    use super::super::*;
    use std::path::Path;
    use tempfile::tempdir;

    #[test]
    fn read_npm_membership_admits_all_when_no_package_json_file_exists() {
        let dir = tempdir().unwrap();
        let m = read_npm_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("packages/anything"), false));
    }

    #[test]
    fn read_npm_membership_admits_all_when_package_json_present_but_no_workspaces_field() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("package.json"), r#"{"name": "root"}"#).unwrap();
        let m = read_npm_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("packages/anything"), false));
    }

    #[test]
    fn read_npm_membership_honors_well_formed_package_json_workspaces() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("package.json"), r#"{"workspaces": ["packages/*"]}"#).unwrap();
        let m = read_npm_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("packages/kept"), false));
        assert!(!m.admits(Path::new("tools/outside"), false));
    }

    #[test]
    fn read_npm_membership_empty_workspaces_array_admits_nothing() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("package.json"), r#"{"workspaces": []}"#).unwrap();
        let m = read_npm_membership(dir.path()).unwrap();
        assert!(!m.admits(Path::new("packages/anything"), false));
    }

    #[test]
    fn read_npm_membership_prefers_pnpm_packages_over_package_json_workspaces() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("package.json"), r#"{"workspaces": ["packages/*"]}"#).unwrap();
        std::fs::write(dir.path().join("pnpm-workspace.yaml"), "packages:\n  - \"tools/*\"\n").unwrap();
        let m = read_npm_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("tools/x"), false));
        assert!(!m.admits(Path::new("packages/y"), false));
    }

    #[test]
    fn read_npm_membership_pnpm_empty_packages_list_admits_nothing() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("pnpm-workspace.yaml"), "packages: []\n").unwrap();
        let m = read_npm_membership(dir.path()).unwrap();
        assert!(!m.admits(Path::new("packages/anything"), false));
    }

    #[test]
    fn read_npm_membership_rejects_a_top_level_that_is_not_a_mapping_or_object() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("pnpm-workspace.yaml"), "- packages/*\n").unwrap();
        let err = read_npm_membership(dir.path()).err().unwrap();
        assert!(matches!(err, LocateError::InvalidMembership { .. }), "{err:?}");
        std::fs::remove_file(dir.path().join("pnpm-workspace.yaml")).unwrap();

        std::fs::write(dir.path().join("package.json"), "[]").unwrap();
        let err = read_npm_membership(dir.path()).err().unwrap();
        assert!(matches!(err, LocateError::InvalidMembership { .. }), "{err:?}");
    }

    #[test]
    fn read_npm_membership_rejects_workspaces_that_is_null_or_an_object_without_packages() {
        let dir = tempdir().unwrap();
        for workspaces in ["null", r#"{"nohoist": ["**/x"]}"#] {
            std::fs::write(
                dir.path().join("package.json"),
                format!(r#"{{"workspaces": {workspaces}}}"#),
            )
            .unwrap();
            let err = read_npm_membership(dir.path()).err().unwrap();
            assert!(
                matches!(err, LocateError::InvalidMembership { .. }),
                "{workspaces}: {err:?}"
            );
        }
    }

    #[test]
    fn read_npm_membership_rejects_a_malformed_pnpm_yaml() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("pnpm-workspace.yaml"), "packages: [\"packages/*\"\n").unwrap();
        let err = read_npm_membership(dir.path()).err().unwrap();
        assert!(
            matches!(&err, LocateError::ManifestParseError { path, .. } if path.ends_with("pnpm-workspace.yaml")),
            "{err:?}"
        );
    }

    #[test]
    fn read_npm_membership_rejects_a_malformed_pnpm_yaml_even_when_package_json_has_workspaces() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("package.json"), r#"{"workspaces": ["packages/*"]}"#).unwrap();
        std::fs::write(dir.path().join("pnpm-workspace.yaml"), "packages: [\"packages/*\"\n").unwrap();
        let err = read_npm_membership(dir.path()).err().unwrap();
        assert!(matches!(err, LocateError::ManifestParseError { .. }), "{err:?}");
    }

    #[test]
    fn read_npm_membership_admits_all_when_pnpm_yaml_has_zero_documents() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("pnpm-workspace.yaml"), "# no packages here\n").unwrap();
        let m = read_npm_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("packages/anything"), false));
    }

    #[test]
    fn read_npm_membership_admits_all_when_pnpm_packages_key_is_missing_and_rejects_a_scalar() {
        let dir_missing = tempdir().unwrap();
        std::fs::write(dir_missing.path().join("pnpm-workspace.yaml"), "other_key: true\n").unwrap();
        let m_missing = read_npm_membership(dir_missing.path()).unwrap();
        assert!(m_missing.admits(Path::new("packages/anything"), false));

        let dir_wrong_type = tempdir().unwrap();
        std::fs::write(
            dir_wrong_type.path().join("pnpm-workspace.yaml"),
            "packages: \"packages/*\"\n",
        )
        .unwrap();
        let err = read_npm_membership(dir_wrong_type.path()).err().unwrap();
        assert!(matches!(err, LocateError::InvalidMembership { .. }), "{err:?}");
    }

    #[test]
    fn read_npm_membership_rejects_workspaces_that_is_a_bare_string() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("package.json"), r#"{"workspaces": "packages/*"}"#).unwrap();
        let err = read_npm_membership(dir.path()).err().unwrap();
        assert!(
            matches!(&err, LocateError::InvalidMembership { path, .. } if path.ends_with("package.json")),
            "{err:?}"
        );
    }

    #[test]
    fn read_npm_membership_reads_yarn_classic_object_workspaces() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"workspaces": {"packages": ["packages/*"], "nohoist": ["**/x"]}}"#,
        )
        .unwrap();
        let m = read_npm_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("packages/kept"), false));
        assert!(!m.admits(Path::new("tools/outside"), false));
    }

    #[test]
    fn read_npm_membership_reads_a_package_json_that_starts_with_a_byte_order_mark() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            "\u{FEFF}{\"workspaces\": [\"packages/*\"]}",
        )
        .unwrap();
        let m = read_npm_membership(dir.path()).unwrap();
        assert!(!m.admits(Path::new("tools/outside"), false));
    }

    #[test]
    fn read_npm_membership_rejects_a_workspaces_array_with_a_non_string_entry() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("package.json"), r#"{"workspaces": ["packages/*", 42]}"#).unwrap();
        let err = read_npm_membership(dir.path()).err().unwrap();
        assert!(matches!(err, LocateError::InvalidMembership { .. }), "{err:?}");
    }

    #[test]
    fn read_npm_membership_rejects_a_pnpm_packages_sequence_with_a_non_string_element() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("pnpm-workspace.yaml"), "packages:\n  - \"a\"\n  - 42\n").unwrap();
        let err = read_npm_membership(dir.path()).err().unwrap();
        assert!(matches!(err, LocateError::InvalidMembership { .. }), "{err:?}");
    }

    #[test]
    fn read_npm_membership_rejects_a_root_package_json_with_invalid_syntax() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("package.json"), "{\"workspaces\": [\"packages/*\"],}").unwrap();
        let err = read_npm_membership(dir.path()).err().unwrap();
        assert!(
            matches!(&err, LocateError::ManifestParseError { path, .. } if path.ends_with("package.json")),
            "{err:?}"
        );
    }

    #[test]
    fn read_npm_membership_package_json_workspaces_honors_negated_pattern() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"workspaces": ["packages/*", "!packages/excluded-one"]}"#,
        )
        .unwrap();
        let m = read_npm_membership(dir.path()).unwrap();
        assert!(
            m.admits(Path::new("packages/kept"), false),
            "a package not named by the negative pattern must remain a workspace member"
        );
        assert!(
            !m.admits(Path::new("packages/excluded-one"), false),
            "a `!`-prefixed workspaces entry must exclude the package, not be silently ignored"
        );
    }

    #[test]
    fn read_npm_membership_pnpm_packages_honors_negated_pattern() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("pnpm-workspace.yaml"),
            "packages:\n  - \"packages/*\"\n  - \"!packages/excluded-one\"\n",
        )
        .unwrap();
        let m = read_npm_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("packages/kept"), false));
        assert!(!m.admits(Path::new("packages/excluded-one"), false));
    }

    #[test]
    fn read_npm_membership_hybrid_root_is_admitted_even_when_workspaces_glob_does_not_match_root() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"name": "root-package", "workspaces": ["packages/*"]}"#,
        )
        .unwrap();
        let m = read_npm_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("."), true));
    }
}

mod glob_tests {
    use super::super::*;
    use std::path::Path;

    #[test]
    fn build_globset_rejects_an_invalid_entry_instead_of_skipping_it() {
        let entries = vec!["crates/kept-example".to_string(), "crates/[unterminated".to_string()];
        assert!(build_globset(&entries).is_err());
    }

    #[test]
    fn build_globset_rejects_a_list_of_only_invalid_entries() {
        assert!(build_globset(&["crates/[unterminated".to_string()]).is_err());
    }

    #[test]
    fn build_globset_literal_separator_true_means_star_does_not_cross_slash_but_double_star_does() {
        let single_star = build_globset(&["crates/*".to_string()]).unwrap();
        assert!(single_star.is_match(Path::new("crates/a")), "* must match one segment");
        assert!(
            !single_star.is_match(Path::new("crates/a/b")),
            "* must NOT cross a path separator -- this is what literal_separator(true) guarantees"
        );

        let double_star = build_globset(&["crates/**".to_string()]).unwrap();
        assert!(
            double_star.is_match(Path::new("crates/a/b")),
            "** must match zero or more full path segments recursively"
        );
    }

    #[test]
    fn build_globset_negated_pattern_excludes_an_otherwise_matching_path() {
        let entries = vec!["packages/*".to_string(), "!packages/excluded-one".to_string()];
        let set = build_globset(&entries).unwrap();
        assert!(
            set.is_match(Path::new("packages/kept")),
            "a package not named by the negative pattern must still match"
        );
        assert!(
            !set.is_match(Path::new("packages/excluded-one")),
            "a leading `!` must exclude an otherwise-matching path, not be ignored"
        );
    }

    #[test]
    fn build_globset_positive_only_list_is_unaffected_by_negation_support() {
        // A pattern list with no `!` entries matches exactly its globs.
        let set = build_globset(&["packages/*".to_string()]).unwrap();
        assert!(set.is_match(Path::new("packages/a")));
        assert!(!set.is_match(Path::new("tools/a")));
    }

    #[test]
    fn build_globset_all_negative_list_matches_nothing() {
        // With no positive pattern at all, there's no baseline set for a
        // negation to carve an exclusion out of -- matches nothing, exactly
        // like real npm/pnpm/Yarn workspace-glob resolution.
        let set = build_globset(&["!packages/anything".to_string()]).unwrap();
        assert!(!set.is_match(Path::new("packages/anything")));
        assert!(!set.is_match(Path::new("packages/something-else")));
    }

    #[test]
    fn build_globset_negation_applies_across_multiple_positive_patterns() {
        let entries = vec![
            "packages/*".to_string(),
            "tools/*".to_string(),
            "!packages/excluded-one".to_string(),
        ];
        let set = build_globset(&entries).unwrap();
        assert!(set.is_match(Path::new("packages/kept")));
        assert!(set.is_match(Path::new("tools/kept")));
        assert!(!set.is_match(Path::new("packages/excluded-one")));
    }
}

mod python_membership_tests {
    use super::super::*;
    use std::path::Path;
    use tempfile::tempdir;

    #[test]
    fn read_python_membership_admits_all_when_no_pyproject_toml_file_exists() {
        let dir = tempdir().unwrap();
        let m = read_python_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("packages/anything"), false));
    }

    #[test]
    fn read_python_membership_honors_well_formed_members_and_exclude() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("pyproject.toml"),
            "[tool.uv.workspace]\nmembers = [\"packages/*\"]\nexclude = [\"packages/examples/demo\"]\n",
        )
        .unwrap();
        let m = read_python_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("packages/kept-example"), false));
        assert!(!m.admits(Path::new("packages/examples/demo"), false));
        assert!(!m.admits(Path::new("tools/outside"), false));
    }

    #[test]
    fn read_python_membership_admits_all_when_workspace_table_absent_but_file_exists() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("pyproject.toml"),
            "[project]\nname = \"solo\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        let m = read_python_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("packages/anything"), false));
    }

    #[test]
    fn read_python_membership_rejects_a_uv_workspace_of_the_wrong_shape() {
        let dir = tempdir().unwrap();
        for workspace in [
            "members = \"packages/*\"",
            "members = [\"packages/*\", 1]",
            "exclude = \"x\"",
        ] {
            std::fs::write(
                dir.path().join("pyproject.toml"),
                format!("[tool.uv.workspace]\n{workspace}\n"),
            )
            .unwrap();
            let err = read_python_membership(dir.path()).err().unwrap();
            assert!(
                matches!(err, LocateError::InvalidMembership { .. }),
                "{workspace}: {err:?}"
            );
        }
    }

    #[test]
    fn read_python_membership_rejects_a_root_toml_that_is_unparseable() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("pyproject.toml"), "[tool.uv.workspace\nmembers = [\n").unwrap();
        let err = read_python_membership(dir.path()).err().unwrap();
        assert!(matches!(err, LocateError::ManifestParseError { .. }), "{err:?}");
    }

    #[test]
    fn read_python_membership_detects_hybrid_root_and_exempts_it_from_exclude() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("pyproject.toml"),
            "[project]\nname = \"root-pkg\"\nversion = \"0.1.0\"\n\n[tool.uv.workspace]\nmembers = [\"packages/*\"]\nexclude = [\".\"]\n",
        )
        .unwrap();
        let m = read_python_membership(dir.path()).unwrap();
        assert!(m.admits(Path::new("."), true));
    }
}
