//! Golden bytes of the keystore's broker messages (`wire::Request`,
//! `wire::Response`) in `tests/golden/v1-wire.txt`: the system server's
//! keystore service (java/services `KeystoreWire`) reads and writes the same
//! file in its host test. `ANDRUNA_BLESS=1 cargo test -p andruna-keystore
//! --test golden_wire` rewrites it after an intended change.

use andruna_keystore::params::tag;
use andruna_keystore::wire::{Request, Response};
use andruna_keystore::{KeyParam, KeyRef, Metadata, Started, Value};

fn p(tag: i32, value: Value) -> KeyParam {
    KeyParam { tag, value }
}

fn aes_params() -> Vec<KeyParam> {
    vec![
        p(tag::PURPOSE, Value::Int(0)),
        p(tag::PURPOSE, Value::Int(1)),
        p(tag::ALGORITHM, Value::Int(32)),
        p(tag::KEY_SIZE, Value::Int(256)),
        p(tag::BLOCK_MODE, Value::Int(32)),
        p(tag::PADDING, Value::Int(1)),
        p(tag::MIN_MAC_LENGTH, Value::Int(128)),
        p(tag::NO_AUTH_REQUIRED, Value::Bool),
        p(tag::CREATION_DATETIME, Value::Long(1_795_000_000_000)),
        p(tag::APPLICATION_ID, Value::Bytes(vec![1, 2, 3])),
    ]
}

fn requests() -> Vec<(&'static str, Request)> {
    vec![
        (
            "req.get_key_entry_alias",
            Request::GetKeyEntry {
                key: KeyRef::Alias("aes".into()),
            },
        ),
        (
            "req.get_key_entry_id",
            Request::GetKeyEntry {
                key: KeyRef::Id(-42),
            },
        ),
        (
            "req.update_subcomponent",
            Request::UpdateSubcomponent {
                key: KeyRef::Alias("ec".into()),
                cert: Some(vec![0x30, 0x82]),
                chain: None,
            },
        ),
        (
            "req.list_from",
            Request::List {
                start_past: Some("a".into()),
            },
        ),
        ("req.list", Request::List { start_past: None }),
        ("req.count", Request::Count),
        (
            "req.delete",
            Request::Delete {
                key: KeyRef::Alias("aes".into()),
            },
        ),
        (
            "req.generate",
            Request::Generate {
                alias: "aes".into(),
                attestation_key: false,
                params: aes_params(),
            },
        ),
        (
            "req.import",
            Request::Import {
                alias: "imported".into(),
                attestation_key: true,
                params: vec![p(tag::ALGORITHM, Value::Int(32))],
                data: vec![9; 16],
            },
        ),
        (
            "req.begin",
            Request::Begin {
                key: KeyRef::Id(7),
                params: vec![p(tag::PURPOSE, Value::Int(0))],
            },
        ),
        (
            "req.update_aad",
            Request::UpdateAad {
                op: u64::MAX,
                data: vec![0xAA],
            },
        ),
        (
            "req.update",
            Request::Update {
                op: 3,
                data: b"hello".to_vec(),
            },
        ),
        (
            "req.finish",
            Request::Finish {
                op: 3,
                input: Some(vec![1]),
                signature: None,
            },
        ),
        (
            "req.finish_verify",
            Request::Finish {
                op: 4,
                input: None,
                signature: Some(vec![0x30, 0x45]),
            },
        ),
        ("req.abort", Request::Abort { op: 3 }),
    ]
}

fn responses() -> Vec<(&'static str, Response)> {
    vec![
        ("resp.done", Response::Done),
        (
            "resp.metadata",
            Response::Metadata(Metadata {
                id: 7,
                alias: "ec".into(),
                level: 1,
                authorizations: vec![
                    (1, p(tag::ALGORITHM, Value::Int(3))),
                    (0, p(tag::CREATION_DATETIME, Value::Long(5))),
                ],
                cert: Some(vec![0x30, 0x82, 1]),
                chain: None,
                modified_ms: 1_795_000_000_123,
            }),
        ),
        (
            "resp.aliases",
            Response::Aliases(vec!["aes".into(), "\u{5de}\u{5e4}\u{5ea}\u{5d7}".into()]),
        ),
        ("resp.count", Response::Count(2)),
        (
            "resp.started",
            Response::Started(Started {
                op: 11,
                params: vec![p(tag::NONCE, Value::Bytes(vec![7; 12]))],
                challenge: None,
            }),
        ),
        (
            "resp.started_challenge",
            Response::Started(Started {
                op: 12,
                params: vec![],
                challenge: Some(0x0102_0304_0506_0708),
            }),
        ),
        ("resp.data", Response::Data(Some(b"out".to_vec()))),
        ("resp.data_none", Response::Data(None)),
        (
            "resp.error",
            Response::Error {
                code: -38,
                message: "invalid argument".into(),
            },
        ),
    ]
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn render() -> String {
    let mut s = String::from(
        "# The keystore's broker messages (andruna-keystore::wire, ADR 0091).\n\
         # <name> <hex>; written by crates/andruna-keystore/tests/golden_wire.rs, read by\n\
         # java/services KeystoreWireTest. Do not edit by hand.\n",
    );
    for (name, r) in requests() {
        assert_eq!(Request::decode(&r.encode()), Ok(r.clone()), "{name}");
        s.push_str(&format!("{name} {}\n", hex(&r.encode())));
    }
    for (name, r) in responses() {
        assert_eq!(Response::decode(&r.encode()), Ok(r.clone()), "{name}");
        s.push_str(&format!("{name} {}\n", hex(&r.encode())));
    }
    s
}

#[test]
fn golden_wire() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/v1-wire.txt");
    let text = render();
    if std::env::var("ANDRUNA_BLESS").as_deref() == Ok("1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let file = std::fs::read_to_string(&path).expect("tests/golden/v1-wire.txt");
    assert_eq!(
        file.replace("\r\n", "\n"),
        text,
        "rerun with ANDRUNA_BLESS=1 if intended"
    );
}
