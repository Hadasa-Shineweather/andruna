//! APKs made by real tools:
//!
//! - `tests/fixtures/real/fixture.apk`, built from `src/` by aapt2, d8,
//!   zipalign and apksigner (`build.py`); committed, 13 KB.
//! - `fixture-dsa.apk` and `fixture-dsa-v1.apk`, the same app signed by
//!   apksigner with a 2048-bit DSA key (`build.py dsa`): schemes v1, v2
//!   and v3 with the verity variant, and v1 alone; committed, 17 and 6 KB.
//! - An open-source app from F-Droid (Binary Eye 1.76.1, MIT license),
//!   downloaded at test time and checked against a pinned SHA-256; the test
//!   is skipped offline unless `ANDRUNA_REQUIRE_NETWORK=1`.
//!
//! The dex2oat step runs for real when `ANDRUNA_APP_EXE` (andruna-app.exe)
//! and `ANDRUNA_ART_ROOT` (an ART root with a boot image) are set; it is
//! skipped otherwise, unless `ANDRUNA_REQUIRE_GUEST=1`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use andruna_pkg::apk;
use andruna_pkg::arsc::ResTable;
use andruna_pkg::compile::{Compiler, Outcome, isa, oat_value};
use andruna_pkg::sig::Scheme;
use andruna_pkg::store::{Store, StoreConfig};
use andruna_pkg::sys::MappedFile;
use andruna_pkg::zip::Archive;
use sha2::{Digest, Sha256};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/real/fixture.apk")
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("andruna-pkg-real-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn pixel(png: &[u8], x: u32, y: u32) -> [u8; 4] {
    let p = tiny_skia::Pixmap::decode_png(png).unwrap();
    let c = p.pixel(x, y).unwrap().demultiply();
    [c.red(), c.green(), c.blue(), c.alpha()]
}

#[test]
fn fixture_from_aapt2_d8_and_apksigner() {
    let p = apk::parse_file(&fixture()).unwrap();
    let m = &p.manifest;
    assert_eq!(m.package, "org.andruna.fixture");
    assert_eq!(m.version_code, 3);
    assert_eq!(m.version_name.as_deref(), Some("1.2.3"));
    assert_eq!((m.min_sdk, m.target_sdk), (26, 35));
    assert!(m.has_code);
    let perms: Vec<_> = m.permissions.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        perms,
        ["android.permission.INTERNET", "android.permission.VIBRATE"]
    );
    let launchers: Vec<_> = m.launcher_activities().map(|a| a.name.as_str()).collect();
    assert_eq!(launchers, ["org.andruna.fixture.MainActivity"]);
    assert_eq!(m.activities.len(), 2);
    assert_eq!(p.signing.scheme, Scheme::V3);
    assert_eq!(p.signing.signers.len(), 1);
    assert!(p.abis.is_empty());

    let map = MappedFile::open(&fixture()).unwrap();
    let a = Archive::parse(&map).unwrap();
    let table = ResTable::parse(&a.read_name("resources.arsc").unwrap().unwrap()).unwrap();
    let labels = apk::labels(Some(&table), m.label.as_ref());
    assert_eq!(
        apk::label_for(&labels, "en-US").as_deref(),
        Some("Andruna Fixture")
    );
    assert_eq!(
        apk::label_for(&labels, "he-IL").as_deref(),
        Some("\u{05de}\u{05ea}\u{05e7}\u{05df} \u{05d1}\u{05d3}\u{05d9}\u{05e7}\u{05d4}")
    );
    let icon = andruna_pkg::icon::render(&a, Some(&table), m.icon.unwrap()).unwrap();
    assert_eq!(icon.kind, "adaptive-icon");
    // The 36 dp foreground square covers the middle half of the 72 dp
    // visible area; the background shows around it.
    assert_eq!(pixel(&icon.png256, 128, 128), [0x07, 0x30, 0x42, 255]);
    assert_eq!(pixel(&icon.png256, 128, 40), [0x3D, 0xDC, 0x84, 255]);
    assert_eq!(pixel(&icon.png256, 0, 0)[3], 0);
}

fn real(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/real")
        .join(name)
}

/// The signing block's value for `id`, as bytes.
fn block_value(apk: &[u8], id: u32) -> Vec<u8> {
    let a = Archive::parse(apk).unwrap();
    let b = andruna_pkg::sig::block::find(&a).unwrap().unwrap();
    b.pairs[&id].to_vec()
}

/// An APK signed with DSA as apksigner signs it, the way Waze is signed:
/// v2 and v3 carry DSA with SHA-256 (0x0301) and its verity variant
/// (0x0425), and v1 carries dsa-with-SHA256.
#[test]
fn dsa_signed_by_apksigner() {
    use andruna_pkg::sig::block::{V2_ID, V3_ID};
    let bytes = std::fs::read(real("fixture-dsa.apk")).unwrap();
    for id in [V2_ID, V3_ID] {
        let v = block_value(&bytes, id);
        for alg in [0x0301u32, 0x0425] {
            assert!(
                v.windows(4).any(|w| w == alg.to_le_bytes()),
                "block {id:#x} lacks algorithm {alg:#06x}"
            );
        }
    }
    let p = apk::parse_file(&real("fixture-dsa.apk")).unwrap();
    assert_eq!(p.manifest.package, "org.andruna.fixture");
    assert_eq!(p.signing.scheme, Scheme::V3);
    assert_eq!(p.signing.signers.len(), 1);
    // v1 alone: the signature verifies, but an app targeting API 30+
    // signed only with v1 is not installed (as on Android).
    let v1_bytes = std::fs::read(real("fixture-dsa-v1.apk")).unwrap();
    let a = Archive::parse(&v1_bytes).unwrap();
    let v1 = andruna_pkg::sig::verify(&a, andruna_pkg::sig::VerifyOptions::default()).unwrap();
    assert_eq!(v1.scheme, Scheme::V1);
    assert_eq!(v1.signers, p.signing.signers, "the same DSA key");
    let e = apk::parse_file(&real("fixture-dsa-v1.apk")).unwrap_err();
    assert!(e.message.contains("API 30"), "{e}");
}

/// A changed byte in either DSA-signed APK is caught: in the code, in a
/// v1 signature file, or in the v3 signer's DSA signature.
#[test]
fn dsa_signed_and_tampered_is_rejected() {
    use andruna_pkg::Code;
    use andruna_pkg::sig::{VerifyOptions, verify};
    let check = |bytes: &[u8]| -> andruna_pkg::Result<()> {
        let a = Archive::parse(bytes)?;
        verify(&a, VerifyOptions::default()).map(|_| ())
    };
    for name in ["fixture-dsa.apk", "fixture-dsa-v1.apk"] {
        let bytes = std::fs::read(real(name)).unwrap();
        check(&bytes).unwrap();
        let a = Archive::parse(&bytes).unwrap();
        let mut spots = vec![a.find("classes.dex").unwrap().data_offset as usize + 64];
        if let Some(sf) = a.find("META-INF/FIXTURE.SF") {
            spots.push(sf.data_offset as usize + 8);
        }
        drop(a);
        if name == "fixture-dsa.apk" {
            // Inside the v3 signer's 0x0301 signature: the record whose
            // length is a DER DSA signature's (44 to 80 bytes; the digest
            // records of 0x0301 and 0x0425 are 32 and 40 bytes long).
            let v3 = block_value(&bytes, andruna_pkg::sig::block::V3_ID);
            let at = bytes
                .windows(v3.len())
                .position(|w| w == v3.as_slice())
                .unwrap();
            let sig = (0..v3.len() - 8)
                .find(|&i| {
                    v3[i..i + 4] == 0x0301u32.to_le_bytes()
                        && (44..=80)
                            .contains(&u32::from_le_bytes(v3[i + 4..i + 8].try_into().unwrap()))
                })
                .expect("the 0x0301 signature in v3");
            spots.push(at + sig + 8 + 20);
        }
        for pos in spots {
            let mut bad = bytes.clone();
            bad[pos] ^= 0x01;
            let e = check(&bad).unwrap_err();
            assert!(
                matches!(e.code, Code::InvalidSignature | Code::InvalidArchive),
                "{name} at {pos}: {e}"
            );
        }
    }
}

fn compiler_from_env(scratch: &Path) -> Option<Compiler> {
    let exe = std::env::var_os("ANDRUNA_APP_EXE").map(PathBuf::from);
    let root = std::env::var_os("ANDRUNA_ART_ROOT").map(PathBuf::from);
    match (exe, root) {
        (Some(exe), Some(root)) if exe.is_file() && root.is_dir() => Some(Compiler {
            app_exe: Some(exe),
            art_root: Some(root),
            scratch: scratch.join("dex2oat"),
            timeout: Duration::from_secs(600),
        }),
        _ => {
            assert!(
                std::env::var_os("ANDRUNA_REQUIRE_GUEST").is_none(),
                "ANDRUNA_REQUIRE_GUEST is set but ANDRUNA_APP_EXE / ANDRUNA_ART_ROOT are not usable"
            );
            None
        }
    }
}

/// An app whose code an earlier build compiled against ART's jars alone
/// is found stale, its code removed and compiled again against the
/// runtime's boot class path ([`Store::recompile`]; sysd does this at its
/// start for users upgrading from such a build).
#[test]
fn code_compiled_by_an_earlier_build_is_compiled_again() {
    let dir = scratch("recompile");
    let Some(compiler) = compiler_from_env(&dir) else {
        eprintln!("skipped: set ANDRUNA_APP_EXE and ANDRUNA_ART_ROOT to run dex2oat");
        return;
    };
    let exe = compiler.app_exe.clone().unwrap();
    let root = compiler.art_root.clone().unwrap();
    if !andruna_pkg::compile::framework_in(&root) {
        eprintln!("skipped: the ART root has no framework");
        return;
    }
    let mut cfg = StoreConfig::new(dir.join("root"));
    cfg.compiler = compiler;
    let store = Store::open(cfg).unwrap();
    let r = store.install(&[fixture()]).unwrap();
    assert_eq!(r.compile, Outcome::Compiled, "{}", r.compile.message());
    let pkg = "org.andruna.fixture";
    assert!(store.stale_code().is_empty(), "{:?}", store.stale_code());

    // The earlier build: `andruna-app --compile` without `--framework`.
    let odex = store.odex(pkg);
    std::fs::remove_file(&odex).unwrap();
    let st = Command::new(&exe)
        .arg("--art-root")
        .arg(&root)
        .arg("--data")
        .arg(dir.join("old-dex2oat"))
        .arg("--compile")
        .arg(store.app_dir(pkg).join("base.apk"))
        .status()
        .unwrap();
    assert!(st.success(), "{st}");
    let bcp = oat_value(&odex, "bootclasspath").unwrap();
    assert!(!bcp.contains("/system/framework/"), "{bcp}");

    let stale = store.stale_code();
    assert_eq!(stale.len(), 1, "{stale:?}");
    assert_eq!(stale[0].0, pkg);
    assert!(stale[0].1.contains("without the framework"), "{stale:?}");
    // Removed: the app runs with the JIT until it is compiled again.
    store.remove_code(pkg).unwrap();
    assert!(!odex.exists());
    assert!(store.stale_code().is_empty());

    let t = std::time::Instant::now();
    assert_eq!(store.recompile(pkg), Outcome::Compiled);
    eprintln!("compiled again in {} ms", t.elapsed().as_millis());
    let bcp = oat_value(&odex, "bootclasspath").unwrap();
    assert!(bcp.contains("/system/framework/framework.jar"), "{bcp}");
    assert!(odex.with_extension("vdex").is_file());
    assert!(store.stale_code().is_empty(), "{:?}", store.stale_code());
    assert_eq!(store.get(pkg).unwrap().compile, "compiled");
    // No staging directory is left behind.
    let left: Vec<_> = std::fs::read_dir(store.app_root())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with('.'))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    store.uninstall(pkg, false).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn install_fixture_with_dex2oat() {
    let dir = scratch("dex2oat");
    let mut cfg = StoreConfig::new(dir.join("root"));
    let compiler = compiler_from_env(&dir);
    let have_compiler = compiler.is_some();
    if let Some(c) = compiler {
        cfg.compiler = c;
    }
    let store = Store::open(cfg).unwrap();
    let r = store.install(&[fixture()]).unwrap();
    let odex = store
        .app_dir("org.andruna.fixture")
        .join("oat")
        .join(isa())
        .join("base.odex");
    if have_compiler {
        assert_eq!(r.compile, Outcome::Compiled, "{}", r.compile.message());
        assert!(odex.is_file());
        assert!(odex.with_extension("vdex").is_file());
        // The odex is compiled against the boot class path the app runs
        // with: with the framework in the ART root, its jars follow ART's.
        // (ART takes an odex compiled against a prefix of the runtime's
        // boot class path; code compiled against ART's jars alone ran with
        // app classes that shadow framework classes resolved to the app's
        // copies, and corrupted the heap of an app at run time.)
        let bcp = oat_value(&odex, "bootclasspath").expect("bootclasspath in the odex");
        let root = std::env::var_os("ANDRUNA_ART_ROOT")
            .map(PathBuf::from)
            .unwrap();
        if andruna_pkg::compile::framework_in(&root) {
            assert!(
                bcp.contains("/system/framework/framework.jar"),
                "the odex is compiled against {bcp}"
            );
        } else {
            assert!(!bcp.contains("/system/framework/"), "{bcp}");
        }
        eprintln!(
            "dex2oat wrote {} bytes of odex",
            std::fs::metadata(&odex).unwrap().len()
        );
    } else {
        eprintln!("dex2oat skipped: set ANDRUNA_APP_EXE and ANDRUNA_ART_ROOT to run it");
        assert_eq!(r.compile.as_str(), "unavailable");
        assert!(!odex.exists());
    }
    store.uninstall("org.andruna.fixture", false).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The pinned open-source APK.
const FDROID_FILE: &str = "de.markusfisch.android.binaryeye_184.apk";
const FDROID_SHA256: &str = "6995b9a4242ea54141ac0a31a8b933a764c84d64e45d6082a33d7d808fdabedb";
/// F-Droid moves older versions from `repo` to `archive`; the main site
/// refuses some automated clients, so mirrors are tried too.
const FDROID_URLS: &[&str] = &[
    "https://f-droid.org/repo/",
    "https://ftp.lysator.liu.se/pub/fdroid/repo/",
    "https://f-droid.org/archive/",
    "https://ftp.lysator.liu.se/pub/fdroid/archive/",
];

fn fetch_fdroid() -> Option<PathBuf> {
    let cache = Path::new(env!("CARGO_TARGET_TMPDIR")).join("downloads");
    std::fs::create_dir_all(&cache).ok()?;
    let path = cache.join(FDROID_FILE);
    let ok = |p: &Path| {
        std::fs::read(p)
            .map(|b| format!("{:x}", Sha256::digest(&b)) == FDROID_SHA256)
            .unwrap_or(false)
    };
    if ok(&path) {
        return Some(path);
    }
    for base in FDROID_URLS {
        let tmp = path.with_extension("part");
        let st = Command::new("curl.exe")
            .args(["-fsSL", "--max-time", "120", "-o"])
            .arg(&tmp)
            .arg(format!("{base}{FDROID_FILE}"))
            .status();
        if st.is_ok_and(|s| s.success()) && ok(&tmp) && std::fs::rename(&tmp, &path).is_ok() {
            return Some(path);
        }
        let _ = std::fs::remove_file(&tmp);
    }
    None
}

#[test]
fn open_source_app_from_fdroid() {
    let Some(path) = fetch_fdroid() else {
        assert!(
            std::env::var_os("ANDRUNA_REQUIRE_NETWORK").is_none(),
            "could not download {FDROID_FILE}"
        );
        eprintln!("skipped: {FDROID_FILE} could not be downloaded");
        return;
    };
    let p = apk::parse_file(&path).unwrap();
    let m = &p.manifest;
    assert_eq!(m.package, "de.markusfisch.android.binaryeye");
    assert_eq!(m.version_code, 184);
    assert_eq!(m.version_name.as_deref(), Some("1.76.1"));
    assert!(m.launcher_activities().count() >= 1);
    assert!(p.signing.scheme >= Scheme::V2, "{:?}", p.signing.scheme);
    eprintln!(
        "signature v{}, ABIs {:?}, {} activities, {} permissions",
        p.signing.scheme.number(),
        p.abis,
        m.activities.len(),
        m.permissions.len()
    );

    let dir = scratch("fdroid");
    let store = Store::open(StoreConfig::new(dir.join("root"))).unwrap();
    let i = store.inspect(std::slice::from_ref(&path), "en").unwrap();
    assert_eq!(i.label, "Binary Eye");
    let png = std::fs::read(i.icon_png.as_ref().expect("icon")).unwrap();
    let opaque = tiny_skia::Pixmap::decode_png(&png)
        .unwrap()
        .pixels()
        .iter()
        .filter(|px| px.alpha() > 0)
        .count();
    assert!(
        opaque > 256 * 256 / 4,
        "the icon has content ({opaque} pixels)"
    );
    if !p.abis.is_empty() {
        assert!(
            i.set.abi.is_some(),
            "a 64-bit ABI is selected from {:?}",
            p.abis
        );
    }
    let r = store.install(&[path]).unwrap();
    assert!(r.record.has_icon, "{:?}", r.warnings);
    assert!(store.app_dir(&m.package).join("icon.ico").is_file());
    store.uninstall(&m.package, false).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
