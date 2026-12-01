//! Removing the keystore's keys (the uninstaller's step when the user
//! removes Andruna's data) on the real providers. Each test narrows the
//! removal to its own keys, so the keystores of this user are not touched.

use andruna_keystore::backend::{self, is_keystore_key};
use andruna_keystore::cng::{self, Curve, KeyAlg, Provider, ProviderKind};

fn tag() -> String {
    cng::random(6)
        .unwrap()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn exists(p: &Provider, name: &str) -> bool {
    match p.open_key(name) {
        Ok(_) => true,
        Err(e) if e.is_missing_key() => false,
        Err(e) => panic!("{name}: {e}"),
    }
}

/// Creates two keystore keys and two unrelated ones in `p`, removes the
/// keystore's, and checks that only those are gone.
fn removes_only_keystore_keys(p: &Provider) {
    let t = tag();
    let ours = [
        format!("{}rmtest{t}", backend::APP_KEY_PREFIX),
        format!("{}rmtest{t}", backend::WRAP_KEY_PREFIX),
    ];
    let others = [format!("AndrunaX.ks.rmtest{t}"), format!("Other rmtest{t}")];
    for n in ours.iter().chain(&others) {
        p.create_key(n, KeyAlg::Ec(Curve::P256)).unwrap();
    }
    let listed = p.key_names().unwrap();
    for n in ours.iter().chain(&others) {
        assert!(listed.contains(n), "{n} is not listed");
    }

    let only_ours = |n: &str| is_keystore_key(n) && n.contains(&t);
    let removed = backend::remove_keys_where(only_ours).unwrap();
    let count = match p.kind() {
        ProviderKind::Software => removed.software,
        ProviderKind::Platform => removed.tpm,
    };
    assert_eq!(count, 2, "{removed:?}");
    assert!(removed.failed.is_empty(), "{removed:?}");
    for n in &ours {
        assert!(!exists(p, n), "{n} was not removed");
    }
    for n in &others {
        assert!(exists(p, n), "{n} was removed");
        p.delete_key(n).unwrap();
    }

    // Nothing left to remove: no error, nothing counted.
    let again = backend::remove_keys_where(only_ours).unwrap();
    assert_eq!((again.software, again.tpm), (0, 0));
    assert!(again.failed.is_empty());
}

#[test]
fn name_patterns() {
    assert!(is_keystore_key("Andruna.ks.0123abcd"));
    assert!(is_keystore_key("Andruna Keystore 0011223344556677"));
    for n in [
        "Andruna",
        "Andruna.ks",
        "andruna.ks.0123",
        "Andruna Keystore",
        "Andruna-probe-1",
        "X Andruna.ks.1",
        "",
    ] {
        assert!(!is_keystore_key(n), "{n}");
    }
}

#[test]
fn software_provider() {
    let p = Provider::open(ProviderKind::Software).unwrap();
    removes_only_keystore_keys(&p);
}

/// Skipped with a message when the machine has no usable TPM 2.0, unless
/// `ANDRUNA_REQUIRE_TPM=1`.
#[test]
fn tpm_provider() {
    let tpm = Provider::open(ProviderKind::Platform).ok().filter(|p| {
        p.platform_type()
            .is_some_and(|t| t.contains("TPM-Version:2.0"))
    });
    let Some(p) = tpm else {
        if std::env::var("ANDRUNA_REQUIRE_TPM").as_deref() == Ok("1") {
            panic!("no TPM");
        }
        eprintln!("skipped: no usable TPM 2.0 on this machine");
        return;
    };
    removes_only_keystore_keys(&p);
}
