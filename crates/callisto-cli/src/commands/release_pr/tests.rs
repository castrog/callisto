use clap::Parser;

use crate::cli::{Cli, Command, ReleasePrArgs};
use crate::error::CliError;
use crate::io::JsonInput;

fn read_decision_arg(text: &str) -> Result<callisto_model::ReleasePrDecisionWireV2, CliError> {
    super::read_decision_arg(JsonInput::Inline(text.to_owned()))
}

fn decision_json() -> serde_json::Value {
    serde_json::json!({
        "schemaVersion": 2,
        "config": {"schemaVersion": 1, "repository": "orin-dx/callisto",
            "baseBranch": "main", "releaseBranch": "callisto/version-packages"},
        "snapshot": {"schemaVersion": 2, "repository": "orin-dx/callisto",
            "baseBranch": "main", "baseCommit": "a".repeat(40), "openPullRequests": []},
        "action": {"kind": "create", "branch": "callisto/version-packages",
            "stagingBranch": "callisto/version-packages--staging"}
    })
}

#[test]
fn decision_reader_accepts_bare_and_report_shapes() {
    let mut json = decision_json();
    read_decision_arg(&json.to_string()).unwrap();
    json["command"] = serde_json::json!("release-pr decide");
    for dry_run in [false, true] {
        json["dryRun"] = serde_json::json!(dry_run);
        let wire = read_decision_arg(&json.to_string()).unwrap();
        callisto_model::ReleasePrDecisionV2::from_wire(wire).unwrap();
    }
}

#[test]
fn decision_reader_rejects_invalid_metadata_and_unknown_fields() {
    for (command, dry_run) in [
        (serde_json::json!("other"), serde_json::json!(false)),
        (serde_json::Value::Null, serde_json::json!(false)),
        (serde_json::json!(1), serde_json::json!(false)),
        (serde_json::json!("release-pr decide"), serde_json::Value::Null),
        (serde_json::json!("release-pr decide"), serde_json::json!("false")),
    ] {
        let mut json = decision_json();
        json["command"] = command;
        json["dryRun"] = dry_run;
        assert!(matches!(
            read_decision_arg(&json.to_string()),
            Err(CliError::ReleasePrArgJsonInvalid { .. })
        ));
    }
    for field in ["command", "dryRun", "unexpected"] {
        let mut json = decision_json();
        json[field] = match field {
            "command" => serde_json::json!("release-pr decide"),
            _ => serde_json::json!(false),
        };
        assert!(matches!(
            read_decision_arg(&json.to_string()),
            Err(CliError::ReleasePrArgJsonInvalid { .. })
        ));
    }
}

#[test]
fn decision_reader_rejects_duplicate_payload_and_metadata() {
    for (field, value) in [
        ("schemaVersion", "2"),
        ("command", "\"release-pr decide\""),
        ("dryRun", "false"),
    ] {
        let mut json = decision_json();
        json["command"] = serde_json::json!("release-pr decide");
        json["dryRun"] = serde_json::json!(false);
        let text = format!("{{\"{field}\":{value},{}", &json.to_string()[1..]);
        assert!(matches!(
            read_decision_arg(&text),
            Err(CliError::ReleasePrArgJsonInvalid { .. })
        ));
    }
}

#[test]
fn decision_reader_preserves_typed_domain_validation() {
    let mut json = decision_json();
    json["config"]["releaseBranch"] = serde_json::json!("bad..branch");
    let wire = read_decision_arg(&json.to_string()).unwrap();
    assert!(matches!(
        callisto_model::ReleasePrDecisionV2::from_wire(wire),
        Err(callisto_model::ReleasePrDecisionError::InvalidBranch { .. })
    ));
}

/// Malformed inline JSON on a `release-pr` argument must surface as the typed
/// `ReleasePrArgJsonInvalid` (`E281`) naming the offending flag, not a bare `serde_json`
/// error nor `CliError::Other`.
#[test]
fn read_json_input_reports_typed_error_for_malformed_json() {
    let err = JsonInput::Inline("{not json".to_owned())
        .read::<serde_json::Value>("snapshot")
        .unwrap_err();
    match err {
        CliError::ReleasePrArgJsonInvalid { flag, detail } => {
            assert_eq!(flag, "snapshot");
            assert!(!detail.is_empty());
        }
        other => panic!("expected ReleasePrArgJsonInvalid, got: {other:?}"),
    }
}

#[test]
fn cli_parses_release_pr_decide_with_explicit_snapshot_and_identity() {
    let cli = Cli::try_parse_from([
        "callisto",
        "release-pr",
        "decide",
        "--snapshot",
        "snapshot.json",
        "--repository",
        "orin-dx/callisto",
        "--base-branch",
        "main",
        "--release-branch",
        "callisto/version-packages",
    ])
    .unwrap();
    assert!(matches!(cli.command, Command::ReleasePr(ReleasePrArgs::Decide(_))));
}

#[test]
fn cli_parses_release_pr_snapshot_verification() {
    let cli = Cli::try_parse_from([
        "callisto",
        "release-pr",
        "verify",
        "--decision",
        "decision.json",
        "--snapshot",
        "snapshot.json",
    ])
    .unwrap();
    assert!(matches!(cli.command, Command::ReleasePr(ReleasePrArgs::Verify(_))));
}

#[test]
fn cli_parses_release_pr_commit_plan() {
    let cli = Cli::try_parse_from([
        "callisto",
        "release-pr",
        "commit-plan",
        "--base-commit",
        &"a".repeat(40),
        "--message",
        "chore(release): version packages",
        "--out",
        "plan.json",
    ])
    .unwrap();
    assert!(matches!(cli.command, Command::ReleasePr(ReleasePrArgs::CommitPlan(_))));
}
