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
fn durable_decisions_decode_native_versions_in_both_readable_schemas() {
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
        for schema in ReleaseDecisionV1::READABLE_SCHEMA_VERSIONS {
            let wire = if schema < 3 {
                serde_json::to_value(decision.clone().older_schema(schema)).unwrap()
            } else {
                serialized.clone()
            };
            let decoded: ReleaseDecisionV1 = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(decoded.entries, decision.entries);
            assert_eq!(serde_json::to_value(decoded).unwrap(), wire);
        }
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
    let digest = decision_digest(&entries, Some(&[]));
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
fn decision_schema_four_is_unsupported() {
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
    wire["schemaVersion"] = serde_json::json!(4);
    let error = serde_json::from_value::<ReleaseDecisionV1>(wire)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("unsupported release decision schema version 4"),
        "{error}"
    );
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
        consumed.consumed_changesets.as_deref(),
        Some(&[".changeset/a.md".to_string(), ".changeset/b.md".to_string()][..])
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
    assert!(serde_json::from_value::<ReleaseDecisionV1>(missing.clone()).is_err());
    // A schema 3 decision with no consumed changesets cannot pass as an older one under the same digest.
    let none_consumed = serde_json::to_value(&decision).unwrap();
    let mut downgraded = none_consumed.clone();
    downgraded["schemaVersion"] = serde_json::json!(2);
    downgraded.as_object_mut().unwrap().remove("consumedChangesets");
    assert!(serde_json::from_value::<ReleaseDecisionV1>(downgraded).is_err());
    let older = decision.older_schema(2);
    assert_eq!(
        serde_json::from_value::<ReleaseDecisionV1>(serde_json::to_value(&older).unwrap()).unwrap(),
        older
    );
}

#[test]
fn committed_v1_decision_file_still_reads_and_writes_as_v1() {
    let raw = include_str!("../../../tests/fixtures/release-decision-v1-0.8.0.json");
    let value: serde_json::Value = serde_json::from_str(raw).unwrap();
    assert_eq!(value["schemaVersion"], 1);
    let decision: ReleaseDecisionV1 = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(decision.entries.len(), value["entries"].as_array().unwrap().len());
    assert_eq!(decision.digest.to_string(), value["digest"].as_str().unwrap());
    assert_eq!(serde_json::to_value(&decision).unwrap(), value);
    assert_eq!(decision.consumed_changesets, None);
}
