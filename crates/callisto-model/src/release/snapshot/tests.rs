use serde_json::json;

use super::*;

fn fingerprint(byte: char) -> String {
    byte.to_string().repeat(64)
}

fn wire(schema_version: u8, packages: serde_json::Value) -> serde_json::Value {
    json!({
        "schemaVersion": schema_version,
        "source": { "kind": "gitCommit", "sha": "a".repeat(40) },
        "packages": packages,
    })
}

#[test]
fn a_snapshot_decodes_only_what_new_would_build() {
    let canonical = json!([
        { "package": "cargo/alpha", "fingerprint": fingerprint('a') },
        { "package": "cargo/zeta", "fingerprint": fingerprint('b') },
    ]);
    let decoded = serde_json::from_value::<ReleaseInputSnapshotV1>(wire(1, canonical)).unwrap();
    assert_eq!(
        serde_json::from_value::<ReleaseInputSnapshotV1>(serde_json::to_value(&decoded).unwrap()).unwrap(),
        decoded
    );

    let reordered = json!([
        { "package": "cargo/zeta", "fingerprint": fingerprint('b') },
        { "package": "cargo/alpha", "fingerprint": fingerprint('a') },
    ]);
    let repeated = json!([
        { "package": "cargo/alpha", "fingerprint": fingerprint('a') },
        { "package": "cargo/alpha", "fingerprint": fingerprint('b') },
    ]);
    for rejected in [wire(1, reordered), wire(1, repeated), wire(255, json!([]))] {
        assert!(serde_json::from_value::<ReleaseInputSnapshotV1>(rejected).is_err());
    }
}
