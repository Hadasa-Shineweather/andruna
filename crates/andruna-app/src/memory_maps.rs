//! Measurement aid (docs/plan/memory-baseline.md): with
//! `ANDRUNA_MEMORY_MAPS` set (sysd passes it through `ANDRUNA_APP_ENV`),
//! a thread writes lx's `/proc/self/maps` to `andruna-maps-<pid>.txt` in
//! the process's starting directory (its data directory) each time a file
//! `andruna-maps-<pid>.req` appears there, and removes the request.
//! `cargo xtask mem-regions --guest-maps` reads it to attribute the
//! process's Windows pages to guest mappings. Off by default; nothing runs
//! without the variable.
//!
//! Lines without a name that lie in an ELF object the linker loaded get
//! the object's path, prefixed with `[elf]`: segments the linker copied
//! into anonymous memory (objects not opened through lx, and `.bss`), whose
//! file lx does not know.

use std::path::PathBuf;
use std::time::Duration;

/// Starts the thread when `ANDRUNA_MEMORY_MAPS` is set.
pub fn start() {
    if std::env::var_os("ANDRUNA_MEMORY_MAPS").is_none() {
        return;
    }
    let Ok(dir) = std::env::current_dir() else {
        return;
    };
    let pid = std::process::id();
    let req: PathBuf = dir.join(format!("andruna-maps-{pid}.req"));
    let out: PathBuf = dir.join(format!("andruna-maps-{pid}.txt"));
    let _ = std::thread::Builder::new()
        .name("memory-maps".into())
        .spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(300));
                if req.exists() {
                    let _ = std::fs::write(&out, maps_with_objects());
                    let _ = std::fs::remove_file(&req);
                }
            }
        });
}

/// lx's maps, with unnamed lines inside a loaded ELF object named after it.
fn maps_with_objects() -> Vec<u8> {
    let objects: Vec<(u64, u64, String)> = andruna_linker::dl::with(|l| {
        l.objects()
            .map(|o| (o.image.base, o.image.base + o.image.size, o.path.clone()))
            .collect()
    })
    .unwrap_or_default();
    let text = String::from_utf8_lossy(&andruna_lx::mem::maps()).into_owned();
    let mut out = String::with_capacity(text.len() * 2);
    for line in text.lines() {
        out.push_str(line);
        let named = line.split_whitespace().count() > 5;
        let start = line
            .split('-')
            .next()
            .and_then(|a| u64::from_str_radix(a, 16).ok());
        if !named
            && let Some(a) = start
            && let Some((_, _, path)) = objects.iter().find(|(b, e, _)| a >= *b && a < *e)
        {
            out.push_str("                          [elf]");
            out.push_str(path);
        }
        out.push('\n');
    }
    out.into_bytes()
}
