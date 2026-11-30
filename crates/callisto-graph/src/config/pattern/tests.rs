use super::*;

/// An ecosystem-prefixed pattern like `"cargo/internal-*"` must match only
/// packages in that ecosystem, not any package with a matching name
/// regardless of ecosystem.
#[test]
fn ecosystem_prefixed_pattern_matches_only_that_ecosystem() {
    let pattern = PackagePattern::parse("cargo/internal-*").expect("valid glob");

    let cargo_pkg = PackageId::parse("cargo:internal-foo").expect("valid package id");
    let npm_pkg = PackageId::parse("npm:internal-foo").expect("valid package id");

    assert!(
        pattern.matches(&cargo_pkg),
        "'cargo/internal-*' must match the Cargo package 'internal-foo'"
    );
    assert!(
        !pattern.matches(&npm_pkg),
        "'cargo/internal-*' must NOT match the npm package 'internal-foo'"
    );
}

/// `eco/glob` must be accepted as an alias of `eco:glob` -- before the
/// fix, `/` was never checked as a separator, so the whole string
/// (`"cargo/foo-*"`) was compiled as one literal glob that could never
/// match a bare package name like `foo-a`.
#[test]
fn slash_separated_pattern_matches_only_that_ecosystem() {
    let pattern = PackagePattern::parse("cargo/foo-*").expect("valid glob");
    let cargo_pkg = PackageId::parse("cargo:foo-a").expect("valid package id");
    let npm_pkg = PackageId::parse("npm:foo-a").expect("valid package id");

    assert!(
        pattern.matches(&cargo_pkg),
        "'cargo/foo-*' must match the Cargo package 'foo-a'"
    );
    assert!(
        !pattern.matches(&npm_pkg),
        "'cargo/foo-*' must not match the npm package 'foo-a'"
    );
}
