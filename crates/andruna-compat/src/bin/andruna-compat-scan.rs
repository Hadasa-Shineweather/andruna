//! `andruna-compat-scan`: scans APKs against Andruna before they run
//! (andruna-compat). Usually run through `cargo xtask compat-scan`.
//!
//! ```text
//! andruna-compat-scan --art-root <dir> [--native-dir <dir>]... [--services-src <dir>]
//!     [--feature <name>]... [--out <dir>] [--classes-out <file>] <apk or dir>...
//! ```
//!
//! Writes `<out>/compat-scan.md` (the merged gap list, then each app) and
//! `<out>/compat-scan.json`; prints the merged list. With `--baseline
//! <file>` it exits 3 when an app the baseline lists has a gap the
//! baseline does not (or is missing); `--write-baseline <file>` writes the
//! current gaps as the baseline.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use andruna_compat::{AppReport, Platform, markdown, merge, scan};

fn usage() -> ! {
    eprintln!(
        "usage: andruna-compat-scan --art-root <dir> [--sdk-jar <android.jar>] [--native-dir <dir>]... [--services-src <dir>] [--feature <name>]... [--out <dir>] [--classes-out <file>] <apk or dir>..."
    );
    std::process::exit(2);
}

/// Managers apps get from `getSystemService` by a name no binder service
/// has: the app's own code (SystemServiceRegistry) builds them over the
/// binder services listed (none: over settings or the app's own state).
/// Such a name is served when those binder services are registered
/// (ADR 0139).
const CLIENT_SIDE: &[(&str, &[&str])] = &[
    ("layout_inflater", &[]),
    // Captioning reads the secure settings.
    ("captioning", &[]),
    // SystemSensorManager lists the sensors of the native sensor service;
    // without it the list is empty, as on a device without sensors.
    ("sensor", &[]),
    // DownloadManager talks to the `downloads` provider (DownloadsProvider).
    ("download", &[]),
    // CameraManager asks the native camera service, which does not run:
    // the camera list is empty, as on a device without cameras.
    ("camera", &[]),
    ("storage", &["mount"]),
    ("keyguard", &["trust", "window"]),
    ("vibrator", &["vibrator_manager"]),
    ("batterymanager", &["batterystats", "batteryproperties"]),
];

/// The names `services` serve: themselves, and the client-side managers
/// whose binder services are among them.
fn with_client_side(mut services: BTreeSet<String>) -> BTreeSet<String> {
    for (name, needs) in CLIENT_SIDE {
        if needs.iter().all(|n| services.contains(*n)) {
            services.insert((*name).to_string());
        }
    }
    services
}

/// The services the system server registers: the `NAME = "..."` constants
/// of its sources.
fn registered_services(dir: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "java")
                && let Ok(text) = std::fs::read_to_string(&p)
            {
                for line in text.lines() {
                    let l = line.trim();
                    if let Some(rest) = l
                        .strip_prefix("public static final String NAME = \"")
                        .or_else(|| l.strip_prefix("static final String NAME = \""))
                        && let Some(name) = rest.split('"').next()
                    {
                        out.insert(name.to_string());
                    }
                }
            }
        }
    }
    out
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut art_root = None;
    let mut native_dirs = Vec::new();
    let mut services = BTreeSet::new();
    let mut features = BTreeSet::new();
    let mut out = PathBuf::from(".");
    let mut classes_out = None;
    let mut sdk_jar = None;
    let mut baseline = None;
    let mut write_baseline = None;
    let mut inputs = Vec::new();
    while let Some(a) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| usage());
        match a.as_str() {
            "--art-root" => art_root = Some(PathBuf::from(value())),
            "--native-dir" | "--native-lib" => native_dirs.push(PathBuf::from(value())),
            "--services-src" => services.extend(registered_services(Path::new(&value()))),
            "--feature" => {
                features.insert(value());
            }
            "--out" => out = PathBuf::from(value()),
            "--classes-out" => classes_out = Some(PathBuf::from(value())),
            "--sdk-jar" => sdk_jar = Some(PathBuf::from(value())),
            "--baseline" => baseline = Some(PathBuf::from(value())),
            "--write-baseline" => write_baseline = Some(PathBuf::from(value())),
            s if s.starts_with("--") => usage(),
            _ => inputs.push(PathBuf::from(a)),
        }
    }
    let Some(art_root) = art_root else { usage() };
    let services = if services.is_empty() {
        services
    } else {
        with_client_side(services)
    };
    let platform = match Platform::load(&art_root, &native_dirs, features, services) {
        Ok(p) => match sdk_jar {
            Some(j) => match std::fs::read(&j)
                .map_err(|e| e.to_string())
                .and_then(|b| andruna_compat::classfile::read_jar(&b))
            {
                Ok(sdk) => {
                    eprintln!("sdk: {} public classes in {}", sdk.len(), j.display());
                    p.with_sdk(sdk)
                }
                Err(e) => {
                    eprintln!("{}: {e}", j.display());
                    std::process::exit(1);
                }
            },
            None => p,
        },
        Err(e) => {
            eprintln!("andruna-compat-scan: {e}");
            std::process::exit(1);
        }
    };
    eprintln!(
        "platform: {} boot classes, {} registered services",
        platform.class_count(),
        platform.services.len()
    );
    if let Some(f) = classes_out {
        let names: Vec<String> = platform.class_names().into_iter().collect();
        if let Err(e) = std::fs::write(&f, names.join("\n") + "\n") {
            eprintln!("{}: {e}", f.display());
        }
    }
    let mut apks = Vec::new();
    for i in inputs {
        if i.is_dir() {
            let mut v: Vec<PathBuf> = std::fs::read_dir(&i)
                .map(|rd| rd.flatten().map(|e| e.path()).collect())
                .unwrap_or_default();
            v.retain(|p| p.extension().is_some_and(|x| x == "apk"));
            v.sort();
            apks.extend(v);
        } else {
            apks.push(i);
        }
    }
    let mut reports: Vec<AppReport> = Vec::new();
    for a in &apks {
        let file = a
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let r = match std::fs::read(a) {
            Ok(b) => scan(&platform, &file, &[b]),
            Err(e) => AppReport {
                file: file.clone(),
                error: Some(e.to_string()),
                ..AppReport::default()
            },
        };
        eprintln!(
            "{file}: {} gaps in {} kinds",
            r.gaps.values().map(|v| v.len()).sum::<usize>(),
            r.gaps.len()
        );
        reports.push(r);
    }
    let merged = merge(&reports);
    let md = markdown(&reports, &merged);
    let _ = std::fs::create_dir_all(&out);
    let json: Vec<serde_json::Value> = merged
        .iter()
        .map(|g| {
            serde_json::json!({
                "apps": g.apps.len(),
                "kind": g.kind.name(),
                "gap": g.item,
                "hit_by": g.apps,
            })
        })
        .collect();
    let per_app: Vec<serde_json::Value> = reports
        .iter()
        .map(|r| {
            serde_json::json!({
                "file": r.file,
                "package": r.package,
                "target_sdk": r.target_sdk,
                "abi": r.abi,
                "native_libs": r.native_libs,
                "services_used": r.services_used,
                "error": r.error,
                "gaps": r.gaps.iter().map(|(k, v)| (k.name().to_string(), v.iter().cloned().collect::<Vec<_>>())).collect::<std::collections::BTreeMap<_, _>>(),
            })
        })
        .collect();
    let doc = serde_json::json!({ "merged": json, "apps": per_app });
    let _ = std::fs::write(out.join("compat-scan.md"), &md);
    let _ = std::fs::write(
        out.join("compat-scan.json"),
        serde_json::to_string_pretty(&doc).unwrap_or_default(),
    );
    for g in merged.iter().take(80) {
        println!("{:>3}  {:<30} {}", g.apps.len(), g.kind.name(), g.item);
    }
    println!(
        "{} apps, {} distinct gaps; {}",
        reports.len(),
        merged.len(),
        out.join("compat-scan.md").display()
    );
    let now = andruna_compat::baseline_of(&reports);
    if let Some(f) = write_baseline {
        let text = serde_json::to_string_pretty(&now).unwrap_or_default() + "\n";
        if let Err(e) = std::fs::write(&f, text) {
            eprintln!("{}: {e}", f.display());
            std::process::exit(1);
        }
        println!("baseline written: {}", f.display());
    }
    if let Some(f) = baseline {
        let before: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
            match std::fs::read_to_string(&f)
                .map_err(|e| e.to_string())
                .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
            {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("{}: {e}", f.display());
                    std::process::exit(1);
                }
            };
        let missing: Vec<&String> = before.keys().filter(|k| !now.contains_key(*k)).collect();
        let new = andruna_compat::new_gaps(&before, &now);
        for (app, g) in &new {
            println!("NEW GAP {app}: {g}");
        }
        for app in &missing {
            println!("NOT SCANNED {app} (in the baseline)");
        }
        if !new.is_empty() || !missing.is_empty() {
            println!(
                "compat-scan: {} new gaps, {} baseline apps not scanned (baseline {})",
                new.len(),
                missing.len(),
                f.display()
            );
            std::process::exit(3);
        }
        println!("compat-scan: no app gained a gap ({})", f.display());
    }
}
