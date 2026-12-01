//! Replacing string values inside JSON text without touching anything else.
//!
//! Re-serializing a whole `package.json` to change one version rewrites every inline array and object in it, so a
//! version bump becomes a noisy diff. A change that only replaces string values is made on the original text instead.

use jsonc_parser::cst::{CstInputValue, CstRootNode};
use jsonc_parser::ParseOptions;
use serde_json::{Map, Value};

/// Every string value that differs between `before` and `after`, as `(key path, new value)`; `None` when they differ
/// in anything else (a key added or removed, a changed array, a changed type), which needs the whole document written.
pub(crate) fn string_edits(
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> Option<Vec<(Vec<String>, String)>> {
    let mut edits = Vec::new();
    objects_differ_only_in_strings(before, after, &mut Vec::new(), &mut edits).then_some(edits)
}

fn objects_differ_only_in_strings(
    before: &Map<String, Value>,
    after: &Map<String, Value>,
    path: &mut Vec<String>,
    edits: &mut Vec<(Vec<String>, String)>,
) -> bool {
    if before.len() != after.len() {
        return false;
    }
    for (key, old) in before {
        let Some(new) = after.get(key) else {
            return false;
        };
        path.push(key.clone());
        let same_shape = match (old, new) {
            (Value::String(old), Value::String(new)) => {
                if old != new {
                    edits.push((path.clone(), new.clone()));
                }
                true
            }
            (Value::Object(old), Value::Object(new)) => objects_differ_only_in_strings(old, new, path, edits),
            (old, new) => old == new,
        };
        path.pop();
        if !same_shape {
            return false;
        }
    }
    true
}

/// `source` with each edit's string value replaced; `None` when a path does not lead to an existing string.
pub(crate) fn replace_strings(source: &str, edits: &[(Vec<String>, String)]) -> Option<String> {
    let root = CstRootNode::parse(source, &ParseOptions::default()).ok()?;
    for (path, value) in edits {
        let (last, parents) = path.split_last()?;
        let mut object = root.object_value()?;
        for key in parents {
            object = object.object_value(key)?;
        }
        let property = object.get(last)?;
        property.value()?.as_string_lit()?;
        property.set_value(CstInputValue::String(value.clone()));
    }
    Some(root.to_string())
}

#[cfg(test)]
mod tests;
