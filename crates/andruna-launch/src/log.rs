//! The launcher's short log: `<data root>\logs\launch.log`.
//!
//! Each run writes a few logfmt lines (as sysd's log): what was asked
//! (`launch`), whether sysd had to be started, and how it ended
//! (`launch_done`, `launch_cancelled` or `launch_failed` with the error).
//! A start that fails before sysd sees it (sysd does not start, does not
//! answer, refuses) leaves a trace only here; the manager's problem report
//! carries the end of this file.
//!
//! The file is kept small: past [`MAX_BYTES`] it becomes `launch.1.log`
//! (the previous one is dropped) and a new one starts. Writing never fails
//! the launch: errors are ignored.

use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// Size at which the log is rotated.
pub const MAX_BYTES: u64 = 64 << 10;

/// The log file's stem in the logs directory.
pub const STEM: &str = "launch";

static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Logs to `<root>\logs` from now on (only the first call has an effect).
pub fn init(root: &Path) {
    let _ = DIR.set(root.join("logs"));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Error,
}

/// Writes one event with its fields; nothing before [`init`].
pub fn event(level: Level, event: &str, fields: &[(&str, &str)]) {
    let Some(dir) = DIR.get() else { return };
    write(
        dir,
        MAX_BYTES,
        &format_line(&utc_now(), level, event, fields),
    );
}

/// One logfmt line with its newline.
pub fn format_line(ts: &str, level: Level, event: &str, fields: &[(&str, &str)]) -> String {
    let level = match level {
        Level::Info => "info",
        Level::Error => "error",
    };
    let mut line = format!("ts={ts} level={level} pid={} event=", std::process::id());
    push_value(&mut line, event);
    for (k, v) in fields {
        line.push(' ');
        line.push_str(k);
        line.push('=');
        push_value(&mut line, v);
    }
    line.push('\n');
    line
}

/// A value bare when it can be, else quoted with escapes.
fn push_value(out: &mut String, v: &str) {
    let bare = !v.is_empty()
        && !v
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '=');
    if bare {
        out.push_str(v);
        return;
    }
    out.push('"');
    for c in v.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Appends `line` to `<dir>\launch.log`, rotating it first when the line
/// would take it past `max`.
pub fn write(dir: &Path, max: u64, line: &str) {
    let _ = fs::create_dir_all(dir);
    let path = dir.join(format!("{STEM}.log"));
    let size = fs::metadata(&path).map_or(0, |m| m.len());
    if size > 0 && size + line.len() as u64 > max {
        // Another launcher may rotate at the same moment: errors ignored.
        let _ = fs::rename(&path, dir.join(format!("{STEM}.1.log")));
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// Now as `2026-12-06T10:00:00.123Z`.
fn utc_now() -> String {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    utc(d.as_secs() as i64, d.subsec_millis())
}

/// A Unix time in seconds and milliseconds as an ISO 8601 UTC timestamp.
pub fn utc(secs: i64, millis: u32) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (proleptic Gregorian).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_are_utc_iso_8601() {
        assert_eq!(utc(0, 0), "1970-01-01T00:00:00.000Z");
        assert_eq!(utc(951_782_400, 5), "2000-02-29T00:00:00.005Z");
        assert_eq!(utc(1_796_515_200 + 3661, 123), "2026-12-06T01:01:01.123Z");
    }

    #[test]
    fn lines_are_logfmt() {
        let pid = std::process::id();
        assert_eq!(
            format_line(
                "T",
                Level::Error,
                "launch_failed",
                &[("package", "com.example"), ("detail", "no \"sysd\"")]
            ),
            format!(
                "ts=T level=error pid={pid} event=launch_failed package=com.example detail=\"no \\\"sysd\\\"\"\n"
            )
        );
    }

    #[test]
    fn the_log_stays_small() {
        let dir = std::env::temp_dir().join(format!("andruna-launch-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let line = format!("{}\n", "x".repeat(39));
        for _ in 0..30 {
            write(&dir, 200, &line);
        }
        for name in ["launch.log", "launch.1.log"] {
            let len = fs::metadata(dir.join(name)).unwrap().len();
            assert!(len > 0 && len <= 200, "{name}: {len}");
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        fs::remove_dir_all(&dir).unwrap();
    }
}
