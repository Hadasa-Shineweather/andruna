//! `cargo xtask clean-profiles [--apply]`: the one-time cleanup of the
//! AppContainer profiles that tests leaked before the profile ledger
//! existed (ADR 0162).
//!
//! Read-only unless `--apply`. Every entry under
//! `HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\
//! CurrentVersion\AppContainer\Mappings` is classified:
//!
//! - **NotAndruna**: its moniker is not `Andruna.<32 hex digits>` (nor the
//!   spike profile [`SPIKE_PROFILE`]). Never touched.
//! - **Protected**: the profile name of a package of an Andruna data
//!   directory that exists (the installed one, `--root` of running Andruna
//!   processes, `--root` given here, data directories in the repository,
//!   its worktrees and `%TEMP%`, and those the user's profile ledger
//!   names), computed as sysd's `profile_name` does from the salts of
//!   `system\packages.json`, `system\packages\*.txt` and
//!   `system\android.salt`; or an entry of the user's profile ledger whose
//!   data directory exists (sysd's reconcile owns those).
//! - **Running**: a process runs in it, or its registry key or folder was
//!   written within `--recent-minutes` (default 30).
//! - **Leftover**: everything else; only these are deleted with `--apply`,
//!   one by one with `DeleteAppContainerProfile`, after the running and
//!   recent checks are made again.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::util::{Error, Result};

/// The fixed profile of spike S7 (a throwaway prototype outside the
/// workspace); a leftover like any test profile.
pub const SPIKE_PROFILE: &str = "andruna.s7.test";

/// The user's profile ledger, relative to `%LOCALAPPDATA%` (as in
/// andruna-sysd's `appcontainer::ledger`).
const USER_LEDGER: &str = "AndrunaProfiles";

pub struct Options {
    pub apply: bool,
    pub roots: Vec<PathBuf>,
    pub recent_minutes: u64,
    pub list: bool,
}

/// sysd's `profile_name`: `Andruna.` and the first 128 bits of
/// SHA-256(package, NUL, salt) in hex.
pub fn profile_name(package: &str, salt: &str) -> String {
    let mut h = Sha256::new();
    h.update(package.as_bytes());
    h.update([0u8]);
    h.update(salt.as_bytes());
    let d = h.finalize();
    format!("Andruna.{}", crate::util::hex(&d[..16]))
}

fn is_salt(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_andruna_moniker(m: &str) -> bool {
    let l = m.to_ascii_lowercase();
    l == SPIKE_PROFILE
        || l.strip_prefix("andruna.")
            .is_some_and(|h| h.len() == 32 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Whether `dir` is an Andruna data directory.
pub fn is_data_root(dir: &Path) -> bool {
    let sys = dir.join("system");
    if !sys.is_dir() {
        return false;
    }
    if sys.join("android.salt").is_file() || sys.join("packages.json").is_file() {
        return true;
    }
    std::fs::read_dir(sys.join("packages"))
        .map(|rd| {
            rd.flatten()
                .any(|e| e.path().extension().is_some_and(|x| x == "txt"))
        })
        .unwrap_or(false)
}

fn is_reparse_point(e: &std::fs::DirEntry) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        e.metadata()
            .map(|m| m.file_attributes() & 0x400 != 0)
            .unwrap_or(true)
    }
    #[cfg(not(windows))]
    {
        e.file_type().map(|t| t.is_symlink()).unwrap_or(true)
    }
}

/// Data directories under `dir` (itself included) to `max_depth` levels,
/// skipping build and source trees and not descending into a data
/// directory found.
pub fn find_data_roots(dir: &Path, max_depth: usize) -> Vec<PathBuf> {
    const SKIP: [&str; 6] = [
        "target",
        "aosp",
        ".git",
        "node_modules",
        "guest-src",
        "worktrees",
    ];
    let mut found = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    while let Some((d, depth)) = stack.pop() {
        if is_data_root(&d) {
            found.push(d);
            continue;
        }
        if depth >= max_depth {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) || is_reparse_point(&e) {
                continue;
            }
            let name = e.file_name();
            if SKIP.iter().any(|s| name.eq_ignore_ascii_case(s)) {
                continue;
            }
            stack.push((e.path(), depth + 1));
        }
    }
    found
}

/// The profile names of a data directory's packages, or an error naming
/// what could not be read (then nothing of the directory is known, and
/// the whole run stops rather than guess).
pub fn data_root_profiles(root: &Path) -> std::result::Result<Vec<(String, String)>, String> {
    let sys = root.join("system");
    let mut out = Vec::new();
    let mut add = |package: &str, salt: &str| {
        let salt = salt.trim();
        if is_salt(salt) {
            out.push((profile_name(package, salt), package.to_string()));
        }
    };
    let db = sys.join("packages.json");
    if db.is_file() {
        let text = std::fs::read_to_string(&db).map_err(|e| format!("{}: {e}", db.display()))?;
        let v: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", db.display()))?;
        if let Some(p) = v.get("packages").and_then(|p| p.as_object()) {
            for (k, r) in p {
                let package = r.get("package").and_then(|x| x.as_str()).unwrap_or(k);
                if let Some(salt) = r.get("install_salt").and_then(|x| x.as_str()) {
                    add(package, salt);
                }
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(sys.join("packages")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "txt") {
                continue;
            }
            let Some(package) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            if let Some(salt) = text.lines().find_map(|l| l.trim().strip_prefix("salt=")) {
                add(package, salt);
            }
        }
    }
    match std::fs::read_to_string(sys.join("android.salt")) {
        Ok(s) => add("android", &s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("android.salt in {}: {e}", root.display())),
    }
    Ok(out)
}

/// One entry of the user's profile ledger: (profile, data directory).
fn ledger_entries(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.path().extension().is_none_or(|x| x != "entry") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(e.path()) else {
            continue;
        };
        let get = |k: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(k).and_then(|r| r.strip_prefix('=')))
                .map(str::trim)
        };
        if let (Some(p), Some(d)) = (get("profile"), get("data_dir")) {
            out.push((p.to_string(), PathBuf::from(d)));
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    NotAndruna,
    Protected,
    Running,
    Leftover,
}

/// Classifies one mapping (the pure part of the rules above).
pub fn classify(moniker: &str, protected: &HashSet<String>, running: bool, recent: bool) -> Class {
    if !is_andruna_moniker(moniker) {
        Class::NotAndruna
    } else if protected.contains(&moniker.to_ascii_lowercase()) {
        Class::Protected
    } else if running || recent {
        Class::Running
    } else {
        Class::Leftover
    }
}

#[cfg(not(windows))]
pub fn run(_o: &Options) -> Result<()> {
    Err(Error::msg("clean-profiles runs on Windows only"))
}

#[cfg(windows)]
pub fn run(o: &Options) -> Result<()> {
    use std::time::{Duration, SystemTime};

    let local = PathBuf::from(
        std::env::var_os("LOCALAPPDATA").ok_or_else(|| Error::msg("LOCALAPPDATA is not set"))?,
    );
    // --- Data directories to protect.
    let mut roots: Vec<(PathBuf, String)> = Vec::new();
    let add_root = |p: &Path, source: &str, roots: &mut Vec<(PathBuf, String)>| {
        let Ok(full) = std::path::absolute(p) else {
            return;
        };
        if !full.join("system").is_dir() {
            return;
        }
        let key = full.to_string_lossy().to_lowercase();
        if roots
            .iter()
            .any(|(r, _)| r.to_string_lossy().to_lowercase() == key)
        {
            return;
        }
        roots.push((full, source.to_string()));
    };
    add_root(&local.join("Andruna"), "installed", &mut roots);
    for r in &o.roots {
        add_root(r, "--root", &mut roots);
    }
    for r in win::running_roots() {
        add_root(&r, "running process", &mut roots);
    }
    let repo = crate::util::repo_root();
    let mut trees = vec![repo.clone()];
    if let Ok(out) = crate::util::output(
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["worktree", "list", "--porcelain"]),
    ) {
        trees.extend(
            out.lines()
                .filter_map(|l| l.strip_prefix("worktree "))
                .map(|p| PathBuf::from(p.replace('/', "\\"))),
        );
    }
    for d in std::fs::read_dir(repo.join(r".claude\worktrees"))
        .into_iter()
        .flatten()
        .flatten()
    {
        trees.push(d.path());
    }
    trees.sort();
    trees.dedup();
    for t in trees.iter().filter(|t| t.is_dir()) {
        for r in find_data_roots(t, 7) {
            add_root(&r, "dev tree", &mut roots);
        }
    }
    let temp = std::env::temp_dir();
    for d in std::fs::read_dir(&temp).into_iter().flatten().flatten() {
        if d.file_name()
            .to_string_lossy()
            .to_lowercase()
            .starts_with("andruna")
        {
            for r in find_data_roots(&d.path(), 3) {
                add_root(&r, "test temp", &mut roots);
            }
        }
    }
    let ledger = ledger_entries(&local.join(USER_LEDGER));
    for (_, d) in &ledger {
        add_root(d, "profile ledger", &mut roots);
    }

    let mut protected: HashSet<String> = HashSet::new();
    let mut errors = Vec::new();
    for (r, _) in &roots {
        match data_root_profiles(r) {
            Ok(v) => protected.extend(v.into_iter().map(|(p, _)| p.to_ascii_lowercase())),
            Err(e) => errors.push(e),
        }
    }
    // Ledger entries whose data directory exists are sysd's to reconcile.
    for (p, d) in &ledger {
        if d.is_dir() {
            protected.insert(p.to_ascii_lowercase());
        }
    }
    if !errors.is_empty() {
        return Err(Error::msg(format!(
            "cannot read the packages of a data directory, so its profiles are unknown; nothing was classified:\n  {}",
            errors.join("\n  ")
        )));
    }
    println!(
        "protected data directories: {} ({} profile names)",
        roots.len(),
        protected.len()
    );
    let mut by_source: HashMap<&str, usize> = HashMap::new();
    for (_, s) in &roots {
        *by_source.entry(s.as_str()).or_default() += 1;
    }
    let mut sources: Vec<_> = by_source.into_iter().collect();
    sources.sort();
    for (s, n) in sources {
        println!("  {s}: {n}");
    }

    // --- Mappings.
    let packages = local.join("Packages");
    let cutoff = SystemTime::now() - Duration::from_secs(o.recent_minutes * 60);
    let running = win::running_container_sids();
    let mut rows = Vec::new();
    for m in win::mappings()? {
        let folder = packages.join(&m.moniker);
        let (size, folder_write) = folder_size_and_write(&folder);
        let last = folder_write.map_or(m.key_write, |f| f.max(m.key_write));
        let class = classify(
            &m.moniker,
            &protected,
            running.contains(&m.sid.to_ascii_uppercase()),
            last > cutoff,
        );
        rows.push((class, m, size));
    }
    let mut summary: HashMap<Class, (usize, u64)> = HashMap::new();
    for (c, _, size) in &rows {
        let e = summary.entry(*c).or_default();
        e.0 += 1;
        e.1 += size;
    }
    let mut classes: Vec<_> = summary.into_iter().collect();
    classes.sort();
    println!("AppContainer mappings: {}", rows.len());
    for (c, (n, bytes)) in &classes {
        println!(
            "  {:<11} {n:>6}  {:>10.1} MB in their folders",
            format!("{c:?}"),
            *bytes as f64 / 1048576.0
        );
    }
    if o.list {
        for (c, m, _) in &rows {
            if *c == Class::Leftover {
                println!("  leftover: {} ({})", m.moniker, m.display_name);
            }
        }
    }
    if !o.apply {
        println!("dry run: nothing was changed; --apply deletes the Leftover profiles");
        return Ok(());
    }

    // --- Apply: the running and recent checks again, then delete.
    let running = win::running_container_sids();
    let cutoff = SystemTime::now() - Duration::from_secs(o.recent_minutes * 60);
    let (mut deleted, mut failed, mut skipped) = (0usize, 0usize, 0usize);
    for (_, m, _) in rows.iter().filter(|(c, _, _)| *c == Class::Leftover) {
        let (_, folder_write) = folder_size_and_write(&packages.join(&m.moniker));
        let recent = folder_write.is_some_and(|w| w > cutoff);
        if classify(
            &m.moniker,
            &protected,
            running.contains(&m.sid.to_ascii_uppercase()),
            recent,
        ) != Class::Leftover
        {
            skipped += 1;
            continue;
        }
        match win::delete_profile(&m.moniker) {
            Ok(()) => deleted += 1,
            Err(e) => {
                failed += 1;
                eprintln!("not deleted: {}: {e}", m.moniker);
            }
        }
    }
    println!("deleted {deleted}, failed {failed}, skipped {skipped} (became running or recent)");
    if failed > 0 {
        Err(Error::msg(format!("{failed} profiles were not deleted")))
    } else {
        Ok(())
    }
}

/// Total size of the files under `dir` and the latest write time of `dir`
/// and anything in it (reparse points are not followed); `(0, None)` when
/// it does not exist.
fn folder_size_and_write(dir: &Path) -> (u64, Option<std::time::SystemTime>) {
    let mut size = 0;
    let mut stack = vec![dir.to_path_buf()];
    let Ok(m) = std::fs::metadata(dir) else {
        return (0, None);
    };
    let mut last = m.modified().ok();
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            if let Ok(w) = m.modified() {
                last = Some(last.map_or(w, |l: std::time::SystemTime| l.max(w)));
            }
            if is_reparse_point(&e) {
                continue;
            }
            if m.is_dir() {
                stack.push(e.path());
            } else {
                size += m.len();
            }
        }
    }
    (size, last)
}

#[cfg(windows)]
mod win {
    use std::collections::HashSet;
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use windows::Win32::Foundation::{
        CloseHandle, ERROR_SUCCESS, FILETIME, HANDLE, HLOCAL, LocalFree,
    };
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::Isolation::DeleteAppContainerProfile;
    use windows::Win32::Security::{
        GetTokenInformation, TOKEN_APPCONTAINER_INFORMATION, TOKEN_QUERY, TokenAppContainerSid,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW,
        RegOpenKeyExW,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::core::{PCWSTR, PWSTR};

    use crate::util::{Error, Result};

    const MAPPINGS: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Mappings";

    pub struct Mapping {
        pub sid: String,
        pub moniker: String,
        pub display_name: String,
        pub key_write: SystemTime,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn filetime(ft: FILETIME) -> SystemTime {
        let t = (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime);
        // 100 ns intervals since 1601 to the Unix epoch.
        let unix = t.saturating_sub(116_444_736_000_000_000) / 10;
        UNIX_EPOCH + Duration::from_micros(unix)
    }

    fn reg_string(key: HKEY, sub: &str, value: &str) -> String {
        let (s, v) = (wide(sub), wide(value));
        let mut buf = vec![0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        // SAFETY: valid key; NUL-terminated names; the buffer and its
        // length in bytes match.
        let rc = unsafe {
            RegGetValueW(
                key,
                PCWSTR(s.as_ptr()),
                PCWSTR(v.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast::<c_void>()),
                Some(&mut len),
            )
        };
        if rc != ERROR_SUCCESS {
            return String::new();
        }
        let n = (len as usize / 2).min(buf.len());
        String::from_utf16_lossy(&buf[..n])
            .trim_end_matches('\0')
            .to_string()
    }

    /// The AppContainer mappings of the current user.
    pub fn mappings() -> Result<Vec<Mapping>> {
        let path = wide(MAPPINGS);
        let mut key = HKEY::default();
        // SAFETY: NUL-terminated path; `key` is closed below.
        let rc = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(path.as_ptr()),
                None,
                KEY_READ,
                &mut key,
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(Error::msg(format!("cannot open HKCU\\{MAPPINGS}: {rc:?}")));
        }
        let mut out = Vec::new();
        let mut i = 0u32;
        loop {
            let mut name = vec![0u16; 256];
            let mut len = name.len() as u32;
            let mut ft = FILETIME::default();
            // SAFETY: valid key; the name buffer and its length in
            // characters match; FILETIME is a valid out pointer.
            let rc = unsafe {
                RegEnumKeyExW(
                    key,
                    i,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    Some(&mut ft),
                )
            };
            if rc != ERROR_SUCCESS {
                break;
            }
            i += 1;
            let sid = String::from_utf16_lossy(&name[..len as usize]);
            out.push(Mapping {
                moniker: reg_string(key, &sid, "Moniker"),
                display_name: reg_string(key, &sid, "DisplayName"),
                sid,
                key_write: filetime(ft),
            });
        }
        // SAFETY: opened above.
        unsafe {
            let _ = RegCloseKey(key);
        }
        Ok(out)
    }

    /// The AppContainer SIDs (upper case) of the processes this user can
    /// query.
    pub fn running_container_sids() -> HashSet<String> {
        let mut set = HashSet::new();
        for pid in processes() {
            // SAFETY: handles are closed below; buffers are sized for the
            // calls; the SID pointer points into the buffer.
            unsafe {
                let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                    continue;
                };
                let mut tok = HANDLE::default();
                if OpenProcessToken(h, TOKEN_QUERY, &mut tok).is_ok() {
                    let mut buf = vec![0u64; 32];
                    let mut n = 0u32;
                    if GetTokenInformation(
                        tok,
                        TokenAppContainerSid,
                        Some(buf.as_mut_ptr().cast()),
                        (buf.len() * 8) as u32,
                        &mut n,
                    )
                    .is_ok()
                    {
                        let info = &*(buf.as_ptr() as *const TOKEN_APPCONTAINER_INFORMATION);
                        if !info.TokenAppContainer.0.is_null() {
                            let mut s = PWSTR::null();
                            if ConvertSidToStringSidW(info.TokenAppContainer, &mut s).is_ok() {
                                if let Ok(text) = s.to_string() {
                                    set.insert(text.to_ascii_uppercase());
                                }
                                LocalFree(Some(HLOCAL(s.0.cast())));
                            }
                        }
                    }
                    let _ = CloseHandle(tok);
                }
                let _ = CloseHandle(h);
            }
        }
        set
    }

    fn processes() -> Vec<u32> {
        let mut out = Vec::new();
        // SAFETY: the snapshot handle is closed below; the entry's size
        // field is set as the API requires.
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return out;
            };
            let mut e = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut ok = Process32FirstW(snap, &mut e).is_ok();
            while ok {
                out.push(e.th32ProcessID);
                ok = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        out
    }

    /// `--root` of the Andruna processes running now (their command lines,
    /// read through PowerShell as no API of the windows crate reads
    /// another process's command line).
    pub fn running_roots() -> Vec<PathBuf> {
        let script = "Get-CimInstance Win32_Process -Filter \"Name LIKE 'andruna%'\" | ForEach-Object { $_.CommandLine }";
        let Ok(out) = crate::util::output(std::process::Command::new("powershell").args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ])) else {
            return vec![];
        };
        let mut roots = Vec::new();
        for line in out.lines() {
            let Some(i) = line.find("--root") else {
                continue;
            };
            let rest = line[i + 6..].trim_start();
            let value = if let Some(q) = rest.strip_prefix('"') {
                q.split('"').next().unwrap_or("")
            } else {
                rest.split_whitespace().next().unwrap_or("")
            };
            if !value.is_empty() {
                roots.push(PathBuf::from(value));
            }
        }
        roots
    }

    pub fn delete_profile(name: &str) -> std::io::Result<()> {
        let n = wide(name);
        // SAFETY: NUL-terminated name.
        unsafe { DeleteAppContainerProfile(PCWSTR(n.as_ptr())) }
            .map_err(|e| std::io::Error::other(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_names_match_sysd() {
        // The test vector of sysd's profile_name_is_stable, computed
        // independently.
        assert_eq!(
            profile_name("com.example.app", "00112233445566778899aabbccddeeff"),
            "Andruna.3109b8799819e2f684ed00259897e057"
        );
    }

    #[test]
    fn classification() {
        let p: HashSet<String> = ["andruna.3109b8799819e2f684ed00259897e057".to_string()].into();
        assert_eq!(
            classify("Microsoft.Photos_8wekyb3d8bbwe", &p, false, false),
            Class::NotAndruna
        );
        assert_eq!(
            classify("Andruna.notahash", &p, false, false),
            Class::NotAndruna
        );
        assert_eq!(
            classify("Andruna.3109b8799819e2f684ed00259897e057", &p, false, false),
            Class::Protected
        );
        let other = "andruna.00000000000000000000000000000000";
        assert_eq!(classify(other, &p, true, false), Class::Running);
        assert_eq!(classify(other, &p, false, true), Class::Running);
        assert_eq!(classify(other, &p, false, false), Class::Leftover);
        assert_eq!(classify(SPIKE_PROFILE, &p, false, false), Class::Leftover);
    }

    #[test]
    fn data_roots_and_their_profiles() {
        let d = std::env::temp_dir().join(format!("xtask-clean-profiles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let root = d.join(r"out\root");
        std::fs::create_dir_all(root.join(r"system\packages")).unwrap();
        std::fs::write(
            root.join(r"system\packages\com.example.app.txt"),
            "salt=00112233445566778899aabbccddeeff\n",
        )
        .unwrap();
        std::fs::write(
            root.join(r"system\packages.json"),
            r#"{"version":1,"next_uid":10000,"packages":{"com.example.b":{"package":"com.example.b","install_salt":"ffeeddccbbaa99887766554433221100"}}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(d.join(r"target\x\system")).unwrap();
        std::fs::write(d.join(r"target\x\system\android.salt"), "x").unwrap();
        assert_eq!(find_data_roots(&d, 4), vec![root.clone()]);
        let mut names: Vec<_> = data_root_profiles(&root).unwrap();
        names.sort();
        assert_eq!(
            names,
            vec![
                (
                    "Andruna.3109b8799819e2f684ed00259897e057".to_string(),
                    "com.example.app".to_string()
                ),
                (
                    profile_name("com.example.b", "ffeeddccbbaa99887766554433221100"),
                    "com.example.b".to_string()
                ),
            ]
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
        );
        std::fs::write(root.join(r"system\packages.json"), "{ bad").unwrap();
        assert!(data_root_profiles(&root).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
