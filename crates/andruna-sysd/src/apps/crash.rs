//! Crash reports from what an app wrote to standard error before it ended.
//!
//! The runtime reports a crash on standard error, as it does into logcat on
//! a device: an uncaught exception as `Exception in thread "<name>" ...`
//! with its stack, a native fault through the linker's report
//! (`[andruna-linker] guest fault ...`), a fatal signal as
//! `[andruna-lx] process terminated by signal <n>`, an abort as `F/...`
//! lines. sysd keeps the last lines of each app's standard error and
//! turns them into the summary of an `AppCrashed` event.
//!
//! The exit code says by itself whether a signal ended the process: lx
//! ends it with `0xE0A00000 | wait status` (ADR 0040), decoded with
//! `andruna_lx::signal::decode_exit_code`.
//!
//! A summary holds only the fatal report: the uncaught exception (the
//! runtime's `Exception in thread` block or the framework's `FATAL
//! EXCEPTION` block), the linker's fault report, the abort lines or the
//! signal. Warnings an app wrote before it ended are never part of it.
//!
//! A process that something outside ended (`TerminateProcess`, the Task
//! Manager, a test's cleanup) is not a crash: it sent no exit status, wrote
//! no fatal report, and its exit code is neither a guest signal nor a
//! Windows exception status. [`classify`] calls it [`Ending::Killed`].

use std::collections::VecDeque;

use andruna_ipc::host::{Crash, CrashKind};
use andruna_lx::signal::{ExitStatus, decode_exit_code};

/// Lines of standard error kept per process.
pub const TAIL_LINES: usize = 64;

/// Stack lines kept in a summary.
const STACK_LINES: usize = 8;

/// The last lines of a stream.
#[derive(Debug, Default)]
pub struct Tail(VecDeque<String>);

impl Tail {
    pub fn push(&mut self, line: &str) {
        if self.0.len() == TAIL_LINES {
            self.0.pop_front();
        }
        self.0
            .push_back(line.trim_end_matches(['\r', '\n']).to_string());
    }

    pub fn lines(&self) -> Vec<String> {
        self.0.iter().cloned().collect()
    }
}

/// How a host process ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Ending {
    /// Exit status 0.
    Clean,
    /// Ended from outside the app: no exit status from the host, no fatal
    /// report, an exit code that is neither a guest signal nor a Windows
    /// exception status. Not a crash; no dialog.
    Killed,
    Crashed(Crash),
}

/// How the process ended: its exit `code`, the `status` the app ended with
/// (the host's `Exit`, absent when the host never sent one), the host's own
/// crash report and the last lines of standard error.
pub fn classify(
    code: u32,
    status: Option<i32>,
    host_crash: Option<Crash>,
    stderr: &[String],
) -> Ending {
    let effective = status.map_or(i64::from(code), i64::from);
    let Some(c) = from_output(effective, stderr) else {
        return Ending::Clean;
    };
    let windows_exception = (0xC000_0000..0xFFFF_FFFF).contains(&code);
    if status.is_none()
        && host_crash.is_none()
        && c.kind == CrashKind::Other
        && fatal_report(stderr).is_none()
        && !windows_exception
        // A panic of the host itself (Rust's report).
        && !stderr.iter().any(|l| l.contains("panicked at"))
    {
        return Ending::Killed;
    }
    Ending::Crashed(match host_crash {
        Some(h) if c.kind == CrashKind::Other => h,
        _ => c,
    })
}

/// The crash report for a process that ended with `code` after writing
/// `stderr` (its last lines). `None` for a clean exit (`code` 0).
pub fn from_output(code: i64, stderr: &[String]) -> Option<Crash> {
    if code == 0 {
        return None;
    }
    if let Some(c) = fatal_report(stderr) {
        return Some(c);
    }
    let signal = signal_of(code).or_else(|| {
        stderr.iter().rev().find_map(|l| {
            l.strip_prefix("[andruna-lx] process terminated by signal ")
                .and_then(|n| n.trim().parse::<i32>().ok())
        })
    });
    let kind = match signal {
        Some(6) => CrashKind::Abort,
        Some(_) => CrashKind::NativeFault,
        None => CrashKind::Other,
    };
    let summary = match signal {
        Some(sig) if signal_of(code).is_none() => format!("the process was ended by signal {sig}"),
        _ => describe_code(code),
    };
    Some(Crash { kind, summary })
}

/// The fatal report in `stderr`, if there is one: an uncaught exception,
/// the linker's fault report or the runtime's abort lines.
pub fn fatal_report(stderr: &[String]) -> Option<Crash> {
    if let Some(c) = fatal_exception(stderr) {
        return Some(c);
    }
    if let Some(i) = stderr
        .iter()
        .rposition(|l| l.starts_with("Exception in thread \""))
    {
        let head = &stderr[i];
        // `Exception in thread "main" java.lang.X: message`
        let what = head
            .split_once("\" ")
            .map_or(head.as_str(), |x| x.1)
            .to_string();
        let thread = head
            .strip_prefix("Exception in thread \"")
            .and_then(|r| r.split('"').next())
            .unwrap_or("?");
        let mut summary = format!("{what}\n(thread \"{thread}\")");
        for l in stderr[i + 1..]
            .iter()
            .take_while(|l| l.starts_with('\t') || l.starts_with("Caused by:"))
            .take(STACK_LINES)
        {
            summary.push('\n');
            summary.push_str(l.trim());
        }
        return Some(Crash {
            kind: CrashKind::UncaughtException,
            summary,
        });
    }
    if let Some(i) = stderr
        .iter()
        .rposition(|l| l.starts_with("[andruna-linker] guest fault"))
    {
        let summary = stderr[i..]
            .iter()
            .take_while(|l| l.starts_with("[andruna-linker]"))
            .take(STACK_LINES + 1)
            .map(|l| l.trim_start_matches("[andruna-linker] ").trim())
            .collect::<Vec<_>>()
            .join("\n");
        return Some(Crash {
            kind: CrashKind::NativeFault,
            summary,
        });
    }
    // The runtime's abort: its `F/` lines (a failed check, `Runtime
    // aborting`), nothing else.
    let fatal: Vec<&str> = stderr
        .iter()
        .map(|l| l.trim())
        .filter(|l| l.starts_with("F/") || l.contains("Runtime aborting"))
        .collect();
    if !fatal.is_empty() {
        return Some(Crash {
            kind: CrashKind::Abort,
            summary: fatal[fatal.len().saturating_sub(STACK_LINES)..].join("\n"),
        });
    }
    None
}

/// The framework's report of an uncaught exception
/// (`RuntimeInit`'s handler writes it to the log as `AndroidRuntime`):
/// `E/AndroidRuntime(<pid>): FATAL EXCEPTION: <thread>`, then the process
/// line, the exception and its stack, each with the same log prefix.
fn fatal_exception(stderr: &[String]) -> Option<Crash> {
    let i = stderr
        .iter()
        .rposition(|l| l.contains("FATAL EXCEPTION: "))?;
    let thread = stderr[i]
        .split_once("FATAL EXCEPTION: ")
        .map_or("?", |x| x.1.trim());
    // The text after the log prefix (`E/AndroidRuntime(123): `).
    let body = |l: &String| -> Option<String> { l.split_once("): ").map(|x| x.1.to_string()) };
    let prefix = stderr[i].split_once("): ").map(|x| x.0);
    let mut lines = stderr[i + 1..]
        .iter()
        .take_while(|l| prefix.is_some_and(|p| l.starts_with(p)))
        .filter_map(body)
        .filter(|b| !b.starts_with("Process: "));
    let what = lines.next()?;
    let mut summary = format!("{}\n(thread \"{thread}\")", what.trim());
    for l in lines
        .take_while(|l| l.starts_with('\t') || l.starts_with("Caused by:"))
        .take(STACK_LINES)
    {
        summary.push('\n');
        summary.push_str(l.trim());
    }
    Some(Crash {
        kind: CrashKind::UncaughtException,
        summary,
    })
}

/// The signal that ended a process with exit code `code` (ADR 0040).
pub fn signal_of(code: i64) -> Option<i32> {
    match decode_exit_code(code as u32) {
        ExitStatus::Signaled { sig, .. } => Some(sig),
        _ => None,
    }
}

/// Text for an exit code without output: signal deaths by signal, NTSTATUS
/// codes in hex.
pub fn describe_code(code: i64) -> String {
    let c = code as u32;
    if let ExitStatus::Signaled { sig, core } = decode_exit_code(c) {
        return format!(
            "the process was ended by signal {sig}{}",
            if core { " (core)" } else { "" }
        );
    }
    if c >= 0xC000_0000 {
        format!("the process ended with status {c:#010x}")
    } else {
        format!("the process ended with code {code}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<String> {
        s.lines().map(str::to_string).collect()
    }

    #[test]
    fn uncaught_exception() {
        let out = lines(
            "E/dalvikvm(1): IcuRegistration: no time zone files\n\
             Exception in thread \"main\" java.lang.NullPointerException: Attempt to read from field 'int Faults.value'\n\
             \tat Faults.read(Faults.java:10)\n\
             \tat Faults.main(Faults.java:23)\n",
        );
        let c = from_output(1, &out).unwrap();
        assert_eq!(c.kind, CrashKind::UncaughtException);
        assert_eq!(
            c.summary,
            "java.lang.NullPointerException: Attempt to read from field 'int Faults.value'\n\
             (thread \"main\")\nat Faults.read(Faults.java:10)\nat Faults.main(Faults.java:23)"
        );
        assert_eq!(from_output(0, &out), None);
    }

    #[test]
    fn faults_signals_and_others() {
        let c = from_output(
            0xC000_0005,
            &lines(
                "[andruna-linker] guest fault 0xc0000005 at 0x1234 libfoo.so+0x34\n\
                 [andruna-linker]   read from address 0x0\n\
                 [andruna-linker]   #1 0x99 libart.so+0x10\nother\n",
            ),
        )
        .unwrap();
        assert_eq!(c.kind, CrashKind::NativeFault);
        assert!(
            c.summary.starts_with("guest fault 0xc0000005"),
            "{}",
            c.summary
        );
        assert_eq!(c.summary.lines().count(), 3);
        let c = from_output(
            134,
            &lines("F/art: check failed\n[andruna-lx] process terminated by signal 6\n"),
        )
        .unwrap();
        assert_eq!(c.kind, CrashKind::Abort);
        let c = from_output(
            139,
            &lines("[andruna-lx] process terminated by signal 11\n"),
        )
        .unwrap();
        assert_eq!(c.kind, CrashKind::NativeFault);
        // A signal death is known from the exit code alone.
        let c = from_output(0xE0A0_008B, &[]).unwrap();
        assert_eq!(c.kind, CrashKind::NativeFault);
        assert_eq!(c.summary, "the process was ended by signal 11 (core)");
        let c = from_output(
            0xE0A0_0086,
            &lines(
                "last words
",
            ),
        )
        .unwrap();
        assert_eq!(c.kind, CrashKind::Abort);
        assert_eq!(signal_of(0xE0A0_0009), Some(9));
        assert_eq!(signal_of(139), None);
        let c = from_output(3, &[]).unwrap();
        assert_eq!(c.kind, CrashKind::Other);
        assert_eq!(c.summary, "the process ended with code 3");
        assert!(describe_code(0xC000_0409).contains("0xc0000409"));
    }

    /// The process that a test's cleanup ended on 2026-12-01: warnings,
    /// then `TerminateProcess(-1)`. Not a crash, and nothing of the
    /// warnings is a summary.
    #[test]
    fn ended_from_outside_is_killed_not_a_crash() {
        let out = lines(
            "W/SystemServiceRegistry(30744): No service published for: netstats\n\
             E/TrafficStats(30744): TrafficStats not initialized, uid=10001\n\
             W/Activity(30744): notifyVoiceInteractionManagerServiceActivityEvent: Can not get VoiceInteractionManagerService\n",
        );
        assert_eq!(classify(0xFFFF_FFFF, None, None, &out), Ending::Killed);
        // taskkill /F
        assert_eq!(classify(1, None, None, &out), Ending::Killed);
        assert_eq!(classify(0, None, None, &out), Ending::Clean);
        // The app ended itself with a status: its choice, reported as before.
        match classify(1, Some(1), None, &out) {
            Ending::Crashed(c) => {
                assert_eq!(c.kind, CrashKind::Other);
                assert_eq!(c.summary, "the process ended with code 1");
            }
            e => panic!("{e:?}"),
        }
        // A Windows exception in the host is a crash, with no warnings.
        match classify(0xC000_0005, None, None, &out) {
            Ending::Crashed(c) => {
                assert!(c.summary.contains("0xc0000005"), "{}", c.summary);
                assert!(!c.summary.contains("netstats"));
            }
            e => panic!("{e:?}"),
        }
        // A guest signal is a crash.
        assert!(matches!(
            classify(0xE0A0_008B, None, None, &out),
            Ending::Crashed(Crash {
                kind: CrashKind::NativeFault,
                ..
            })
        ));
        // The host's own report wins over an unrecognized ending.
        let host = Crash {
            kind: CrashKind::NativeFault,
            summary: "guest fault".into(),
        };
        assert_eq!(
            classify(0xFFFF_FFFF, None, Some(host.clone()), &out),
            Ending::Crashed(host)
        );
    }

    #[test]
    fn framework_fatal_exception_is_the_summary() {
        let out = lines(
            "W/ContextImpl(77): something unrelated\n\
             E/AndroidRuntime(77): FATAL EXCEPTION: main\n\
             E/AndroidRuntime(77): Process: org.example, PID: 77\n\
             E/AndroidRuntime(77): java.lang.IllegalStateException: boom\n\
             E/AndroidRuntime(77): \tat org.example.Main.onCreate(Main.java:5)\n\
             E/AndroidRuntime(77): Caused by: java.lang.NullPointerException\n\
             W/Later(77): a warning after the report\n",
        );
        // Killed by its handler after the report: still a crash.
        match classify(0xFFFF_FFFF, None, None, &out) {
            Ending::Crashed(c) => {
                assert_eq!(c.kind, CrashKind::UncaughtException);
                assert_eq!(
                    c.summary,
                    "java.lang.IllegalStateException: boom\n(thread \"main\")\n\
                     at org.example.Main.onCreate(Main.java:5)\nCaused by: java.lang.NullPointerException"
                );
            }
            e => panic!("{e:?}"),
        }
    }

    #[test]
    fn tail_keeps_the_last_lines() {
        let mut t = Tail::default();
        for i in 0..100 {
            t.push(&format!("{i}\r\n"));
        }
        let l = t.lines();
        assert_eq!(l.len(), TAIL_LINES);
        assert_eq!(l.last().unwrap(), "99");
    }
}
