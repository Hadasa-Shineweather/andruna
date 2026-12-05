//! The job of a package: every app process runs in a job of its own,
//! nested in the supervisor's kill-on-close job, with the UI limits of
//! [`UI_LIMITS`].
//!
//! The job is part of the app-owned window path (`window_owner = "app"`,
//! ADR 0172): [`crate::apps::start_host`] starts an app through [`launch`]
//! when its [`crate::apps::StartContext::package_job`] is set, which the
//! supervisor does while [`crate::supervisor::Supervisor::package_jobs`]
//! is on (with `window_owner = "app"`, the settings file or
//! `ANDRUNA_WINDOW_OWNER`). With the default `window_owner = "sysd"`
//! every app process stays directly in the supervisor's job, as before.
//!
//! The processes an app starts (WebView2's browser, renderer and GPU
//! processes) inherit the job: it does not allow breakaway. The job ends
//! with the supervisor's job, which kills the whole hierarchy when sysd's
//! handle closes.
//!
//! The evidence for each flag is spike S9 task T1 (the probe of what one
//! package's process can do to another's window, per limit, measured
//! 2026-12-04).

use std::io;
use std::os::windows::io::{AsHandle, BorrowedHandle, OwnedHandle};

use windows::Win32::System::JobObjects::{
    JOB_OBJECT_UILIMIT_DESKTOP, JOB_OBJECT_UILIMIT_DISPLAYSETTINGS, JOB_OBJECT_UILIMIT_EXITWINDOWS,
    JOB_OBJECT_UILIMIT_GLOBALATOMS, JOB_OBJECT_UILIMIT_READCLIPBOARD,
    JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS, JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
};

use super::win;
use crate::appcontainer::{self, ContainedProcess, Launch, SandboxError};

/// The supervisor's job, in which every package's job is nested.
pub use crate::sys::Job as OuterJob;

/// The UI limits (`JOBOBJECT_BASIC_UI_RESTRICTIONS`) of every package's
/// job. This is the only place that decides them.
///
/// Not in the set, on purpose:
///
/// - `JOB_OBJECT_UILIMIT_HANDLES` must never be set on an app's job.
///   WebView2's processes inherit the job, and under this limit its
///   renderer does not start: the T1 probe got `processFailed` with
///   `launchFailed` and exit code `0x12`, and no page loaded. It is the
///   limit that would hide other packages' windows; Windows already
///   refuses `PostMessage`, `SendMessage`, `SetWindowPos` and
///   `AttachThreadInput` between two packages' windows without it.
/// - The clipboard limits: see [`CLIPBOARD_LIMITS`].
pub const UI_LIMITS: u32 =
    // A global atom table of the job's own: the app's global atoms are
    // not seen outside it, and it does not see the desktop's. T1: an atom
    // added by the app was no longer seen by the launcher; the IME
    // context, TSF, the drop target and messages from sysd still worked.
    JOB_OBJECT_UILIMIT_GLOBALATOMS.0
    // No `SystemParametersInfo` changes. T1: the AppContainer refuses
    // them already (access denied), so this adds depth, at no cost.
    | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS.0
    // No `CreateDesktop` or `SwitchDesktop`. T1: refused by the
    // AppContainer already; depth, at no cost.
    | JOB_OBJECT_UILIMIT_DESKTOP.0
    // No `ChangeDisplaySettings`. T1: fails in the AppContainer already;
    // depth, at no cost.
    | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS.0
    // No `ExitWindowsEx` (log off, shut down). T1 did not exercise it
    // (where it is allowed it ends the session); an app never needs it.
    | JOB_OBJECT_UILIMIT_EXITWINDOWS.0;

/// Every UI limit T1 found safe without WebView2, by name: the candidates
/// for [`UI_LIMITS`]. andruna-webview's per-flag test loads a page under
/// each one alone.
pub const CANDIDATE_LIMITS: &[(&str, u32)] = &[
    ("GLOBALATOMS", JOB_OBJECT_UILIMIT_GLOBALATOMS.0),
    ("SYSTEMPARAMETERS", JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS.0),
    ("DESKTOP", JOB_OBJECT_UILIMIT_DESKTOP.0),
    ("DISPLAYSETTINGS", JOB_OBJECT_UILIMIT_DISPLAYSETTINGS.0),
    ("EXITWINDOWS", JOB_OBJECT_UILIMIT_EXITWINDOWS.0),
];

/// The limits that close the Windows clipboard to the job's processes, so
/// that sysd's clipboard broker is the only way to it. T1: with them the
/// app's direct `OpenClipboard` read and write are refused; without them
/// both succeed, even in the background.
///
/// They are not applied while [`CLIPBOARD_LIMITS_ON`] is false: WebView2's
/// processes are in the job too, and copy and paste inside a page would
/// stop working unless it goes through the broker.
pub const CLIPBOARD_LIMITS: u32 =
    JOB_OBJECT_UILIMIT_READCLIPBOARD.0 | JOB_OBJECT_UILIMIT_WRITECLIPBOARD.0;

/// Whether [`CLIPBOARD_LIMITS`] are part of a package's job. Off until a
/// run of andruna-webview's `copy_and_paste_in_a_page_with_the_clipboard_limits`
/// test shows that copy and paste inside a WebView2 page works with them.
pub const CLIPBOARD_LIMITS_ON: bool = false;

/// The UI limits a package's job gets.
pub const fn limits() -> u32 {
    if CLIPBOARD_LIMITS_ON {
        UI_LIMITS | CLIPBOARD_LIMITS
    } else {
        UI_LIMITS
    }
}

/// A package's job.
#[derive(Debug)]
pub struct PackageJob(OwnedHandle);

impl PackageJob {
    /// A job with the limits of [`limits`].
    pub fn new() -> io::Result<Self> {
        Self::with_limits(limits())
    }

    /// A job with other UI limits (tests of a limit before it is turned
    /// on).
    pub fn with_limits(ui_limits: u32) -> io::Result<Self> {
        win::create_job(ui_limits, false).map(Self)
    }

    /// A job with other UI limits that lets a process created with
    /// `CREATE_BREAKAWAY_FROM_JOB` start outside it
    /// (`JOB_OBJECT_LIMIT_BREAKAWAY_OK`). Diagnostics only: it lets
    /// WebView2's processes leave the package's job and its limits.
    pub fn with_breakaway(ui_limits: u32) -> io::Result<Self> {
        win::create_job(ui_limits, true).map(Self)
    }

    /// Puts a process into the job. A process that is in another job
    /// already makes this job a child of that one.
    pub fn assign(&self, process: BorrowedHandle<'_>) -> io::Result<()> {
        win::assign_to_job(self.0.as_handle(), process)
    }

    /// The job's UI limits, as Windows reports them.
    pub fn ui_limits(&self) -> io::Result<u32> {
        win::job_ui_limits(self.0.as_handle())
    }

    /// The ids of the processes in the job.
    pub fn pids(&self) -> io::Result<Vec<u32>> {
        win::job_pids(self.0.as_handle())
    }

    /// Whether `process` runs in the job.
    pub fn contains(&self, process: BorrowedHandle<'_>) -> io::Result<bool> {
        win::process_in_job(self.0.as_handle(), process)
    }

    pub fn handle(&self) -> BorrowedHandle<'_> {
        self.0.as_handle()
    }
}

/// Whether `process` runs in `job` (or in a job nested in it).
pub fn process_in_job(job: BorrowedHandle<'_>, process: BorrowedHandle<'_>) -> io::Result<bool> {
    win::process_in_job(job, process)
}

/// Starts a process in a package's container as [`appcontainer::launch`]
/// does, in a new job of the package nested in `l.job` (the supervisor's
/// job). The process runs no code outside the package's job: it is created
/// suspended and resumed only after it was assigned, unless `l.suspended`
/// asks for a suspended process. A process that cannot be put into its job
/// is ended.
pub fn launch(l: &Launch<'_>) -> Result<(ContainedProcess, PackageJob), SandboxError> {
    launch_with(l, limits())
}

/// [`launch`] with other UI limits (tests of a limit before it is turned
/// on).
pub fn launch_with(
    l: &Launch<'_>,
    ui_limits: u32,
) -> Result<(ContainedProcess, PackageJob), SandboxError> {
    launch_in(
        l,
        PackageJob::with_limits(ui_limits).map_err(SandboxError::System)?,
    )
}

/// [`launch`] into a job made by the caller (diagnostics: a job of
/// [`PackageJob::with_breakaway`]).
pub fn launch_in(
    l: &Launch<'_>,
    job: PackageJob,
) -> Result<(ContainedProcess, PackageJob), SandboxError> {
    let p = appcontainer::launch(&Launch {
        suspended: true,
        ..*l
    })?;
    if let Err(e) = job.assign(p.process()) {
        p.kill();
        crate::error!(
            "package_job_failed",
            package = l.sandbox.package,
            pid = p.pid,
            error = e
        );
        return Err(SandboxError::System(e));
    }
    if !l.suspended
        && let Err(e) = p.resume()
    {
        p.kill();
        return Err(SandboxError::System(e));
    }
    Ok((p, job))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::JobObjects::JOB_OBJECT_UILIMIT_HANDLES;

    #[test]
    fn the_limit_set_is_the_one_t1_allows() {
        assert_eq!(UI_LIMITS, 0x20 | 0x08 | 0x40 | 0x10 | 0x80);
        // Never: WebView2's renderer does not start under it.
        assert_eq!(UI_LIMITS & JOB_OBJECT_UILIMIT_HANDLES.0, 0);
        assert_eq!(limits() & JOB_OBJECT_UILIMIT_HANDLES.0, 0);
        assert_eq!(CLIPBOARD_LIMITS, 0x02 | 0x04);
        assert_eq!(UI_LIMITS & CLIPBOARD_LIMITS, 0);
    }

    #[test]
    fn the_clipboard_limits_follow_their_switch() {
        if CLIPBOARD_LIMITS_ON {
            assert_eq!(limits(), UI_LIMITS | CLIPBOARD_LIMITS);
        } else {
            assert_eq!(limits(), UI_LIMITS);
        }
    }

    #[test]
    fn a_new_job_has_exactly_the_limits() {
        let job = PackageJob::new().unwrap();
        assert_eq!(job.ui_limits().unwrap(), limits());
        assert!(job.pids().unwrap().is_empty());
        let other = PackageJob::with_limits(UI_LIMITS | CLIPBOARD_LIMITS).unwrap();
        assert_eq!(other.ui_limits().unwrap(), UI_LIMITS | CLIPBOARD_LIMITS);
    }
}
