use super::*;
use callisto_model::VersionGrammar;

#[test]
fn platform_write_carries_from_field_distinct_from_version() {
    let pw = PlatformWrite {
        manifest: PathBuf::from("platform/package.json"),
        version: Version::parse("1.1.0", VersionGrammar::SemVer).unwrap(),
        from: Version::parse("1.0.0", VersionGrammar::SemVer).unwrap(),
    };
    assert_eq!(pw.from.render(), "1.0.0");
    assert_eq!(pw.version.render(), "1.1.0");
}

#[test]
fn a_plan_releases_exactly_its_bumps() {
    assert_eq!(VersionPlan::default().pending_release(), None);
    let package = PackageId::parse("cargo/pkg").unwrap();
    let plan = VersionPlan {
        bumps: vec![PlannedBump {
            package: package.clone(),
            from: Version::semver(1, 0, 0),
            to: Version::semver(1, 1, 0),
            severity: Severity::Minor,
            governed_by: None,
            trigger: None,
            writes: Vec::new(),
        }],
        ..Default::default()
    };
    let pending = plan.pending_release().unwrap();
    assert_eq!(
        pending.packages().collect::<Vec<_>>(),
        vec![(&package, &Version::semver(1, 1, 0))]
    );
}
