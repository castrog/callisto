use super::*;
use std::str::FromStr;

#[test]
fn parses_lowercase_variants() {
    assert_eq!(Severity::from_str("major").unwrap(), Severity::Major);
    assert_eq!(Severity::from_str("minor").unwrap(), Severity::Minor);
    assert_eq!(Severity::from_str("patch").unwrap(), Severity::Patch);
    assert_eq!(Severity::from_str("none").unwrap(), Severity::None);
}

#[test]
fn parses_case_insensitively() {
    assert_eq!(Severity::from_str("MAJOR").unwrap(), Severity::Major);
    assert_eq!(Severity::from_str("Minor").unwrap(), Severity::Minor);
}

#[test]
fn rejects_unknown_token() {
    let err = Severity::from_str("critical").unwrap_err();
    assert_eq!(err.found, "critical");
}

#[test]
fn displays_lowercase_regardless_of_input_case() {
    assert_eq!(Severity::Major.to_string(), "major");
    assert_eq!(Severity::None.to_string(), "none");
}

#[test]
fn orders_none_patch_minor_major_ascending() {
    assert!(Severity::None < Severity::Patch);
    assert!(Severity::Patch < Severity::Minor);
    assert!(Severity::Minor < Severity::Major);
}

#[test]
fn max_of_mixed_severities_picks_highest() {
    let severities = [Severity::Patch, Severity::None, Severity::Major, Severity::Minor];
    assert_eq!(severities.iter().copied().max().unwrap(), Severity::Major);
}
