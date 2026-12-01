//! What protects app secrets (ADR 0091), written for the manager's
//! Diagnostics page to `diagnostics\data-protection.txt`, one `key=value`
//! per line:
//!
//! - `keystore`: `tpm`, `software` or `unavailable`; `keystore_detail`:
//!   the TPM's description, or why the software provider is used, or why
//!   the keystore could not be opened.
//!
//! App data is never encrypted (ADR 0092), so nothing is recorded for it.
//!
//! Values are single lines. The file holds no secret.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::Layout;

/// The file name under `diagnostics\`.
pub const FILE: &str = "data-protection.txt";

static LOCK: Mutex<()> = Mutex::new(());

fn path(layout: &Layout) -> PathBuf {
    layout.diagnostics_dir().join(FILE)
}

fn one_line(s: &str) -> String {
    s.replace(['\r', '\n'], " ")
}

/// The recorded values.
pub fn read(layout: &Layout) -> BTreeMap<String, String> {
    std::fs::read_to_string(path(layout))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Records `name` = `value` and `name_detail` = `detail`.
pub fn record(layout: &Layout, name: &str, value: &str, detail: &str) {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = read(layout);
    all.insert(name.to_string(), one_line(value));
    all.insert(format!("{name}_detail"), one_line(detail));
    let text: String = all.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
    let p = path(layout);
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Err(e) = std::fs::write(&p, text) {
        crate::warn!("protection_status_unwritten", error = e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_and_reads_back() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("protection-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let layout = Layout::new(root.clone());
        record(&layout, "keystore", "tpm", "TPM-Version:2.0\nx");
        assert_eq!(read(&layout)["keystore_detail"], "TPM-Version:2.0 x");
        record(&layout, "keystore", "software", "no TPM");
        let r = read(&layout);
        assert_eq!(r["keystore"], "software");
        assert_eq!(r["keystore_detail"], "no TPM");
        assert_eq!(r.len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }
}
