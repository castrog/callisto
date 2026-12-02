use super::*;

#[test]
fn pre_json_round_trips() {
    let json = r#"{
  "mode": "pre",
  "tag": "next",
  "initialVersions": {
    "foo": "1.0.0"
  },
  "changesets": [
    "cool-dragons-fly"
  ]
}
"#;
    let state = parse_pre_json(json).unwrap();
    assert_eq!(state.tag, "next");
    let written = write_pre_json(&state);
    assert_eq!(written, json);
}

#[test]
fn pre_json_accepts_pep440_initial_versions() {
    // PEP 440 strings such as "0.3.2a1" in initialVersions must parse, or pre-mode is unusable for Python.
    let json = r#"{
  "mode": "pre",
  "tag": "beta",
  "initialVersions": {
    "my-python-pkg": "0.3.2a1"
  },
  "changesets": []
}
"#;
    let state = parse_pre_json(json).unwrap();
    assert_eq!(state.initial_versions().unwrap()["my-python-pkg"].raw(), "0.3.2a1");
}

#[test]
fn pre_json_round_trips_pep440_version() {
    // The PEP 440 initial version string must survive a write → parse cycle
    // unchanged so that pre.json files are idempotent.
    let state = PreState::entering(
        "beta",
        [("pkg".to_string(), {
            crate::Version::parse("1.0.0a1", crate::VersionGrammar::Pep440).unwrap()
        })],
    );
    let written = write_pre_json(&state);
    let reparsed = parse_pre_json(&written).unwrap();
    assert_eq!(reparsed.initial_versions().unwrap()["pkg"].raw(), "1.0.0a1");
}

#[test]
fn baseline_grammars_follow_their_owners_without_changing_the_wire_shape() {
    let json = r#"{"mode":"pre","tag":"beta","initialVersions":{"python":"1.2.3","cargo":"1.2.3","npm":"1.2.3","removed":"1.2.3"},"changesets":[]}"#;
    let mut state = parse_pre_json(json).unwrap();
    let raw_versions =
        IndexMap::from(["python", "cargo", "npm", "removed"].map(|k| (k.to_string(), "1.2.3".to_string())));
    state
        .resolve_initial_versions_from_raw(&raw_versions, |key| match key {
            "python" => Some(Ecosystem::Pypi),
            "cargo" => Some(Ecosystem::Cargo),
            "npm" => Some(Ecosystem::Npm),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        state.initial_versions().unwrap()["python"].grammar(),
        VersionGrammar::Pep440
    );
    for key in ["cargo", "npm", "removed"] {
        assert_eq!(state.initial_versions().unwrap()[key].grammar(), VersionGrammar::SemVer);
    }
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&write_pre_json(&state)).unwrap(),
        serde_json::from_str::<serde_json::Value>(json).unwrap()
    );
}

#[test]
fn baseline_rejects_a_version_valid_only_in_a_different_ecosystem() {
    for (raw, ecosystem) in [("1.2.3-alpha.beta", Ecosystem::Pypi), ("1!2.3rc1", Ecosystem::Cargo)] {
        let mut state = PreState::entering(
            "beta",
            [(
                "package".to_string(),
                Version::parse(raw, VersionGrammar::SemVer)
                    .or_else(|_| Version::parse(raw, VersionGrammar::Pep440))
                    .unwrap(),
            )],
        );
        let raw_versions = IndexMap::from([("package".to_string(), raw.to_string())]);
        let error = state
            .resolve_initial_versions_from_raw(&raw_versions, |_| Some(ecosystem))
            .unwrap_err();
        assert!(
            matches!(error, PreJsonError::InvalidInitialVersion { package, raw: found, source }
            if package == "package" && found == raw && source.grammar == ecosystem.version_grammar())
        );
    }
}

#[test]
fn baseline_validation_uses_original_wire_spelling_after_pep440_fallback() {
    for raw in ["v1.2.3", " 1.2.3 "] {
        let json = serde_json::json!({
            "mode": "pre",
            "tag": "beta",
            "initialVersions": {"pkg": raw},
            "changesets": []
        })
        .to_string();
        let mut state = parse_pre_json(&json).unwrap();
        let raw_versions = IndexMap::from([("pkg".to_string(), raw.to_string())]);
        let error = state
            .resolve_initial_versions_from_raw(&raw_versions, |_| Some(Ecosystem::Cargo))
            .unwrap_err();
        assert!(matches!(error, PreJsonError::InvalidInitialVersion { raw: found, .. } if found == raw));
    }
}

/// `PreState::exiting()` is the only public way out of pre-release mode
/// The mode flips to `Exit` and survives a real write -> parse round trip, matching
/// `pre_json_round_trips`'s style for the "pre" mode above.
#[test]
fn pre_state_exiting_flips_mode_and_round_trips_as_exit() {
    let state = PreState::entering(
        "next",
        [(
            "foo".to_string(),
            Version::parse("1.0.0", VersionGrammar::SemVer).unwrap(),
        )],
    );
    assert_eq!(state.mode, PreMode::Pre);

    let exited = state.exiting();
    assert_eq!(exited.mode, PreMode::Exit);

    let written = write_pre_json(&exited);
    assert!(
        written.contains("\"mode\": \"exit\""),
        "written pre.json must serialize mode as \"exit\", got:\n{written}"
    );

    let reparsed = parse_pre_json(&written).unwrap();
    assert_eq!(reparsed.mode, PreMode::Exit);
}

#[test]
fn parse_pre_json_rejects_non_object_json() {
    let err = parse_pre_json("[1, 2, 3]").unwrap_err();
    assert!(
        matches!(err, PreJsonError::Malformed { ref message } if message == "expected a JSON object"),
        "expected Malformed{{\"expected a JSON object\"}}, got {err:?}"
    );
}

#[test]
fn parse_pre_json_rejects_unrecognized_mode_string() {
    let json = r#"{"mode": "paused", "tag": "next", "initialVersions": {}, "changesets": []}"#;
    let err = parse_pre_json(json).unwrap_err();
    assert!(
        matches!(err, PreJsonError::InvalidMode { ref found } if found == "paused"),
        "expected InvalidMode{{\"paused\"}}, got {err:?}"
    );
}

#[test]
fn parse_pre_json_rejects_initial_version_that_is_neither_semver_nor_pep440() {
    let json = r#"{"mode": "pre", "tag": "next", "initialVersions": {"pkg": "not-a-version"}, "changesets": []}"#;
    let err = parse_pre_json(json).unwrap_err();
    assert!(
        matches!(err, PreJsonError::InvalidInitialVersion { ref package, ref raw, .. } if package == "pkg" && raw == "not-a-version"),
        "expected InvalidInitialVersion{{package: \"pkg\", raw: \"not-a-version\"}}, got {err:?}"
    );
}

/// Spec: rewriting a CRLF `pre.json` must keep CRLF, the same fingerprinting contract as the manifest editors.
#[test]
fn write_pre_json_preserving_keeps_crlf() {
    let existing = "{\r\n  \"mode\": \"pre\",\r\n  \"tag\": \"beta\",\r\n  \"initialVersions\": {},\r\n  \"changesets\": []\r\n}\r\n";
    let state = parse_pre_json(existing).unwrap();

    let rewritten = write_pre_json_preserving(&state, existing);

    assert!(
        rewritten.contains("\r\n"),
        "expected CRLF preserved, got: {rewritten:?}"
    );
    assert!(
        !rewritten.replace("\r\n", "").contains('\n'),
        "no bare LF should remain: {rewritten:?}"
    );
}

/// Spec: a tab-indented `pre.json` must be rewritten with tabs, not the default 2-space indent.
#[test]
fn write_pre_json_preserving_keeps_tab_indent() {
    let existing =
        "{\n\t\"mode\": \"pre\",\n\t\"tag\": \"beta\",\n\t\"initialVersions\": {},\n\t\"changesets\": []\n}\n";
    let state = parse_pre_json(existing).unwrap();

    let rewritten = write_pre_json_preserving(&state, existing);

    assert!(
        rewritten.lines().any(|l| l.starts_with('\t')),
        "expected tab indent preserved, got: {rewritten:?}"
    );
}

/// Spec: a BOM-prefixed `pre.json` must be rewritten with the BOM kept.
#[test]
fn write_pre_json_preserving_keeps_bom() {
    let existing =
        "\u{FEFF}{\n  \"mode\": \"pre\",\n  \"tag\": \"beta\",\n  \"initialVersions\": {},\n  \"changesets\": []\n}\n";
    let state = parse_pre_json(existing).unwrap();

    let rewritten = write_pre_json_preserving(&state, existing);

    assert!(
        rewritten.starts_with('\u{FEFF}'),
        "expected BOM preserved, got: {rewritten:?}"
    );
    // The BOM-stripped body must still parse back to the same state.
    let reparsed = parse_pre_json(&rewritten).unwrap();
    assert_eq!(reparsed, state);
}

const V3_JSON: &str = "{\n  \"mode\": \"pre\",\n  \"tag\": \"next\"\n}\n";

#[test]
fn v3_pre_json_parses_without_baseline_or_id_list() {
    let state = parse_pre_json(V3_JSON).unwrap();
    assert_eq!(state.shape(), PreStateShape::V3);
    assert_eq!(state.tag, "next");
    assert!(state.initial_versions().is_none());
    assert!(state.changesets().is_none());
}

#[test]
fn v3_pre_json_round_trips_as_mode_and_tag_only() {
    let state = parse_pre_json(V3_JSON).unwrap();
    assert_eq!(write_pre_json(&state), V3_JSON);
    assert_eq!(write_pre_json_preserving(&state, V3_JSON), V3_JSON);
}

#[test]
fn v2_pre_json_reports_v2_shape() {
    let state = parse_pre_json(r#"{"mode":"pre","tag":"a","initialVersions":{},"changesets":[]}"#).unwrap();
    assert_eq!(state.shape(), PreStateShape::V2);
    assert_eq!(PreState::entering("a", []).shape(), PreStateShape::V2);
}

#[test]
fn unknown_keys_survive_a_rewrite_in_original_order() {
    for json in [
        r#"{"mode":"pre","tag":"a","zeta":1,"alpha":{"k":[true]}}"#,
        r#"{"mode":"pre","tag":"a","initialVersions":{},"zeta":1,"changesets":[],"alpha":{"k":[true]}}"#,
    ] {
        let state = parse_pre_json(json).unwrap();
        let written = write_pre_json(&state);
        let value: serde_json::Value = serde_json::from_str(&written).unwrap();
        assert_eq!(value["zeta"], 1);
        assert_eq!(value["alpha"]["k"][0], true);
        assert!(written.find("\"zeta\"").unwrap() < written.find("\"alpha\"").unwrap());
        assert_eq!(parse_pre_json(&written).unwrap(), state);
    }
}

#[test]
fn a_rewrite_keeps_the_files_own_key_order() {
    let json = "{\n  \"zeta\": 1,\n  \"tag\": \"a\",\n  \"mode\": \"pre\"\n}\n";
    let state = parse_pre_json(json).unwrap();
    assert_eq!(write_pre_json_preserving(&state, json), json);
}

#[test]
fn half_v3_files_are_rejected() {
    let only_baseline = r#"{"mode":"pre","tag":"a","initialVersions":{}}"#;
    assert!(matches!(
        parse_pre_json(only_baseline).unwrap_err(),
        PreJsonError::MissingField { field: "changesets" }
    ));
    let only_ids = r#"{"mode":"pre","tag":"a","changesets":[]}"#;
    assert!(matches!(
        parse_pre_json(only_ids).unwrap_err(),
        PreJsonError::MissingField {
            field: "initialVersions"
        }
    ));
}

#[test]
fn exiting_a_v3_state_writes_v3() {
    let exited = parse_pre_json(V3_JSON).unwrap().exiting();
    assert_eq!(exited.shape(), PreStateShape::V3);
    let written = write_pre_json(&exited);
    assert_eq!(written, "{\n  \"mode\": \"exit\",\n  \"tag\": \"next\"\n}\n");
}

#[test]
fn v3_rewrite_keeps_bom_crlf_and_tab_indent() {
    let existing = "\u{FEFF}{\r\n\t\"mode\": \"pre\",\r\n\t\"tag\": \"next\"\r\n}\r\n";
    let state = parse_pre_json(existing).unwrap();
    assert_eq!(write_pre_json_preserving(&state, existing), existing);
}

#[test]
fn a_qualified_baseline_key_decodes_with_its_ecosystem() {
    let state = PreState::entering(
        "beta",
        [(
            "pypi/example".to_string(),
            Version::parse_for_ecosystem("1.2.3", Ecosystem::Pypi).unwrap(),
        )],
    );
    let reparsed = parse_pre_json(&write_pre_json(&state)).unwrap();
    assert_eq!(
        reparsed.initial_versions().unwrap()["pypi/example"].grammar(),
        VersionGrammar::Pep440
    );

    let json = r#"{"mode":"pre","tag":"beta","initialVersions":{"cargo/pkg":"1.0rc1"},"changesets":[]}"#;
    let error = parse_pre_json(json).unwrap_err();
    assert!(
        matches!(&error, PreJsonError::InvalidInitialVersion { package, source, .. }
            if package == "cargo/pkg" && source.grammar == VersionGrammar::SemVer),
        "{error}"
    );
}
