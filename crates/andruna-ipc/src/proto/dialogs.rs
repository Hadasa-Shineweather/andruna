//! Messages of the kinds 0x0020..=0x002F: system dialogs that the
//! manager shows for sysd (ADR 0069, ADR 0070).
//!
//! sysd keeps a queue of dialogs. The manager long-polls it with
//! [`Request::WaitDialog`](super::Request::WaitDialog) on a connection of
//! its own and so claims the next dialog; it reports when the dialog is
//! on screen ([`Request::DialogShown`](super::Request::DialogShown)) and
//! the user's choice ([`Request::FinishDialog`](super::Request::FinishDialog)).
//! A dialog is
//!
//! ```text
//! u64 id
//! str package
//! str label      (in the locale of the WaitDialog request)
//! str icon PNG   (empty when the package has none)
//! u16 dialog type
//! u32 body length
//! ...  body
//! ```
//!
//! so a manager that does not know a type can skip it and answer
//! [`choice::DISMISSED`].

use super::{DecodeError, Reader, Writer};

mod dialog_type {
    pub const PERMISSION: u16 = 1;
    pub const CRASH: u16 = 2;
}

/// The user's choice in a dialog, by dialog type. 0 is always "closed
/// without a choice".
pub mod choice {
    /// The dialog was closed without a choice (Escape, the close button)
    /// or the manager could not show it.
    pub const DISMISSED: u16 = 0;
    /// Permission: allow ("Allow", or "While using the app" when
    /// [`PermissionDialog::one_time`] is offered).
    pub const ALLOW: u16 = 1;
    /// Permission: "Only this time" (offered only with
    /// [`PermissionDialog::one_time`]).
    pub const ALLOW_ONCE: u16 = 2;
    /// Permission: "Don't allow".
    pub const DENY: u16 = 3;
    /// Crash: "Close".
    pub const CRASH_CLOSE: u16 = 1;
    /// Crash: "Open again" (the manager opens the app).
    pub const CRASH_OPEN_AGAIN: u16 = 2;
    /// Crash: "Report a problem" (the manager opens diagnostics).
    pub const CRASH_REPORT: u16 = 3;
}

/// A runtime permission request (Android's `requestPermissions`): one
/// permission group, as the platform asks for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionDialog {
    /// The group, for example `android.permission-group.CAMERA`; the
    /// manager words the question by it.
    pub group: String,
    /// The permissions of the group the app asked for, for example
    /// `android.permission.CAMERA`.
    pub permissions: Vec<String>,
    /// Offer "While using the app", "Only this time" and "Don't allow"
    /// (camera, microphone, location) instead of "Allow" and "Don't
    /// allow".
    pub one_time: bool,
}

/// An app process that ended abnormally (P-23).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrashDialog {
    pub pid: u32,
    pub exit_code: u32,
    /// The runtime's report (for example the uncaught exception); empty
    /// when the process ended without one.
    pub reason: String,
}

/// What a dialog asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogBody {
    /// Type 1.
    Permission(PermissionDialog),
    /// Type 2.
    Crash(CrashDialog),
    /// A type this version does not know; its body was skipped.
    Unknown(u16),
}

impl DialogBody {
    /// Whether `choice` is an answer this dialog can have.
    pub fn accepts(&self, c: u16) -> bool {
        match self {
            Self::Permission(p) => {
                matches!(c, choice::DISMISSED | choice::ALLOW | choice::DENY)
                    || (c == choice::ALLOW_ONCE && p.one_time)
            }
            Self::Crash(_) => c <= choice::CRASH_REPORT,
            Self::Unknown(_) => c == choice::DISMISSED,
        }
    }
}

/// A dialog as the manager receives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dialog {
    /// Unique within a sysd instance.
    pub id: u64,
    pub package: String,
    /// The app's label in the requested locale (the package name when it
    /// has none).
    pub label: String,
    /// A 256 x 256 PNG of the app's icon; empty when it has none.
    pub icon_png: String,
    pub body: DialogBody,
}

pub(super) fn write_body(w: &mut Writer, b: &DialogBody) {
    let mut body = Writer(Vec::new());
    let ty = match b {
        DialogBody::Permission(p) => {
            body.str(&p.group);
            body.strs(&p.permissions);
            body.u8(u8::from(p.one_time));
            dialog_type::PERMISSION
        }
        DialogBody::Crash(c) => {
            body.u32(c.pid);
            body.u32(c.exit_code);
            body.str(&c.reason);
            dialog_type::CRASH
        }
        // Never produced by a server; written with an empty body.
        DialogBody::Unknown(t) => *t,
    };
    w.u16(ty);
    w.u32(body.0.len() as u32);
    w.0.extend_from_slice(&body.0);
}

pub(super) fn read_body(r: &mut Reader<'_>) -> Result<DialogBody, DecodeError> {
    let ty = r.u16()?;
    let len = r.u32()? as usize;
    let mut b = Reader(r.take(len)?);
    let body = match ty {
        dialog_type::PERMISSION => DialogBody::Permission(PermissionDialog {
            group: b.str()?,
            permissions: b.strs()?,
            one_time: b.bool()?,
        }),
        dialog_type::CRASH => DialogBody::Crash(CrashDialog {
            pid: b.u32()?,
            exit_code: b.u32()?,
            reason: b.str()?,
        }),
        t => {
            b.0 = &[];
            DialogBody::Unknown(t)
        }
    };
    b.end()?;
    Ok(body)
}

pub(super) fn write_dialog(w: &mut Writer, d: &Dialog) {
    w.u64(d.id);
    w.str(&d.package);
    w.str(&d.label);
    w.str(&d.icon_png);
    write_body(w, &d.body);
}

pub(super) fn read_dialog(r: &mut Reader<'_>) -> Result<Dialog, DecodeError> {
    Ok(Dialog {
        id: r.u64()?,
        package: r.str()?,
        label: r.str()?,
        icon_png: r.str()?,
        body: read_body(r)?,
    })
}

pub(super) fn write_ids(w: &mut Writer, ids: &[u64]) {
    w.u32(ids.len() as u32);
    for id in ids {
        w.u64(*id);
    }
}

pub(super) fn read_ids(r: &mut Reader<'_>) -> Result<Vec<u64>, DecodeError> {
    let n = r.count(8)?;
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        v.push(r.u64()?);
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::super::{Request, Response};
    use super::*;

    fn camera() -> DialogBody {
        DialogBody::Permission(PermissionDialog {
            group: "android.permission-group.CAMERA".into(),
            permissions: vec!["android.permission.CAMERA".into()],
            one_time: true,
        })
    }

    #[test]
    fn round_trips() {
        let reqs = [
            Request::WaitDialog {
                locale: "he-IL".into(),
                timeout_ms: 25_000,
            },
            Request::DialogShown { id: 7 },
            Request::FinishDialog {
                id: 7,
                choice: choice::ALLOW_ONCE,
            },
            Request::RequestDialog {
                package: "com.example.cam".into(),
                body: camera(),
                timeout_ms: 60_000,
            },
        ];
        for r in reqs {
            assert_eq!(Request::decode(&r.encode(3)).unwrap(), (3, r));
        }
        let resps = [
            Response::Dialogs {
                cancelled: vec![1, 2],
                dialog: Some(Dialog {
                    id: 3,
                    package: "com.example.cam".into(),
                    label: "\u{5de}\u{5e6}\u{5dc}\u{5de}\u{5d4}".into(),
                    icon_png: r"C:\x\icon.png".into(),
                    body: camera(),
                }),
            },
            Response::Dialogs {
                cancelled: vec![],
                dialog: None,
            },
            Response::DialogShownNoted,
            Response::DialogFinished,
            Response::DialogResult {
                choice: choice::DENY,
                shown_us: 41_250,
            },
        ];
        for r in resps {
            assert_eq!(Response::decode(&r.encode(9)).unwrap(), (9, r));
        }
    }

    #[test]
    fn unknown_dialog_types_are_skipped() {
        let mut w = Writer(Vec::new());
        w.u16(77);
        w.u32(3);
        w.0.extend_from_slice(&[1, 2, 3]);
        let mut r = Reader(&w.0);
        assert_eq!(read_body(&mut r).unwrap(), DialogBody::Unknown(77));
        r.end().unwrap();
    }

    #[test]
    fn choices_depend_on_the_dialog() {
        let cam = camera();
        assert!(cam.accepts(choice::ALLOW_ONCE));
        assert!(!cam.accepts(9));
        let contacts = DialogBody::Permission(PermissionDialog {
            group: "android.permission-group.CONTACTS".into(),
            permissions: vec!["android.permission.READ_CONTACTS".into()],
            one_time: false,
        });
        assert!(!contacts.accepts(choice::ALLOW_ONCE));
        assert!(contacts.accepts(choice::DENY));
        let crash = DialogBody::Crash(CrashDialog {
            pid: 1,
            exit_code: 2,
            reason: String::new(),
        });
        assert!(crash.accepts(choice::CRASH_REPORT));
        assert!(!crash.accepts(4));
        assert!(DialogBody::Unknown(9).accepts(choice::DISMISSED));
        assert!(!DialogBody::Unknown(9).accepts(1));
    }

    #[test]
    fn a_huge_id_count_is_rejected_before_allocating() {
        let mut w = Writer(Vec::new());
        w.u32(u32::MAX);
        assert_eq!(read_ids(&mut Reader(&w.0)), Err(DecodeError::Truncated));
    }
}
