//! Golden payloads of the kinds 0x0020..=0x002F (system dialogs), in
//! `tests/golden/v1-dialogs.txt`, in the format of `tests/golden.rs`. The
//! manager's codec (`ui/`) is tested against the same file.
//! `ANDRUNA_BLESS=1 cargo test -p andruna-ipc --test golden_dialogs`
//! rewrites it after an intended change.

use andruna_ipc::{
    CrashDialog, Dialog, DialogBody, ErrorCode, PermissionDialog, Request, Response, choice,
};

fn camera() -> DialogBody {
    DialogBody::Permission(PermissionDialog {
        group: "android.permission-group.CAMERA".into(),
        permissions: vec!["android.permission.CAMERA".into()],
        one_time: true,
    })
}

fn requests() -> Vec<(&'static str, u32, Request)> {
    vec![
        (
            "request.wait_dialog",
            20,
            Request::WaitDialog {
                locale: "he-IL".into(),
                timeout_ms: 25_000,
            },
        ),
        (
            "request.dialog_shown",
            21,
            Request::DialogShown {
                id: 0x0102_0304_0506_0708,
            },
        ),
        (
            "request.finish_dialog",
            22,
            Request::FinishDialog {
                id: 5,
                choice: choice::ALLOW_ONCE,
            },
        ),
        (
            "request.request_dialog_permission",
            23,
            Request::RequestDialog {
                package: "com.example.camera".into(),
                body: camera(),
                timeout_ms: 60_000,
            },
        ),
        (
            "request.request_dialog_crash",
            24,
            Request::RequestDialog {
                package: "com.example.app".into(),
                body: DialogBody::Crash(CrashDialog {
                    pid: 4242,
                    exit_code: 0xC000_0005,
                    reason: "java.lang.IllegalStateException: boom".into(),
                }),
                timeout_ms: 1000,
            },
        ),
    ]
}

fn responses() -> Vec<(&'static str, u32, Response)> {
    vec![
        (
            "response.dialogs_permission",
            20,
            Response::Dialogs {
                cancelled: vec![3, 4],
                dialog: Some(Dialog {
                    id: 5,
                    package: "com.example.camera".into(),
                    label: "\u{5de}\u{5e6}\u{5dc}\u{5de}\u{5d4}".into(),
                    icon_png: r"C:\Andruna\app\com.example.camera\icon.png".into(),
                    body: DialogBody::Permission(PermissionDialog {
                        group: "android.permission-group.CONTACTS".into(),
                        permissions: vec![
                            "android.permission.READ_CONTACTS".into(),
                            "android.permission.WRITE_CONTACTS".into(),
                        ],
                        one_time: false,
                    }),
                }),
            },
        ),
        (
            "response.dialogs_crash",
            21,
            Response::Dialogs {
                cancelled: vec![],
                dialog: Some(Dialog {
                    id: 6,
                    package: "com.example.app".into(),
                    label: "Example".into(),
                    icon_png: String::new(),
                    body: DialogBody::Crash(CrashDialog {
                        pid: 4242,
                        exit_code: 1,
                        reason: String::new(),
                    }),
                }),
            },
        ),
        (
            "response.dialogs_empty",
            22,
            Response::Dialogs {
                cancelled: vec![],
                dialog: None,
            },
        ),
        (
            "response.dialog_shown_noted",
            23,
            Response::DialogShownNoted,
        ),
        ("response.dialog_finished", 24, Response::DialogFinished),
        (
            "response.dialog_result",
            25,
            Response::DialogResult {
                choice: choice::DENY,
                shown_us: 41_250,
            },
        ),
        (
            "response.error_no_dialog_host",
            26,
            Response::error(ErrorCode::NoDialogHost, "no manager"),
        ),
        (
            "response.error_unknown_dialog",
            27,
            Response::error(ErrorCode::UnknownDialog, "x"),
        ),
        (
            "response.error_invalid_choice",
            28,
            Response::error(ErrorCode::InvalidChoice, "x"),
        ),
        (
            "response.error_dialog_timed_out",
            29,
            Response::error(ErrorCode::DialogTimedOut, "x"),
        ),
    ]
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn render() -> String {
    let mut out = String::from(
        "# Golden payloads of the sysd pipe protocol, version 1, kinds 0x0020..=0x002F.\n\
         # <name> <request id> <payload hex: header and body, no length prefix>\n\
         # Generated by crates/andruna-ipc/tests/golden_dialogs.rs; do not edit by hand.\n",
    );
    for (name, id, req) in requests() {
        out.push_str(&format!("{name} {id} {}\n", hex(&req.encode(id))));
    }
    for (name, id, resp) in responses() {
        out.push_str(&format!("{name} {id} {}\n", hex(&resp.encode(id))));
    }
    out
}

#[test]
fn golden_dialog_payloads() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/v1-dialogs.txt");
    let expected = render();
    if std::env::var_os("ANDRUNA_BLESS").is_some() {
        std::fs::write(&path, &expected).unwrap();
    }
    let actual = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(actual, expected, "{} is out of date", path.display());
    for (_, id, req) in requests() {
        assert_eq!(Request::decode(&req.encode(id)), Ok((id, req)));
    }
    for (_, id, resp) in responses() {
        assert_eq!(Response::decode(&resp.encode(id)), Ok((id, resp)));
    }
}
