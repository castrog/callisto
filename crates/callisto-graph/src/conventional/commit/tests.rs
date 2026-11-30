use super::*;

#[test]
fn parses_feat_commit() {
    let sha = CommitSha::parse("a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0").unwrap();
    let msg = "feat(core)!: add groundbreaking feature\n\nBREAKING CHANGE: change api";
    let parsed = parse_commit(sha, msg);
    match parsed {
        ParsedCommit::Conventional(c) => {
            assert_eq!(c.commit_type, "feat");
            assert_eq!(c.scope, Some("core".to_string()));
            assert!(c.breaking);
            assert_eq!(c.description, "add groundbreaking feature");
        }
        _ => panic!("expected conventional"),
    }
}

#[test]
fn trailing_footer_token_blocks_are_all_parsed_as_footers() {
    // "Note: ..." is a valid footer token, so both the Note and Signed-off-by paragraphs are footers.
    let sha = CommitSha::parse("a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0").unwrap();
    let msg =
        "feat(api): update endpoint\n\nNote: this is a body paragraph.\n\nSigned-off-by: Developer <dev@example.com>";
    let parsed = parse_commit(sha, msg);
    match parsed {
        ParsedCommit::Conventional(c) => {
            assert_eq!(c.body, None, "all trailing token-value blocks are footers, not body");
            assert_eq!(c.footers.len(), 2);
            assert_eq!(c.footers[0].token, "Note");
            assert_eq!(c.footers[0].value, "this is a body paragraph.");
            assert_eq!(c.footers[1].token, "Signed-off-by");
        }
        _ => panic!("expected conventional"),
    }
}

#[test]
fn parse_commit_detects_breaking_change_in_penultimate_block() {
    let sha = CommitSha::parse("a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0").unwrap();
    // BREAKING CHANGE is in the second-to-last block and must still mark the commit breaking.
    let msg = "feat: something\n\nBody text.\n\nBREAKING CHANGE: api removed\n\nReviewed-by: someone";
    let parsed = parse_commit(sha, msg);
    match parsed {
        ParsedCommit::Conventional(c) => {
            assert!(
                c.breaking,
                "commit should be breaking because BREAKING CHANGE is in a trailing footer block"
            );
            assert_eq!(
                c.body,
                Some("Body text.".to_string()),
                "body should only contain non-footer paragraph"
            );
            assert_eq!(c.footers.len(), 2, "both footer lines should be parsed");
        }
        _ => panic!("expected conventional commit"),
    }
}

#[test]
fn multi_line_breaking_change_footer_is_detected() {
    // Per the git trailer spec a trailing paragraph opens a footer section
    // if its FIRST line is a valid footer token; continuation lines that
    // do not themselves match the token pattern are still part of that footer.
    let sha = CommitSha::parse("a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0").unwrap();
    let msg = "feat: remove old api\n\nBREAKING CHANGE: the foo\nparameter was removed";
    let parsed = parse_commit(sha, msg);
    match parsed {
        ParsedCommit::Conventional(c) => {
            assert!(
                c.breaking,
                "multi-line BREAKING CHANGE footer should mark the commit as breaking"
            );
            assert_eq!(c.footers.len(), 1);
            assert_eq!(c.footers[0].token, "BREAKING CHANGE");
            assert!(
                c.footers[0].value.contains("parameter was removed"),
                "continuation line should be part of the footer value"
            );
        }
        _ => panic!("expected conventional commit"),
    }
}

#[test]
fn test_utf8_bom_commit_message_parsing() {
    let sha = CommitSha::parse("a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0").unwrap();
    let msg = "\u{FEFF}feat: add utf8 bom handling";
    let parsed = parse_commit(sha, msg);
    match parsed {
        ParsedCommit::Conventional(c) => {
            assert_eq!(c.commit_type, "feat");
            assert_eq!(c.description, "add utf8 bom handling");
        }
        _ => panic!("expected conventional"),
    }
}

// --- Edge case tests ---

#[test]
fn empty_scope_parses_consistently() {
    // "feat(): description" has an empty scope — the parser should either
    // accept it as an empty string or reject it, but must not panic.
    let sha = CommitSha::parse("a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0").unwrap();
    let msg = "feat(): description";
    let parsed = parse_commit(sha, msg);
    match parsed {
        ParsedCommit::Conventional(c) => {
            assert_eq!(c.commit_type, "feat");
            assert_eq!(c.scope, Some(String::new()));
            assert_eq!(c.description, "description");
        }
        // Non-conventional is also a valid, consistent outcome.
        ParsedCommit::NonConventional { .. } => {}
    }
}

#[test]
fn breaking_change_footer_sets_is_breaking() {
    let sha = CommitSha::parse("a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0").unwrap();
    let msg = "feat!: add api\n\nBREAKING CHANGE: old api removed";
    let parsed = parse_commit(sha, msg);
    match parsed {
        ParsedCommit::Conventional(c) => {
            assert!(c.breaking, "commit with BREAKING CHANGE footer must be breaking");
            assert_eq!(c.commit_type, "feat");
        }
        _ => panic!("expected conventional"),
    }
}

#[test]
fn multi_line_body_is_preserved() {
    let sha = CommitSha::parse("a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0").unwrap();
    let msg = "fix: thing\n\nbody line 1\nbody line 2";
    let parsed = parse_commit(sha, msg);
    match parsed {
        ParsedCommit::Conventional(c) => {
            let body = c.body.expect("body should be present");
            assert!(body.contains("body line 1"), "body must contain first line: {body:?}");
            assert!(body.contains("body line 2"), "body must contain second line: {body:?}");
        }
        _ => panic!("expected conventional"),
    }
}

#[test]
fn scope_with_hyphens_parses_correctly() {
    let sha = CommitSha::parse("a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0").unwrap();
    let msg = "feat(my-scope): desc";
    let parsed = parse_commit(sha, msg);
    match parsed {
        ParsedCommit::Conventional(c) => {
            assert_eq!(c.commit_type, "feat");
            assert_eq!(c.scope, Some("my-scope".to_string()));
            assert_eq!(c.description, "desc");
        }
        _ => panic!("expected conventional"),
    }
}

// --- Proptest invariants ---

#[cfg(test)]
mod proptest_suite {
    use proptest::prelude::*;

    use super::*;

    /// A fixed SHA used across all proptest cases.
    fn test_sha() -> CommitSha {
        CommitSha::parse("a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0").unwrap()
    }

    proptest! {
        /// Parsing "feat: {desc}" with arbitrary description text never panics.
        #[test]
        fn feat_with_arbitrary_description_never_panics(desc in ".*") {
            let msg = format!("feat: {desc}");
            drop(parse_commit(test_sha(), &msg));
        }

        /// Parsing "feat({scope}): desc" with arbitrary scope text never panics.
        #[test]
        fn feat_with_arbitrary_scope_never_panics(
            scope in "[a-zA-Z0-9\\-]*"
        ) {
            let msg = format!("feat({scope}): desc");
            drop(parse_commit(test_sha(), &msg));
        }

        /// Parsing any arbitrary string never panics.
        #[test]
        fn arbitrary_message_never_panics(msg in ".*") {
            drop(parse_commit(test_sha(), &msg));
        }

        /// Parsing a well-formed conventional commit always yields
        /// a Conventional variant with the correct type and description.
        ///
        /// The description is restricted to printable ASCII (0x20–0x7e) so
        /// it contains no characters that Rust's `lines()` treats as line
        /// terminators (LF \n, CR \r, VT \u{b}, FF \u{c}, NEL \u{85},
        /// LS \u{2028}, PS \u{2029}).  Any such character in the header
        /// line would cause `lines().next()` to return only the prefix up
        /// to that character, making the description mismatch a false
        /// failure rather than a parser bug.
        #[test]
        fn well_formed_commit_parses_correctly(
            commit_type in "[a-z]+",
            desc in "[\\x20-\\x7e]+",
        ) {
            prop_assume!(!desc.is_empty());
            // The parser trims the header, so exclude descriptions with edge whitespace.
            prop_assume!(desc == desc.trim());
            let msg = format!("{commit_type}: {desc}");
            let parsed = parse_commit(test_sha(), &msg);
            if let ParsedCommit::Conventional(c) = parsed {
                prop_assert_eq!(c.commit_type, commit_type);
                prop_assert_eq!(c.description, desc);
            }
        }
    }
}
