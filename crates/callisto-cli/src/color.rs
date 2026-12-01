//! The one color/table decision, shared by every command's text-format output.
//!
//! `NO_COLOR` (non-empty) always wins over everything else; otherwise
//! `CLICOLOR_FORCE`/`FORCE_COLOR` force color on (anstream's own auto-detection
//! doesn't see `FORCE_COLOR`, hence checking it explicitly here); otherwise
//! anstream's own TTY auto-detection decides. Color and box-drawing table
//! formatting are never decided independently -- callers gate both off the
//! same [`enabled`] result.

/// Resolves the color/table `ColorChoice` from the real process environment and stdout.
pub fn resolve() -> anstream::ColorChoice {
    resolve_with(&|name| std::env::var(name).ok())
}

#[expect(clippy::disallowed_methods, reason = "only asks whether stdout is a terminal")]
fn resolve_with(var: &dyn Fn(&str) -> Option<String>) -> anstream::ColorChoice {
    if var("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        return anstream::ColorChoice::Never;
    }
    if var("CLICOLOR_FORCE").is_some() || var("FORCE_COLOR").is_some() {
        return anstream::ColorChoice::Always;
    }
    anstream::AutoStream::choice(&std::io::stdout())
}

/// True when color and box-drawing table formatting should render for stdout.
pub fn enabled() -> bool {
    resolve() != anstream::ColorChoice::Never
}

/// The shared stdout sink over an `AutoStream` using the one resolved `ColorChoice`, so any ANSI codes a renderer
/// emits are stripped when color is disabled.
#[expect(clippy::disallowed_methods, reason = "wrapped in the shared stdout sink")]
pub fn stdout() -> crate::output::Stdout<anstream::AutoStream<std::io::Stdout>> {
    crate::output::Stdout::new(anstream::AutoStream::new(std::io::stdout(), resolve()))
}

#[cfg(test)]
mod tests;
