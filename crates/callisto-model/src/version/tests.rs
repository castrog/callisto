use super::*;
use crate::identity::assert_string_wire_schema;
use std::hash::Hash as _;

#[test]
fn only_a_pep440_version_with_an_epoch_has_one() {
    assert_eq!(Version::parse("2!0.4.8", VersionGrammar::Pep440).unwrap().epoch(), 2);
    assert_eq!(Version::parse("0.4.8", VersionGrammar::Pep440).unwrap().epoch(), 0);
    assert_eq!(Version::semver(1, 2, 3).epoch(), 0);
}

#[test]
fn contextual_versions_use_native_grammar_without_fallback() {
    let python = Version::parse_for_ecosystem("1.2.3", Ecosystem::Pypi).unwrap();
    assert_eq!(python.grammar(), VersionGrammar::Pep440);
    assert_eq!(python.render(), "1.2.3");
    for ecosystem in [Ecosystem::Cargo, Ecosystem::Npm] {
        let version = Version::parse_for_ecosystem("1.2.3-beta.1+build.2", ecosystem).unwrap();
        assert_eq!(version.grammar(), VersionGrammar::SemVer);
        assert_eq!(version.render(), "1.2.3-beta.1+build.2");
        assert!(Version::parse_for_ecosystem("1!2.3rc1", ecosystem).is_err());
    }
    assert!(Version::parse_for_ecosystem("1.2.3-alpha.beta", Ecosystem::Pypi).is_err());
    let error = Version::parse_for_ecosystem("1.2.3", Ecosystem::Maven).unwrap_err();
    assert_eq!(error.grammar, VersionGrammar::Maven);
    assert!(error.message.contains("no versioning implementation"));
    let generic: Version = serde_json::from_str(r#""1.2.3""#).unwrap();
    assert_eq!(generic.grammar(), VersionGrammar::SemVer);
}

#[test]
fn version_schema_describes_semver_and_pep440_strings() {
    for (raw, grammar, wire) in [
        ("1.2.3-alpha.1+build.5", VersionGrammar::SemVer, "1.2.3-alpha.1+build.5"),
        ("1.2.3-alpha1", VersionGrammar::Pep440, "1.2.3a1"),
        ("1!2.3.post1.dev2", VersionGrammar::Pep440, "1!2.3.post1.dev2"),
    ] {
        let version = Version::parse(raw, grammar).unwrap();
        assert_string_wire_schema(&version, "Version", wire);
    }
}

#[test]
fn version_req_schema_describes_native_requirement_strings() {
    for (raw, ecosystem, wire) in [
        ("^1.2", Ecosystem::Cargo, "^1.2"),
        ("~1.2.3", Ecosystem::Npm, "~1.2.3"),
        (">=1.0.0A1", Ecosystem::Pypi, ">=1.0.0a1"),
        ("~=1.4.2", Ecosystem::Pypi, "~=1.4.2"),
    ] {
        let requirement = VersionReq::parse(raw, ecosystem).unwrap();
        assert_string_wire_schema(&requirement, "VersionReq", wire);
    }
}

#[test]
fn npm_ranges_match_all_valid_disjunctions_without_changing_wire_spelling() {
    for (range, candidate, expected) in [
        ("^1.0.0 || ^2.0.0", "2.4.0", true),
        ("^1.0.0 || ^2.0.0", "3.0.0", false),
        ("1.2.3", "1.2.4", false),
        ("1.2", "1.2.9", true),
        ("1.2", "1.3.0", false),
    ] {
        let requirement = VersionReq::parse(range, Ecosystem::Npm).unwrap();
        let version = Version::parse(candidate, VersionGrammar::SemVer).unwrap();
        assert_eq!(requirement.matches(&version).unwrap(), expected, "{range}: {candidate}");
        assert_eq!(requirement.render(), range);
    }
    for invalid in ["^1.0.0 ||", "|| ^1.0.0", "^1.0.0 || nonsense"] {
        assert!(VersionReq::parse(invalid, Ecosystem::Npm).is_err(), "{invalid}");
    }
}

/// npm writes the comparators of one range with spaces; they must read as one range, not as an unparseable one.
#[test]
fn npm_space_separated_comparators_form_one_range() {
    for (range, candidate, expected) in [
        (">=1.0.0 <2.0.0", "1.5.0", true),
        (">=1.0.0 <2.0.0", "2.0.0", false),
        (">= 1.0.0 < 2.0.0", "1.9.9", true),
        (">= 1.0.0 < 2.0.0", "0.9.0", false),
        ("  >=1.0.0   <2.0.0  ", "1.2.0", true),
        (">=1.2.3 <2.0.0 || ^3.0.0", "3.1.0", true),
        (">=1.2.3 <2.0.0 || ^3.0.0", "2.5.0", false),
        (">=1.0.0, <2.0.0", "1.5.0", true),
        ("1.0.0 - 2.0.0", "2.0.0", true),
        ("1.0.0 - 2.0.0", "2.0.1", false),
        ("1.0.0 - 2.0.0 || 4.0.0", "4.0.0", true),
    ] {
        let requirement = VersionReq::parse(range, Ecosystem::Npm).unwrap_or_else(|e| panic!("{range}: {e}"));
        let version = Version::parse(candidate, VersionGrammar::SemVer).unwrap();
        assert_eq!(requirement.matches(&version).unwrap(), expected, "{range}: {candidate}");
        assert_eq!(requirement.render(), range, "the wire spelling is kept");
    }
    // A dangling operator, and a hyphen range with a partial version (npm rounds its upper bound up), are refused.
    for invalid in [">=1.0.0 <", "1.0 - 2", "1.0.0 - 2"] {
        assert!(VersionReq::parse(invalid, Ecosystem::Npm).is_err(), "{invalid}");
    }
}

#[test]
fn parses_valid_semver_and_exposes_components() {
    let v = Version::parse("1.2.3", VersionGrammar::SemVer).unwrap();
    assert_eq!(v.grammar(), VersionGrammar::SemVer);
    assert_eq!(v.major(), Some(1));
    assert_eq!(v.minor(), Some(2));
    assert_eq!(v.patch(), Some(3));
    assert!(!v.is_prerelease());
}

#[test]
fn serde_version_roundtrips() {
    let v = Version::parse("1.2.3", VersionGrammar::SemVer).unwrap();
    let json = serde_json::to_string(&v).unwrap();
    assert_eq!(json, "\"1.2.3\"");
    let deserialized: Version = serde_json::from_str(&json).unwrap();
    assert_eq!(v, deserialized);
}

#[test]
fn parses_valid_pep440_and_prerelease() {
    let v = Version::parse("0.3.2a1", VersionGrammar::Pep440).unwrap();
    assert_eq!(v.grammar(), VersionGrammar::Pep440);
    assert_eq!(v.major(), Some(0));
    assert_eq!(v.minor(), Some(3));
    assert_eq!(v.patch(), Some(2));
    assert!(v.is_prerelease());

    let req = VersionReq::parse(">=0.3.0", Ecosystem::Pypi).unwrap();
    assert!(req.matches(&v).unwrap());
}

#[test]
fn pep440_dev_release_is_prerelease() {
    // PEP 440 dev releases (.devN) are pre-release in the sense that they
    // precede the final release and must be finalized before shipping.
    // is_prerelease() must return true for them, not just for alpha/beta/rc.
    let v = Version::parse("1.0.0.dev1", VersionGrammar::Pep440).unwrap();
    assert!(v.is_prerelease(), "1.0.0.dev1 must be considered a pre-release");

    let v2 = Version::parse("2.0.0.dev0", VersionGrammar::Pep440).unwrap();
    assert!(v2.is_prerelease(), "2.0.0.dev0 must be considered a pre-release");
}

#[test]
fn pep440_non_canonical_inputs_normalize_to_equal_versions() {
    let dash = Version::parse("1.0.0-alpha1", VersionGrammar::Pep440).unwrap();
    let underscore = Version::parse("1.0.0_alpha1", VersionGrammar::Pep440).unwrap();
    let canonical = Version::parse("1.0.0a1", VersionGrammar::Pep440).unwrap();

    assert_eq!(dash, canonical);
    assert_eq!(underscore, canonical);

    let mut hasher_dash = std::collections::hash_map::DefaultHasher::new();
    dash.hash(&mut hasher_dash);
    let mut hasher_canonical = std::collections::hash_map::DefaultHasher::new();
    canonical.hash(&mut hasher_canonical);
    assert_eq!(
        std::hash::Hasher::finish(&hasher_dash),
        std::hash::Hasher::finish(&hasher_canonical)
    );
}

/// A genuinely malformed PEP 440 string returns a proper `Err`
/// from the public parse entry point, never a panic.
#[test]
fn pep440_parse_malformed_string_returns_err_not_panic() {
    let result = Version::parse("garbage-not-a-version", VersionGrammar::Pep440);
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert_eq!(err.grammar, VersionGrammar::Pep440);
    assert_eq!(err.raw, "garbage-not-a-version");
}

/// PEP 440 pre-release markers are case-insensitive per the spec
/// (`pep440_rs` normalizes both spellings to the same canonical `a1`
/// form), so `A1` and `a1` parse to equal, identically-rendered versions.
/// Verified empirically, not assumed.
#[test]
fn pep440_prerelease_marker_is_case_insensitive() {
    let upper = Version::parse("1.0.0A1", VersionGrammar::Pep440).unwrap();
    let lower = Version::parse("1.0.0a1", VersionGrammar::Pep440).unwrap();
    assert_eq!(upper, lower);
    assert_eq!(upper.render(), "1.0.0a1");
    assert_eq!(lower.render(), "1.0.0a1");
}

/// Whitespace-padded input. Verified empirically: `pep440_rs`
/// trims surrounding whitespace and accepts the input, normalizing `raw`
/// to the trimmed canonical form; `semver` does not trim and rejects
/// whitespace-padded input with a parse error. The two grammars behave
/// differently here, so both are pinned explicitly.
#[test]
fn pep440_whitespace_padded_input_is_trimmed_and_accepted() {
    let v = Version::parse(" 1.0.0a1 ", VersionGrammar::Pep440).unwrap();
    assert_eq!(v.render(), "1.0.0a1");
}

#[test]
fn semver_whitespace_padded_input_is_rejected() {
    let result = Version::parse(" 1.0.0 ", VersionGrammar::SemVer);
    assert!(result.is_err());
}

/// `Version::deserialize` now mirrors
/// `VersionReq::deserialize`'s multi-grammar fallback (see the doc comment
/// on the `Deserialize` impl): SemVer is tried first since it is the
/// strictest, most unambiguous grammar, and PEP 440 is tried only if
/// SemVer parsing fails. A PEP-440-only version string (e.g. `1.2.3a1`,
/// which SemVer rejects because of the bare `a1` suffix) now round-trips
/// through `Version`'s serde impls and is recovered with
/// `VersionGrammar::Pep440`.
#[test]
fn version_deserialize_falls_back_to_pep440_for_pep440_only_strings() {
    // Valid under PEP 440, but not valid SemVer.
    let pep440_only = Version::parse("1.2.3a1", VersionGrammar::Pep440).unwrap();
    assert_eq!(pep440_only.grammar(), VersionGrammar::Pep440);

    let json = serde_json::to_string(&pep440_only).unwrap();
    assert_eq!(json, "\"1.2.3a1\"");

    let round_tripped: Version = serde_json::from_str(&json).unwrap();
    assert_eq!(round_tripped, pep440_only);
    assert_eq!(round_tripped.grammar(), VersionGrammar::Pep440);
}

#[test]
fn pep440_post_dev_version_is_not_prerelease() {
    // PEP 440 orders 1.2.3.post1.dev1 above 1.2.3, so it is not a prerelease; treating it as one
    // would make bump() finalize down to 1.2.3.
    let v = Version::parse("1.2.3.post1.dev1", VersionGrammar::Pep440).unwrap();
    assert!(
        !v.is_prerelease(),
        "1.2.3.post1.dev1 is above 1.2.3 in PEP 440 and must not be a pre-release"
    );
}

#[test]
fn pep440_version_req_non_canonical_normalizes_for_eq() {
    // Equivalent specifiers written differently must compare equal, or they dedup badly as map keys.
    let upper = VersionReq::parse(">=1.0.0A1", Ecosystem::Pypi).unwrap();
    let lower = VersionReq::parse(">=1.0.0a1", Ecosystem::Pypi).unwrap();
    assert_eq!(
        upper, lower,
        ">=1.0.0A1 and >=1.0.0a1 are the same PEP 440 specifier and must be equal"
    );
}

/// A string that a genuinely malformed value under both grammars still
/// produces a clear parse error, not a panic, and the error surfaces
/// after both attempts have failed.
#[test]
fn version_deserialize_rejects_strings_invalid_under_both_grammars() {
    let json = "\"not-a-version-at-all!!!\"";
    let result: Result<Version, _> = serde_json::from_str(json);
    assert!(result.is_err());
}

/// Residual ambiguity, documented on the `Deserialize` impl: a string
/// that parses successfully under both grammars (e.g. plain
/// `major.minor.patch`) always resolves to `VersionGrammar::SemVer`,
/// since SemVer is tried first. This mirrors the same tradeoff already
/// accepted by `VersionReq::deserialize`'s Cargo/Npm/Pypi fallback chain.
#[test]
fn version_deserialize_prefers_semver_when_string_is_valid_under_both_grammars() {
    let json = "\"1.2.3\"";
    let v: Version = serde_json::from_str(json).unwrap();
    assert_eq!(v.grammar(), VersionGrammar::SemVer);
}

#[test]
fn version_parse_rejects_maven_grammar_as_unimplemented() {
    let err = Version::parse("1.0", VersionGrammar::Maven).unwrap_err();
    assert_eq!(err.grammar, VersionGrammar::Maven);
    assert!(
        err.message.contains("no versioning implementation"),
        "got: {}",
        err.message
    );
}

#[test]
fn version_compare_errors_on_grammar_mismatch() {
    // `Version::compare` errors on mixed grammars, reachable by any caller holding both.
    let semver = Version::parse("1.0.0", VersionGrammar::SemVer).unwrap();
    let pep440 = Version::parse("1.0.0", VersionGrammar::Pep440).unwrap();

    let err = semver.compare(&pep440).unwrap_err();
    assert_eq!(err.left, VersionGrammar::SemVer);
    assert_eq!(err.right, VersionGrammar::Pep440);
    assert_eq!(semver.partial_compare(&pep440), None);
}

#[test]
fn version_req_parse_rejects_malformed_semver_and_pep440_requirements() {
    let err = VersionReq::parse("not a valid range!!!", Ecosystem::Cargo).unwrap_err();
    assert_eq!(err.grammar, VersionGrammar::SemVer);

    let err = VersionReq::parse("===not-valid===", Ecosystem::Pypi).unwrap_err();
    assert_eq!(err.grammar, VersionGrammar::Pep440);
}

#[test]
fn version_req_parse_rejects_maven_grammar_as_unimplemented() {
    let err = VersionReq::parse("1.0", Ecosystem::Maven).unwrap_err();
    assert_eq!(err.grammar, VersionGrammar::Maven);
    assert!(err.message.contains("not implemented"), "got: {}", err.message);
}

#[test]
fn version_req_matches_errors_on_grammar_mismatch() {
    let semver_req = VersionReq::parse("^1.0", Ecosystem::Cargo).unwrap();
    let pep440_version = Version::parse("1.0.0", VersionGrammar::Pep440).unwrap();

    let err = semver_req.matches(&pep440_version).unwrap_err();
    assert_eq!(err.left, VersionGrammar::SemVer);
    assert_eq!(err.right, VersionGrammar::Pep440);
}

#[test]
fn version_req_ecosystem_returns_the_parsing_ecosystem() {
    let req = VersionReq::parse("^1.0", Ecosystem::Npm).unwrap();
    assert_eq!(req.ecosystem(), Ecosystem::Npm);
}

#[test]
fn version_req_serializes_and_round_trips_through_deserialize() {
    let req = VersionReq::parse("^1.0", Ecosystem::Cargo).unwrap();
    let json = serde_json::to_string(&req).unwrap();
    assert_eq!(json, "\"^1.0\"");

    let reparsed: VersionReq = serde_json::from_str(&json).unwrap();
    assert_eq!(reparsed.render(), "^1.0");
}

#[test]
fn version_req_deserialize_falls_back_through_npm_and_pypi_when_not_valid_cargo_semver() {
    // A range using PEP 440's compatible-release operator is not valid
    // Cargo/Npm SemVer syntax, exercising VersionReq::deserialize's
    // fallback all the way to its final Pypi attempt.
    let json = "\"~=1.4.2\"";
    let req: VersionReq = serde_json::from_str(json).unwrap();
    assert_eq!(req.ecosystem(), Ecosystem::Pypi);
}

#[test]
fn version_req_deserialize_rejects_strings_invalid_under_every_ecosystem() {
    let json = "\"not a version requirement!!!\"";
    let result: Result<VersionReq, _> = serde_json::from_str(json);
    assert!(result.is_err());
}
