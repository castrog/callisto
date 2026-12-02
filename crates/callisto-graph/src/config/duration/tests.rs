use super::*;

#[test]
fn each_unit_parses_to_whole_seconds() {
    assert_eq!(parse_duration("90s"), Some(Duration::from_secs(90)));
    assert_eq!(parse_duration("6m"), Some(Duration::from_secs(360)));
    assert_eq!(parse_duration("1h"), Some(Duration::from_secs(3600)));
}

#[test]
fn zero_oversize_and_malformed_values_are_rejected() {
    for bad in [
        "",
        "0s",
        "61m",
        "2h",
        "6",
        "m",
        "-5m",
        "1.5m",
        " 6m",
        "6 m",
        "6M",
        "99999999999999999999s",
        "5é",
        "é",
    ] {
        assert_eq!(parse_duration(bad), None, "{bad:?}");
    }
}

#[test]
fn rendering_round_trips_through_parsing() {
    for seconds in [1, 59, 60, 90, 120, 360, 3600] {
        let duration = Duration::from_secs(seconds);
        assert_eq!(parse_duration(&render_duration(duration)), Some(duration));
    }
    assert_eq!(render_duration(Duration::from_secs(360)), "6m");
    assert_eq!(render_duration(Duration::from_secs(90)), "90s");
}
