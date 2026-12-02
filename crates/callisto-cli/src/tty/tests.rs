use super::{editor_words, listed_name, Listed, Words};

/// The grammar [`super::pick_many`] reads: a name is a listed name or id.
fn choices(answer: &str, items: &[Listed]) -> Result<Vec<usize>, String> {
    let by_name = |word: &str| listed_name(items, word);
    super::choices(answer, items.len(), Words::for_list(items, &by_name))
}

fn answer(line: &str, items: &[Listed], marked: &[bool], one: bool) -> Result<Vec<usize>, String> {
    let by_name = |word: &str| listed_name(items, word);
    super::answer(line, items, marked, one, Words::for_list(items, &by_name))
}

#[test]
fn a_name_the_lookup_resolves_wins_over_a_row_and_its_refusal_is_the_reason() {
    let lookup = |word: &str| match word {
        "tool" => Some(Ok(1)),
        "2" => Some(Ok(0)),
        "lib" => Some(Err("`lib` does not produce a binary".to_owned())),
        _ => None,
    };
    let words = Words::NamesOrRows(&lookup);
    assert_eq!(super::choices("tool", 2, words), Ok(vec![1]));
    assert_eq!(super::choices("2", 2, words), Ok(vec![0]), "a name wins over row 2");
    assert_eq!(
        super::choices("1", 2, words),
        Ok(vec![0]),
        "a word naming nothing is a row"
    );
    assert_eq!(
        super::choices("lib", 2, words),
        Err("`lib` does not produce a binary".to_owned())
    );
    assert!(super::choices("other", 2, words).is_err());
}

fn names(names: &[&str]) -> Vec<Listed> {
    names.iter().map(|name| Listed::by_id(name)).collect()
}

/// npm packages shown by their bare names.
fn npm(names: &[&str]) -> Vec<Listed> {
    names
        .iter()
        .map(|name| Listed {
            name: (*name).to_owned(),
            id: format!("npm/{name}"),
        })
        .collect()
}

#[test]
fn an_answer_picks_by_number_range_and_name_in_list_order() {
    let listed = names(&["a", "b", "c", "d", "cargo/e"]);
    assert_eq!(choices("3, 1", &listed), Ok(vec![0, 2]));
    assert_eq!(choices("2-4", &listed), Ok(vec![1, 2, 3]));
    assert_eq!(choices("cargo/e a 1", &listed), Ok(vec![0, 4]));
    assert_eq!(choices("1-1,,  b", &listed), Ok(vec![0, 1]));
}

#[test]
fn an_answer_naming_nothing_listed_says_why() {
    let listed = names(&["a", "b", "c"]);
    for (answer, reason) in [
        ("0", "`0` is not in the list (1-3)"),
        ("4", "`4` is not in the list (1-3)"),
        ("2-9", "`2-9` is not in the list (1-3)"),
        ("99999999999999999999999", "is not in the list (1-3)"),
        ("3-1", "`3-1` runs backwards"),
        ("x", "`x` is not a number, a range or a listed name"),
        ("1-", "`1-` is not a number"),
        ("-1", "`-1` is not a number"),
        ("A", "`A` is not a number"),
    ] {
        let error = choices(answer, &listed).expect_err(answer);
        assert!(error.contains(reason), "{answer}: {error}");
    }
}

#[test]
fn an_exact_name_wins_over_a_row_number() {
    // Rows: `2` then `1`.
    let listed = npm(&["2", "1"]);
    assert_eq!(choices("1", &listed), Ok(vec![1]));
    assert_eq!(choices("2", &listed), Ok(vec![0]));
    assert_eq!(choices("npm/1", &listed), Ok(vec![1]));
    assert_eq!(choices("1-2", &listed), Ok(vec![0, 1]));
    assert_eq!(choices("1-2", &npm(&["a", "b", "1-2"])), Ok(vec![2]));
    // A number that names no package still means its row.
    assert_eq!(choices("1", &names(&["a", "b"])), Ok(vec![0]));
}

#[test]
fn an_answer_of_only_separators_is_asked_again() {
    let items = names(&["a", "b"]);
    assert_eq!(
        choices(",, ,", &items),
        Err("type at least one number, range or name".to_owned())
    );
}

#[test]
fn windows_editor_settings_keep_backslashes() {
    assert_eq!(
        editor_words(r"C:\Tools\vim.exe", true),
        Ok(vec![r"C:\Tools\vim.exe".to_owned()])
    );
    assert_eq!(
        editor_words(r#""C:\Program Files\Editor\ed.exe" --wait"#, true),
        Ok(vec![r"C:\Program Files\Editor\ed.exe".to_owned(), "--wait".to_owned()])
    );
    assert!(editor_words(r#""C:\open"#, true).is_err());
    assert_eq!(
        editor_words("'C:/Program Files/Notepad++/notepad++.exe' -multiInst -nosession", true),
        Ok(vec![
            "C:/Program Files/Notepad++/notepad++.exe".to_owned(),
            "-multiInst".to_owned(),
            "-nosession".to_owned()
        ])
    );
    assert_eq!(
        editor_words("code --wait", false),
        Ok(vec!["code".to_owned(), "--wait".to_owned()])
    );
}

#[test]
fn a_qualified_id_is_accepted_as_a_listed_name() {
    let listed = npm(&["a", "b"]);
    assert_eq!(choices("npm/b a", &listed), Ok(vec![0, 1]));
    assert!(choices("cargo/a", &listed).is_err());
}

#[test]
fn a_number_or_range_without_those_rows_is_matched_as_a_name() {
    assert_eq!(choices("42", &names(&["42"])), Ok(vec![0]));
    assert_eq!(choices("42", &names(&["a", "42"])), Ok(vec![1]));
    assert_eq!(choices("2-9", &names(&["a", "2-9"])), Ok(vec![1]));
    assert_eq!(choices("3-1", &names(&["a", "3-1"])), Ok(vec![1]));
    // The rows exist, so the number is a row.
    assert_eq!(choices("1", &names(&["42"])), Ok(vec![0]));
}

/// What [`super::pick_many`] accepts for `line` over `items`.
fn pick(line: &str, items: &[Listed], marked: &[bool]) -> Result<Vec<usize>, String> {
    answer(line, items, marked, false)
}

/// What [`super::pick_one`] accepts for `line` over `ids`, with typed names resolved by `by_name`.
fn pick_one(line: &str, ids: &[&str], by_name: super::NameLookup<'_>) -> Result<Vec<usize>, String> {
    let items = names(ids);
    super::answer(line, &items, &[], true, Words::for_list(&items, by_name))
}

#[test]
fn a_list_with_a_name_that_cannot_be_typed_is_picked_by_row_only() {
    // Typing `trail ` (or its id) must not pick the package named `trail`.
    let listed = npm(&["trail", "trail "]);
    for line in ["trail ", "trail", "npm/trail ", "npm/trail", "2 trail"] {
        let error = pick(line, &listed, &[]).expect_err(line);
        assert!(error.contains("is not a row number"), "{line:?}: {error}");
    }
    assert_eq!(pick("2", &listed, &[]), Ok(vec![1]));
    assert_eq!(pick("1-2", &listed, &[]), Ok(vec![0, 1]));
    assert_eq!(pick(" ", &listed, &[false, true]), Ok(vec![1]));
    assert_eq!(
        pick(",, ,", &listed, &[]),
        Err("type at least one number or range".to_owned())
    );
}

#[test]
fn the_parts_of_a_name_with_a_separator_do_not_pick_other_packages() {
    for name in ["a b", "a,b", "a\u{a0}b", "a\tb"] {
        let listed = npm(&["a", "b", name]);
        for line in [name, "a", "b", &format!("npm/{name}")] {
            assert!(pick(line, &listed, &[]).is_err(), "{name:?}: {line:?} is refused");
        }
        assert_eq!(pick("3", &listed, &[]), Ok(vec![2]), "{name:?}");
    }
}

#[test]
fn a_name_shown_differently_from_how_it_reads_makes_the_list_rows_only() {
    // Edge or inner whitespace, a comma, and anything the list shows escaped.
    for name in [
        " lead",
        "trail ",
        "\u{a0}nbsp",
        "in\u{3000}side",
        "a,b",
        "bell\u{7}",
        "quo\"te",
        "back\\slash",
    ] {
        let listed = npm(&["ok", name]);
        assert!(pick("ok", &listed, &[]).is_err(), "{name:?}");
        assert_eq!(pick("1", &listed, &[]), Ok(vec![0]), "{name:?}");
    }
    for name in ["é", "@scope/pkg", "a-b", "a.b_c", "1-2"] {
        let listed = npm(&["ok", name]);
        assert_eq!(pick("ok", &listed, &[]), Ok(vec![0]), "{name:?} can be typed");
    }
}

#[test]
fn in_a_rows_only_list_a_number_is_a_row_even_when_a_package_has_that_name() {
    // Rows: `2`, `1`, `a b`.
    let listed = npm(&["2", "1", "a b"]);
    assert_eq!(pick("1", &listed, &[]), Ok(vec![0]));
    assert_eq!(pick("2-3", &listed, &[]), Ok(vec![1, 2]));
    assert!(pick("npm/1", &listed, &[]).is_err());
}

#[test]
fn a_rows_only_single_pick_ignores_the_name_lookup() {
    // The product question resolves names its own way; a row is still a row.
    let lookup = |word: &str| (word == "tool" || word == "1").then_some(Ok(1));
    assert!(pick_one("tool", &["cargo/a b", "cargo/tool"], &lookup).is_err());
    assert_eq!(pick_one("1", &["cargo/a b", "cargo/tool"], &lookup), Ok(vec![0]));
    assert_eq!(pick_one("2", &["cargo/a b", "cargo/tool"], &lookup), Ok(vec![1]));
    assert_eq!(pick_one("1", &["cargo/app", "cargo/tool"], &lookup), Ok(vec![1]));
}

#[test]
fn an_empty_line_keeps_the_marked_ones_and_one_pick_needs_exactly_one() {
    let listed = names(&["a", "b", "c"]);
    assert_eq!(answer("  ", &listed, &[false, true, true], false), Ok(vec![1, 2]));
    assert_eq!(answer("", &listed, &[], false), Ok(vec![]));
    assert_eq!(answer("2", &listed, &[], true), Ok(vec![1]));
    for line in ["", "1 2", "1-2"] {
        assert_eq!(
            answer(line, &listed, &[], true),
            Err("pick exactly one".to_owned()),
            "{line:?}"
        );
    }
}
