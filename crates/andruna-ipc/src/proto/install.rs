//! Messages of the kinds 0x0060..=0x006F: an install the manager follows
//! and can cancel.
//!
//! [`super::Request::InstallPackage`] answers only at the end. These
//! messages run the same install in sysd's background and let the caller
//! ask how far it is:
//!
//! ```text
//! BeginInstall          strs paths
//! InstallBegun          u64 install
//! WaitInstall           u64 install, u32 after (sequence number),
//!                       u32 timeout_ms
//!   answered with InstallProgress while it runs, Installed (0x8007)
//!   when it is done, or Error (Cancelled, an install error)
//! InstallProgress       u32 seq, u8 stage (InstallStage), u64 done,
//!                       u64 total, u8 cancellable
//! CancelInstall         u64 install
//! InstallCancelNoted    u8 cancelling (0: too late or already ended)
//! ```
//!
//! `done` and `total` are in the stage's own unit (bytes); `total` 0 means
//! the stage cannot tell how far it is (one APK's signature check, dex2oat,
//! the registration), and the manager shows the stage without a fraction.
//! Only the process that began an install may follow or cancel it.
//!
//! An older sysd answers BeginInstall with `UnknownRequest`; the manager
//! then installs with InstallPackage, without progress.

use super::{DecodeError, Reader, Writer};

/// The step an install is in, in the order the steps run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallStage {
    /// Another install or uninstall runs; this one waits.
    Waiting,
    /// The files are copied in (unit: bytes of the given files).
    Copying,
    /// The APKs are read and their signatures verified (unit: bytes of
    /// the APKs; no fraction for one APK).
    Verifying,
    /// Native libraries are extracted (unit: uncompressed bytes).
    ExtractingLibraries,
    /// dex2oat compiles the code (no fraction).
    Compiling,
    /// The package is moved into place and recorded; it can no longer be
    /// cancelled.
    Registering,
    /// Installed; the result follows.
    Finished,
    /// A value this version does not know.
    Other(u8),
}

impl InstallStage {
    pub fn to_u8(self) -> u8 {
        match self {
            Self::Waiting => 0,
            Self::Copying => 1,
            Self::Verifying => 2,
            Self::ExtractingLibraries => 3,
            Self::Compiling => 4,
            Self::Registering => 5,
            Self::Finished => 6,
            Self::Other(v) => v,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Waiting,
            1 => Self::Copying,
            2 => Self::Verifying,
            3 => Self::ExtractingLibraries,
            4 => Self::Compiling,
            5 => Self::Registering,
            6 => Self::Finished,
            v => Self::Other(v),
        }
    }
}

/// How far a running install is ([`super::Response::InstallProgress`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstallProgress {
    /// Increases with every report; the `after` of the next wait.
    pub seq: u32,
    pub stage: InstallStage,
    pub done: u64,
    /// 0: the stage reports no fraction.
    pub total: u64,
    /// A cancel can still stop the install.
    pub cancellable: bool,
}

pub(super) fn write_progress(w: &mut Writer, p: &InstallProgress) {
    w.u32(p.seq);
    w.u8(p.stage.to_u8());
    w.u64(p.done);
    w.u64(p.total);
    w.u8(u8::from(p.cancellable));
}

pub(super) fn read_progress(r: &mut Reader<'_>) -> Result<InstallProgress, DecodeError> {
    Ok(InstallProgress {
        seq: r.u32()?,
        stage: InstallStage::from_u8(r.u8()?),
        done: r.u64()?,
        total: r.u64()?,
        cancellable: r.bool()?,
    })
}
