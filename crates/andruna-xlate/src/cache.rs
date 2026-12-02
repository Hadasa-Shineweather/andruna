//! The on-disk translation cache, per library build id, shared by every
//! app of the user (ADR 0118).
//!
//! dynarmic's translations cannot be saved: its code refers to the live
//! JIT's state and dispatcher. What is kept per library today is the input
//! of ahead-of-time translation: the entry points that x64 code called (JNI
//! functions, callbacks, initializers), as offsets in the library, in
//! `<dir>/<build-id>/entries`. Ahead-of-time translation in the background
//! (the later step) adds the translated code next to it under the same
//! key, and starts from these entries plus the library's symbols and
//! `.eh_frame`.
//!
//! The directory is `ANDRUNA_XLATE_CACHE_DIR`, else
//! `%LOCALAPPDATA%\Andruna\cache\xlate`. `ANDRUNA_XLATE_CACHE_DIR=off`
//! turns the cache off.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;

const FORMAT: &str = "andruna-xlate-entries 1";

struct Module {
    start: u64,
    end: u64,
    build_id: String,
    entries: BTreeSet<u64>,
    unsaved: usize,
}

static MODULES: Mutex<Vec<Module>> = Mutex::new(Vec::new());

pub fn dir() -> Option<PathBuf> {
    match std::env::var("ANDRUNA_XLATE_CACHE_DIR") {
        Ok(v) if v == "off" => None,
        Ok(v) => Some(PathBuf::from(v)),
        Err(_) => std::env::var_os("LOCALAPPDATA")
            .map(|l| PathBuf::from(l).join("Andruna").join("cache").join("xlate")),
    }
}

fn entries_path(build_id: &str) -> Option<PathBuf> {
    if build_id.is_empty() || !build_id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(dir()?.join(build_id).join("entries"))
}

/// A library was loaded at `[start, end)`; returns its known entries (as
/// addresses).
pub fn module_loaded(start: u64, end: u64, build_id: &str) -> Vec<u64> {
    let mut entries = BTreeSet::new();
    if let Some(p) = entries_path(build_id)
        && let Ok(text) = std::fs::read_to_string(&p)
    {
        let mut lines = text.lines();
        if lines.next() == Some(FORMAT) {
            entries.extend(lines.filter_map(|l| u64::from_str_radix(l.trim(), 16).ok()));
        }
    }
    let known = entries.iter().map(|o| start + o).collect();
    MODULES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Module {
            start,
            end,
            build_id: build_id.to_string(),
            entries,
            unsaved: 0,
        });
    known
}

pub fn module_unloaded(start: u64) {
    let mut v = MODULES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(i) = v.iter().position(|m| m.start == start) {
        let m = v.remove(i);
        save(&m);
    }
}

/// x64 code entered guest code at `addr`.
pub fn record_entry(addr: u64) {
    let mut v = MODULES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(m) = v.iter_mut().find(|m| (m.start..m.end).contains(&addr)) else {
        return;
    };
    if m.entries.insert(addr - m.start) {
        m.unsaved += 1;
        // Saved at 1, 2, 4, ... new entries: few writes, nothing lost for
        // long when a process is killed.
        if m.unsaved.is_power_of_two() {
            save(m);
        }
    }
}

/// Saves every module's entries (at exit, or on request).
pub fn flush() {
    let v = MODULES.lock().unwrap_or_else(|e| e.into_inner());
    for m in v.iter() {
        save(m);
    }
}

fn save(m: &Module) {
    let Some(p) = entries_path(&m.build_id) else {
        return;
    };
    let Some(parent) = p.parent() else { return };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    // Merge with what other processes saved meanwhile.
    let mut all = m.entries.clone();
    if let Ok(text) = std::fs::read_to_string(&p) {
        let mut lines = text.lines();
        if lines.next() == Some(FORMAT) {
            all.extend(lines.filter_map(|l| u64::from_str_radix(l.trim(), 16).ok()));
        }
    }
    let mut out = String::from(FORMAT);
    out.push('\n');
    for e in &all {
        out.push_str(&format!("{e:x}\n"));
    }
    // Write and rename, so readers never see a partial file.
    let tmp = p.with_extension(format!("tmp{}", std::process::id()));
    if std::fs::write(&tmp, out).is_ok() && std::fs::rename(&tmp, &p).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// Entries known per build id (tests and diagnostics).
pub fn known_entries() -> HashMap<String, usize> {
    MODULES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|m| (m.build_id.clone(), m.entries.len()))
        .collect()
}
