use super::*;

/// A timed-out `gh api` call retries instead of handing `CommandError::TimedOut` straight to `?`.
#[test]
fn a_timed_out_gh_api_call_retries_and_settles() {
    struct FlakyGh(std::sync::Mutex<std::collections::VecDeque<Result<CommandOutput, callisto_model::CommandError>>>);
    impl CommandRunner for FlakyGh {
        fn run(
            &self,
            program: &str,
            _args: &[&str],
            _cwd: &Path,
        ) -> Result<CommandOutput, callisto_model::CommandError> {
            assert_eq!(program, "gh");
            self.0.lock().unwrap().pop_front().expect("script exhausted")
        }

        fn run_with_stdin(
            &self,
            program: &str,
            args: &[&str],
            cwd: &std::path::Path,
            _stdin: &[u8],
        ) -> Result<callisto_model::CommandOutput, callisto_model::CommandError> {
            self.run(program, args, cwd)
        }
    }
    let runner = FlakyGh(std::sync::Mutex::new(
        vec![
            Err(callisto_model::CommandError::TimedOut {
                program: "gh".to_owned(),
                seconds: 60,
            }),
            Ok(CommandOutput {
                exit_code: Some(1),
                stdout: "HTTP/2 404\r\ncontent-type: application/json\r\n\r\n{\"message\":\"Not Found\"}".to_owned(),
                stderr: "gh: Not Found (HTTP 404)".to_owned(),
            }),
        ]
        .into(),
    ));
    let sleeper = super::super::provider::policy::tests::RecordingSleeper::new();
    let root = std::env::temp_dir();
    let result = retry_observation(&sleeper, || {
        github_api_get_once(&root, &runner, "repos/o/r/releases/tags/v1")
    });
    assert!(matches!(result, Ok(GitHubReleaseLookup::Absent)));
    assert_eq!(sleeper.waits(), vec![std::time::Duration::from_secs(2)]);
}

#[test]
fn github_api_observation_parser_requires_an_explicit_http_status() {
    let response = parse_github_api_response(
        "gh",
        &["api"],
        "HTTP/2 404\r\ncontent-type: application/json\r\n\r\n{\"message\":\"Not Found\"}",
    )
    .unwrap();
    assert_eq!(response.status, 404);
    assert_eq!(response.body, "{\"message\":\"Not Found\"}");
    assert!(parse_github_api_response("gh", &["api"], "not a response").is_err());
}

#[test]
fn github_api_response_preserves_a_parseable_not_found_on_nonzero_exit() {
    let output = CommandOutput {
        exit_code: Some(1),
        stdout: "HTTP/2 404\r\ncontent-type: application/json\r\n\r\n{\"message\":\"Not Found\"}".to_owned(),
        stderr: "gh: Not Found (HTTP 404)".to_owned(),
    };
    assert_eq!(github_api_response("gh", &["api"], &output).unwrap().status, 404);
}

#[test]
fn github_release_status_only_proves_absence_for_not_found() {
    assert!(github_release_response_status(200).is_none());
    assert!(matches!(
        github_release_response_status(404),
        Some(GitHubReleaseLookup::Absent)
    ));
    for status in [401, 403, 429, 500, 503] {
        assert!(
            matches!(
                github_release_response_status(status),
                Some(GitHubReleaseLookup::Indeterminate { status: found }) if found == status
            ),
            "HTTP {status} must not be reported as a conflicting remote release"
        );
    }
}

#[test]
fn the_captured_gh_output_parses_with_its_status_headers_and_body() {
    use super::super::provider::loopback::fixtures;
    let output = CommandOutput {
        exit_code: Some(0),
        stdout: fixtures::GITHUB_RELEASE_PUBLISHED.to_owned(),
        stderr: String::new(),
    };
    let response = github_api_response("gh", &["api"], &output).unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(response.header("content-type"), Some("application/json; charset=utf-8"));
    let release: serde_json::Value = serde_json::from_str(&response.body).unwrap();
    assert_eq!(release["tag_name"], "v2.101.0");
    assert_eq!(release["draft"], false);
    assert_eq!(release["immutable"], true);
    assert_eq!(release["assets"].as_array().unwrap().len(), 2);
    assert!(release["assets"][0]["digest"].as_str().unwrap().starts_with("sha256:"));

    let missing = CommandOutput {
        exit_code: Some(1),
        stdout: fixtures::GITHUB_RELEASE_404.to_owned(),
        stderr: "gh: Not Found (HTTP 404)".to_owned(),
    };
    assert_eq!(github_api_response("gh", &["api"], &missing).unwrap().status, 404);
}

#[test]
fn a_truncated_captured_response_is_malformed_not_a_release() {
    use super::super::provider::loopback::fixtures;
    let truncated = &fixtures::GITHUB_RELEASE_PUBLISHED[..200];
    let output = CommandOutput {
        exit_code: Some(0),
        stdout: truncated.to_owned(),
        stderr: String::new(),
    };
    assert!(matches!(
        github_api_response("gh", &["api"], &output),
        Err(GraphError::ReleaseCommand {
            failure: CommandFailure::MalformedOutput { .. },
            ..
        })
    ));
}
