//! The runtime files in the install directory: `andruna-app.exe` and the
//! ART root `art\` next to sysd (installer/README.md).
//!
//! Two things are prepared once per install and checked again at every sysd
//! start ([ADR 0036](../../../docs/decisions/0036-appcontainer-file-access-and-sysd-channel.md),
//! [ADR 0043](../../../docs/decisions/0043-runtime-in-the-installer-and-boot-image-at-install.md)):
//!
//! - the inheritable read-and-execute ACE for the `andrunaRuntime`
//!   capability on the install directory, so that app containers can load
//!   the runtime;
//! - the boot image (`art\javalib\<isa>\boot.art` and its companions),
//!   written by `andruna-app --compile-boot` on the user's PC, and, when the
//!   ART root holds the framework, the framework's boot image extension
//!   (`art\framework\<isa>\boot-framework.art` and its companions, written
//!   by `andruna-app --framework --compile-boot`). The installer
//!   runs `andruna-sysd --prepare-runtime`, which does both and waits; a sysd
//!   that starts and finds no boot image (a failed or interrupted install
//!   step) builds it in the background.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use andruna_pkg::store::Store;

use crate::{Layout, appcontainer, info, warn};

/// Upper bound for writing the boot image.
pub const BOOT_IMAGE_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// `CREATE_NO_WINDOW`: andruna-app is a console program; sysd has no
/// console, and the user must not see one appear.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The runtime as installed next to sysd.
#[derive(Clone, Debug)]
pub struct Runtime {
    /// The install directory (where sysd, andruna-app and `art\` are).
    pub install_dir: PathBuf,
    pub app_exe: PathBuf,
    pub art_root: PathBuf,
}

impl Runtime {
    /// The runtime in `dir`, when `andruna-app.exe` and `art\` are there.
    pub fn in_dir(dir: &Path) -> Option<Self> {
        let r = Self {
            install_dir: dir.to_path_buf(),
            app_exe: dir.join("andruna-app.exe"),
            art_root: dir.join("art"),
        };
        (r.app_exe.is_file() && r.art_root.join("lib64").join("libart.so").is_file()).then_some(r)
    }

    /// The runtime next to this executable.
    pub fn beside_exe() -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        Self::in_dir(exe.parent()?)
    }

    /// The boot image directory, `art\javalib\<isa>`.
    pub fn boot_image_dir(&self) -> PathBuf {
        self.art_root
            .join("javalib")
            .join(andruna_pkg::compile::isa())
    }

    /// The primary boot image file.
    pub fn boot_image(&self) -> PathBuf {
        self.boot_image_dir().join("boot.art")
    }

    pub fn has_boot_image(&self) -> bool {
        self.boot_image().is_file()
    }

    /// Whether the ART root holds the framework and the system server's
    /// code ([`crate::framework_files`]).
    pub fn has_framework(&self) -> bool {
        crate::framework_files(&self.art_root).is_ok()
    }

    /// The boot image extension's directory, `art\framework\<isa>`.
    pub fn framework_boot_image_dir(&self) -> PathBuf {
        self.art_root
            .join("framework")
            .join(andruna_pkg::compile::isa())
    }

    /// The first file of the framework's boot image extension.
    pub fn framework_boot_image(&self) -> PathBuf {
        self.framework_boot_image_dir().join("boot-framework.art")
    }

    /// The boot image, and the framework's extension when the framework is
    /// installed.
    pub fn is_prepared(&self) -> bool {
        self.has_boot_image() && (!self.has_framework() || self.framework_boot_image().is_file())
    }

    /// Lets every Andruna container read and execute the install directory
    /// (idempotent).
    pub fn grant(&self) -> Result<(), String> {
        appcontainer::grant_runtime(&self.install_dir).map_err(|e| e.to_string())
    }

    /// Writes the boot image with `andruna-app --compile-boot`, using
    /// `scratch` as the guest root. A failed run leaves no partial image.
    pub fn compile_boot_image(&self, scratch: &Path) -> Result<Duration, String> {
        self.compile(scratch, false)
    }

    /// Writes the framework's boot image extension with `andruna-app
    /// --framework --compile-boot` (on top of the boot image). A failed run
    /// leaves no partial extension.
    pub fn compile_framework_boot_image(&self, scratch: &Path) -> Result<Duration, String> {
        self.compile(scratch, true)
    }

    fn compile(&self, scratch: &Path, framework: bool) -> Result<Duration, String> {
        let (image, dir) = if framework {
            (self.framework_boot_image(), self.framework_boot_image_dir())
        } else {
            (self.boot_image(), self.boot_image_dir())
        };
        std::fs::create_dir_all(scratch)
            .map_err(|e| format!("cannot create {}: {e}", scratch.display()))?;
        let err_log = scratch.join("compile-boot.err.log");
        let out = std::fs::File::create(scratch.join("compile-boot.log"))
            .map(Stdio::from)
            .unwrap_or_else(|_| Stdio::null());
        let err = std::fs::File::create(&err_log)
            .map(Stdio::from)
            .unwrap_or_else(|_| Stdio::null());
        let start = Instant::now();
        let mut child = {
            use std::os::windows::process::CommandExt as _;
            let mut c = Command::new(&self.app_exe);
            c.arg("--art-root")
                .arg(&self.art_root)
                .arg("--data")
                .arg(scratch);
            if framework {
                c.arg("--framework");
            }
            c.arg("--compile-boot")
                .stdin(Stdio::null())
                .stdout(out)
                .stderr(err)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("cannot start {}: {e}", self.app_exe.display()))?
        };
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if start.elapsed() > BOOT_IMAGE_TIMEOUT => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = std::fs::remove_dir_all(&dir);
                    return Err(format!(
                        "dex2oat did not finish in {} s",
                        BOOT_IMAGE_TIMEOUT.as_secs()
                    ));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                Err(e) => return Err(e.to_string()),
            }
        };
        let took = start.elapsed();
        if status.success() && image.is_file() {
            return Ok(took);
        }
        let _ = std::fs::remove_dir_all(&dir);
        let log = std::fs::read_to_string(&err_log).unwrap_or_default();
        Err(format!(
            "andruna-app {}--compile-boot exited with {status}: {}",
            if framework { "--framework " } else { "" },
            failure_lines(&log).join(" | ")
        ))
    }
}

/// The lines of a failed compilation's error output worth reporting: the
/// crash report from its first line (`guest fault` or `host fault`, which
/// name where the fault happened; a frame walk alone does not), at most
/// [`CRASH_LINES`] of it, then the last five lines.
fn failure_lines(log: &str) -> Vec<&str> {
    let lines: Vec<&str> = log.lines().collect();
    let tail_from = lines.len().saturating_sub(5);
    let mut out: Vec<&str> = Vec::new();
    if let Some(start) = lines
        .iter()
        .position(|l| {
            l.contains("[andruna-linker] guest fault") || l.contains("[andruna-linker] host fault")
        })
        .filter(|&s| s < tail_from)
    {
        out.extend(
            lines[start..tail_from.min(start + CRASH_LINES)]
                .iter()
                .copied(),
        );
        if start + CRASH_LINES < tail_from {
            out.push("...");
        }
    }
    out.extend(lines[tail_from..].iter().copied());
    out
}

/// Most lines of a crash report kept by [`failure_lines`].
const CRASH_LINES: usize = 24;

/// Scratch guest root for the boot image compilation.
fn scratch(layout: &Layout) -> PathBuf {
    layout.root.join("tmp").join("boot-image")
}

/// Grants the runtime capability and writes the boot image when it is
/// missing; returns an error text when either fails. Used by
/// `--prepare-runtime` (the installer) and, in a background thread, at sysd
/// start.
pub fn prepare(rt: &Runtime, layout: &Layout) -> Result<(), String> {
    let t = Instant::now();
    rt.grant()
        .map_err(|e| format!("granting {}: {e}", appcontainer::RUNTIME_CAPABILITY))?;
    info!(
        "runtime_granted",
        dir = rt.install_dir.display(),
        ms = t.elapsed().as_millis()
    );
    let dir = scratch(layout);
    if !rt.has_boot_image() {
        info!("boot_image_started", art_root = rt.art_root.display());
        let r = rt.compile_boot_image(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        match r {
            Ok(took) => info!("boot_image_written", ms = took.as_millis()),
            Err(e) => {
                warn!("boot_image_failed", error = e);
                return Err(e);
            }
        }
    }
    // The framework's extension, on top of the boot image (ADR 0043):
    // without it a framework process opens the framework's jars without an
    // image, which is slower.
    if rt.has_framework() && !rt.framework_boot_image().is_file() {
        info!(
            "framework_boot_image_started",
            art_root = rt.art_root.display()
        );
        let r = rt.compile_framework_boot_image(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        match r {
            Ok(took) => info!("framework_boot_image_written", ms = took.as_millis()),
            Err(e) => {
                warn!("framework_boot_image_failed", error = e);
                return Err(e);
            }
        }
    }
    Ok(())
}

/// At sysd start: the same as [`prepare`], in the background, when the
/// runtime is installed next to sysd. Installs report the compile step as
/// unavailable until the boot image exists.
pub fn prepare_in_background(layout: &Layout, store: &Arc<Store>) {
    let Some(rt) = Runtime::beside_exe() else {
        return;
    };
    if rt.is_prepared() {
        // Granting again keeps the capability on files a repair or an
        // update added; it is quick.
        if let Err(e) = rt.grant() {
            warn!("runtime_grant_failed", error = e);
        }
        // Before any app starts: compiled code that does not fit the
        // runtime is removed now, and written again in the background.
        let stale = remove_stale_code(store);
        recompile_in_background(store, stale);
        return;
    }
    let layout = layout.clone();
    let store = store.clone();
    // Without a boot image no app runs compiled code yet; its code is
    // checked once the runtime is prepared.
    let _ = std::thread::Builder::new()
        .name("prepare-runtime".into())
        .spawn(move || {
            if prepare(&rt, &layout).is_ok() {
                let stale = remove_stale_code(&store);
                recompile(&store, &stale);
            }
        });
}

/// Removes the compiled code of every installed app whose code does not
/// fit the runtime ([`andruna_pkg::compile::stale_reason`]): code compiled
/// by an earlier build against another boot class path or boot image. The
/// app runs with the JIT until [`recompile`] writes new code. Returns the
/// packages whose code was removed.
pub fn remove_stale_code(store: &Store) -> Vec<String> {
    let mut removed = Vec::new();
    for (package, reason) in store.stale_code() {
        match store.remove_code(&package) {
            Ok(()) => {
                info!("app_code_stale", package = package, reason = reason);
                removed.push(package);
            }
            Err(e) => warn!(
                "app_code_remove_failed",
                package = package,
                reason = reason,
                error = e
            ),
        }
    }
    removed
}

/// Compiles the code of `packages` again (dex2oat), one after another.
pub fn recompile(store: &Store, packages: &[String]) {
    for package in packages {
        let t = Instant::now();
        let out = store.recompile(package);
        if out == andruna_pkg::compile::Outcome::Compiled {
            info!(
                "app_recompiled",
                package = package,
                ms = t.elapsed().as_millis()
            );
        } else {
            warn!(
                "app_recompile_failed",
                package = package,
                outcome = out.as_str(),
                error = out.message()
            );
        }
    }
}

/// [`recompile`] on a thread of its own (nothing when `packages` is empty).
pub fn recompile_in_background(store: &Arc<Store>, packages: Vec<String>) {
    if packages.is_empty() {
        return;
    }
    let store = store.clone();
    let _ = std::thread::Builder::new()
        .name("recompile-apps".into())
        .spawn(move || recompile(&store, &packages));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_lines_keep_the_crash_report_head() {
        let mut log = vec!["dex2oat: starting".to_string()];
        log.push("[andruna-linker] guest fault 0xc0000005 at 0x10 libart.so+0x10".into());
        log.push("[andruna-linker]   read from address 0x0".into());
        for i in 0..40 {
            log.push(format!("[andruna-linker]   #{i} frame"));
        }
        log.push("[andruna-lx] process terminated by signal 11".into());
        let l = failure_lines(&log.join("\n")).join("\n");
        assert!(l.starts_with("[andruna-linker] guest fault"), "{l}");
        assert!(l.contains("read from address 0x0"));
        assert!(l.contains("\n...\n"));
        assert!(l.ends_with("process terminated by signal 11"));
        // Without a crash report: the last five lines.
        assert_eq!(failure_lines("a\nb\nc\nd\ne\nf"), ["b", "c", "d", "e", "f"]);
    }

    #[test]
    fn runtime_needs_app_and_art_root() {
        let d = std::env::temp_dir().join(format!("andruna-sysd-rt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("art").join("lib64")).unwrap();
        assert!(Runtime::in_dir(&d).is_none());
        std::fs::write(d.join("andruna-app.exe"), b"").unwrap();
        assert!(Runtime::in_dir(&d).is_none());
        std::fs::write(d.join("art").join("lib64").join("libart.so"), b"").unwrap();
        let rt = Runtime::in_dir(&d).unwrap();
        assert!(!rt.has_boot_image());
        assert!(!rt.has_framework() && !rt.is_prepared());
        assert!(
            rt.framework_boot_image().ends_with(
                Path::new("framework")
                    .join(andruna_pkg::compile::isa())
                    .join("boot-framework.art")
            )
        );
        assert!(
            rt.boot_image().ends_with(
                Path::new("javalib")
                    .join(andruna_pkg::compile::isa())
                    .join("boot.art")
            )
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn failed_compile_leaves_no_image() {
        let d = std::env::temp_dir().join(format!("andruna-sysd-rt-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("art").join("lib64")).unwrap();
        std::fs::write(d.join("art").join("lib64").join("libart.so"), b"").unwrap();
        // A program that exits with an error and writes nothing.
        let cmd =
            std::env::var("ComSpec").unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".into());
        std::fs::copy(cmd, d.join("andruna-app.exe")).unwrap();
        let rt = Runtime::in_dir(&d).unwrap();
        std::fs::create_dir_all(rt.boot_image_dir()).unwrap();
        std::fs::write(rt.boot_image_dir().join("boot.oat"), b"partial").unwrap();
        let e = rt.compile_boot_image(&d.join("scratch")).unwrap_err();
        assert!(e.contains("--compile-boot"), "{e}");
        assert!(!rt.boot_image_dir().exists());
        std::fs::create_dir_all(rt.framework_boot_image_dir()).unwrap();
        std::fs::write(
            rt.framework_boot_image_dir().join("boot-framework.oat"),
            b"partial",
        )
        .unwrap();
        let e = rt
            .compile_framework_boot_image(&d.join("scratch"))
            .unwrap_err();
        assert!(e.contains("--framework --compile-boot"), "{e}");
        assert!(!rt.framework_boot_image_dir().exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn prepared_needs_the_extension_only_with_the_framework() {
        let d = std::env::temp_dir().join(format!("andruna-sysd-rt-fw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let art = d.join("art");
        std::fs::create_dir_all(art.join("lib64")).unwrap();
        std::fs::write(art.join("lib64").join("libart.so"), b"").unwrap();
        std::fs::write(d.join("andruna-app.exe"), b"").unwrap();
        let rt = Runtime::in_dir(&d).unwrap();
        std::fs::create_dir_all(rt.boot_image_dir()).unwrap();
        std::fs::write(rt.boot_image(), b"").unwrap();
        assert!(rt.is_prepared());
        for f in [
            r"bin\andruna_app_process",
            r"lib64\libandroid_runtime.so",
            r"framework\framework.jar",
            r"framework\framework-location.jar",
            r"framework\framework-telecom.jar",
            r"framework\framework-res.apk",
            r"framework\andruna-services.jar",
        ] {
            let p = art.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"").unwrap();
        }
        assert!(rt.has_framework());
        assert!(!rt.is_prepared());
        std::fs::create_dir_all(rt.framework_boot_image_dir()).unwrap();
        std::fs::write(rt.framework_boot_image(), b"").unwrap();
        assert!(rt.is_prepared());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
