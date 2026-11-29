//! The guest build farm (ADR 0059): which stages CI builds, the inputs of
//! each stage, its input key, how it is built and which outputs it uploads.
//!
//! A stage's key is a SHA-256 over everything its outputs are made from, as
//! committed (`git ls-tree` blob ids, so line endings and untracked files do
//! not matter): the lock entries of the AOSP projects it uses and their
//! patches, the build glue in `aosp/`, the stage's own inputs, the keys of
//! the stages it is built from, the stage's entry in [`STAGES`] and its
//! recipe version. Two commits with the same key
//! give the same outputs, so a farm run reuses the artifact of an earlier run
//! with the same key instead of building again, and `fetch-guest` can use the
//! outputs of any commit whose key matches.
//!
//! CI builds each stage with only the projects listed here checked out
//! (`farm-prepare` moves the others aside), so a stage that starts using a
//! project not in its list fails to build instead of getting a key that
//! misses an input.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::aosp::{self, Lock};
use crate::build_cmd::Arch;
use crate::util::{self, Context, Error, Result};

/// Bump when the manifest format or the meaning of a key changes.
pub const FORMAT: u32 = 1;

/// The llvm-project tag whose runtimes (libc++, libc++abi, compiler-rt
/// builtins) the sysroot stage builds; the farm workflows check it out.
pub const LLVM_PROJECT_TAG: &str = "llvmorg-23.1.6";

/// The farm workflow (`.github/workflows/<WORKFLOW>`).
pub const WORKFLOW: &str = "guest-farm.yml";

/// Where a stage's manifest lives, in the artifact and in the checkout.
pub const MANIFEST_DIR: &str = "out/farm/manifests";

/// Build glue under `aosp/` hashed into a stage's key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Glue {
    /// All of `aosp/` except the lock, documentation, `angle/` and `host/`.
    Guest,
    /// All of `aosp/` except the lock, documentation and `angle/`.
    Host,
    /// `aosp/angle` and the Windows toolchain file.
    Angle,
    /// Nothing from `aosp/`.
    None,
}

/// A stage this one is built from.
#[derive(Debug)]
pub enum Dep {
    /// The same stage name for the same architecture.
    Same(&'static str),
    /// A stage for a fixed architecture (`any` for architecture-independent
    /// stages).
    Fixed(&'static str, &'static str),
}

/// Outputs, as repository-relative paths with `{arch}` and `{isa}` (ART's
/// instruction set name) replaced.
#[derive(Debug)]
pub enum Out {
    /// A directory tree, replaced as a whole by `fetch-guest`.
    Tree(&'static str),
    /// The ELF files directly inside a build directory.
    Elf(&'static str),
    /// One file, left out when it does not exist.
    File(&'static str),
}

pub struct Stage {
    pub name: &'static str,
    pub about: &'static str,
    /// Built once for both architectures (`arch` is `any`).
    pub arch_independent: bool,
    /// Order of a farm run: 0 has no dependencies and runs at once, 1 needs
    /// nothing but sources, 2 needs wave 1, 3 needs wave 2.
    pub wave: u8,
    pub deps: &'static [Dep],
    /// `path` of the aosp.lock projects the stage reads.
    pub projects: &'static [&'static str],
    pub glue: Glue,
    /// Further repository paths (files or directories) the stage reads.
    pub inputs: &'static [&'static str],
    pub outputs: &'static [Out],
    /// Version of the stage's build recipe ([`build`] and the stage job in
    /// guest-farm-stage.yml): bump it when a change there changes the
    /// outputs, so the key changes.
    pub recipe: u32,
}

/// Paths every stage's key includes: the fetch and patch code and the
/// toolchain pin. The stage's own table entry is part of the key too; its
/// build recipe is versioned by `Stage::recipe`.
const COMMON_INPUTS: &[&str] = &["xtask/src/aosp.rs", "xtask/src/toolchain.rs"];

/// AOSP layers 1 and 2 (aosp/CMakeLists.txt), configured by every guest
/// stage that adds the aosp directory.
macro_rules! layers {
    ($($extra:literal),* $(,)?) => {
        &[
            "art", "bionic", "external/fmtlib", "external/googletest", "external/lz4",
            "external/tinyxml2", "external/zlib", "frameworks/libs/modules-utils",
            "libnativehelper", "system/core", "system/libbase", "system/libziparchive",
            "system/logging", $($extra),*
        ]
    };
}

pub const STAGES: &[Stage] = &[
    Stage {
        name: "sysroot",
        about: "bionic headers and libraries, compiler-rt builtins (arm64), libc++",
        arch_independent: false,
        wave: 1,
        deps: &[],
        projects: &[
            "bionic",
            "external/arm-optimized-routines",
            "external/google-highway",
            "external/gwp_asan",
            "external/llvm-libc",
            "external/scudo",
            "system/core",
            "system/logging",
        ],
        glue: Glue::Guest,
        inputs: &[],
        recipe: 2,
        outputs: &[
            Out::Tree("out/guest/{arch}/sysroot"),
            Out::Tree("out/guest/{arch}/libcxx-install"),
            Out::File("out/guest/{arch}/builtins/libclang_rt.builtins.a"),
        ],
    },
    Stage {
        name: "java",
        about: "boot class path jars (core-oj, core-libart, core-icu4j, bouncycastle, conscrypt), their classes and the S1 test dex files",
        arch_independent: true,
        wave: 1,
        deps: &[],
        projects: &[
            "art",
            "external/boringssl",
            "external/bouncycastle",
            "external/conscrypt",
            "external/flatbuffers",
            "external/icu",
            "libcore",
        ],
        glue: Glue::None,
        inputs: &["spikes/s1/java"],
        recipe: 1,
        outputs: &[Out::Tree("out/s1/java")],
    },
    Stage {
        name: "host",
        about: "host tools of the framework build (aidl.exe)",
        arch_independent: false,
        wave: 1,
        deps: &[],
        projects: &[
            "external/fmtlib",
            "external/googletest",
            "system/core",
            "system/libbase",
            "system/logging",
            "system/tools/aidl",
        ],
        glue: Glue::Host,
        inputs: &[],
        recipe: 1,
        outputs: &[Out::Tree("out/host/{arch}/bin")],
    },
    Stage {
        name: "angle",
        about: "ANGLE (libEGL.dll, libGLESv2.dll, D3D11 back end)",
        arch_independent: false,
        wave: 0,
        deps: &[],
        projects: &["external/angle", "external/zlib"],
        glue: Glue::Angle,
        inputs: &["xtask/src/angle.rs", "xtask/src/aosp_build.rs"],
        recipe: 1,
        outputs: &[Out::Tree("out/angle/{arch}/bin")],
    },
    Stage {
        name: "tests",
        about: "liblog.so, libbase.so, libbase_test and bionic_tests",
        arch_independent: false,
        wave: 2,
        deps: &[Dep::Same("sysroot")],
        projects: layers!["external/gwp_asan"],
        glue: Glue::Guest,
        inputs: &[],
        recipe: 1,
        outputs: &[
            Out::Elf("out/guest/{arch}/aosp"),
            Out::Elf("out/guest/{arch}/tests"),
        ],
    },
    Stage {
        name: "art",
        about: "the ART root: bionic, libc++, ART, ICU, libcore and Conscrypt natives, dalvikvm, dex2oat, boot jars, ICU data, tzdata",
        arch_independent: false,
        wave: 2,
        deps: &[Dep::Same("sysroot"), Dep::Fixed("java", "any")],
        projects: layers![
            "external/boringssl",
            "external/conscrypt",
            "external/cpu_features",
            "external/dlmalloc",
            "external/expat",
            "external/fdlibm",
            "external/icu",
            "external/lzma",
            "external/vixl",
            "external/xz-embedded",
            "libcore",
            "system/libprocinfo",
            "system/timezone",
            "system/unwinding",
        ],
        glue: Glue::Guest,
        inputs: &[],
        recipe: 1,
        outputs: &[Out::Tree("out/guest/{arch}/art-root")],
    },
    Stage {
        name: "binder",
        about: "libbinder, libbinder_ndk, servicemanager and the binder test programs (system-root)",
        arch_independent: false,
        wave: 2,
        deps: &[Dep::Same("sysroot"), Dep::Fixed("host", "x64")],
        projects: layers!["frameworks/base", "frameworks/native", "system/libhwbinder"],
        glue: Glue::Guest,
        inputs: &[],
        recipe: 1,
        outputs: &[
            Out::Tree("out/guest/{arch}/system-root"),
            Out::Elf("out/guest/{arch}/binder"),
        ],
    },
    // The system root sysd starts servicemanager and andruna_inputd from
    // (installer/README.md): the binder stage's output and libinput, its
    // test programs and the generic key maps. A superset of the binder
    // stage's system-root, so it comes after binder in this table and
    // `fetch-guest` installs it last when both are fetched.
    Stage {
        name: "input",
        about: "the binder stage's system-root with libinput, andruna_inputd, the input test programs and the generic key maps",
        arch_independent: false,
        wave: 2,
        deps: &[Dep::Same("sysroot"), Dep::Fixed("host", "x64")],
        projects: layers!["frameworks/base", "frameworks/native", "system/libhwbinder"],
        glue: Glue::Guest,
        inputs: &[],
        recipe: 1,
        outputs: &[
            Out::Tree("out/guest/{arch}/system-root"),
            Out::Elf("out/guest/{arch}/input"),
        ],
    },
    // andruna-gles's guest stubs (ADR 0048) and its guest test programs;
    // the Khronos headers of the tests come from ANGLE's sources.
    Stage {
        name: "gles",
        about: "andruna-gles's guest stubs (libEGL.so, libGLESv1_CM.so, libGLESv2.so, libGLESv3.so, libandruna_window.so) and guest test programs",
        arch_independent: false,
        wave: 2,
        deps: &[Dep::Same("sysroot")],
        projects: &["external/angle"],
        glue: Glue::None,
        inputs: &[
            "crates/andruna-gles/guest",
            "crates/andruna-gles/tests/guest",
            "crates/andruna-gles/tools/build_guest.py",
        ],
        recipe: 1,
        outputs: &[Out::Elf("out/gles/{arch}/guest")],
    },
    Stage {
        name: "hwui",
        about: "Skia, libui, libgui, libnativewindow, libnativedisplay, libhwui and the binder libraries they link, the Skia and HWUI test programs (hwui/out)",
        arch_independent: false,
        wave: 2,
        deps: &[Dep::Same("sysroot"), Dep::Fixed("host", "x64")],
        projects: layers![
            "external/angle",
            "external/boringssl",
            "external/expat",
            "external/freetype",
            "external/google-highway",
            "external/harfbuzz_ng",
            "external/icu",
            "external/libjpeg-turbo",
            "external/libpng",
            "external/skia",
            "external/vulkan-headers",
            "external/webp",
            "external/wuffs-mirror-release-c",
            "frameworks/base",
            "frameworks/minikin",
            "frameworks/native",
            "hardware/interfaces",
            "hardware/libhardware",
            "system/incremental_delivery",
            "system/libhwbinder",
        ],
        glue: Glue::Guest,
        inputs: &[
            "crates/andruna-gles/guest",
            "crates/andruna-gles/tests/guest",
            "crates/andruna-gles/tools/build_guest.py",
            "tests/hwui",
            "tests/skia/skia_scene.cpp",
        ],
        recipe: 3,
        outputs: &[Out::Tree("out/guest/{arch}/hwui/out")],
    },
    Stage {
        name: "framework-java",
        about: "framework.jar, framework-location.jar, framework-telecom.jar, framework-res.apk, their classes and the framework test dex (out/framework, out/framework-tests)",
        arch_independent: true,
        wave: 2,
        deps: &[Dep::Fixed("java", "any"), Dep::Fixed("host", "x64")],
        projects: &[
            "external/perfetto",
            "external/protobuf",
            "frameworks/base",
            "frameworks/libs/modules-utils",
            "frameworks/native",
            "frameworks/proto_logging",
            "system/core",
            "system/server_configurable_flags",
        ],
        glue: Glue::Guest,
        inputs: &[
            "tests/framework",
            "spikes/s1/java/build_boot.py",
            // Compiled into configchangescheck.dex (its build-with lines).
            "java/services/src/org/andruna/server/ConfigChanges.java",
            "java/services/src/org/andruna/server/TaskConfig.java",
        ],
        recipe: 1,
        outputs: &[
            Out::File("out/framework/framework.jar"),
            Out::File("out/framework/framework-location.jar"),
            Out::File("out/framework/framework-telecom.jar"),
            Out::File("out/framework/framework-connectivity-t.jar"),
            Out::File("out/framework/framework-connectivity-t-classes.jar"),
            Out::File("out/framework/framework-res.apk"),
            Out::File("out/framework/framework-classes.jar"),
            Out::File("out/framework/framework-location-classes.jar"),
            Out::File("out/framework/framework-telecom-classes.jar"),
            Out::File("out/framework/report.json"),
            Out::Tree("out/framework/boot-module"),
            // TrafficStats' JNI sources for the framework stage.
            Out::Tree("out/framework/deps/packages/modules/Connectivity/framework-t/jni"),
            Out::File("out/framework-tests/frameworkbasics.dex"),
            Out::File("out/framework-tests/frameworkinput.dex"),
            Out::File("out/framework-tests/choreographerframes.dex"),
            Out::File("out/framework-tests/configchangescheck.dex"),
        ],
    },
    Stage {
        name: "framework",
        about: "the framework's natives (libandroidfw, libandroid_runtime, andruna_app_process) with the binder stage's libraries and the framework jars, staged into the ART root",
        arch_independent: false,
        wave: 3,
        deps: &[
            Dep::Same("sysroot"),
            Dep::Same("art"),
            Dep::Fixed("host", "x64"),
            Dep::Fixed("framework-java", "any"),
        ],
        projects: layers![
            "external/boringssl",
            "external/conscrypt",
            "external/cpu_features",
            "external/dlmalloc",
            "external/expat",
            "external/fdlibm",
            "external/icu",
            "external/lzma",
            "external/sqlite",
            "external/vixl",
            "external/xz-embedded",
            "frameworks/base",
            "frameworks/native",
            "libcore",
            "system/incremental_delivery",
            "system/libhwbinder",
            "system/libprocinfo",
            "system/memory/libmeminfo",
            "system/server_configurable_flags",
            "system/timezone",
            "system/unwinding",
        ],
        glue: Glue::Guest,
        inputs: &[],
        recipe: 1,
        outputs: &[
            Out::Tree("out/guest/{arch}/art-root/framework"),
            Out::File("out/guest/{arch}/art-root/bin/andruna_app_process"),
            Out::File("out/guest/{arch}/art-root/lib64/libandroidfw.so"),
            Out::File("out/guest/{arch}/art-root/lib64/libandroid_runtime.so"),
            Out::File("out/guest/{arch}/art-root/lib64/libframework-connectivity-tiramisu-jni.so"),
            Out::File("out/guest/{arch}/art-root/lib64/libutils.so"),
            Out::File("out/guest/{arch}/art-root/lib64/libcutils.so"),
            Out::File("out/guest/{arch}/art-root/lib64/libbinder.so"),
            Out::File("out/guest/{arch}/art-root/lib64/libinput.so"),
            Out::File("out/guest/{arch}/art-root/lib64/libvndksupport.so"),
            Out::File("out/guest/{arch}/art-root/lib64/libapexsupport.so"),
        ],
    },
    Stage {
        name: "libcore-tests",
        about: "the selected libcore tests as a dex jar (out/libcore-tests)",
        arch_independent: true,
        wave: 2,
        deps: &[Dep::Fixed("java", "any")],
        projects: &["libcore"],
        glue: Glue::None,
        inputs: &["tests/libcore"],
        recipe: 1,
        outputs: &[
            Out::File("out/libcore-tests/libcore-tests.jar"),
            Out::File("out/libcore-tests/classes.txt"),
            Out::File("out/libcore-tests/build-report.json"),
        ],
    },
    Stage {
        name: "boot-image",
        about: "the boot image of the ART root (art-root/javalib/<isa>), compiled by dex2oat under andruna-app",
        arch_independent: false,
        wave: 3,
        deps: &[Dep::Same("art")],
        projects: &[],
        glue: Glue::None,
        inputs: &["crates/andruna-app/src"],
        recipe: 1,
        outputs: &[Out::Tree("out/guest/{arch}/art-root/javalib/{isa}")],
    },
];

pub fn stage(name: &str) -> Result<&'static Stage> {
    STAGES.iter().find(|s| s.name == name).ok_or_else(|| {
        let names: Vec<_> = STAGES.iter().map(|s| s.name).collect();
        Error::msg(format!(
            "unknown stage `{name}`; stages: {}",
            names.join(", ")
        ))
    })
}

/// The architecture name a stage is keyed and named with.
pub fn stage_arch(s: &Stage, arch: &str) -> &'static str {
    if s.arch_independent {
        "any"
    } else if arch == "arm64" {
        "arm64"
    } else {
        "x64"
    }
}

/// The artifact holding a stage's outputs.
pub fn artifact_name(stage: &str, arch: &str) -> String {
    format!("guest-{stage}-{arch}")
}

/// The small artifact that marks a stage's outputs for one key (it holds
/// the manifest); found by exact name through the GitHub API.
pub fn marker_name(stage: &str, arch: &str, key: &str) -> String {
    format!("farm-key-{stage}-{arch}-{}", &key[..32.min(key.len())])
}

pub fn manifest_path(stage: &str, arch: &str) -> String {
    format!("{MANIFEST_DIR}/{stage}-{arch}.json")
}

/// The stages (name, arch) a stage is built from.
pub fn deps_of(s: &Stage, arch: &str) -> Vec<(&'static Stage, &'static str)> {
    s.deps
        .iter()
        .map(|d| match d {
            Dep::Same(n) => {
                let ds = stage(n).expect("dependency names are in STAGES");
                (ds, stage_arch(ds, arch))
            }
            Dep::Fixed(n, a) => (stage(n).expect("dependency names are in STAGES"), *a),
        })
        .collect()
}

fn isa(arch: &str) -> &'static str {
    if arch == "arm64" { "arm64" } else { "x86_64" }
}

fn expand(p: &str, arch: &str) -> String {
    p.replace("{arch}", arch).replace("{isa}", isa(arch))
}

// ---------------------------------------------------------------------------
// Keys

/// The committed tree of one commit, for hashing.
pub struct Tree {
    pub commit: String,
    /// path -> "mode type blob"
    entries: BTreeMap<String, String>,
    lock: Lock,
}

impl Tree {
    pub fn at(commit: &str) -> Result<Self> {
        let root = util::repo_root();
        let commit = util::output(
            Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(["rev-parse", "--verify"])
                .arg(format!("{commit}^{{commit}}")),
        )?;
        let raw = util::output_raw(Command::new("git").arg("-C").arg(&root).args([
            "ls-tree",
            "-r",
            "--full-tree",
            "-z",
            &commit,
        ]))?;
        let mut entries = BTreeMap::new();
        for rec in raw.split('\0').filter(|r| !r.is_empty()) {
            let (meta, path) = rec
                .split_once('\t')
                .ok_or_else(|| Error::msg(format!("unexpected git ls-tree line `{rec}`")))?;
            entries.insert(path.to_string(), meta.to_string());
        }
        let lock_text = util::output_raw(
            Command::new("git")
                .arg("-C")
                .arg(&root)
                .arg("show")
                .arg(format!("{commit}:aosp/aosp.lock")),
        )?;
        let lock = Lock::parse(&lock_text)?;
        Ok(Self {
            commit,
            entries,
            lock,
        })
    }

    fn under<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = (&'a String, &'a String)> {
        let dir = format!("{}/", prefix.trim_end_matches('/'));
        self.entries
            .iter()
            .filter(move |(p, _)| p.as_str() == prefix || p.starts_with(&dir))
    }
}

fn glue_wanted(glue: Glue, path: &str) -> bool {
    if path == "aosp/aosp.lock" || path.ends_with(".md") {
        return false;
    }
    match glue {
        Glue::Guest => !path.starts_with("aosp/angle/") && !path.starts_with("aosp/host/"),
        Glue::Host => !path.starts_with("aosp/angle/"),
        Glue::Angle => {
            path.starts_with("aosp/angle/") || path == "aosp/cmake/toolchain-llvm-mingw.cmake"
        }
        Glue::None => false,
    }
}

/// The text a stage's key is the SHA-256 of; `memo` caches dependency keys.
pub fn key_material(
    tree: &Tree,
    s: &Stage,
    arch: &str,
    memo: &mut BTreeMap<String, String>,
) -> Result<String> {
    let arch = stage_arch(s, arch);
    let mut lines = vec![
        format!("format {FORMAT}"),
        format!("stage {} {arch} recipe {}", s.name, s.recipe),
        format!("glue {:?} inputs {:?}", s.glue, s.inputs),
        format!("outputs {:?}", s.outputs),
    ];
    for (ds, da) in deps_of(s, arch) {
        lines.push(format!("dep {}-{da} {}", ds.name, key(tree, ds, da, memo)?));
    }
    if s.name == "sysroot" {
        lines.push(format!("llvm-project {LLVM_PROJECT_TAG}"));
    }
    if !s.projects.is_empty() {
        lines.push(format!("lock {} {}", tree.lock.remote, tree.lock.tag));
    }
    for path in s.projects {
        match tree.lock.projects.iter().find(|p| p.path == *path) {
            Some(p) => lines.push(format!(
                "project {} {} {} exclude={}",
                p.path,
                p.name,
                p.commit,
                p.exclude.join(",")
            )),
            None => lines.push(format!("project {path} absent")),
        }
        for (p, meta) in tree.under(&format!("patches/{path}")) {
            lines.push(format!("file {meta} {p}"));
        }
    }
    if s.glue != Glue::None {
        for (p, meta) in tree.under("aosp") {
            if glue_wanted(s.glue, p) {
                lines.push(format!("file {meta} {p}"));
            }
        }
    }
    for input in COMMON_INPUTS.iter().chain(s.inputs) {
        for (p, meta) in tree.under(input) {
            lines.push(format!("file {meta} {p}"));
        }
    }
    Ok(lines.join("\n") + "\n")
}

pub fn key(
    tree: &Tree,
    s: &Stage,
    arch: &str,
    memo: &mut BTreeMap<String, String>,
) -> Result<String> {
    let arch = stage_arch(s, arch);
    let id = format!("{}-{arch}", s.name);
    if let Some(k) = memo.get(&id) {
        return Ok(k.clone());
    }
    let material = key_material(tree, s, arch, memo)?;
    let k = util::hex(&Sha256::digest(material.as_bytes()));
    memo.insert(id, k.clone());
    Ok(k)
}

/// Repository paths of a stage's inputs that differ between the commit and
/// the working tree (uncommitted changes the key does not see).
pub fn dirty_inputs(s: &Stage) -> Result<Vec<String>> {
    let root = util::repo_root();
    let mut paths: Vec<String> = COMMON_INPUTS
        .iter()
        .chain(s.inputs)
        .map(|p| p.to_string())
        .collect();
    paths.extend(s.projects.iter().map(|p| format!("patches/{p}")));
    if s.glue != Glue::None {
        paths.push("aosp".into());
    }
    let out = util::output_raw(
        Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["status", "--porcelain", "--untracked-files=no", "--"])
            .args(&paths),
    )?;
    Ok(out
        .lines()
        .filter_map(|l| l.get(3..))
        .filter(|p| !p.ends_with(".md"))
        .filter(|p| {
            !p.starts_with("aosp/")
                || (*p == "aosp/aosp.lock" && !s.projects.is_empty())
                || glue_wanted(s.glue, p)
        })
        .map(|p| p.to_string())
        .collect())
}

// ---------------------------------------------------------------------------
// Manifest and packing

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FileEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Manifest {
    pub format: u32,
    pub stage: String,
    pub arch: String,
    pub key: String,
    /// The commit the outputs were built from.
    pub commit: String,
    pub git_ref: String,
    pub run_id: String,
    pub run_attempt: String,
    /// Unix time of the pack.
    pub created: u64,
    /// Wall time of the build step, when the job recorded its start.
    pub build_seconds: Option<u64>,
    /// Directories `fetch-guest` replaces as a whole.
    pub roots: Vec<String>,
    pub total_size: u64,
    pub files: Vec<FileEntry>,
}

fn is_elf(p: &Path) -> bool {
    let mut magic = [0u8; 4];
    fs::File::open(p)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_ok()
        && magic == *b"\x7fELF"
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for e in fs::read_dir(dir).context(|| format!("cannot read {}", dir.display()))? {
        let e = e?;
        let t = e.file_type()?;
        if t.is_dir() {
            walk(&e.path(), out)?;
        } else if t.is_file() {
            out.push(e.path());
        }
    }
    Ok(())
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

/// The output files of a stage in the checkout, as repository-relative
/// paths, and the directories it replaces as a whole.
pub fn collect_outputs(s: &Stage, arch: &str) -> Result<(Vec<String>, Vec<String>)> {
    let root = util::repo_root();
    let arch = stage_arch(s, arch);
    let (mut files, mut roots) = (Vec::new(), Vec::new());
    for o in s.outputs {
        match o {
            Out::Tree(p) => {
                let p = expand(p, arch);
                let dir = root.join(&p);
                if !dir.is_dir() {
                    return Err(Error::msg(format!("{p} was not built")));
                }
                let mut found = Vec::new();
                walk(&dir, &mut found)?;
                files.extend(found.iter().map(|f| rel(&root, f)));
                roots.push(p);
            }
            Out::Elf(p) => {
                let p = expand(p, arch);
                let dir = root.join(&p);
                for e in fs::read_dir(&dir).context(|| format!("{p} was not built"))? {
                    let path = e?.path();
                    if path.is_file() && is_elf(&path) {
                        files.push(rel(&root, &path));
                    }
                }
            }
            Out::File(p) => {
                let p = expand(p, arch);
                if root.join(&p).is_file() {
                    files.push(p);
                }
            }
        }
    }
    files.sort();
    files.dedup();
    if files.is_empty() {
        return Err(Error::msg(format!("stage {} has no outputs", s.name)));
    }
    Ok((files, roots))
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Writes the artifact directory of a stage: its outputs at their
/// repository-relative paths (hard links where possible) and the manifest;
/// and the marker directory, which holds the manifest alone.
pub fn pack(s: &Stage, arch: &str, key: &str, dir: &Path, marker: &Path) -> Result<Manifest> {
    let root = util::repo_root();
    let arch = stage_arch(s, arch);
    let (paths, roots) = collect_outputs(s, arch)?;
    util::remove_dir_all_if_exists(dir)?;
    util::remove_dir_all_if_exists(marker)?;
    let mut files = Vec::new();
    for p in &paths {
        let src = root.join(p);
        let dst = dir.join(p);
        fs::create_dir_all(dst.parent().expect("output paths have a parent"))?;
        if fs::hard_link(&src, &dst).is_err() {
            fs::copy(&src, &dst).context(|| format!("copying {p}"))?;
        }
        files.push(FileEntry {
            path: p.clone(),
            size: fs::metadata(&src)?.len(),
            sha256: util::sha256_file(&src)?,
        });
    }
    let commit = match env("GITHUB_SHA") {
        c if !c.is_empty() => c,
        _ => util::output(
            Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(["rev-parse", "HEAD"]),
        )?,
    };
    let build_seconds = env("FARM_BUILD_START")
        .parse::<u64>()
        .ok()
        .map(|t| now().saturating_sub(t));
    let m = Manifest {
        format: FORMAT,
        stage: s.name.into(),
        arch: arch.into(),
        key: key.into(),
        commit,
        git_ref: env("GITHUB_REF"),
        run_id: env("GITHUB_RUN_ID"),
        run_attempt: env("GITHUB_RUN_ATTEMPT"),
        created: now(),
        build_seconds,
        roots,
        total_size: files.iter().map(|f| f.size).sum(),
        files,
    };
    let text = serde_json::to_string_pretty(&m).map_err(|e| Error::msg(e.to_string()))? + "\n";
    let mp = dir.join(manifest_path(s.name, arch));
    fs::create_dir_all(mp.parent().expect("manifest path has a parent"))?;
    fs::write(&mp, &text)?;
    fs::create_dir_all(marker)?;
    fs::write(marker.join(format!("{}-{arch}.json", s.name)), &text)?;
    println!(
        "packed {} for {arch}: {} files, {:.1} MB, key {}",
        s.name,
        m.files.len(),
        m.total_size as f64 / 1e6,
        &key[..16]
    );
    Ok(m)
}

// ---------------------------------------------------------------------------
// CI: sources and build

/// Leaves only a stage's projects in third_party/aosp (the others move to
/// third_party/aosp-unused), fetches what is missing and applies the
/// patches from a clean checkout. CI only: it rearranges the checkout.
pub fn prepare(s: &Stage) -> Result<()> {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        return Err(Error::msg(
            "farm-prepare rearranges third_party/aosp and runs in CI only",
        ));
    }
    if s.projects.is_empty() {
        println!("stage {} uses no AOSP sources", s.name);
        return Ok(());
    }
    let root = util::repo_root();
    let aosp_dir = root.join("third_party").join("aosp");
    let unused = root.join("third_party").join("aosp-unused");
    let lock = Lock::load(&root.join("aosp").join("aosp.lock"))?;
    for p in &lock.projects {
        let dir = aosp_dir.join(&p.path);
        if s.projects.contains(&p.path.as_str()) || !dir.exists() {
            continue;
        }
        let dst = unused.join(&p.path);
        fs::create_dir_all(dst.parent().expect("project paths have a parent"))?;
        util::rename_with_retry(&dir, &dst)
            .context(|| format!("moving {} aside", dir.display()))?;
        println!("{}: not used by stage {}, moved aside", p.path, s.name);
    }
    let projects: Vec<String> = s.projects.iter().map(|p| p.to_string()).collect();
    let sel = aosp::Selection::only(projects);
    aosp::fetch(&sel)?;
    aosp::patch(&sel, &root.join("patches"), true, false)
}

fn python() -> Command {
    Command::new(std::env::var("PYTHON").unwrap_or_else(|_| "python".into()))
}

fn run_py(args: &[&str], envs: &[(&str, String)]) -> Result<()> {
    let root = util::repo_root();
    let mut c = python();
    c.args(args).current_dir(&root);
    for (k, v) in envs {
        c.env(k, v);
    }
    util::run(&mut c)
}

/// Builds a stage from sources, its dependencies' outputs already in place.
pub fn build(s: &Stage, arch: &str) -> Result<()> {
    let arch = stage_arch(s, arch);
    let root = util::repo_root();
    let guest = "aosp/tools/build_guest.py";
    match s.name {
        "sysroot" => run_py(
            &[
                guest, "--arch", arch, "sysroot", "builtins", "bionic", "libcxx",
            ],
            &[],
        ),
        "tests" => run_py(&[guest, "--arch", arch, "aosp", "tests"], &[]),
        "art" => run_py(&[guest, "--arch", arch, "art"], &[]),
        "binder" => {
            let aidl = root.join("out/host/x64/bin/aidl.exe");
            run_py(
                &[guest, "--arch", arch, "binder"],
                &[("ANDRUNA_AIDL", aidl.display().to_string())],
            )
        }
        "input" => {
            let aidl = root.join("out/host/x64/bin/aidl.exe");
            run_py(
                &[guest, "--arch", arch, "input"],
                &[("ANDRUNA_AIDL", aidl.display().to_string())],
            )
        }
        "gles" => run_py(
            &["crates/andruna-gles/tools/build_guest.py", "--arch", arch],
            &[],
        ),
        "hwui" => {
            run_py(
                &["crates/andruna-gles/tools/build_guest.py", "--arch", arch],
                &[],
            )?;
            let jobs = std::env::var("ANDRUNA_JOBS").unwrap_or_else(|_| "4".into());
            let aidl = root.join("out/host/x64/bin/aidl.exe").display().to_string();
            // KEEP_GOING: a failed build reports every source that fails,
            // not the first one only.
            let env = [
                ("ANDRUNA_JOBS", jobs),
                ("ANDRUNA_AIDL", aidl),
                ("KEEP_GOING", "1".into()),
            ];
            run_py(&[guest, "--arch", arch, "hwui"], &env)
        }
        "java" => run_py(&["spikes/s1/java/build_boot.py", "--skip-verify"], &[]),
        "libcore-tests" => run_py(&["tests/libcore/build.py"], &[]),
        "framework-java" => {
            run_py(&["aosp/framework/build.py"], &[])?;
            run_py(&["tests/framework/build.py"], &[])
        }
        // The input stage (stage binder and libinput) again for the
        // generated headers, which its artifact does not carry, then the
        // framework's natives with the input natives on libinput.
        "framework" => {
            let aidl = root.join("out/host/x64/bin/aidl.exe");
            run_py(
                &[guest, "--arch", arch, "input", "framework"],
                &[("ANDRUNA_AIDL", aidl.display().to_string())],
            )
        }
        "host" => run_py(&["aosp/tools/build_host.py", "--arch", arch, "aidl"], &[]),
        "angle" => crate::angle::build(&crate::angle::Options {
            arch: Arch::parse(arch)?,
            debug: false,
        }),
        "boot-image" => {
            let a = Arch::parse(arch)?;
            let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
            util::run(
                Command::new(cargo)
                    .args(["build", "--release", "-p", "andruna-app", "--target"])
                    .arg(a.rust_target())
                    .current_dir(&root),
            )?;
            let app = root
                .join("target")
                .join(a.rust_target())
                .join("release")
                .join("andruna-app.exe");
            util::run(
                Command::new(app)
                    .arg("--art-root")
                    .arg(root.join(format!("out/guest/{arch}/art-root")))
                    .arg("--compile-boot")
                    .current_dir(&root),
            )
        }
        other => Err(Error::msg(format!("no build recipe for stage {other}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_consistent() {
        for s in STAGES {
            for (d, a) in deps_of(s, "x64") {
                assert!(d.wave < s.wave, "{} must come after {}", s.name, d.name);
                assert_eq!(a, stage_arch(d, a));
            }
            for p in s.projects {
                assert!(!p.ends_with('/'));
            }
            assert!(!s.outputs.is_empty());
        }
    }

    #[test]
    fn input_replaces_the_binder_system_root_after_it() {
        // Both stages write system-root; input's is a superset and must be
        // installed last (fetch-guest installs in table order per wave).
        let pos = |n: &str| STAGES.iter().position(|s| s.name == n).unwrap();
        assert!(pos("input") > pos("binder"));
        assert_eq!(stage("input").unwrap().wave, stage("binder").unwrap().wave);
        assert_eq!(
            stage("input").unwrap().projects,
            stage("binder").unwrap().projects
        );
    }

    #[test]
    fn names() {
        let k = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        assert_eq!(artifact_name("art", "x64"), "guest-art-x64");
        assert_eq!(
            marker_name("art", "x64", k),
            "farm-key-art-x64-0123456789abcdef0123456789abcdef"
        );
        assert_eq!(
            expand("out/{arch}/javalib/{isa}", "x64"),
            "out/x64/javalib/x86_64"
        );
        assert_eq!(stage_arch(stage("java").unwrap(), "arm64"), "any");
    }

    #[test]
    fn glue_selection() {
        assert!(glue_wanted(Glue::Guest, "aosp/modules/libart.cmake"));
        assert!(!glue_wanted(Glue::Guest, "aosp/aosp.lock"));
        assert!(!glue_wanted(Glue::Guest, "aosp/README.md"));
        assert!(!glue_wanted(Glue::Guest, "aosp/angle/CMakeLists.txt"));
        assert!(!glue_wanted(Glue::Guest, "aosp/host/aidl.cmake"));
        assert!(glue_wanted(Glue::Host, "aosp/host/aidl.cmake"));
        assert!(glue_wanted(Glue::Angle, "aosp/angle/CMakeLists.txt"));
        assert!(!glue_wanted(Glue::Angle, "aosp/modules/libart.cmake"));
    }

    #[test]
    fn keys_of_head_are_stable_and_distinct() {
        let tree = Tree::at("HEAD").unwrap();
        let mut memo = BTreeMap::new();
        let a = key(&tree, stage("art").unwrap(), "x64", &mut memo).unwrap();
        let b = key(&tree, stage("art").unwrap(), "arm64", &mut BTreeMap::new()).unwrap();
        let again = key(&tree, stage("art").unwrap(), "x64", &mut BTreeMap::new()).unwrap();
        assert_eq!(a, again);
        assert_ne!(a, b);
        // The dependency keys are part of the material.
        let m = key_material(&tree, stage("art").unwrap(), "x64", &mut memo).unwrap();
        assert!(m.contains(&format!("dep sysroot-x64 {}", memo["sysroot-x64"])));
        assert!(m.contains("project art platform/art "));
        assert!(m.contains("file 100644 blob "));
        assert!(!m.contains("aosp/README.md"));
    }
}
