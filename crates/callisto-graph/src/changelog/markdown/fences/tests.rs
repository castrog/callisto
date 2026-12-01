use super::Fences;

fn classify(text: &str) -> Vec<bool> {
    let mut fences = Fences::default();
    text.lines().map(|line| fences.is_code(line)).collect()
}

#[test]
fn a_fence_and_its_contents_are_code() {
    assert_eq!(classify("a\n```sh\n# x\n```\nb"), [false, true, true, true, false]);
    assert_eq!(classify("~~~\n# x\n~~~"), [true, true, true]);
}

#[test]
fn a_fence_opened_on_a_bullet_closes_indented() {
    assert_eq!(classify("- ```md\n  # Title\n  ```\n# Real"), [true, true, true, false]);
    assert_eq!(classify("1. ```\n   # Title\n   ```"), [true, true, true]);
}

#[test]
fn a_shorter_or_different_fence_does_not_close() {
    assert_eq!(classify("````\n```\n# x\n````\n# y"), [true, true, true, true, false]);
    assert_eq!(classify("```\n~~~\n# x\n```"), [true, true, true, true]);
}

#[test]
fn inline_code_on_one_line_is_not_a_fence() {
    assert_eq!(classify("```a``` text\n# Real"), [false, false]);
}

#[test]
fn a_list_marker_is_followed_by_a_space_a_tab_or_the_end_of_the_line() {
    use super::strip_list_marker;
    for (text, rest) in [
        ("- item", "item"),
        ("* item", "item"),
        ("+ item", "item"),
        ("1. item", "item"),
        ("12) item", "item"),
        ("1.\titem", "item"),
        ("-\titem", "item"),
        ("1.", ""),
        ("-", ""),
    ] {
        assert_eq!(strip_list_marker(text), rest, "{text:?}");
    }
    for text in [
        "1.5x faster",
        "**bold**",
        "---",
        "-item",
        "1234567890. too many digits",
        "1 . spaced",
        "word",
    ] {
        assert_eq!(strip_list_marker(text), text, "{text:?}");
    }
}

#[test]
fn a_fence_opened_after_a_tab_separated_marker_is_a_fence() {
    assert_eq!(classify("1.\t```sh\n   # x\n   ```\n# Real"), [true, true, true, false]);
}
