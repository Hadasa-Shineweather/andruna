//! Builds the JIT library (dynarmic and `cpp/xlate_jit.cpp`) for x64
//! Windows targets and links it (ADR 0118).
//!
//! dynarmic is fetched at the pinned commit, patched with
//! `dynarmic/*.patch`, and built with CMake, Ninja and llvm-mingw's clang.
//! The result is kept in a cache shared by every worktree of the
//! repository (`out/xlate/<key>` of the main checkout, or
//! `ANDRUNA_XLATE_CACHE`), keyed by the commit, the patches, the C++
//! sources and the compiler, so it is built once per change, not once per
//! target directory. Other targets build nothing: the crate is empty there.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

/// The dynarmic repository and commit (0BSD; see THIRD_PARTY_NOTICES).
const DYNARMIC_URL: &str = "https://github.com/lioncash/dynarmic.git";
const DYNARMIC_COMMIT: &str = "a41c380246d3d9f9874f0f792d234dc0cc17c180";
/// The commit's tree object: checked after the fetch, so the sources are
/// exactly the pinned ones.
const DYNARMIC_TREE: &str = "ae26cd080b5d5345edbb0dcbb81d00e155882f67";
/// How long the fetch may take before the build gives up.
const FETCH_TIMEOUT: Duration = Duration::from_secs(300);

/// The static libraries of the cached dynarmic build, in link order (after
/// the C interface, which build.rs compiles itself).
const LIBS: &[(&str, &str)] = &[
    ("dynarmic/src/dynarmic", "dynarmic"),
    ("dynarmic/externals/mcl/src", "mcl"),
    ("dynarmic/externals/fmt", "fmt"),
    ("dynarmic/externals/zydis", "Zydis"),
    ("dynarmic/externals/zydis/zycore", "Zycore"),
];

fn main() {
    let manifest = PathBuf::from(env("CARGO_MANIFEST_DIR"));
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=cpp");
    println!("cargo:rerun-if-changed=dynarmic");
    for v in [
        "ANDRUNA_XLATE_CACHE",
        "ANDRUNA_LLVM_MINGW",
        "ANDRUNA_XLATE_JOBS",
        "ANDRUNA_XLATE_SKIP",
        "ANDRUNA_XLATE_SRC",
    ] {
        println!("cargo:rerun-if-env-changed={v}");
    }
    println!("cargo::rustc-check-cfg=cfg(xlate_jit)");
    let arch = env("CARGO_CFG_TARGET_ARCH");
    let os = env("CARGO_CFG_TARGET_OS");
    // Only the gnullvm targets (the shipped builds): the JIT library is
    // built with llvm-mingw and its C++ runtime.
    if arch != "x86_64" || os != "windows" || env("CARGO_CFG_TARGET_ENV") != "gnu" {
        return;
    }
    if std::env::var_os("ANDRUNA_XLATE_SKIP").is_some() {
        println!("cargo:warning=andruna-xlate: ANDRUNA_XLATE_SKIP set, arm64 translation disabled");
        return;
    }

    let mingw = PathBuf::from(
        std::env::var("ANDRUNA_LLVM_MINGW").unwrap_or_else(|_| r"C:\tools\llvm-mingw".into()),
    );
    let bin = mingw.join("bin");
    let cxx = bin.join("x86_64-w64-mingw32-clang++.exe");
    let cc = bin.join("x86_64-w64-mingw32-clang.exe");
    let cmake = find_tool(
        "cmake",
        "ANDRUNA_CMAKE",
        &[PathBuf::from(r"C:\Program Files\CMake\bin\cmake.exe")],
    );
    let winget = std::env::var_os("LOCALAPPDATA")
        .map(|l| PathBuf::from(l).join("Microsoft").join("WinGet"))
        .unwrap_or_default();
    let ninja = find_tool(
        "ninja",
        "ANDRUNA_NINJA",
        &[
            winget.join("Links").join("ninja.exe"),
            winget
                .join("Packages")
                .join("Ninja-build.Ninja_Microsoft.Winget.Source_8wekyb3d8bbwe")
                .join("ninja.exe"),
        ],
    );
    let compiler_version = Command::new(&cxx)
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_else(|e| panic!("andruna-xlate: cannot run {}: {e}", cxx.display()));

    // The cache key.
    let mut key = Fnv::new();
    key.add(DYNARMIC_URL.as_bytes());
    key.add(DYNARMIC_COMMIT.as_bytes());
    key.add(compiler_version.as_bytes());
    let patches = sorted_files(&manifest.join("dynarmic"), "patch");
    for p in &patches {
        key.add(&fs::read(p).expect("read patch"));
    }
    // The C interface (cpp/xlate_jit.cpp) is not in the key: it is compiled
    // per build below, so changing it does not rebuild dynarmic.
    key.add(&fs::read(manifest.join("cpp").join("CMakeLists.txt")).expect("read CMakeLists.txt"));
    let key = format!("{:016x}", key.0);

    let root = cache_root(&manifest);
    let dir = root.join(&key);
    let done = dir.join("done");
    if !done.exists() {
        fs::create_dir_all(&root).expect("create xlate cache");
        let _lock = Lock::take(&root.join(format!("{key}.lock")), &done);
        if !done.exists() {
            build(
                &dir,
                &patches,
                &manifest.join("cpp"),
                &cmake,
                &ninja,
                &cc,
                &cxx,
            );
            fs::write(&done, b"ok").expect("write done marker");
        }
    }

    // The C interface, against the cached build's dynarmic headers.
    let out = PathBuf::from(env("OUT_DIR"));
    let obj = out.join("xlate_jit.o");
    let st = Command::new(&cxx)
        .args(["-std=c++20", "-O2", "-c"])
        .arg(format!(
            "-I{}",
            slash(&dir.join("dynarmic-src").join("src"))
        ))
        .arg(manifest.join("cpp").join("xlate_jit.cpp"))
        .arg("-o")
        .arg(&obj)
        .status()
        .unwrap_or_else(|e| fail(&format!("cannot run {}: {e}", cxx.display())));
    if !st.success() {
        fail("compiling cpp/xlate_jit.cpp failed");
    }
    let lib = out.join("libandruna_xlate_jit.a");
    let _ = fs::remove_file(&lib);
    let st = Command::new(bin.join("llvm-ar.exe"))
        .arg("rcs")
        .arg(&lib)
        .arg(&obj)
        .status()
        .unwrap_or_else(|e| fail(&format!("cannot run llvm-ar: {e}")));
    if !st.success() {
        fail("archiving the C interface failed");
    }
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=andruna_xlate_jit");

    let build_dir = dir.join("build");
    for (sub, name) in LIBS {
        println!(
            "cargo:rustc-link-search=native={}",
            build_dir.join(sub).display()
        );
        println!("cargo:rustc-link-lib=static={name}");
    }
    // The C++ runtime of llvm-mingw (libc++ with libc++abi), statically.
    println!(
        "cargo:rustc-link-search=native={}",
        mingw.join("x86_64-w64-mingw32").join("lib").display()
    );
    println!("cargo:rustc-link-lib=static=c++");
    println!("cargo:rustc-cfg=xlate_jit");
}

fn build(
    dir: &Path,
    patches: &[PathBuf],
    cpp: &Path,
    cmake: &Path,
    ninja: &Path,
    cc: &Path,
    cxx: &Path,
) {
    let bin = cc.parent().expect("compiler directory");
    let src = dir.join("dynarmic-src");
    if src.exists() {
        let _ = fs::remove_dir_all(&src);
    }
    fs::create_dir_all(&src).expect("create source dir");
    let git = |args: &[&str], timeout: Duration| -> String {
        let mut child = Command::new("git")
            .args(["-c", "core.autocrlf=false"])
            .args(args)
            .current_dir(&src)
            .stdout(Stdio::piped())
            .stdin(Stdio::null())
            .spawn()
            .unwrap_or_else(|e| fail(&format!("cannot run git: {e}")));
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(st)) => {
                    let mut out = String::new();
                    if let Some(mut o) = child.stdout.take() {
                        let _ = std::io::Read::read_to_string(&mut o, &mut out);
                    }
                    if !st.success() {
                        fail(&format!("git {} failed ({st})", args.join(" ")));
                    }
                    return out.trim().to_string();
                }
                Ok(None) if start.elapsed() > timeout => {
                    let _ = child.kill();
                    fail(&format!(
                        "git {} did not finish in {} s",
                        args.join(" "),
                        timeout.as_secs()
                    ));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(200)),
                Err(e) => fail(&format!("git: {e}")),
            }
        }
    };
    let short = Duration::from_secs(60);
    git(&["init", "-q"], short);
    match std::env::var("ANDRUNA_XLATE_SRC") {
        // A local clone (offline builds): the pinned commit is taken from it.
        Ok(local) => {
            git(&["fetch", "-q", &local, DYNARMIC_COMMIT], short);
        }
        Err(_) => {
            git(
                &[
                    "-c",
                    "http.lowSpeedLimit=1000",
                    "-c",
                    "http.lowSpeedTime=60",
                    "fetch",
                    "-q",
                    "--depth",
                    "1",
                    DYNARMIC_URL,
                    DYNARMIC_COMMIT,
                ],
                FETCH_TIMEOUT,
            );
        }
    }
    git(&["checkout", "-q", "FETCH_HEAD"], short);
    let commit = git(&["rev-parse", "HEAD"], short);
    let tree = git(&["rev-parse", "HEAD^{tree}"], short);
    if commit != DYNARMIC_COMMIT || tree != DYNARMIC_TREE {
        fail(&format!(
            "dynarmic is commit {commit} tree {tree}, expected commit {DYNARMIC_COMMIT} tree {DYNARMIC_TREE}"
        ));
    }
    for p in patches {
        git(
            &["apply", "--whitespace=nowarn", &p.display().to_string()],
            short,
        );
    }

    let build = dir.join("build");
    // Two jobs on shared development machines; every CPU on CI runners.
    let jobs = std::env::var("ANDRUNA_XLATE_JOBS").unwrap_or_else(|_| {
        if std::env::var_os("CI").is_some() {
            std::thread::available_parallelism()
                .map_or(2, |n| n.get())
                .to_string()
        } else {
            "2".into()
        }
    });
    let path = format!(
        "{};{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let st = Command::new(cmake)
        .env("PATH", &path)
        .arg("-S")
        .arg(cpp)
        .arg("-B")
        .arg(&build)
        .args(["-G", "Ninja", "-DCMAKE_BUILD_TYPE=Release"])
        .arg("-DCMAKE_POLICY_VERSION_MINIMUM=3.5")
        .arg(format!("-DCMAKE_MAKE_PROGRAM={}", slash(ninja)))
        .arg(format!("-DCMAKE_C_COMPILER={}", slash(cc)))
        .arg(format!("-DCMAKE_CXX_COMPILER={}", slash(cxx)))
        // fmt 10's compile-time format checks do not compile with current
        // clang; the checks are diagnostics only.
        .arg("-DCMAKE_CXX_FLAGS=-DFMT_CONSTEVAL=")
        .arg(format!("-DDYNARMIC_SOURCE_DIR={}", slash(&src)))
        .status()
        .unwrap_or_else(|e| fail(&format!("cannot run CMake ({}): {e}", cmake.display())));
    if !st.success() {
        fail("CMake configure failed");
    }
    let st = Command::new(cmake)
        .env("PATH", &path)
        .arg("--build")
        .arg(&build)
        .args(["--target", "dynarmic", "-j", &jobs])
        .status()
        .unwrap_or_else(|e| fail(&format!("cannot run CMake: {e}")));
    if !st.success() {
        fail("the JIT library build failed");
    }
}

/// Stops the build with what to do about it.
fn fail(what: &str) -> ! {
    panic!(
        "andruna-xlate: {what}.\n\
         The arm64 translator's JIT (dynarmic {DYNARMIC_COMMIT} from {DYNARMIC_URL}) is \
         fetched and built on the first build; it needs network access, git, CMake and \
         Ninja (ADR 0119). Offline: set ANDRUNA_XLATE_SRC to a local clone that has \
         that commit, or ANDRUNA_XLATE_SKIP=1 to build without arm64 translation."
    )
}

fn slash(p: &Path) -> String {
    p.display().to_string().replace('\\', "/")
}

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_default()
}

/// `var`, else `name` on PATH, else the first existing fallback.
fn find_tool(name: &str, var: &str, fallbacks: &[PathBuf]) -> PathBuf {
    println!("cargo:rerun-if-env-changed={var}");
    if let Some(p) = std::env::var_os(var) {
        return PathBuf::from(p);
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&paths) {
            let p = d.join(format!("{name}.exe"));
            if p.is_file() {
                return p;
            }
        }
    }
    fallbacks
        .iter()
        .find(|p| p.is_file())
        .cloned()
        .unwrap_or_else(|| PathBuf::from(name))
}

/// `ANDRUNA_XLATE_CACHE`, else `out/xlate` of the main checkout (shared by
/// its worktrees), else `out/xlate` of this workspace.
fn cache_root(manifest: &Path) -> PathBuf {
    if let Ok(p) = std::env::var("ANDRUNA_XLATE_CACHE") {
        return PathBuf::from(p);
    }
    let common = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .current_dir(manifest)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()));
    if let Some(c) = common
        && let Some(main) = c.parent()
    {
        return main.join("out").join("xlate");
    }
    manifest.join("..").join("..").join("out").join("xlate")
}

fn sorted_files(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .map(|r| r.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    v.retain(|p| p.is_file() && (ext.is_empty() || p.extension().is_some_and(|e| e == ext)));
    v.sort();
    v
}

struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    fn add(&mut self, b: &[u8]) {
        for &x in b.iter().chain(&[0xffu8]) {
            self.0 ^= u64::from(x);
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }
}

/// A lock file: one build per key at a time across worktrees.
struct Lock(PathBuf);

impl Lock {
    fn take(path: &Path, done: &Path) -> Lock {
        let start = Instant::now();
        loop {
            if fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .is_ok()
            {
                return Lock(path.to_path_buf());
            }
            if done.exists() {
                return Lock(PathBuf::new());
            }
            // A lock older than two hours is left over from a killed build.
            let stale = fs::metadata(path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| SystemTime::now().duration_since(t).ok())
                .is_some_and(|age| age > Duration::from_secs(7200));
            if stale {
                let _ = fs::remove_file(path);
                continue;
            }
            assert!(
                start.elapsed() < Duration::from_secs(3 * 3600),
                "andruna-xlate: waited too long for {}",
                path.display()
            );
            std::thread::sleep(Duration::from_secs(5));
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.0);
        }
    }
}
