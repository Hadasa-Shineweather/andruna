//! The system server's notification lines (ADR 0096), as the Java side
//! writes them (`tests/golden/v1-notify.txt`, written by
//! java/services/test/org/andruna/server/NotificationCodecTest.java with
//! the same cases), parsed by sysd's control channel reader.

use andruna_ipc::Notification;
use andruna_sysd::framework::{REPLY_PREFIX, Reply, parse_reply};

const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xae, 0x42,
    0x60, 0x82,
];

fn golden() -> Vec<(String, String)> {
    let text = include_str!("golden/v1-notify.txt");
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let (name, line) = l.split_once(' ').unwrap();
            (name.to_string(), line.to_string())
        })
        .collect()
}

fn parse(line: &str) -> Reply {
    parse_reply(&format!("{REPLY_PREFIX}{line}")).unwrap_or_else(|| panic!("not parsed: {line}"))
}

#[test]
fn golden_lines() {
    let cases = golden();
    let names: Vec<&str> = cases.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "notify.full",
            "notify.bare",
            "notify.cut",
            "unnotify.plain",
            "unnotify.tag",
            "toast.text"
        ]
    );
    for (name, line) in &cases {
        let r = parse(line);
        match name.as_str() {
            "notify.full" => assert_eq!(
                r,
                Reply::Notify(Notification {
                    package: "com.example.chat".into(),
                    id: 7,
                    tag: String::new(),
                    channel: "messages".into(),
                    title: "\u{5e9}\u{5dc}\u{5d5}\u{5dd}".into(),
                    text: "hi there".into(),
                    importance: 3,
                    activity: "com.example.chat.MainActivity".into(),
                    icon_png: PNG.to_vec(),
                })
            ),
            "notify.bare" => assert_eq!(
                r,
                Reply::Notify(Notification {
                    package: "org.example.app".into(),
                    id: -5,
                    tag: "t 1".into(),
                    channel: String::new(),
                    title: String::new(),
                    text: String::new(),
                    importance: 5,
                    activity: String::new(),
                    icon_png: Vec::new(),
                })
            ),
            "notify.cut" => {
                let Reply::Notify(n) = r else { panic!("{r:?}") };
                assert_eq!(n.title, "x".repeat(1023));
                assert_eq!(n.text, "y");
                assert_eq!(n.channel, "c");
                assert_eq!(n.importance, 0);
            }
            "unnotify.plain" => assert_eq!(
                r,
                Reply::Unnotify {
                    package: "com.example.chat".into(),
                    id: 7,
                    tag: String::new()
                }
            ),
            "unnotify.tag" => assert_eq!(
                r,
                Reply::Unnotify {
                    package: "org.example.app".into(),
                    id: -5,
                    tag: "t 1".into()
                }
            ),
            "toast.text" => assert_eq!(
                r,
                Reply::Toast {
                    package: "com.example.chat".into(),
                    text: "Saved \u{2713}".into(),
                    duration_ms: 2000
                }
            ),
            other => panic!("unknown case {other}"),
        }
    }
}

#[test]
fn malformed_lines_are_ignored() {
    for line in [
        // A package name that is not one.
        "notify com..x 1 - - 3 - - - -",
        // Importance out of range.
        "notify a.b 1 - - 6 - - - -",
        // Odd hex, invalid UTF-8.
        "notify a.b 1 abc - 3 - - - -",
        "notify a.b 1 ff - 3 - - - -",
        // An icon that is not a PNG.
        "notify a.b 1 - - 3 - - - 0102",
        // A relative activity name (the Java side sends full names).
        "notify a.b 1 - - 3 .Main - - -",
        // Missing and extra words.
        "notify a.b 1 - - 3 - - -",
        "notify a.b 1 - - 3 - - - - x",
        "unnotify a.b x -",
        "unnotify a.b 1 - extra",
    ] {
        assert_eq!(
            parse_reply(&format!("{REPLY_PREFIX}{line}")),
            None,
            "{line}"
        );
    }
}
