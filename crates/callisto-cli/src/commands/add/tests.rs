use super::*;
use callisto_model::{ManifestDecl, ManifestFormat, ManifestRole, Package, PackageId, ReleaseTrigger};
use std::collections::HashSet;
use std::path::PathBuf;

/// Answers the wizard from a script: each package list, then the summary, then the confirmation.
#[derive(Default)]
struct Scripted {
    /// `None` answers as Esc.
    selections: std::collections::VecDeque<Option<Vec<usize>>>,
    summary: Option<Summary>,
    confirm: bool,
    /// Esc at the summary or at the confirmation.
    esc_at_summary: bool,
    esc_at_confirm: bool,
    confirm_asked: bool,
    /// The names each list was shown, in order.
    shown: Vec<Vec<String>>,
    /// Which names each list marked.
    marked: Vec<Vec<bool>>,
    /// Whether each list accepted Enter with nothing picked.
    empty_ok: Vec<bool>,
    summary_asked: bool,
}

impl AddPrompter for Scripted {
    fn pick(
        &mut self,
        _heading: &str,
        items: &[Listed],
        marked: &[bool],
        empty_ok: bool,
    ) -> Result<Vec<usize>, CliError> {
        self.shown.push(items.iter().map(|item| item.name.clone()).collect());
        self.marked.push(marked.to_vec());
        self.empty_ok.push(empty_ok);
        self.selections
            .pop_front()
            .expect("an unexpected package list")
            .ok_or(CliError::Cancelled)
    }

    fn summary(&mut self, _prompt: &str) -> Result<Option<Summary>, CliError> {
        self.summary_asked = true;
        if self.esc_at_summary {
            return Err(CliError::Cancelled);
        }
        Ok(self.summary.clone())
    }

    fn confirm(&mut self, _prompt: &str, _default: bool) -> Result<bool, CliError> {
        self.confirm_asked = true;
        if self.esc_at_confirm {
            return Err(CliError::Cancelled);
        }
        Ok(self.confirm)
    }
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Answers each package list with these picks.
fn picks<const N: usize>(answers: [Vec<usize>; N]) -> std::collections::VecDeque<Option<Vec<usize>>> {
    answers.into_iter().map(Some).collect()
}

/// Packages none of which changed since their last tag.
fn unchanged(names: &[&str]) -> Vec<Choice> {
    names
        .iter()
        .map(|name| Choice {
            item: Listed::by_id(name),
            changed: false,
        })
        .collect()
}

#[test]
fn changed_packages_are_listed_first_and_marked() {
    let choices = [
        ("cargo/a", false),
        ("cargo/b", true),
        ("cargo/c", false),
        ("cargo/d", true),
    ]
    .map(|(name, changed)| Choice {
        item: Listed::by_id(name),
        changed,
    });
    let mut prompter = Scripted {
        selections: picks([vec![0, 1, 2], vec![], vec![]]),
        summary: Some(Summary::new("Fix").unwrap()),
        confirm: true,
        ..Default::default()
    };
    let (entries, _) = run_wizard(&choices, None, false, &mut prompter)
        .unwrap()
        .expect("confirmed");
    assert_eq!(prompter.shown[0], names(&["cargo/b", "cargo/d", "cargo/a", "cargo/c"]));
    assert_eq!(prompter.marked[0], [true, true, false, false]);
    assert_eq!(prompter.shown[1], names(&["cargo/b", "cargo/d", "cargo/a"]));
    assert_eq!(prompter.marked[1], [false, false, false]);
    assert_eq!(
        prompter.empty_ok[..3],
        [false, true, true],
        "only the first list needs a pick, so only the bump lists offer Enter for none"
    );
    assert_eq!(
        severities(&entries),
        [
            ("cargo/b", Severity::Patch),
            ("cargo/d", Severity::Patch),
            ("cargo/a", Severity::Patch)
        ]
    );
}

#[test]
fn esc_at_any_of_the_five_questions_cancels() {
    for at in 0..5 {
        let mut selections = picks([vec![0, 1], vec![], vec![]]);
        if at < 3 {
            selections[at] = None;
        }
        let mut prompter = Scripted {
            selections,
            summary: Some(Summary::new("Fix").unwrap()),
            confirm: true,
            esc_at_summary: at == 3,
            esc_at_confirm: at == 4,
            ..Default::default()
        };
        assert!(
            matches!(
                run_wizard(&unchanged(&["cargo/a", "cargo/b"]), None, false, &mut prompter),
                Err(CliError::Cancelled)
            ),
            "question {at}"
        );
        if at < 3 {
            assert_eq!(prompter.shown.len(), at + 1, "nothing is asked after Esc");
        }
        assert_eq!(prompter.summary_asked, at >= 3, "question {at}");
        assert_eq!(prompter.confirm_asked, at == 4, "question {at}");
    }
}

#[test]
fn an_editor_that_saves_nothing_writes_nothing() {
    let mut prompter = Scripted {
        selections: picks([vec![0], vec![], vec![]]),
        summary: None,
        confirm: true,
        ..Default::default()
    };
    assert!(run_wizard(&unchanged(&["cargo/a"]), None, false, &mut prompter)
        .unwrap()
        .is_none());
}

#[test]
fn a_dry_run_does_not_ask_to_write() {
    let mut prompter = Scripted {
        selections: picks([vec![0], vec![], vec![]]),
        summary: Some(Summary::new("Fix").unwrap()),
        confirm: false,
        ..Default::default()
    };
    let answers = run_wizard(&unchanged(&["cargo/a"]), None, true, &mut prompter).unwrap();
    assert!(answers.is_some());
    assert!(!prompter.confirm_asked);
}

#[test]
fn the_review_lists_each_bump_then_the_summary() {
    let entries = [("cargo/a", Severity::Minor), ("cargo/b", Severity::Patch)].map(|(name, severity)| Entry {
        name: name.to_owned(),
        severity,
    });
    assert_eq!(
        review(&entries, "Add v2 exports\n\n- faster\n"),
        "\nThis changeset records:\n  minor  cargo/a\n  patch  cargo/b\n\n  Add v2 exports\n  \n  - faster\n"
    );
}

#[test]
fn the_review_shows_a_control_character_in_a_name_escaped() {
    let entries = [Entry {
        name: "a\x1b[2Jb".to_owned(),
        severity: Severity::Patch,
    }];
    let text = review(&entries, "Fix");
    assert!(text.contains("a\\u{1b}[2Jb"), "{text:?}");
    assert!(!text.contains('\x1b'), "{text:?}");
}

fn severities(entries: &[Entry]) -> Vec<(&str, Severity)> {
    entries
        .iter()
        .map(|entry| (entry.name.as_str(), entry.severity))
        .collect()
}

#[test]
fn the_wizard_gives_majors_then_minors_and_defaults_the_rest_to_patch() {
    let mut prompter = Scripted {
        selections: picks([vec![0, 1, 2], vec![0], vec![0]]),
        summary: Some(Summary::new("Rework the API").unwrap()),
        confirm: true,
        ..Default::default()
    };
    let (entries, summary) = run_wizard(
        &unchanged(&["cargo/a", "cargo/b", "cargo/c"]),
        None,
        false,
        &mut prompter,
    )
    .unwrap()
    .expect("confirmed");
    assert_eq!(
        severities(&entries),
        [
            ("cargo/a", Severity::Major),
            ("cargo/b", Severity::Minor),
            ("cargo/c", Severity::Patch)
        ]
    );
    assert_eq!(summary.0, "Rework the API");
    // The minor question is only about the packages that are not already major.
    assert_eq!(prompter.shown[2], names(&["cargo/b", "cargo/c"]));
}

#[test]
fn the_wizard_only_offers_the_packages_that_were_selected_for_the_bump_questions() {
    let mut prompter = Scripted {
        selections: picks([vec![2, 0], vec![], vec![]]),
        summary: Some(Summary::new("Fix").unwrap()),
        confirm: true,
        ..Default::default()
    };
    let (entries, _) = run_wizard(
        &unchanged(&["cargo/a", "cargo/b", "cargo/c"]),
        None,
        false,
        &mut prompter,
    )
    .unwrap()
    .expect("confirmed");
    assert_eq!(
        severities(&entries),
        [("cargo/c", Severity::Patch), ("cargo/a", Severity::Patch)]
    );
    assert_eq!(prompter.shown[1], names(&["cargo/c", "cargo/a"]));
}

#[test]
fn when_every_package_is_major_there_is_no_minor_question() {
    let mut prompter = Scripted {
        selections: picks([vec![0, 1], vec![0, 1]]),
        summary: Some(Summary::new("Breaking").unwrap()),
        confirm: true,
        ..Default::default()
    };
    run_wizard(&unchanged(&["cargo/a", "cargo/b"]), None, false, &mut prompter).unwrap();
    assert_eq!(prompter.shown.len(), 2, "no third list");
}

#[test]
fn a_summary_given_on_the_command_line_is_not_asked_for_again() {
    let mut prompter = Scripted {
        selections: picks([vec![0], vec![], vec![]]),
        confirm: true,
        ..Default::default()
    };
    let (_, summary) = run_wizard(
        &unchanged(&["cargo/a"]),
        Some(Summary::new("From the flag").unwrap()),
        false,
        &mut prompter,
    )
    .unwrap()
    .expect("confirmed");
    assert_eq!(summary.0, "From the flag");
    assert!(!prompter.summary_asked);
}

#[test]
fn declining_the_preview_cancels_without_a_changeset() {
    let mut prompter = Scripted {
        selections: picks([vec![0], vec![], vec![]]),
        summary: Some(Summary::new("Never mind").unwrap()),
        confirm: false,
        ..Default::default()
    };
    assert!(run_wizard(&unchanged(&["cargo/a"]), None, false, &mut prompter)
        .unwrap()
        .is_none());
}

#[test]
fn a_workspace_with_no_packages_and_a_selection_of_none_are_errors_with_their_own_message() {
    let mut prompter = Scripted::default();
    assert!(matches!(
        run_wizard(&[], None, false, &mut prompter),
        Err(CliError::AddNoPackagesInWorkspace)
    ));
    let mut prompter = Scripted {
        selections: picks([vec![]]),
        ..Default::default()
    };
    assert!(matches!(
        run_wizard(&unchanged(&["cargo/a"]), None, false, &mut prompter),
        Err(CliError::AddNoPackagesSelected)
    ));
}

/// Constructs a minimal `Package` for a given id string (e.g. `"cargo/foo"`).
fn make_package(id_str: &str) -> Package {
    let id = PackageId::parse(id_str).unwrap();
    let decl = ManifestDecl::new(
        PathBuf::from(format!("{}/Cargo.toml", id.name())),
        ManifestRole::Canonical,
        ManifestFormat::CargoToml,
    )
    .unwrap();
    Package {
        id,
        manifests: vec![decl],
        changelog: None,
        release_trigger: ReleaseTrigger::Changeset,
        publish_to: vec![],
        tag_template: None,
    }
}

#[test]
fn a_blank_summary_is_rejected_and_any_other_is_trimmed() {
    for blank in ["", "   \t\n  "] {
        assert!(matches!(Summary::new(blank), Err(CliError::AddSummaryEmpty)));
    }
    assert_eq!(Summary::new("  important fix  ").unwrap().0, "important fix");
    assert!(matches!(Summary::new("\u{feff}  "), Err(CliError::AddSummaryEmpty)));
}

#[test]
fn a_summary_loses_a_leading_byte_order_mark_and_crlf_line_ends() {
    assert_eq!(
        Summary::new("\u{feff}Fix b\r\n\r\n- one\r\n").unwrap().0,
        "Fix b\n\n- one"
    );
    // A lone CR (classic Mac line ends) is a line end too, as the changeset reader treats it.
    assert_eq!(Summary::new("Fix b\r- one\r").unwrap().0, "Fix b\n- one");
}

#[test]
fn a_changeset_that_cannot_be_written_is_refused_before_the_confirmation() {
    for name in ["npm/a\"b", "npm/a\nb", "npm/a\rb"] {
        for dry_run in [false, true] {
            let mut prompter = Scripted {
                selections: picks([vec![0], vec![], vec![]]),
                summary: Some(Summary::new("Fix").unwrap()),
                confirm: true,
                ..Default::default()
            };
            assert!(
                matches!(
                    run_wizard(&unchanged(&[name]), None, dry_run, &mut prompter),
                    Err(CliError::ChangesetWrite(
                        callisto_model::format::WriteError::NameNotRepresentable { .. }
                    ))
                ),
                "{name:?} dry_run={dry_run}"
            );
            assert!(
                !prompter.confirm_asked,
                "{name:?}: the question must not be asked for a changeset that cannot be written"
            );
        }
    }
}

#[test]
fn a_name_with_boundary_whitespace_reaches_the_review_and_is_kept_or_declined() {
    for name in ["npm/\tlead", "npm/trail\u{a0}", "npm/ lead"] {
        for (confirm, esc_at_confirm, dry_run) in [
            (true, false, false),
            (false, false, false),
            (true, true, false),
            (false, false, true),
        ] {
            let mut prompter = Scripted {
                selections: picks([vec![0], vec![], vec![]]),
                summary: Some(Summary::new("Fix").unwrap()),
                confirm,
                esc_at_confirm,
                ..Default::default()
            };
            let result = run_wizard(&unchanged(&[name]), None, dry_run, &mut prompter);
            assert_eq!(prompter.confirm_asked, !dry_run, "{name:?}");
            match result {
                Ok(Some((entries, _))) => {
                    assert!((confirm || dry_run) && !esc_at_confirm, "{name:?}");
                    assert_eq!(severities(&entries), [(name, Severity::Patch)]);
                }
                Ok(None) => assert!(!confirm && !dry_run, "{name:?}"),
                Err(err) => assert!(
                    esc_at_confirm && matches!(err, CliError::Cancelled),
                    "{name:?}: {err:?}"
                ),
            }
        }
    }
}

#[test]
fn parse_severity_rejects_invalid_value_with_accurate_message() {
    let err = parse_severity("bogus").unwrap_err();
    assert_eq!(
        err.to_string(),
        "Invalid severity `bogus`. Must be none, patch, minor, or major."
    );
}

#[test]
fn parse_severity_accepts_none() {
    assert_eq!(parse_severity("none").unwrap(), Severity::None);
}

/// Consecutive calls to generate_human_slug() must all produce distinct values,
/// even when the OS clock resolution coalesces rapid calls to the same tick.
#[test]
fn test_generate_human_slug_consecutive_calls_differ() {
    let slugs: HashSet<String> = (0..50).map(|_| generate_human_slug()).collect();
    assert_eq!(
        slugs.len(),
        50,
        "expected 50 distinct slugs from 50 consecutive calls; got {} unique values",
        slugs.len()
    );
}

fn every_slug() -> HashSet<String> {
    let mut slugs = HashSet::new();
    for _ in 0..200_000 {
        slugs.insert(generate_human_slug());
        if slugs.len() == 8000 {
            break;
        }
    }
    assert_eq!(slugs.len(), 8000);
    slugs
}

#[test]
fn an_existing_changeset_is_never_chosen_as_the_new_filename() {
    let dir = tempfile::tempdir().unwrap();
    let taken: Vec<String> = every_slug().into_iter().take(4000).collect();
    for slug in &taken {
        fs::write(dir.path().join(format!("{slug}.md")), "x").unwrap();
    }
    let chosen = unused_changeset_filename(dir.path(), &dir.path().join("pre")).unwrap();
    assert!(!dir.path().join(&chosen).exists(), "{chosen} already exists");
}

#[test]
fn a_name_taken_after_it_was_chosen_is_skipped_and_the_other_changeset_survives() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("taken.md"), "someone else's").unwrap();
    let mut slugs = ["taken", "taken", "free"].into_iter().map(String::from);
    let chosen = create_changeset(
        dir.path(),
        &dir.path().join("pre"),
        "mine",
        &ApplyPermit::force_for_tests(),
        || slugs.next().unwrap(),
    )
    .unwrap();
    assert_eq!(chosen, "free.md");
    assert_eq!(
        fs::read_to_string(dir.path().join("taken.md")).unwrap(),
        "someone else's"
    );
    assert_eq!(fs::read_to_string(dir.path().join("free.md")).unwrap(), "mine");
}

#[test]
fn a_name_a_pre_cycle_archived_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("pre");
    fs::create_dir_all(&archive).unwrap();
    fs::write(archive.join("taken.md"), "released this cycle").unwrap();
    let mut slugs = ["taken", "free"].into_iter().map(String::from);
    let chosen = create_changeset(dir.path(), &archive, "mine", &ApplyPermit::force_for_tests(), || {
        slugs.next().unwrap()
    })
    .unwrap();
    assert_eq!(chosen, "free.md");
    assert!(!dir.path().join("taken.md").exists());
}

#[test]
fn a_directory_with_every_slug_taken_is_an_error_not_an_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    for slug in every_slug() {
        fs::write(dir.path().join(format!("{slug}.md")), "x").unwrap();
    }
    assert!(matches!(
        unused_changeset_filename(dir.path(), &dir.path().join("pre")),
        Err(CliError::Io { .. })
    ));
}

#[test]
fn a_changesets_directory_that_does_not_exist_yet_gives_a_filename() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("not-created");
    assert!(unused_changeset_filename(&missing, &missing.join("pre"))
        .unwrap()
        .ends_with(".md"));
}

#[test]
fn when_changed_packages_cannot_be_worked_out_every_package_is_offered_unmarked() {
    let packages = [make_package("npm/a"), make_package("npm/b")];
    let failed = Err(callisto_model::vcs::VcsError::Git("cat-file failed".to_owned()).into());
    let choices = wizard_choices(packages.iter(), failed);
    assert_eq!(choices.len(), 2);
    assert!(choices.iter().all(|choice| !choice.changed));
}

/// When a polyglot workspace contains `cargo/foo` and `npm/foo`, the
/// interactive wizard's package-selection list must show two distinct,
/// ecosystem-qualified names so the user can tell them apart.
///
/// Pins `.display_name()`: `"cargo/foo"` and `"npm/foo"`, not two identical `"foo"` entries.
#[test]
fn polyglot_package_selection_names_are_distinct() {
    let packages = [make_package("cargo/foo"), make_package("npm/foo")];
    let names: Vec<String> = wizard_choices(packages.iter(), Ok(std::collections::BTreeMap::new()))
        .into_iter()
        .map(|choice| choice.item.name)
        .collect();

    assert_eq!(names.len(), 2, "expected 2 entries; got {names:?}");
    assert!(
        names.contains(&"cargo/foo".to_string()),
        "expected ecosystem-qualified name 'cargo/foo'; got {names:?}"
    );
    assert!(
        names.contains(&"npm/foo".to_string()),
        "expected ecosystem-qualified name 'npm/foo'; got {names:?}"
    );
}
