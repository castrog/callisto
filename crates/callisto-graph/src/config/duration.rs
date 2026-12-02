//! Whole-second durations written as `90s`, `6m` or `1h`.

use std::time::Duration;

/// The longest duration a config value may name.
pub const MAX_DURATION: Duration = Duration::from_secs(3600);

/// Parses `<digits><s|m|h>`; zero and anything over [`MAX_DURATION`] are rejected.
pub fn parse_duration(text: &str) -> Option<Duration> {
    let (digits, unit) = text.split_at_checked(text.len().checked_sub(1)?)?;
    let seconds_per_unit = match unit {
        "s" => 1,
        "m" => 60,
        "h" => 3600,
        _ => return None,
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let duration = Duration::from_secs(digits.parse::<u64>().ok()?.checked_mul(seconds_per_unit)?);
    (!duration.is_zero() && duration <= MAX_DURATION).then_some(duration)
}

/// The shortest exact spelling: `6m` for 360 seconds, `90s` for 90.
pub fn render_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    if seconds != 0 && seconds.is_multiple_of(3600) {
        format!("{}h", seconds / 3600)
    } else if seconds != 0 && seconds.is_multiple_of(60) {
        format!("{}m", seconds / 60)
    } else {
        format!("{seconds}s")
    }
}

#[cfg(test)]
mod tests;
