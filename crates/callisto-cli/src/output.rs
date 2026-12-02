use std::io::{self, Write};

use serde::Serialize;

use crate::cli::OutputFormat;

/// Writes a JSON document that is not a report, such as the intent `release inspect` echoes, which carries its own
/// version. A report goes through [`emit_report`], the only way to get the envelope and `schemaVersion`; this is
/// crate-private so a command cannot bypass it.
pub(crate) fn write_document<W: io::Write, S: Serialize + ?Sized>(w: &mut W, val: &S) -> io::Result<()> {
    let text = serde_json::to_string_pretty(val)?;
    writeln!(w, "{text}")
}

/// Serializes any `Report` value to the one JSON success envelope every
/// command shares: `{schemaVersion, command, dryRun, ...payload,
/// diagnostics}`. `command` comes from `R::COMMAND`, `schemaVersion` from
/// the payload's own `Report::schema_version()` (re-inserted at the top
/// level rather than left flattened, so it appears exactly once). Callers
/// pass their `Report` to this function instead of hand-building a JSON envelope.
pub fn emit_report<W: io::Write, R: callisto_model::Report>(w: &mut W, val: &R, dry_run: bool) -> io::Result<()> {
    let mut value = serde_json::to_value(val)?;
    if let serde_json::Value::Object(map) = &mut value {
        map.insert("schemaVersion".to_string(), serde_json::json!(val.schema_version()));
        map.insert("command".to_string(), serde_json::json!(R::COMMAND));
        map.insert("dryRun".to_string(), serde_json::json!(dry_run));
    }
    let text = serde_json::to_string_pretty(&value)?;
    writeln!(w, "{text}")
}

/// Standard output as every command writes it. A reader that closes it early (`callisto status | head`) ends the
/// output, not the command: a write to the closed pipe counts as done. Any other write error is returned.
pub struct Stdout<W>(W);

impl<W: Write> Stdout<W> {
    pub fn new(inner: W) -> Self {
        Self(inner)
    }
}

/// The process's stdout, through [`Stdout`].
#[expect(clippy::disallowed_methods, reason = "the one place stdout is opened for writing")]
pub fn stdout() -> Stdout<io::Stdout> {
    Stdout::new(io::stdout())
}

impl<W: Write> Write for Stdout<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self.0.write(buf) {
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(buf.len()),
            result => result,
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self.0.flush() {
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
            result => result,
        }
    }
}

/// Writes `bytes` to [`stdout`].
pub fn write_stdout(bytes: &[u8]) -> io::Result<()> {
    stdout().write_all(bytes)
}

/// Writes one line (plus trailing newline) through [`write_stdout`].
pub fn emit_line(line: &str) -> io::Result<()> {
    write_stdout(format!("{line}\n").as_bytes())
}

pub use callisto_graph::note::advise;

/// Writes one line of wizard narration (`callisto add`'s step prompts) to stderr, off stdout so a script piping
/// stdout never sees prompt text mixed into a report or changeset preview.
pub fn prompt_line(line: &str) -> io::Result<()> {
    writeln!(io::stderr(), "{line}")
}

/// A progress line: stdout in text; in JSON, where stdout carries only the report, an advisory line on stderr.
pub fn log_line(format: OutputFormat, line: &str) -> io::Result<()> {
    match format {
        OutputFormat::Json => {
            advise(&mut io::stderr(), format_args!("{line}\n"));
            Ok(())
        }
        OutputFormat::Text => emit_line(line),
    }
}

#[cfg(test)]
mod tests;
