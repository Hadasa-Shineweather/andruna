//! An arm64-only JNI library in an x64 app process on the real ART
//! (andruna-xlate, ADR 0118): `tests/java/XltMain.java` loads
//! `tests/java/xltjni.c`, built for arm64 only. Covers JNI_OnLoad,
//! RegisterNatives, a native found by name, a native calling Java back,
//! strings, many mixed arguments and natives on several Java threads.
//!
//! Inputs: the x64 ART root, the boot class path classes
//! (`ANDRUNA_S1_OUT`, default `out/s1`: `java/classes/boot`), d8
//! (`ANDRUNA_D8`, default `out/s1/tools/.../d8.jar`), a JDK, the arm64
//! sysroot (`cargo xtask fetch-guest --arch arm64 --stage sysroot`).
//! Skipped when missing unless `ANDRUNA_REQUIRE_GUEST=1`.

#![cfg(target_arch = "x86_64")]

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn var_or(name: &str, default: PathBuf) -> PathBuf {
    std::env::var_os(name).map(PathBuf::from).unwrap_or(default)
}

fn skip(what: &Path) -> Option<()> {
    assert!(
        std::env::var_os("ANDRUNA_REQUIRE_GUEST").is_none(),
        "{} is missing",
        what.display()
    );
    eprintln!("skipped: {} is missing", what.display());
    None
}

fn run(cmd: &mut Command) {
    let o = cmd.output().expect("spawn");
    assert!(
        o.status.success(),
        "{cmd:?}\n{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
}

/// Builds the dex file and the arm64 library into one directory.
fn build() -> Option<(PathBuf, PathBuf)> {
    if !andruna_xlate::available() {
        eprintln!("skipped: arm64 translation is not in this build");
        return None;
    }
    let root = var_or("ANDRUNA_ART_ROOT", repo().join("out/guest/x64/art-root"));
    let s1 = var_or("ANDRUNA_S1_OUT", repo().join("out/s1"));
    let boot = s1.join("java/classes/boot");
    let core = s1.join("java/classes/core-oj-classes.jar");
    let d8 = var_or(
        "ANDRUNA_D8",
        s1.join("tools/extracted/android-37.0/lib/d8.jar"),
    );
    let sysroot = repo().join("out/guest/arm64/sysroot");
    let builtins = repo().join("out/guest/arm64/builtins/libclang_rt.builtins.a");
    for p in [
        root.join("lib64/libart.so"),
        boot.clone(),
        core.clone(),
        d8.clone(),
        sysroot.join("usr/lib/libc.so"),
        builtins.clone(),
    ] {
        if !p.exists() {
            skip(&p)?;
        }
    }
    let src = repo().join("crates/andruna-app/tests/java");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("xlate-art");
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(out.join("classes")).unwrap();
    run(Command::new("javac")
        .args([
            "-encoding",
            "UTF-8",
            "-source",
            "21",
            "-target",
            "21",
            "--system=none",
        ])
        .arg("--module-path")
        .arg(&boot)
        .args(["-XDstringConcat=inline", "-nowarn", "-d"])
        .arg(out.join("classes"))
        .arg(src.join("XltMain.java")));
    let classes: Vec<PathBuf> = std::fs::read_dir(out.join("classes"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    run(Command::new("java")
        .arg("-cp")
        .arg(&d8)
        .args([
            "com.android.tools.r8.D8",
            "--release",
            "--min-api",
            "36",
            "--output",
        ])
        .arg(&out)
        .arg("--lib")
        .arg(&core)
        .args(&classes));
    let llvm = var_or("ANDRUNA_LLVM_MINGW", PathBuf::from(r"C:\tools\llvm-mingw"));
    let lib = sysroot.join("usr/lib");
    run(Command::new(llvm.join("bin/clang.exe"))
        .args([
            "--target=aarch64-linux-android29",
            "-fuse-ld=lld",
            "-O2",
            "-g",
            "-fPIC",
            "-shared",
            "-nostdlib",
            "-mno-outline-atomics",
            "-Wl,-soname,libxltjni.so",
            "-Wl,-z,max-page-size=16384",
            "-Wl,--build-id=sha1",
        ])
        .arg(format!("--sysroot={}", sysroot.display()))
        .arg("-I")
        .arg(repo().join("crates/andruna-linker/tests/xlate"))
        .arg(lib.join("crtbegin_so.o"))
        .arg(src.join("xltjni.c"))
        .arg(format!("-L{}", lib.display()))
        .args(["-lc", "-ldl"])
        .arg(&builtins)
        .arg(lib.join("crtend_so.o"))
        .arg("-o")
        .arg(out.join("libxltjni.so")));
    Some((root, out))
}

fn expected_work(n: u64) -> u64 {
    let mut h: u64 = 1469598103934665603;
    for i in 0..n * 100 {
        h = (h ^ i).wrapping_mul(1099511628211);
    }
    h % 1000003
}

#[test]
fn arm64_jni_library_on_art() {
    let Some((root, out)) = build() else { return };
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("xlate-art-data");
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    // The dex file's directory is /data/app/cp0, the library next to it.
    let o = Command::new(env!("CARGO_BIN_EXE_andruna-app"))
        .arg("--art-root")
        .arg(&root)
        .arg("--data")
        .arg(&data)
        .args(["--mode", "jit", "--no-boot-image", "--classpath"])
        .arg(out.join("classes.dex"))
        .args(["XltMain", "/data/app/cp0/libxltjni.so"])
        .env("ANDRUNA_XLATE_CACHE_DIR", out.join("cache"))
        .output()
        .expect("spawn andruna-app");
    let stdout = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&o.stderr);
    eprintln!("--- stdout\n{stdout}--- stderr\n{stderr}");
    assert_eq!(o.status.code(), Some(0));
    let threads: u64 = (1000..1003).map(expected_work).sum();
    for line in [
        "xlt add 28".to_string(),
        "xlt greet hello andruna (7) 1.50".to_string(),
        "xlt twice 42".to_string(),
        "xlt valist 1015".to_string(),
        "xlt many 1536.5".to_string(),
        "xlt mixed 671.5".to_string(),
        format!("xlt threads {threads}"),
        "xlt done".to_string(),
    ] {
        assert!(stdout.lines().any(|l| l == line), "missing {line:?}");
    }
    // The translation cache recorded the library's entry points.
    let cache = std::fs::read_dir(out.join("cache"))
        .map(|d| d.flatten().count())
        .unwrap_or(0);
    assert!(cache > 0, "no translation cache entries");
}
