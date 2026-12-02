//! On the GNU targets andruna-webview opens WebView2Loader.dll beside the
//! running executable (src/loader.rs). The installer and the app sweep put
//! it there; for the binaries and tests cargo builds, this copies the
//! loader of the webview2-com-sys package cargo fetched into the profile's
//! directory and its `deps` directory, where they run. A loader that
//! cannot be found is a warning: only WebViews need it.

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // Linked statically there.
        return;
    }
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86_64") => "x64",
        Ok("aarch64") => "arm64",
        _ => return,
    };
    let Some(dll) = loader(arch) else {
        println!(
            "cargo:warning=WebView2Loader.dll not found in the webview2-com-sys package; WebViews of this build will not start"
        );
        return;
    };
    println!("cargo:rerun-if-changed={}", dll.display());
    // OUT_DIR is <target>/<profile>/build/<crate>-<hash>/out.
    let Some(profile) = std::env::var_os("OUT_DIR")
        .map(PathBuf::from)
        .and_then(|o| o.ancestors().nth(3).map(Path::to_path_buf))
    else {
        return;
    };
    for dir in [profile.clone(), profile.join("deps")] {
        let _ = std::fs::create_dir_all(&dir);
        let dst = dir.join("WebView2Loader.dll");
        let same = std::fs::metadata(&dst)
            .ok()
            .zip(std::fs::metadata(&dll).ok())
            .is_some_and(|(a, b)| a.len() == b.len());
        if !same && let Err(e) = std::fs::copy(&dll, &dst) {
            println!(
                "cargo:warning=copying {} to {}: {e}",
                dll.display(),
                dst.display()
            );
        }
    }
}

/// The loader in the registry source of the webview2-com-sys version
/// Cargo.lock names.
fn loader(arch: &str) -> Option<PathBuf> {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR")?);
    let lock = manifest
        .ancestors()
        .map(|d| d.join("Cargo.lock"))
        .find(|l| l.is_file())?;
    println!("cargo:rerun-if-changed={}", lock.display());
    let text = std::fs::read_to_string(&lock).ok()?;
    let mut lines = text.lines();
    let version = loop {
        let l = lines.next()?;
        if l.trim() == "name = \"webview2-com-sys\"" {
            let v = lines.next()?.trim();
            break v
                .strip_prefix("version = \"")?
                .strip_suffix('"')?
                .to_string();
        }
    };
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".cargo")))?;
    let package = format!("webview2-com-sys-{version}");
    std::fs::read_dir(home.join("registry").join("src"))
        .ok()?
        .flatten()
        .map(|index| {
            index
                .path()
                .join(&package)
                .join(arch)
                .join("WebView2Loader.dll")
        })
        .find(|p| p.is_file())
}
