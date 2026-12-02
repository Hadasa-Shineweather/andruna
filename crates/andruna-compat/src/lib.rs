//! A static compatibility scan of APKs against what Andruna provides,
//! before they run:
//!
//! 1. Every framework type, method and field an app's dex code references,
//!    resolved against the real boot class path (the ART module's jars and
//!    the framework's): missing classes, methods and fields by signature.
//! 2. The app's native libraries for the ABI Andruna loads (x86_64, else
//!    arm64-v8a): `DT_NEEDED` libraries and undefined symbols that neither
//!    the guest's system libraries nor the app's own provide.
//! 3. The manifest: `uses-feature` entries Andruna does not declare,
//!    `uses-library` it does not have, and the system service names in the
//!    app's strings that Andruna's system server does not register.
//!
//! [`scan`] reports one app; [`merge`] ranks the gaps by how many apps hit
//! each. `andruna-compat-scan` (`cargo xtask compat-scan`) runs it.

pub mod classfile;
pub mod dex;
pub mod elf;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use andruna_pkg::zip::Archive;
use dex::{ClassDef, Dex, MemberRef, java_name};

/// The ART module's jars, then the framework's (Android's BOOTCLASSPATH
/// order; andruna-app's `BOOT_JARS` and `FRAMEWORK_JARS`).
pub const BOOT_JARS: [&str; 10] = [
    "javalib/core-oj.jar",
    "javalib/core-libart.jar",
    "javalib/core-icu4j.jar",
    "javalib/bouncycastle.jar",
    "javalib/conscrypt.jar",
    "javalib/okhttp.jar",
    "framework/framework.jar",
    "framework/framework-location.jar",
    "framework/framework-telecom.jar",
    "framework/framework-connectivity-t.jar",
];

/// A kind of gap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Class,
    Method,
    Field,
    NativeLibrary,
    NativeSymbol,
    Abi,
    Feature,
    Library,
    Service,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Class => "missing class",
            Self::Method => "missing method",
            Self::Field => "missing field",
            Self::NativeLibrary => "missing native library",
            Self::NativeSymbol => "missing native symbol",
            Self::Abi => "no loadable native code",
            Self::Feature => "feature not declared",
            Self::Library => "shared library missing",
            Self::Service => "service asked for, none of that name",
        }
    }
}

/// What Andruna provides.
pub struct Platform {
    classes: HashMap<String, ClassDef>,
    /// The SDK's public API (android.jar): a reference that fails here is
    /// a gap only when the public API has it; one that is in neither is the
    /// app's optional code or a non-SDK use.
    sdk: Option<HashMap<String, ClassDef>>,
    /// Exports of the guest's libraries by file name.
    natives: HashMap<String, BTreeSet<String>>,
    all_exports: HashSet<String>,
    pub features: BTreeSet<String>,
    pub services: BTreeSet<String>,
    /// System service names (`Context.*_SERVICE` values) to their constants.
    service_names: BTreeMap<String, String>,
    pub shared_libraries: BTreeSet<String>,
}

fn read_jar_dexes(path: &Path) -> Result<Vec<Dex>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    dexes_of(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// The dex files of an APK or jar (`classes.dex`, `classes2.dex`, ...).
pub fn dexes_of(zip: &[u8]) -> Result<Vec<Dex>, String> {
    let a = Archive::parse(zip).map_err(|e| e.to_string())?;
    let mut names: Vec<String> = a
        .entries()
        .iter()
        .map(|e| e.name.clone())
        .filter(|n| n.starts_with("classes") && n.ends_with(".dex") && !n.contains('/'))
        .collect();
    names.sort_by_key(|n| {
        n.trim_start_matches("classes")
            .trim_end_matches(".dex")
            .parse::<u32>()
            .unwrap_or(1)
    });
    let mut out = Vec::new();
    for n in names {
        let data = a
            .read_name(&n)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("{n} vanished"))?;
        out.push(dex::parse(&data).map_err(|e| format!("{n}: {}", e.0))?);
    }
    Ok(out)
}

impl Platform {
    /// The boot class path under `art_root` (an ART root with `javalib`
    /// and `framework`), the guest's native libraries in `native_dirs`, the
    /// features the system declares and the services it registers.
    pub fn load(
        art_root: &Path,
        native_dirs: &[PathBuf],
        features: BTreeSet<String>,
        services: BTreeSet<String>,
    ) -> Result<Platform, String> {
        let mut dexes = Vec::new();
        for j in BOOT_JARS {
            dexes.extend(read_jar_dexes(&art_root.join(j))?);
        }
        let classes = dex::index(&dexes);
        let mut natives = HashMap::new();
        let mut all_exports = HashSet::new();
        // Directories of libraries, or single library files.
        let mut files = Vec::new();
        for d in native_dirs {
            if d.is_file() {
                files.push(d.clone());
            } else if let Ok(rd) = std::fs::read_dir(d) {
                files.extend(rd.flatten().map(|e| e.path()));
            }
        }
        for path in files {
            let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            if !name.contains(".so") {
                continue;
            }
            let Ok(b) = std::fs::read(&path) else {
                continue;
            };
            if let Some(lib) = elf::parse(&b) {
                all_exports.extend(lib.defined.iter().cloned());
                natives.insert(name, lib.defined);
            }
        }
        let mut service_names = BTreeMap::new();
        if let Some(c) = classes.get("Landroid/content/Context;") {
            for (n, v) in &c.string_constants {
                if n.ends_with("_SERVICE") {
                    service_names.insert(v.clone(), n.clone());
                }
            }
        }
        Ok(Platform {
            classes,
            sdk: None,
            natives,
            all_exports,
            features,
            services,
            service_names,
            shared_libraries: BTreeSet::new(),
        })
    }

    /// A platform from classes and libraries already read (tests).
    pub fn from_parts(
        classes: HashMap<String, ClassDef>,
        natives: HashMap<String, BTreeSet<String>>,
    ) -> Platform {
        let all_exports = natives.values().flatten().cloned().collect();
        Platform {
            classes,
            sdk: None,
            natives,
            all_exports,
            features: BTreeSet::new(),
            services: BTreeSet::new(),
            service_names: BTreeMap::new(),
            shared_libraries: BTreeSet::new(),
        }
    }

    /// Judges references against the SDK's public API too
    /// (`platforms/android-N/android.jar`).
    pub fn with_sdk(mut self, sdk: HashMap<String, ClassDef>) -> Self {
        self.sdk = Some(sdk);
        self
    }

    pub fn class_count(&self) -> usize {
        self.classes.len()
    }

    /// The boot classes' names (for comparing against an API list).
    pub fn class_names(&self) -> BTreeSet<String> {
        self.classes.keys().map(|k| java_name(k)).collect()
    }
}

/// Whether a class is the platform's to provide (not the app's).
pub fn is_platform(desc: &str) -> bool {
    let n = java_name(dex::element(desc));
    let platform = [
        "android.",
        "java.",
        "javax.",
        "dalvik.",
        "libcore.",
        "org.json.",
        "org.xml.sax.",
        "org.w3c.dom.",
        "org.xmlpull.",
        "org.apache.http.",
        "com.android.internal.",
    ];
    let apps = ["android.support.", "android.arch."];
    platform.iter().any(|p| n.starts_with(p)) && !apps.iter().any(|p| n.starts_with(p))
}

/// One app's result.
#[derive(Debug, Default)]
pub struct AppReport {
    pub file: String,
    pub package: String,
    pub target_sdk: u32,
    pub abi: Option<String>,
    pub dex_files: usize,
    pub app_classes: usize,
    pub refs_checked: usize,
    pub native_libs: Vec<String>,
    pub gaps: BTreeMap<Kind, BTreeSet<String>>,
    /// Where a native gap comes from: item to the app's libraries.
    pub native_users: BTreeMap<String, BTreeSet<String>>,
    pub services_used: BTreeSet<String>,
    pub error: Option<String>,
}

enum Res {
    Found,
    /// A platform class in the hierarchy is not there.
    MissingClass(String),
    /// The member is in none of the classes; the first platform class.
    Missing(String),
    /// The app's own hierarchy is incomplete (optional code): not judged.
    Unknown,
}

struct Resolver<'a> {
    boot: &'a HashMap<String, ClassDef>,
    app: &'a HashMap<String, ClassDef>,
}

impl Resolver<'_> {
    fn lookup(&self, desc: &str) -> Option<(&ClassDef, bool)> {
        // The boot class loader is asked first, as on Android.
        if let Some(c) = self.boot.get(desc) {
            return Some((c, true));
        }
        self.app.get(desc).map(|c| (c, false))
    }

    fn resolve(&self, class: &str, name: &str, sig: &str, field: bool) -> Res {
        let start = if class.starts_with('[') {
            "Ljava/lang/Object;"
        } else {
            class
        };
        let polymorphic = !field
            && matches!(
                start,
                "Ljava/lang/invoke/MethodHandle;" | "Ljava/lang/invoke/VarHandle;"
            );
        let mut queue = VecDeque::from([start.to_string()]);
        let mut seen = HashSet::new();
        let mut first_platform: Option<String> = None;
        let mut unknown = false;
        while let Some(c) = queue.pop_front() {
            if !seen.insert(c.clone()) {
                continue;
            }
            let Some((def, boot)) = self.lookup(&c) else {
                if is_platform(&c) {
                    return Res::MissingClass(c);
                }
                unknown = true;
                continue;
            };
            if boot && first_platform.is_none() {
                first_platform = Some(c.clone());
            }
            let hit = if field {
                def.fields.iter().any(|(n, t)| n == name && t == sig)
            } else if polymorphic {
                def.methods.iter().any(|(n, _)| n == name)
            } else {
                def.methods.iter().any(|(n, p)| n == name && p == sig)
            };
            if hit {
                return Res::Found;
            }
            if let Some(s) = &def.superclass {
                queue.push_back(s.clone());
            }
            for i in &def.interfaces {
                queue.push_back(i.clone());
            }
            if def.superclass.is_none() && c != "Ljava/lang/Object;" {
                queue.push_back("Ljava/lang/Object;".into());
            }
        }
        match (unknown, first_platform) {
            // Only java.lang.Object above the app's own classes: the app's
            // matter, not the platform's.
            (false, Some(p)) if p == "Ljava/lang/Object;" && start != p => Res::Unknown,
            (false, Some(p)) => Res::Missing(p),
            _ => Res::Unknown,
        }
    }
}

fn member(class: &str, r: &MemberRef, field: bool) -> String {
    if field {
        format!("{}.{}:{}", java_name(class), r.name, java_name(&r.sig))
    } else {
        format!("{}.{}{}", java_name(class), r.name, r.sig)
    }
}

/// The dex part: references resolved against the boot class path.
pub fn scan_dex(p: &Platform, dexes: &[Dex], report: &mut AppReport) {
    let app = dex::index(dexes);
    let r = Resolver {
        boot: &p.classes,
        app: &app,
    };
    let sdk = p.sdk.as_ref().map(|s| Resolver { boot: s, app: &app });
    // In the public API (or no SDK to ask): a gap of ours.
    let public = |class: &str, name: &str, sig: &str, field: bool| match &sdk {
        None => true,
        Some(sr) => matches!(sr.resolve(class, name, sig, field), Res::Found),
    };
    let public_class = |c: &str| match &sdk {
        None => true,
        Some(sr) => sr.boot.contains_key(c),
    };
    report.dex_files = dexes.len();
    report.app_classes = r.app.len();
    let mut gap = |k: Kind, s: String| {
        report.gaps.entry(k).or_default().insert(s);
    };
    let mut checked = HashSet::new();
    for d in dexes {
        // Supertypes of the app's classes.
        for c in &d.classes {
            for s in c.superclass.iter().chain(&c.interfaces) {
                if is_platform(s) && r.lookup(s).is_none() && public_class(s) {
                    gap(Kind::Class, java_name(s));
                }
            }
        }
        for (list, field) in [(&d.methods, false), (&d.fields, true)] {
            for m in list.iter() {
                if m.name == "<clinit>" || !checked.insert((m.clone(), field)) {
                    continue;
                }
                // Only references that reach the platform are judged.
                let elem = dex::element(&m.class);
                if !is_platform(elem) && r.app.contains_key(elem) {
                    if let Some((def, false)) = r.lookup(elem)
                        && (if field {
                            def.fields.iter().any(|(n, t)| *n == m.name && *t == m.sig)
                        } else {
                            def.methods.iter().any(|(n, s)| *n == m.name && *s == m.sig)
                        })
                    {
                        continue;
                    }
                } else if !is_platform(elem) && !m.class.starts_with('[') {
                    // A class of a library the app does not ship: its own.
                    continue;
                }
                report.refs_checked += 1;
                match r.resolve(&m.class, &m.name, &m.sig, field) {
                    Res::Found | Res::Unknown => {}
                    Res::MissingClass(c) => {
                        if public_class(&c) {
                            gap(Kind::Class, java_name(&c));
                        }
                    }
                    Res::Missing(c) => {
                        if public(&m.class, &m.name, &m.sig, field) {
                            gap(
                                if field { Kind::Field } else { Kind::Method },
                                member(&c, m, field),
                            );
                        }
                    }
                }
            }
        }
        // The system services the code asks for by name.
        for s in &d.system_services {
            if p.service_names.contains_key(s) {
                report.services_used.insert(s.clone());
            }
        }
    }
    for s in report.services_used.clone() {
        if !p.services.is_empty() && !p.services.contains(&s) {
            gap(Kind::Service, s);
        }
    }
}

/// The ABI Andruna loads: x86_64, else arm64-v8a.
pub fn pick_abi(abis: &BTreeSet<String>) -> Option<&'static str> {
    ["x86_64", "arm64-v8a"]
        .into_iter()
        .find(|a| abis.contains(*a))
}

/// The native part: the libraries of the ABI Andruna loads.
pub fn scan_natives(p: &Platform, libs: &BTreeMap<String, Vec<u8>>, report: &mut AppReport) {
    // lib/<abi>/<name>
    let mut abis = BTreeSet::new();
    for path in libs.keys() {
        if let Some(abi) = path.strip_prefix("lib/").and_then(|r| r.split('/').next()) {
            abis.insert(abi.to_string());
        }
    }
    if abis.is_empty() {
        return;
    }
    let Some(abi) = pick_abi(&abis) else {
        report.gaps.entry(Kind::Abi).or_default().insert(format!(
            "only {}",
            abis.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
        return;
    };
    report.abi = Some(abi.to_string());
    let prefix = format!("lib/{abi}/");
    let mut own: BTreeMap<String, elf::Library> = BTreeMap::new();
    for (path, b) in libs {
        if let Some(name) = path.strip_prefix(&prefix)
            && name.ends_with(".so")
            && let Some(lib) = elf::parse(b)
        {
            own.insert(name.to_string(), lib);
        }
    }
    report.native_libs = own.keys().cloned().collect();
    let own_exports: HashSet<&String> = own.values().flat_map(|l| l.defined.iter()).collect();
    for (name, lib) in &own {
        for n in &lib.needed {
            if !own.contains_key(n) && !p.natives.contains_key(n) {
                report
                    .gaps
                    .entry(Kind::NativeLibrary)
                    .or_default()
                    .insert(n.clone());
                report
                    .native_users
                    .entry(n.clone())
                    .or_default()
                    .insert(name.clone());
            }
        }
        for s in &lib.undefined {
            if !p.all_exports.contains(s) && !own_exports.contains(s) {
                report
                    .gaps
                    .entry(Kind::NativeSymbol)
                    .or_default()
                    .insert(s.clone());
                report
                    .native_users
                    .entry(s.clone())
                    .or_default()
                    .insert(name.clone());
            }
        }
    }
}

/// The manifest part.
pub fn scan_manifest(p: &Platform, manifest: &[u8], report: &mut AppReport) {
    use andruna_pkg::axml::Value;
    let Ok(root) = andruna_pkg::axml::parse(manifest) else {
        report.error = Some("the manifest cannot be read".into());
        return;
    };
    let str_attr = |e: &andruna_pkg::axml::Element, name: &str| -> Option<String> {
        e.attrs
            .iter()
            .find(|a| a.name == name)
            .and_then(|a| match &a.value {
                Value::String(s) => Some(s.clone()),
                _ => None,
            })
    };
    let bool_attr = |e: &andruna_pkg::axml::Element, name: &str| -> Option<bool> {
        e.attrs
            .iter()
            .find(|a| a.name == name)
            .and_then(|a| match &a.value {
                Value::Bool(b) => Some(*b),
                _ => None,
            })
    };
    if let Some(pkg) = root.plain_attr("package").and_then(|a| match &a.value {
        Value::String(s) => Some(s.clone()),
        _ => None,
    }) {
        report.package = pkg;
    }
    for e in root.children_named("uses-sdk") {
        if let Some(a) = e.attrs.iter().find(|a| a.name == "targetSdkVersion") {
            report.target_sdk = match &a.value {
                Value::String(s) => s.parse().unwrap_or(0),
                v => v.as_int().unwrap_or(0),
            };
        }
    }
    for e in root.children_named("uses-feature") {
        let Some(name) = str_attr(e, "name") else {
            continue;
        };
        if p.features.contains(&name) {
            continue;
        }
        let required = bool_attr(e, "required").unwrap_or(true);
        report
            .gaps
            .entry(Kind::Feature)
            .or_default()
            .insert(format!(
                "{name} ({})",
                if required { "required" } else { "optional" }
            ));
    }
    for app in root.children_named("application") {
        for e in app.children_named("uses-library") {
            let Some(name) = str_attr(e, "name") else {
                continue;
            };
            if !p.shared_libraries.contains(&name) {
                let required = bool_attr(e, "required").unwrap_or(true);
                report
                    .gaps
                    .entry(Kind::Library)
                    .or_default()
                    .insert(format!(
                        "{name} ({})",
                        if required { "required" } else { "optional" }
                    ));
            }
        }
    }
}

/// Scans one APK (`bytes` of the base APK and its splits).
pub fn scan(p: &Platform, file: &str, apks: &[Vec<u8>]) -> AppReport {
    let mut report = AppReport {
        file: file.to_string(),
        ..AppReport::default()
    };
    let mut dexes = Vec::new();
    let mut libs = BTreeMap::new();
    for (i, b) in apks.iter().enumerate() {
        match dexes_of(b) {
            Ok(d) => dexes.extend(d),
            Err(e) => report.error = Some(e),
        }
        let Ok(a) = Archive::parse(b) else {
            continue;
        };
        for e in a.entries() {
            if e.name.starts_with("lib/")
                && e.name.ends_with(".so")
                && let Ok(data) = a.read(e)
            {
                libs.insert(e.name.clone(), data.into_owned());
            }
        }
        if i == 0
            && let Ok(Some(m)) = a.read_name("AndroidManifest.xml")
        {
            scan_manifest(p, &m, &mut report);
        }
    }
    scan_dex(p, &dexes, &mut report);
    scan_natives(p, &libs, &mut report);
    report
}

/// Each app's gaps as `kind: item` lines, by APK file name (the baseline
/// file's form).
pub fn baseline_of(reports: &[AppReport]) -> BTreeMap<String, BTreeSet<String>> {
    reports
        .iter()
        .map(|r| {
            let gaps = r
                .gaps
                .iter()
                .flat_map(|(k, v)| v.iter().map(move |i| format!("{}: {i}", k.name())))
                .collect();
            (r.file.clone(), gaps)
        })
        .collect()
}

/// The gaps an app has that its baseline entry does not list (apps not in
/// the baseline are not judged).
pub fn new_gaps(
    baseline: &BTreeMap<String, BTreeSet<String>>,
    now: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (app, gaps) in now {
        if let Some(before) = baseline.get(app) {
            for g in gaps.difference(before) {
                out.push((app.clone(), g.clone()));
            }
        }
    }
    out
}

/// One gap across apps.
#[derive(Debug)]
pub struct Merged {
    pub kind: Kind,
    pub item: String,
    pub apps: Vec<String>,
}

/// The gaps of all apps, the ones most apps hit first.
pub fn merge(reports: &[AppReport]) -> Vec<Merged> {
    let mut m: BTreeMap<(Kind, String), Vec<String>> = BTreeMap::new();
    for r in reports {
        let who = if r.package.is_empty() {
            r.file.clone()
        } else {
            r.package.clone()
        };
        for (k, items) in &r.gaps {
            for i in items {
                m.entry((*k, i.clone())).or_default().push(who.clone());
            }
        }
    }
    let mut v: Vec<Merged> = m
        .into_iter()
        .map(|((kind, item), apps)| Merged { kind, item, apps })
        .collect();
    v.sort_by(|a, b| {
        b.apps
            .len()
            .cmp(&a.apps.len())
            .then(a.kind.cmp(&b.kind))
            .then(a.item.cmp(&b.item))
    });
    v
}

/// The Markdown report: the merged list, then one section per app.
pub fn markdown(reports: &[AppReport], merged: &[Merged]) -> String {
    let mut s = String::from("# Compatibility scan\n\n## Gaps across apps\n\n");
    s.push_str("| Apps | Kind | Gap | Hit by |\n| --- | --- | --- | --- |\n");
    for g in merged {
        let mut who = g.apps.clone();
        who.truncate(6);
        let more = if g.apps.len() > 6 {
            format!(" and {} more", g.apps.len() - 6)
        } else {
            String::new()
        };
        s.push_str(&format!(
            "| {} | {} | `{}` | {}{} |\n",
            g.apps.len(),
            g.kind.name(),
            g.item.replace('|', "\\|"),
            who.join(", "),
            more
        ));
    }
    for r in reports {
        s.push_str(&format!(
            "\n## {} ({})\n\ntarget SDK {}, {} dex files, {} classes, {} platform references checked, native ABI {}{}\n\n",
            if r.package.is_empty() { &r.file } else { &r.package },
            r.file,
            r.target_sdk,
            r.dex_files,
            r.app_classes,
            r.refs_checked,
            r.abi.as_deref().unwrap_or("none"),
            r.error
                .as_ref()
                .map(|e| format!(" (error: {e})"))
                .unwrap_or_default()
        ));
        if !r.services_used.is_empty() {
            s.push_str(&format!(
                "System service names in its strings: {}\n\n",
                r.services_used
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if r.gaps.is_empty() {
            s.push_str("No gaps found.\n");
            continue;
        }
        s.push_str("| Kind | Gap |\n| --- | --- |\n");
        for (k, items) in &r.gaps {
            for i in items {
                let users = r
                    .native_users
                    .get(i)
                    .map(|u| {
                        format!(
                            " (from {})",
                            u.iter().cloned().collect::<Vec<_>>().join(", ")
                        )
                    })
                    .unwrap_or_default();
                s.push_str(&format!(
                    "| {} | `{}`{} |\n",
                    k.name(),
                    i.replace('|', "\\|"),
                    users
                ));
            }
        }
    }
    s
}
