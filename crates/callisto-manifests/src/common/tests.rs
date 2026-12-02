use super::*;

#[test]
fn is_bare_semver_accepts_three_part_numeric() {
    assert!(is_bare_semver("1.2.3"));
    assert!(is_bare_semver("0.0.0"));
}

#[test]
fn is_bare_semver_rejects_non_digit_start() {
    assert!(!is_bare_semver("^1.2.3"));
    assert!(!is_bare_semver("a.b.c"));
    assert!(!is_bare_semver(""));
}

#[test]
fn is_bare_semver_rejects_wrong_part_count() {
    assert!(!is_bare_semver("1.2"));
    assert!(!is_bare_semver("1.2.3.4"));
    assert!(!is_bare_semver("1"));
}

#[test]
fn is_bare_semver_rejects_prerelease_suffix() {
    // A prerelease suffix on the patch segment (e.g. "3-beta") plus its
    // own dot-separated identifier pushes the split count to 4, so this
    // is correctly rejected as "not bare".
    assert!(!is_bare_semver("1.2.3-beta.1"));
}

#[test]
fn split_single_operator_prefix_recognizes_all_operators() {
    assert_eq!(split_single_operator_prefix("^1.2.3"), ("^", "1.2.3"));
    assert_eq!(split_single_operator_prefix("~1.2.3"), ("~", "1.2.3"));
    assert_eq!(split_single_operator_prefix(">=1.2.3"), (">=", "1.2.3"));
    assert_eq!(split_single_operator_prefix(">1.2.3"), (">", "1.2.3"));
    assert_eq!(split_single_operator_prefix("<=1.2.3"), ("<=", "1.2.3"));
    assert_eq!(split_single_operator_prefix("<1.2.3"), ("<", "1.2.3"));
    assert_eq!(split_single_operator_prefix("=1.2.3"), ("=", "1.2.3"));
}

#[test]
fn split_single_operator_prefix_no_operator_returns_empty_prefix() {
    assert_eq!(split_single_operator_prefix("1.2.3"), ("", "1.2.3"));
}

#[test]
fn split_single_operator_prefix_trims_whitespace() {
    assert_eq!(split_single_operator_prefix("  ^1.2.3  "), ("^", "1.2.3"));
    assert_eq!(split_single_operator_prefix(">=  1.2.3"), (">=", "1.2.3"));
}

#[test]
fn set_scalar_preserving_decor_keeps_existing_comment_on_a_bare_table() {
    let mut doc: toml_edit::DocumentMut = "[package]\nversion = \"0.1.0\" # keep me\n".parse().unwrap();
    let table = doc.get_mut("package").and_then(|p| p.as_table_mut()).unwrap();

    set_scalar_preserving_decor(table, "version", "0.2.0");

    assert_eq!(doc.to_string(), "[package]\nversion = \"0.2.0\" # keep me\n");
}

#[test]
fn set_scalar_preserving_decor_inserts_fresh_entry_when_key_absent_on_a_bare_table() {
    let mut doc: toml_edit::DocumentMut = "[package]\nname = \"pkg\"\n".parse().unwrap();
    let table = doc.get_mut("package").and_then(|p| p.as_table_mut()).unwrap();

    set_scalar_preserving_decor(table, "version", "1.0.0");

    assert_eq!(doc.to_string(), "[package]\nname = \"pkg\"\nversion = \"1.0.0\"\n");
}

/// Same behavior, but through the `Item::as_table_like_mut()` path
/// pyproject.toml's `write_version` uses (a `[project]`/`[tool.poetry]`
/// table is held as an `Item`, not a bare `Table`).
#[test]
fn set_scalar_preserving_decor_keeps_existing_comment_via_item_table_like() {
    let mut doc: toml_edit::DocumentMut = "[project]\nversion = \"0.1.0\" # keep me\n".parse().unwrap();
    let table = doc.get_mut("project").and_then(|p| p.as_table_like_mut()).unwrap();

    set_scalar_preserving_decor(table, "version", "0.2.0");

    assert_eq!(doc.to_string(), "[project]\nversion = \"0.2.0\" # keep me\n");
}

#[test]
fn format_fingerprint_detects_plain_lf_no_bom() {
    let fp = FormatFingerprint::detect("[project]\nversion = \"1.0.0\"\n");
    assert_eq!(
        fp,
        FormatFingerprint {
            has_bom: false,
            line_ending: LineEnding::Lf
        }
    );
}

#[test]
fn format_fingerprint_detects_crlf_no_bom() {
    let fp = FormatFingerprint::detect("[project]\r\nversion = \"1.0.0\"\r\n");
    assert_eq!(
        fp,
        FormatFingerprint {
            has_bom: false,
            line_ending: LineEnding::CrLf
        }
    );
}

#[test]
fn format_fingerprint_detects_bom_with_crlf() {
    let fp = FormatFingerprint::detect("\u{FEFF}[project]\r\nversion = \"1.0.0\"\r\n");
    assert_eq!(
        fp,
        FormatFingerprint {
            has_bom: true,
            line_ending: LineEnding::CrLf
        }
    );
}

#[test]
fn format_fingerprint_detects_bom_with_lf() {
    let fp = FormatFingerprint::detect("\u{FEFF}[project]\nversion = \"1.0.0\"\n");
    assert_eq!(
        fp,
        FormatFingerprint {
            has_bom: true,
            line_ending: LineEnding::Lf
        }
    );
}

#[test]
fn format_fingerprint_apply_round_trips_crlf_and_bom() {
    let fp = FormatFingerprint {
        has_bom: true,
        line_ending: LineEnding::CrLf,
    };
    let rendered = "[project]\nversion = \"1.0.0\"\n";
    assert_eq!(fp.apply(rendered), "\u{FEFF}[project]\r\nversion = \"1.0.0\"\r\n");
}

#[test]
fn format_fingerprint_apply_is_identity_for_plain_lf_no_bom() {
    let fp = FormatFingerprint {
        has_bom: false,
        line_ending: LineEnding::Lf,
    };
    let rendered = "[project]\nversion = \"1.0.0\"\n";
    assert_eq!(fp.apply(rendered), rendered);
}
