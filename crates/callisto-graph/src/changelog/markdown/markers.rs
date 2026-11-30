//! `Breaking:` and `Action:` markers in a changeset summary.

use super::fences::{strip_list_marker, Fences};
use super::headings::atx_level;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkerKind {
    Breaking,
    Action,
}

/// A marker paragraph: its kind and its text, marker word removed and lines joined by single spaces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Marker {
    pub(crate) kind: MarkerKind,
    pub(crate) text: String,
}

const PREFIXES: [(&str, MarkerKind); 4] = [
    ("**Breaking:**", MarkerKind::Breaking),
    ("**Action:**", MarkerKind::Action),
    ("Breaking:", MarkerKind::Breaking),
    ("Action:", MarkerKind::Action),
];

/// The markers of `summary` in order. A marker is a paragraph whose first line starts at column 0 with `Breaking:` or
/// `Action:`, optionally bold. Fenced code, list items and indented code never hold one, and a marker with no text is
/// not a marker.
pub(crate) fn extract_markers(summary: &str) -> Vec<Marker> {
    let mut markers = Vec::new();
    let mut fences = Fences::default();
    let mut paragraph: Vec<&str> = Vec::new();
    for line in summary.lines() {
        let skipped = fences.is_code(line) || line.trim().is_empty() || atx_level(line).is_some();
        if skipped || ends_paragraph(&paragraph, line) {
            markers.extend(marker_of(&paragraph));
            paragraph.clear();
        }
        if !skipped {
            paragraph.push(line);
        }
    }
    markers.extend(marker_of(&paragraph));
    markers
}

/// Whether `line` cannot continue `paragraph`: it opens a heading or list item, or ends an indented code block.
fn ends_paragraph(paragraph: &[&str], line: &str) -> bool {
    let Some(first) = paragraph.first() else {
        return false;
    };
    let trimmed = line.trim_start();
    atx_level(line).is_some()
        || strip_list_marker(trimmed) != trimmed
        || (first.starts_with("    ") && !line.starts_with("    "))
}

fn marker_of(paragraph: &[&str]) -> Option<Marker> {
    let first = paragraph.first()?;
    let (prefix, kind) = PREFIXES.iter().find(|(prefix, _)| first.starts_with(prefix))?;
    let text = std::iter::once(&first[prefix.len()..])
        .chain(paragraph[1..].iter().copied())
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!text.is_empty()).then_some(Marker { kind: *kind, text })
}

#[cfg(test)]
mod tests;
