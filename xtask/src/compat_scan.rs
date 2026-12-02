//! `cargo xtask compat-scan`: the static compatibility scan
//! (crates/andruna-compat) with the staged outputs: the ART root's boot
//! class path, the guest's libraries (ART root, system root, GLES), the
//! system server's sources for its services and the newest SDK
//! platform's android.jar for the public API.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::util::{self, Error, Result};

/// The features scanned apps are measured against: those Andruna declares
/// on a PC with Wi-Fi and Bluetooth (the java services' SystemFeatures).
pub const FEATURES: [&str; 4] = [
    "android.software.webview",
    "android.hardware.wifi",
    "android.hardware.bluetooth",
    "android.hardware.bluetooth_le",
];

/// The SDK platform whose android.jar is the public API the scan judges
/// by (pinned, so the committed baseline means the same everywhere; CI
/// installs it with sdkmanager).
pub const SDK_PLATFORM: &str = "android-36";

/// `platforms/<SDK_PLATFORM>/android.jar` of the Android SDK
/// ($ANDROID_HOME, else the per-user SDK).
fn sdk_jar() -> Option<PathBuf> {
    let root = std::env::var_os("ANDROID_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("LOCALAPPDATA").map(|l| Path::new(&l).join("Android").join("Sdk"))
        })?;
    let jar = root
        .join("platforms")
        .join(SDK_PLATFORM)
        .join("android.jar");
    jar.is_file().then_some(jar)
}

pub struct Options {
    pub arch: String,
    pub inputs: Vec<PathBuf>,
    pub sweep: bool,
    pub out: PathBuf,
    pub sdk_jar: Option<PathBuf>,
    pub baseline: Option<PathBuf>,
    pub write_baseline: Option<PathBuf>,
    /// Fetch the pinned sweep APKs that are not in the cache.
    pub fetch: bool,
}

/// The committed baseline of the sweep apps' gaps.
pub fn default_baseline() -> PathBuf {
    util::repo_root()
        .join("tests")
        .join("app-sweep")
        .join("compat-baseline.json")
}

/// The pinned sweep APKs (apps.toml and native-apps.toml) in the cache;
/// an error names those not there (`cargo xtask app-sweep` fetches them).
fn sweep_apks(root: &Path) -> Result<Vec<PathBuf>> {
    let cache = root.join(".cache").join("app-sweep");
    let mut out = Vec::new();
    let mut absent = Vec::new();
    for f in ["apps.toml", "native-apps.toml"] {
        let p = root.join("tests").join("app-sweep").join(f);
        let text =
            std::fs::read_to_string(&p).map_err(|e| Error::msg(format!("{}: {e}", p.display())))?;
        let doc: toml::Value =
            toml::from_str(&text).map_err(|e| Error::msg(format!("{}: {e}", p.display())))?;
        for app in doc
            .get("app")
            .and_then(|a| a.as_array())
            .into_iter()
            .flatten()
        {
            if let Some(file) = app.get("file").and_then(|f| f.as_str()) {
                let apk = cache.join(file);
                if apk.is_file() {
                    out.push(apk);
                } else {
                    absent.push(file.to_string());
                }
            }
        }
    }
    if !absent.is_empty() {
        return Err(Error::msg(format!(
            "not in {}: {} (fetch them with `cargo xtask app-sweep --stage install`)",
            cache.display(),
            absent.join(", ")
        )));
    }
    Ok(out)
}

pub fn run(o: &Options) -> Result<()> {
    let root = util::repo_root();
    let guest = root.join("out").join("guest").join(&o.arch);
    let art_root = guest.join("art-root");
    if !art_root.join("framework").join("framework.jar").is_file() {
        return Err(Error::msg(format!(
            "no framework.jar in {}: run `cargo xtask stage-dev` (or fetch-guest) first",
            art_root.display()
        )));
    }
    let mut inputs = o.inputs.clone();
    if o.sweep {
        #[cfg(windows)]
        if o.fetch {
            crate::app_sweep::fetch_pinned(&root, &root.join(".cache").join("app-sweep"))?;
        }
        inputs.extend(sweep_apks(&root)?);
    }
    if inputs.is_empty() {
        return Err(Error::msg("give APKs or directories, or --sweep"));
    }
    let mut cmd = Command::new("cargo");
    cmd.args([
        "run",
        "-q",
        "--release",
        "-p",
        "andruna-compat",
        "--bin",
        "andruna-compat-scan",
        "--",
    ])
    .arg("--art-root")
    .arg(&art_root);
    // The guest's libraries as an install lays them out: the ART root's,
    // the system root's (binder and input stages), the hwui stage's
    // graphics libraries (which an install adds to the system root) and
    // the GLES stage's. The same everywhere, so the baseline means the
    // same locally and in CI.
    let hwui = guest.join("hwui").join("out");
    let mut missing = Vec::new();
    for d in [
        art_root.join("lib64"),
        guest.join("system-root").join("lib64"),
        root.join("out").join("gles").join(&o.arch).join("guest"),
    ] {
        if !d.is_dir() {
            missing.push(d.display().to_string());
        }
        cmd.arg("--native-dir").arg(d);
    }
    for f in crate::app_sweep::GRAPHICS_LIBS {
        let p = hwui.join(f);
        if !p.is_file() {
            missing.push(p.display().to_string());
        }
        cmd.arg("--native-lib").arg(p);
    }
    if !missing.is_empty() {
        // Without them their symbols would be reported missing.
        return Err(Error::msg(format!(
            "the guest libraries are not all staged (fetch-guest or stage-dev the art, binder, input, hwui, gles and framework stages): {}",
            missing.join(", ")
        )));
    }
    cmd.arg("--services-src")
        .arg(root.join("java").join("services").join("src"));
    for f in FEATURES {
        cmd.arg("--feature").arg(f);
    }
    match o.sdk_jar.clone().or_else(sdk_jar) {
        Some(j) => {
            cmd.arg("--sdk-jar").arg(j);
        }
        None => {
            return Err(Error::msg(format!(
                "no SDK platform {SDK_PLATFORM} (sdkmanager \"platforms;{SDK_PLATFORM}\"), or pass --sdk-jar"
            )));
        }
    }
    if let Some(b) = &o.baseline {
        cmd.arg("--baseline").arg(b);
    }
    if let Some(b) = &o.write_baseline {
        cmd.arg("--write-baseline").arg(b);
    }
    cmd.arg("--out")
        .arg(&o.out)
        .arg("--classes-out")
        .arg(o.out.join("boot-classes.txt"))
        .args(&inputs);
    util::run(&mut cmd)
}

/// Parses `compat-scan`'s arguments (options and APKs or directories) and
/// runs it.
pub fn command(args: &[String]) -> Result<()> {
    let root = util::repo_root();
    let mut o = Options {
        arch: "x64".into(),
        inputs: Vec::new(),
        sweep: false,
        out: root.join("out").join("compat-scan"),
        sdk_jar: None,
        baseline: None,
        write_baseline: None,
        fetch: false,
    };
    let mut it = args.iter().peekable();
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| Error::msg(format!("`{name}` needs a value")))
        };
        match a.as_str() {
            "--sweep" => o.sweep = true,
            "--fetch" => o.fetch = true,
            "--arch" => o.arch = value("--arch")?,
            "--out" => o.out = PathBuf::from(value("--out")?),
            "--sdk-jar" => o.sdk_jar = Some(PathBuf::from(value("--sdk-jar")?)),
            "--baseline" | "--write-baseline" => {
                // An optional file name: the next word when it is a .json.
                let file = match it.peek() {
                    Some(n) if n.ends_with(".json") => PathBuf::from(it.next().unwrap()),
                    _ => default_baseline(),
                };
                if a == "--baseline" {
                    o.baseline = Some(file);
                } else {
                    o.write_baseline = Some(file);
                }
            }
            s if s.starts_with("--") => {
                return Err(Error::msg(format!("compat-scan: unknown option `{s}`")));
            }
            _ => o.inputs.push(PathBuf::from(a)),
        }
    }
    run(&o)
}
