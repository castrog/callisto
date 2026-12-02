use super::*;

#[test]
fn a_response_keeps_its_status_headers_and_body() {
    let parsed = parse_http_response(
        "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 7\r\nX-RateLimit-Remaining: 0\r\n\r\nslow down",
    )
    .unwrap();
    assert_eq!(parsed.status, 429);
    assert_eq!(parsed.body, "slow down");
    assert_eq!(parsed.retry_after(), Some(Duration::from_secs(7)));
    assert!(parsed.is_rate_limited());
}

#[test]
fn a_body_containing_blank_lines_is_kept_whole() {
    let body = "{\n  \"a\": 1,\n\n  \"b\": 2\n}\n\n";
    let crlf = parse_http_response(&format!("HTTP/2 200\r\ncontent-type: application/json\r\n\r\n{body}")).unwrap();
    assert_eq!(crlf.body, body);
    let lf = parse_http_response(&format!("HTTP/2 200\ncontent-type: application/json\n\n{body}")).unwrap();
    assert_eq!(lf.body, body);
    assert_eq!(lf.header("content-type"), Some("application/json"));
}

#[test]
fn an_interim_continue_block_is_skipped() {
    let parsed =
        parse_http_response("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 201 Created\r\nX-A: b\r\n\r\nok\r\n\r\nmore")
            .unwrap();
    assert_eq!(parsed.status, 201);
    assert_eq!(parsed.body, "ok\r\n\r\nmore");
}

#[test]
fn a_proxy_connect_preamble_with_headers_is_skipped() {
    let parsed = parse_http_response(
        "HTTP/1.1 200 Connection established\r\nProxy-agent: Squid\r\n\r\nHTTP/2 404\r\nx-a: b\r\n\r\nnope",
    )
    .unwrap();
    assert_eq!(parsed.status, 404);
    assert_eq!(parsed.body, "nope");
}

#[test]
fn a_response_without_a_status_line_or_header_break_is_malformed() {
    assert!(parse_http_response("not a response").is_err());
    assert!(parse_http_response("garbage\r\n\r\nbody").is_err());
}

#[test]
fn a_plain_forbidden_response_is_not_a_rate_limit() {
    let parsed = parse_http_response("HTTP/2 403\r\ncontent-type: application/json\r\n\r\n{}").unwrap();
    assert_eq!(parsed.status, 403);
    assert!(!parsed.is_rate_limited());
    assert_eq!(parsed.retry_after(), None);
}

#[test]
fn retry_after_reads_both_delta_seconds_and_an_http_date() {
    assert_eq!(parse_retry_after("120", 0), Some(Duration::from_secs(120)));
    // 1994-11-06T08:49:37Z is 784111777 seconds after the epoch.
    assert_eq!(
        parse_retry_after("Sun, 06 Nov 1994 08:49:37 GMT", 784_111_700),
        Some(Duration::from_secs(77))
    );
    assert_eq!(
        parse_retry_after("Sun, 06 Nov 1994 08:49:37 GMT", 784_111_900),
        Some(Duration::ZERO),
        "a date already past must never produce a negative or huge wait"
    );
    assert_eq!(parse_retry_after("whenever", 0), None);
}
