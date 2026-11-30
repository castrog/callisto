use super::*;

#[test]
fn every_form_a_registry_records_reads_as_host_owner_repo() {
    for url in [
        "https://github.com/Orin-DX/Callisto",
        "https://github.com/orin-dx/callisto.git",
        "git+https://github.com/orin-dx/callisto.git",
        "git://github.com/orin-dx/callisto.git",
        "ssh://git@github.com/orin-dx/callisto.git",
        "git@github.com:orin-dx/callisto.git",
        "github:orin-dx/callisto",
        "orin-dx/callisto",
        "https://github.com/orin-dx/callisto/tree/main/crates/x#readme",
        "https://token@github.com/orin-dx/callisto/",
        "  https://github.com/orin-dx/callisto  ",
    ] {
        assert_eq!(
            repository_identity(url).as_deref(),
            Some("github.com/orin-dx/callisto"),
            "{url}"
        );
    }
}

#[test]
fn other_hosts_keep_their_host_and_nonsense_reads_as_nothing() {
    assert_eq!(
        repository_identity("https://gitlab.com/group/project.git").as_deref(),
        Some("gitlab.com/group/project")
    );
    assert_eq!(
        repository_identity("ssh://git@git.example.com:2222/team/app.git").as_deref(),
        Some("git.example.com/team/app")
    );
    for url in [
        "",
        "   ",
        "https://github.com",
        "https://github.com/onlyowner",
        "not a url",
        "a/b/c",
    ] {
        assert_eq!(repository_identity(url), None, "{url:?}");
    }
}

#[test]
fn differing_repositories_names_both_sides_and_stays_silent_when_it_cannot_tell() {
    let origin = &["https://github.com/example/single.git".to_owned()];
    assert_eq!(
        differing_repositories(Some("https://github.com/CAD97/rust-single"), origin),
        Some((
            "github.com/cad97/rust-single".to_owned(),
            "github.com/example/single".to_owned()
        ))
    );
    // The same repository in another spelling, no recorded repository, and unreadable values prove nothing.
    assert_eq!(
        differing_repositories(Some("git+https://github.com/example/single"), origin),
        None
    );
    assert_eq!(differing_repositories(None, origin), None);
    assert_eq!(differing_repositories(Some("not a url"), origin), None);
    assert_eq!(
        differing_repositories(Some("https://github.com/a/b"), &["/tmp/local/remote.git".to_owned()]),
        None
    );
}

#[test]
fn a_different_repository_is_warned_about_and_the_same_one_is_not() {
    let origin = &["https://github.com/orin-dx/callisto.git".to_owned()];
    let warning = foreign_repository_warning("cargo/itoa", "1.0.0", Some("https://github.com/dtolnay/itoa"), origin)
        .expect("a foreign repository warns");
    assert!(warning.contains("cargo/itoa 1.0.0"), "{warning}");
    assert!(warning.contains("github.com/dtolnay/itoa"), "{warning}");
    assert!(warning.contains("github.com/orin-dx/callisto"), "{warning}");
    assert_eq!(
        foreign_repository_warning(
            "cargo/itoa",
            "1.0.0",
            Some("git+https://github.com/Orin-DX/callisto"),
            origin
        ),
        None
    );
}

/// A registry entry naming any of `origin`'s push destinations names this repository.
#[test]
fn a_registry_naming_any_push_destination_is_not_foreign() {
    let origin = &[
        "https://github.com/orin-dx/callisto.git".to_owned(),
        "ssh://git@gitlab.com/orin-dx/callisto.git".to_owned(),
    ];
    assert_eq!(
        differing_repositories(Some("https://gitlab.com/orin-dx/callisto"), origin),
        None
    );
    assert_eq!(
        differing_repositories(Some("https://github.com/someone/else"), origin),
        Some((
            "github.com/someone/else".to_owned(),
            "github.com/orin-dx/callisto".to_owned()
        ))
    );
}

#[test]
fn a_missing_or_unreadable_repository_is_never_a_warning() {
    let origin = &["https://github.com/orin-dx/callisto".to_owned()];
    assert_eq!(foreign_repository_warning("npm/x", "1.0.0", None, origin), None);
    assert_eq!(
        foreign_repository_warning("npm/x", "1.0.0", Some("nonsense"), origin),
        None
    );
    assert_eq!(
        foreign_repository_warning(
            "npm/x",
            "1.0.0",
            Some("https://github.com/a/b"),
            &["nonsense".to_owned()]
        ),
        None
    );
}
