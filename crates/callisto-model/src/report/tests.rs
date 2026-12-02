mod status_report_tests {
    use super::super::*;
    use crate::{PackageId, ReleaseTrigger, Version, VersionGrammar};

    fn pkg() -> PackageId {
        PackageId::parse("test-pkg").unwrap()
    }

    fn ver() -> Version {
        Version::parse("1.0.0", VersionGrammar::SemVer).unwrap()
    }

    fn record() -> StatusPackageRecord {
        StatusPackageRecord {
            package: pkg(),
            current_version: ver(),
            last_tag: None,
            last_released_version: None,
            pending_severity: None,
            changed_since_last_tag: false,
            release_trigger: ReleaseTrigger::Changeset,
            pending_changesets: vec![],
        }
    }

    /// `StatusReport.hasChangesets` is mandatory — the Action's mode dispatch
    /// reads it — so it must always be present in the serialized JSON, never
    /// omitted regardless of its value.
    #[test]
    fn status_report_json_always_contains_has_changesets() {
        let report = StatusReport {
            schema_version: SCHEMA_VERSION,
            has_changesets: false,
            pending: 0,
            packages: vec![],
            diagnostics: vec![],
        };
        let json = serde_json::to_string(&report).unwrap();
        assert!(
            json.contains("\"hasChangesets\":false"),
            "StatusReport JSON must always contain hasChangesets, even when false; got: {json}"
        );
    }

    /// `pending` (count of packages with a planned bump) must always serialize, including when `0`: a script
    /// reads it to detect pending changesets, since `status --check` gates on errors only.
    #[test]
    fn status_report_json_always_contains_pending() {
        let report = StatusReport {
            schema_version: SCHEMA_VERSION,
            has_changesets: false,
            pending: 0,
            packages: vec![],
            diagnostics: vec![],
        };
        let json = serde_json::to_string(&report).unwrap();
        assert!(
            json.contains("\"pending\":0"),
            "StatusReport JSON must always contain pending, even when 0; got: {json}"
        );
    }

    /// `StatusEntry.changedSinceLastTag` is
    /// mandatory and computed from v0.1 — it must always be serialized,
    /// including when `false`, not omitted via skip_serializing_if.
    #[test]
    fn status_package_record_json_always_contains_changed_since_last_tag() {
        let rec = record();
        let json = serde_json::to_string(&rec).unwrap();
        assert!(
            json.contains("\"changedSinceLastTag\":false"),
            "StatusPackageRecord JSON must always contain changedSinceLastTag, even when \
             false; got: {json}"
        );
    }

    /// The optional fields serialize as `null` rather than being omitted, so every record has the same keys.
    #[test]
    fn status_package_record_json_serializes_absent_options_as_null() {
        let value = serde_json::to_value(record()).unwrap();
        for key in ["lastTag", "lastReleasedVersion", "pendingSeverity"] {
            assert_eq!(
                value.get(key),
                Some(&serde_json::Value::Null),
                "{key} must be present as null: {value}"
            );
        }
    }

    /// `StatusEntry` carries `lastReleasedVersion`
    /// and `releaseTrigger` fields alongside the other five.
    #[test]
    fn status_package_record_carries_last_released_version_and_release_trigger() {
        let rec = StatusPackageRecord {
            last_released_version: Some(ver()),
            release_trigger: ReleaseTrigger::Auto,
            ..record()
        };
        let json = serde_json::to_string(&rec).unwrap();
        assert!(
            json.contains("\"lastReleasedVersion\":\"1.0.0\""),
            "StatusPackageRecord JSON must carry lastReleasedVersion; got: {json}"
        );
        assert!(
            json.contains("\"releaseTrigger\":\"auto\""),
            "StatusPackageRecord JSON must carry releaseTrigger; got: {json}"
        );
    }
}

mod compose_pr_body_report_tests {
    use super::super::*;

    /// `ComposePrBodyReport`'s composed-body field is
    /// documented as `body`, serialized camelCase as `"body"` -- not `"prBody"`.
    ///
    /// NOTE: intentionally doesn't assert a `metadata` key. The original spec also
    /// documented `metadata: PrBodyMetadata` (labels/managedLabels/overflow),
    /// but the data to populate `managedLabels` (round-tripping the
    /// previous run's labels) and `overflow` (notes-branch overflow
    /// detection) isn't computed anywhere in
    /// `callisto-graph::commands::pr_body` today. Adding it here would
    /// mean fabricating placeholder data -- out of scope, left for
    /// separate work.
    #[test]
    fn labels_are_listed_with_an_applied_flag_and_omitted_when_there_are_none() {
        let mut report = ComposePrBodyReport {
            schema_version: SCHEMA_VERSION,
            body: String::new(),
            labels: vec![],
            diagnostics: vec![],
        };
        assert!(!serde_json::to_string(&report).unwrap().contains("labels"));
        report.labels.push(PrLabel {
            name: "callisto: ready".to_owned(),
            color: "0e8a16".to_owned(),
            description: "d".to_owned(),
            applied: true,
        });
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["labels"][0]["name"], "callisto: ready");
        assert_eq!(json["labels"][0]["applied"], true);
        let back: ComposePrBodyReport = serde_json::from_value(json).unwrap();
        assert_eq!(back, report);
    }

    #[test]
    fn compose_pr_body_report_json_uses_body_key_not_pr_body() {
        let report = ComposePrBodyReport {
            schema_version: SCHEMA_VERSION,
            body: "## Release Preview".to_string(),
            labels: vec![],
            diagnostics: vec![],
        };
        let json = serde_json::to_string(&report).unwrap();
        assert!(
            json.contains("\"body\":\"## Release Preview\""),
            "ComposePrBodyReport JSON must contain the \"body\" key; got: {json}"
        );
        assert!(
            !json.contains("\"prBody\""),
            "ComposePrBodyReport JSON must not contain a \"prBody\" key; got: {json}"
        );
    }
}
