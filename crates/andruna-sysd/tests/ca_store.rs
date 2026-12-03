//! The CA stores sysd writes for apps (ADR 0148), from real Windows
//! certificate stores: the test root of tests/ca-app (made by its
//! make_certs.py) in a test store of the user's that sysd reads as the
//! user's trusted roots appears in the system and the user-added stores;
//! moved to a test store sysd reads as disallowed, it leaves both, and
//! sysd notices the change itself (registry notification), without a
//! restart. Test stores stand in for `Root` and `Disallowed`, which
//! Windows guards with a confirmation dialog.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use andruna_sysd::cacerts::{self, CaStore, StoreSet};

#[path = "common/certstore.rs"]
mod certstore;
use certstore::TestStore;

fn root_der() -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\tests\ca-app\root.der"))
        .unwrap()
}

fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| {
            (
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read(e.path()).unwrap(),
            )
        })
        .collect();
    v.sort();
    v
}

fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_root_added_then_disallowed_reaches_both_stores_then_neither() {
    let root = root_der();
    let trusted = TestStore::new("AndrunaTestRoot");
    let banned = TestStore::new("AndrunaTestDisallowed");
    trusted.add(&root);
    let dir: PathBuf = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-ca-store-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = CaStore::start(
        &dir,
        StoreSet::user_test(&trusted.name, &banned.name),
        |_| Ok(()),
    )
    .unwrap();

    // The file is named by the subject's old OpenSSL hash.
    let subject_hash = {
        let s = cacerts::collect(&StoreSet::user_test(&trusted.name, &banned.name), None).unwrap();
        assert_eq!(s.roots.len(), 1);
        assert!(s.roots[0].tls, "the test root must count for TLS");
        cacerts::subject_hash(&s.roots[0].subject).unwrap()
    };
    let want = vec![(format!("{subject_hash}.0"), root.clone())];
    assert_eq!(files(store.system_dir()), want);
    assert_eq!(files(store.user_dir()), want);

    // Disallowed: gone from both, without asking sysd.
    banned.add(&root);
    wait_for("the disallowed root to leave the stores", || {
        files(store.system_dir()).is_empty() && files(store.user_dir()).is_empty()
    });

    // Allowed again.
    banned.clear();
    wait_for("the root to come back", || {
        files(store.system_dir()) == want && files(store.user_dir()) == want
    });
    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Windows' own stores with the program's missing public roots fetched
/// (network; run by hand: `--ignored`). Reports the stores' sizes.
#[test]
#[ignore]
fn windows_stores_with_fetched_public_roots() {
    let dir: PathBuf = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("andruna-ca-windows-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = CaStore::start(&dir, StoreSet::windows(), |_| Ok(())).unwrap();
    let before = files(store.system_dir()).len();
    let t = Instant::now();
    // The fetch runs in the background; wait until the store stops growing.
    let mut last = before;
    let mut stable = Instant::now();
    while stable.elapsed() < Duration::from_secs(90) && t.elapsed() < Duration::from_secs(900) {
        std::thread::sleep(Duration::from_millis(500));
        let n = files(store.system_dir()).len();
        if n != last {
            last = n;
            stable = Instant::now();
        }
    }
    let fetched = std::fs::read_dir(dir.join("cacerts-public")).map_or(0, |d| d.count());
    println!(
        "system store {before} -> {last} roots ({fetched} fetched) in {:.1} s; user-added {}",
        t.elapsed().as_secs_f64(),
        files(store.user_dir()).len()
    );
    assert!(last >= before);
}
