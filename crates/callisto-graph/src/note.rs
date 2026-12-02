use std::collections::BTreeSet;
use std::io::Write;
use std::sync::{Mutex, OnceLock};

/// Writes advisory text to `err` as given: a note, a warning, an error card or a child's echoed output. Never a
/// report, a prompt or text a decision depends on. Best effort: a closed or failing stream cannot change the result.
pub fn advise(err: &mut dyn Write, text: impl std::fmt::Display) {
    // The result is already decided; a lost advisory line cannot change it.
    drop(write!(err, "{text}"));
}

/// Advises `message` on stderr the first time this process sees it; returns whether it was new.
pub(crate) fn note_once(message: String) -> bool {
    // A command can load the workspace several times; the note describes the workspace, not the load.
    static SEEN: OnceLock<Mutex<BTreeSet<String>>> = OnceLock::new();
    let first = SEEN
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(message.clone());
    if first {
        advise(&mut std::io::stderr(), format_args!("{message}\n"));
    }
    first
}

#[cfg(test)]
mod tests;
