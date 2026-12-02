//! The on-disk translation cache, per library build id, shared by every
//! app of the user (ADR 0118).
//!
//! dynarmic's translations cannot be saved: its code refers to the live
//! JIT's state and dispatcher. What is kept per library is what earlier
//! runs learned, as offsets in the library, under `<dir>/<build-id>/`:
//!
//! - `entries`: the entry points x64 code called (JNI functions,
//!   callbacks, initializers);
//! - `blocks`: the blocks the JIT translated, which the next run translates
//!   ahead, in the background (warm.rs).
//!
//! The directory is `ANDRUNA_XLATE_CACHE_DIR`, else
//! `%LOCALAPPDATA%\Andruna\cache\xlate`. `ANDRUNA_XLATE_CACHE_DIR=off`
//! turns the cache off.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Mutex, Once};
use std::time::Duration;

/// A record kept per library: its file name and format line.
#[derive(Clone, Copy)]
enum Kind {
    Entries,
    Blocks,
}

impl Kind {
    fn file(self) -> &'static str {
        match self {
            Kind::Entries => "entries",
            Kind::Blocks => "blocks",
        }
    }
    fn format(self) -> &'static str {
        match self {
            Kind::Entries => "andruna-xlate-entries 1",
            Kind::Blocks => "andruna-xlate-blocks 1",
        }
    }
}

#[derive(Default)]
struct Record {
    offsets: BTreeSet<u64>,
    /// Offsets not saved yet.
    dirty: bool,
}

struct Module {
    start: u64,
    end: u64,
    build_id: String,
    entries: Record,
    blocks: Record,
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

fn path(build_id: &str, kind: Kind) -> Option<PathBuf> {
    if build_id.is_empty() || !build_id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(dir()?.join(build_id).join(kind.file()))
}

fn read(build_id: &str, kind: Kind) -> BTreeSet<u64> {
    let mut set = BTreeSet::new();
    if let Some(p) = path(build_id, kind)
        && let Ok(text) = std::fs::read_to_string(&p)
    {
        let mut lines = text.lines();
        if lines.next() == Some(kind.format()) {
            set.extend(lines.filter_map(|l| u64::from_str_radix(l.trim(), 16).ok()));
        }
    }
    set
}

/// What earlier runs learned about a library, as addresses.
pub struct Known {
    pub entries: Vec<u64>,
    pub blocks: Vec<u64>,
}

/// A library was loaded at `[start, end)`.
pub fn module_loaded(start: u64, end: u64, build_id: &str) -> Known {
    let entries = read(build_id, Kind::Entries);
    let blocks = read(build_id, Kind::Blocks);
    let span = end - start;
    let addrs = |s: &BTreeSet<u64>| s.iter().filter(|&&o| o < span).map(|o| start + o).collect();
    let known = Known {
        entries: addrs(&entries),
        blocks: addrs(&blocks),
    };
    MODULES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Module {
            start,
            end,
            build_id: build_id.to_string(),
            entries: Record {
                offsets: entries,
                ..Record::default()
            },
            blocks: Record {
                offsets: blocks,
                ..Record::default()
            },
        });
    known
}

pub fn module_unloaded(start: u64) {
    let mut v = MODULES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(i) = v.iter().position(|m| m.start == start) {
        let m = v.remove(i);
        save(&m.build_id, Kind::Entries, &m.entries.offsets);
        save(&m.build_id, Kind::Blocks, &m.blocks.offsets);
    }
}

fn record(addr: u64, kind: Kind) {
    let mut v = MODULES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(m) = v.iter_mut().find(|m| (m.start..m.end).contains(&addr)) else {
        return;
    };
    let off = addr - m.start;
    let r = match kind {
        Kind::Entries => &mut m.entries,
        Kind::Blocks => &mut m.blocks,
    };
    if r.offsets.insert(off) {
        r.dirty = true;
        // Saved by a background thread at most a second later (and at a
        // normal exit, `flush`): no file writes on the threads that run
        // guest code, little lost when a process is killed.
        FLUSHER.call_once(|| {
            let _ = std::thread::Builder::new()
                .name("andruna-xlate-cache".into())
                .spawn(|| {
                    loop {
                        std::thread::sleep(FLUSH_EVERY);
                        save_dirty();
                    }
                });
        });
    }
}

const FLUSH_EVERY: Duration = Duration::from_secs(1);
static FLUSHER: Once = Once::new();

/// Saves the records with offsets not saved yet.
fn save_dirty() {
    let mut todo = Vec::new();
    {
        let mut v = MODULES.lock().unwrap_or_else(|e| e.into_inner());
        for m in v.iter_mut() {
            for (kind, r) in [
                (Kind::Entries, &mut m.entries),
                (Kind::Blocks, &mut m.blocks),
            ] {
                if r.dirty {
                    r.dirty = false;
                    todo.push((m.build_id.clone(), kind, r.offsets.clone()));
                }
            }
        }
    }
    for (id, kind, set) in todo {
        save(&id, kind, &set);
    }
}

/// x64 code entered guest code at `addr`.
pub fn record_entry(addr: u64) {
    record(addr, Kind::Entries);
}

/// The JIT translated a block at `addr`.
pub fn record_block(addr: u64) {
    crate::warm::trace(format_args!("translated block {addr:#x}"));
    record(addr, Kind::Blocks);
}

/// Saves what is not saved yet (at exit, or on request).
pub fn flush() {
    save_dirty();
}

fn save(build_id: &str, kind: Kind, set: &BTreeSet<u64>) {
    let Some(p) = path(build_id, kind) else {
        return;
    };
    let Some(parent) = p.parent() else { return };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    // Merge with what other processes saved meanwhile.
    let mut all = set.clone();
    all.extend(read(build_id, kind));
    let mut out = String::from(kind.format());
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

/// Records known per build id: (entries, blocks) (tests and diagnostics).
pub fn known() -> HashMap<String, (usize, usize)> {
    MODULES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|m| {
            (
                m.build_id.clone(),
                (m.entries.offsets.len(), m.blocks.offsets.len()),
            )
        })
        .collect()
}
