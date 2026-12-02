use crate::Ecosystem;

use super::super::test_support::native_versions;
use super::*;
use crate::release::*;

/// `rename_all` on an internally-tagged enum only renames the `kind`
/// discriminant, never fields inside a variant -- the exact gap that
/// shipped `ReleasePrActionV1`'s snake_case `pull_request_number` to
/// production (see `.changeset/fix-release-pr-action-camel-case.md`).
/// `ReleaseInclusionReason` had the identical gap.
#[test]
fn inclusion_reason_variant_fields_serialize_as_camel_case() {
    let fixed = ReleaseInclusionReason::FixedGroup {
        group_id: "workspace".to_string(),
    };
    let value = serde_json::to_value(&fixed).unwrap();
    assert_eq!(value["kind"], "fixedGroup");
    assert_eq!(value["groupId"], "workspace");
    assert!(value.get("group_id").is_none());

    let linked = ReleaseInclusionReason::LinkedGroup {
        group_id: "demo".to_string(),
    };
    let value = serde_json::to_value(&linked).unwrap();
    assert_eq!(value["kind"], "linkedGroup");
    assert_eq!(value["groupId"], "demo");

    let cascade = ReleaseInclusionReason::Cascade {
        from: ReleasePackageId::new(Ecosystem::Cargo, "upstream").unwrap(),
        edge_kind: "peer".to_string(),
    };
    let value = serde_json::to_value(&cascade).unwrap();
    assert_eq!(value["kind"], "cascade");
    assert_eq!(value["edgeKind"], "peer");
    assert!(value.get("edge_kind").is_none());

    let policy = ReleaseInclusionReason::PreReleasePolicy {
        policy_id: "beta".to_string(),
    };
    let value = serde_json::to_value(&policy).unwrap();
    assert_eq!(value["kind"], "preReleasePolicy");
    assert_eq!(value["policyId"], "beta");
}

#[test]
fn durable_decisions_decode_native_versions() {
    for (ecosystem, raw) in native_versions() {
        let decision = ReleaseDecisionV1::new(vec![ReleaseDecisionEntry {
            package: ReleasePackageId::new(ecosystem, "example").unwrap(),
            target_version: Version::parse_for_ecosystem(raw, ecosystem).unwrap(),
            reasons: vec![ReleaseInclusionReason::Cascade {
                from: ReleasePackageId::parse("npm/upstream").unwrap(),
                edge_kind: "runtime".to_string(),
            }],
        }])
        .unwrap();
        let serialized = serde_json::to_value(&decision).unwrap();
        assert_eq!(serialized["entries"][0]["targetVersion"], raw);
        let decoded: ReleaseDecisionV1 = serde_json::from_value(serialized.clone()).unwrap();
        assert_eq!(decoded.entries, decision.entries);
        assert_eq!(serde_json::to_value(decoded).unwrap(), serialized);
    }
}

#[test]
fn decision_rejects_divergent_target_versions_within_a_fixed_group() {
    let a = ReleasePackageId::parse("cargo/crate-a").unwrap();
    let b = ReleasePackageId::parse("cargo/crate-b").unwrap();
    let entries = vec![
        ReleaseDecisionEntry {
            package: a,
            target_version: Version::semver(1, 1, 0),
            reasons: vec![ReleaseInclusionReason::FixedGroup {
                group_id: "demo".to_string(),
            }],
        },
        ReleaseDecisionEntry {
            package: b,
            target_version: Version::semver(1, 2, 0),
            reasons: vec![ReleaseInclusionReason::FixedGroup {
                group_id: "demo".to_string(),
            }],
        },
    ];
    assert!(matches!(
        ReleaseDecisionV1::new(entries),
        Err(ReleaseDecisionError::DivergentGroupTarget { group_id, .. }) if group_id == "demo"
    ));
}

#[test]
fn decision_rejects_divergent_target_versions_within_a_linked_group() {
    let a = ReleasePackageId::parse("cargo/crate-a").unwrap();
    let b = ReleasePackageId::parse("npm/crate-b").unwrap();
    let entries = vec![
        ReleaseDecisionEntry {
            package: a,
            target_version: Version::semver(2, 0, 0),
            reasons: vec![ReleaseInclusionReason::LinkedGroup {
                group_id: "linked-demo".to_string(),
            }],
        },
        ReleaseDecisionEntry {
            package: b,
            target_version: Version::semver(2, 0, 1),
            reasons: vec![ReleaseInclusionReason::LinkedGroup {
                group_id: "linked-demo".to_string(),
            }],
        },
    ];
    assert!(matches!(
        ReleaseDecisionV1::new(entries),
        Err(ReleaseDecisionError::DivergentGroupTarget { group_id, .. }) if group_id == "linked-demo"
    ));
}

#[test]
fn decision_accepts_agreeing_target_versions_within_a_fixed_group() {
    let a = ReleasePackageId::parse("cargo/crate-a").unwrap();
    let b = ReleasePackageId::parse("cargo/crate-b").unwrap();
    let entries = vec![
        ReleaseDecisionEntry {
            package: a,
            target_version: Version::semver(1, 1, 0),
            reasons: vec![ReleaseInclusionReason::FixedGroup {
                group_id: "demo".to_string(),
            }],
        },
        ReleaseDecisionEntry {
            package: b,
            target_version: Version::semver(1, 1, 0),
            reasons: vec![ReleaseInclusionReason::FixedGroup {
                group_id: "demo".to_string(),
            }],
        },
    ];
    assert!(ReleaseDecisionV1::new(entries).is_ok());
}

/// The digest-validating `Deserialize` impl calls `new()` internally, so
/// a hand-crafted (but internally digest-consistent) decision claiming
/// divergent group targets must be rejected the same way a freshly
/// derived one is -- this is the path a merge-commit verifier reading a
/// committed decision file actually exercises, not just direct
/// `ReleaseDecisionV1::new()` calls from a version plan.
#[test]
fn decision_deserialization_rejects_divergent_group_targets_even_with_a_self_consistent_digest() {
    let a = ReleasePackageId::parse("cargo/crate-a").unwrap();
    let b = ReleasePackageId::parse("cargo/crate-b").unwrap();
    let entries = vec![
        ReleaseDecisionEntry {
            package: a,
            target_version: Version::semver(1, 1, 0),
            reasons: vec![ReleaseInclusionReason::FixedGroup {
                group_id: "demo".to_string(),
            }],
        },
        ReleaseDecisionEntry {
            package: b,
            target_version: Version::semver(1, 2, 0),
            reasons: vec![ReleaseInclusionReason::FixedGroup {
                group_id: "demo".to_string(),
            }],
        },
    ];
    // Hand-compute a digest matching this exact (invalid) entry set, so
    // the failure below is provably the group-divergence check and not
    // just the pre-existing digest-mismatch guard.
    let digest = decision_digest(&entries, &[]);
    let wire = serde_json::json!({
        "schemaVersion": ReleaseDecisionV1::SCHEMA_VERSION,
        "entries": entries,
        "consumedChangesets": [],
        "digest": digest,
    });
    let result: Result<ReleaseDecisionV1, _> = serde_json::from_value(wire);
    assert!(
        result.is_err(),
        "expected divergent group targets to be rejected on deserialize"
    );
}

#[test]
fn a_decision_schema_other_than_the_written_one_is_unsupported() {
    assert_eq!(
        serde_json::to_value(ReleaseInclusionReason::UnreleasedVersion).unwrap(),
        serde_json::json!({ "kind": "unreleasedVersion" })
    );
    let decision = ReleaseDecisionV1::new(vec![ReleaseDecisionEntry {
        package: ReleasePackageId::new(Ecosystem::Cargo, "demo").unwrap(),
        target_version: Version::semver(1, 0, 0),
        reasons: vec![ReleaseInclusionReason::UnreleasedVersion],
    }])
    .unwrap();
    let mut wire = serde_json::to_value(&decision).unwrap();
    assert_eq!(
        serde_json::from_value::<ReleaseDecisionV1>(wire.clone()).unwrap(),
        decision
    );
    for schema in [1, 2, ReleaseDecisionV1::SCHEMA_VERSION + 1] {
        wire["schemaVersion"] = serde_json::json!(schema);
        // An older build wrote no `consumedChangesets`; the refusal still names the version, not the missing field.
        let mut older = wire.clone();
        older.as_object_mut().unwrap().remove("consumedChangesets");
        let error = serde_json::from_value::<ReleaseDecisionV1>(older)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(&format!("unsupported release decision schema version {schema}")),
            "{error}"
        );
        let error = serde_json::from_value::<ReleaseDecisionV1>(wire.clone())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(&format!("unsupported release decision schema version {schema}")),
            "{error}"
        );
    }
}

#[test]
fn consumed_changesets_are_sorted_and_part_of_the_digest() {
    let decision = ReleaseDecisionV1::new(vec![ReleaseDecisionEntry {
        package: ReleasePackageId::new(Ecosystem::Cargo, "demo").unwrap(),
        target_version: Version::semver(1, 0, 0),
        reasons: vec![ReleaseInclusionReason::Changeset],
    }])
    .unwrap();
    let consumed = decision
        .clone()
        .consuming([".changeset/b.md".to_string(), ".changeset/a.md".to_string()]);
    assert_eq!(
        consumed.consumed_changesets,
        [".changeset/a.md".to_string(), ".changeset/b.md".to_string()]
    );
    assert_ne!(consumed.digest, decision.digest);
    let wire = serde_json::to_value(&consumed).unwrap();
    assert_eq!(
        serde_json::from_value::<ReleaseDecisionV1>(wire.clone()).unwrap(),
        consumed
    );
    let mut dropped = wire.clone();
    dropped["consumedChangesets"] = serde_json::json!([".changeset/a.md"]);
    assert!(serde_json::from_value::<ReleaseDecisionV1>(dropped).is_err());
    let mut unsorted = wire.clone();
    unsorted["consumedChangesets"] = serde_json::json!([".changeset/b.md", ".changeset/a.md"]);
    assert!(serde_json::from_value::<ReleaseDecisionV1>(unsorted).is_err());
    let mut missing = wire.clone();
    missing.as_object_mut().unwrap().remove("consumedChangesets");
    assert!(serde_json::from_value::<ReleaseDecisionV1>(missing).is_err());
}

#[test]
fn a_decision_rejects_a_target_version_its_package_would_not_decode() {
    let pypi = ReleasePackageId::new(Ecosystem::Pypi, "demo").unwrap();
    for version in [
        Version::semver(1, 2, 3),
        Version::parse("1.2.3-alpha.beta", crate::VersionGrammar::SemVer).unwrap(),
    ] {
        let entry = ReleaseDecisionEntry {
            package: pypi.clone(),
            target_version: version,
            reasons: vec![ReleaseInclusionReason::ExplicitSelection],
        };
        assert!(matches!(
            ReleaseDecisionV1::new(vec![entry]),
            Err(ReleaseDecisionError::ForeignVersion { .. })
        ));
    }
}
