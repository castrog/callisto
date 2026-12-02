use super::*;
use crate::{RegistryBindingDigest, RegistryBindingId, ReleasePackageId, VersionGrammar};

fn registry_operation(ecosystem: Ecosystem, raw: &str) -> ReleaseOperationId {
    ReleaseOperationId::registry_publish(
        ReleasePackageId::new(ecosystem, "example").unwrap(),
        Version::parse_for_ecosystem(raw, ecosystem).unwrap(),
        RegistryBindingId::new("native", RegistryBindingDigest::from_normalized_binding(b"native")).unwrap(),
    )
}

#[test]
fn bound_registry_observations_restore_native_versions_and_optional_evidence() {
    for (ecosystem, raw) in [
        (Ecosystem::Pypi, "1.2.3"),
        (Ecosystem::Pypi, "1.2.3rc1"),
        (Ecosystem::Pypi, "1!2.3.post1.dev2"),
        (Ecosystem::Cargo, "1.2.3-beta.1+build.2"),
        (Ecosystem::Npm, "1.2.3-beta.1+build.2"),
    ] {
        let operation = registry_operation(ecosystem, raw);
        for (checksum, yanked) in [
            (None, None),
            (Some(ArtifactDigest::from_bytes(b"package")), Some(false)),
        ] {
            let observation = ReleaseOperationObservationV1::new(
                operation.clone(),
                ProviderObservationV1::Exact {
                    evidence: ProviderEvidenceV1::RegistryVersion {
                        version: operation.version.clone(),
                        checksum,
                        yanked,
                    },
                },
            )
            .unwrap();
            let serialized = serde_json::to_vec(&observation).unwrap();
            let decoded: ReleaseOperationObservationV1 = serde_json::from_slice(&serialized).unwrap();
            assert_eq!(decoded, observation);
            assert_eq!(serde_json::to_vec(&decoded).unwrap(), serialized);
        }
    }
    let generic: ProviderEvidenceV1 = serde_json::from_str(r#"{"kind":"registryVersion","version":"1.2.3"}"#).unwrap();
    let ProviderEvidenceV1::RegistryVersion { version, .. } = generic else {
        panic!("expected registry evidence");
    };
    assert_eq!(version.grammar(), VersionGrammar::SemVer);
}

#[test]
fn typed_registry_observations_reject_different_versions_and_grammars() {
    let operation = registry_operation(Ecosystem::Pypi, "1.2.3");
    for version in [
        Version::semver(1, 2, 3),
        Version::parse_for_ecosystem("1.2.4", Ecosystem::Pypi).unwrap(),
    ] {
        let observation = ProviderObservationV1::Exact {
            evidence: ProviderEvidenceV1::RegistryVersion {
                version,
                checksum: None,
                yanked: None,
            },
        };
        assert!(matches!(
            ReleaseOperationObservationV1::new(operation.clone(), observation),
            Err(ProviderObservationError::EvidenceVersionMismatch { .. })
        ));
    }
}

#[test]
fn bound_observation_wire_rejects_wrong_versions_cross_grammar_and_unknown_fields() {
    for (ecosystem, invalid) in [
        (Ecosystem::Pypi, "1.2.3-alpha.beta"),
        (Ecosystem::Cargo, "1.2.3a1"),
        (Ecosystem::Npm, "1!2.3rc1"),
    ] {
        let operation = registry_operation(ecosystem, "1.2.3");
        let wire = serde_json::json!({
            "operation": operation,
            "observation": { "kind": "exact", "evidence": { "kind": "registryVersion", "version": "1.2.3" } }
        });
        for value in [
            serde_json::json!(invalid),
            serde_json::json!("1.2.4"),
            serde_json::json!(123),
            serde_json::Value::Null,
        ] {
            let mut changed = wire.clone();
            changed["observation"]["evidence"]["version"] = value;
            assert!(serde_json::from_value::<ReleaseOperationObservationV1>(changed).is_err());
        }
        for field in ["extra", "grammar"] {
            let mut changed = wire.clone();
            changed["observation"]["evidence"][field] = serde_json::json!("pep440");
            assert!(serde_json::from_value::<ReleaseOperationObservationV1>(changed).is_err());
        }
        let mut changed = wire.clone();
        changed["extra"] = serde_json::json!(true);
        assert!(serde_json::from_value::<ReleaseOperationObservationV1>(changed).is_err());
        let mut changed = wire.clone();
        changed["observation"]["extra"] = serde_json::json!(true);
        assert!(serde_json::from_value::<ReleaseOperationObservationV1>(changed).is_err());
        let serialized = serde_json::to_string(&wire).unwrap();
        let duplicate = serialized.replacen(
            "\"kind\":\"registryVersion\",\"version\":\"1.2.3\"",
            "\"kind\":\"registryVersion\",\"version\":\"1.2.3\",\"version\":\"1.2.3\"",
            1,
        );
        assert_ne!(duplicate, serialized);
        assert!(serde_json::from_str::<ReleaseOperationObservationV1>(&duplicate).is_err());
    }
}

#[test]
fn contextual_observation_wire_preserves_other_states_and_role_checks() {
    let operation = registry_operation(Ecosystem::Pypi, "1.2.3");
    for observation in [
        ProviderObservationV1::Absent,
        ProviderObservationV1::Conflict {
            reason: ProviderConflictReason::RegistryVersionYanked,
        },
        ProviderObservationV1::Indeterminate {
            cause: ProviderIndeterminateCause::ProviderStatus { status: 503 },
        },
    ] {
        let bound = ReleaseOperationObservationV1::new(operation.clone(), observation).unwrap();
        let decoded: ReleaseOperationObservationV1 =
            serde_json::from_slice(&serde_json::to_vec(&bound).unwrap()).unwrap();
        assert_eq!(decoded, bound);
    }
    let mismatched = serde_json::json!({
        "operation": operation,
        "observation": {
            "kind": "exact",
            "evidence": { "kind": "gitTag", "peeledCommit": "a".repeat(40) }
        }
    });
    let error = serde_json::from_value::<ReleaseOperationObservationV1>(mismatched).unwrap_err();
    assert!(error.to_string().contains("does not belong to the role"));
}
