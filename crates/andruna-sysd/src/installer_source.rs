//! The installer of record the user set (ADR 0174): per package, whether
//! the app is reported as installed from Google Play.
//!
//! sysd keeps the user's choice in `system\installer-sources.txt`, so that
//! the management app can read and change it while no system server runs,
//! and gives it to the system server (`installer-source` lines), which
//! keeps its own copy and answers the app's queries
//! (java/services `InstallerSources`). The format is the system server's:
//!
//! ```text
//! andruna-installer-sources 1
//! <package> on|off
//! ```
//!
//! A package without a line follows the curated list. Uninstalling a
//! package forgets its choice.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use andruna_ipc::proto::{INSTALLER_DEFAULT, INSTALLER_OFF, INSTALLER_ON};
use andruna_ipc::{ErrorCode, Response, is_valid_package_name};

use crate::server::Context;

const HEADER: &str = "andruna-installer-sources 1";

/// The choices file under a `system` directory.
pub struct InstallerSources {
    path: PathBuf,
}

impl InstallerSources {
    pub fn new(system_dir: &Path) -> Self {
        Self {
            path: system_dir.join("installer-sources.txt"),
        }
    }

    /// Every package with a choice of the user, `on` or `off`.
    pub fn all(&self) -> BTreeMap<String, u8> {
        let mut out = BTreeMap::new();
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return out;
        };
        let mut lines = text.lines();
        if lines.next().map(str::trim) != Some(HEADER) {
            return out;
        }
        for line in lines {
            let mut w = line.split_whitespace();
            let (Some(pkg), Some(choice), None) = (w.next(), w.next(), w.next()) else {
                continue;
            };
            if !is_valid_package_name(pkg) {
                continue;
            }
            match choice {
                "on" => out.insert(pkg.to_owned(), INSTALLER_ON),
                "off" => out.insert(pkg.to_owned(), INSTALLER_OFF),
                _ => None,
            };
        }
        out
    }

    /// The user's choice for `package` ([`INSTALLER_DEFAULT`] when none).
    pub fn get(&self, package: &str) -> u8 {
        self.all()
            .get(package)
            .copied()
            .unwrap_or(INSTALLER_DEFAULT)
    }

    /// Keeps `choice` for `package`; [`INSTALLER_DEFAULT`] removes it.
    pub fn set(&self, package: &str, choice: u8) -> io::Result<()> {
        let mut all = self.all();
        match choice {
            INSTALLER_DEFAULT => {
                all.remove(package);
            }
            INSTALLER_ON | INSTALLER_OFF => {
                all.insert(package.to_owned(), choice);
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("not an installer choice: {choice}"),
                ));
            }
        }
        self.write(&all)
    }

    /// Forgets the choice of an uninstalled package.
    pub fn forget(&self, package: &str) -> io::Result<()> {
        let mut all = self.all();
        if all.remove(package).is_some() {
            self.write(&all)?;
        }
        Ok(())
    }

    fn write(&self, all: &BTreeMap<String, u8>) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut text = format!("{HEADER}\n");
        for (pkg, choice) in all {
            let word = choice_word(*choice);
            text.push_str(&format!("{pkg} {word}\n"));
        }
        let tmp = self.path.with_extension("txt.new");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &self.path)
    }
}

/// The word of the control line for `choice`.
pub fn choice_word(choice: u8) -> &'static str {
    match choice {
        INSTALLER_ON => "on",
        INSTALLER_OFF => "off",
        _ => "default",
    }
}

/// The control line giving the system server the user's choice.
pub fn installer_source_line(package: &str, choice: u8) -> String {
    format!("installer-source {package} {}\n", choice_word(choice))
}

/// Whether the curated list `json` names `package` with one of `signers`
/// (an entry applies only to the certificate it names).
pub fn listed(json: &str, package: &str, signers: &[String]) -> bool {
    let Ok(root) = serde_json::from_str::<serde_json::Value>(json) else {
        return false;
    };
    let Some(entries) = root.get("entries").and_then(|e| e.as_array()) else {
        return false;
    };
    entries.iter().any(|e| {
        let pkg = e.get("package").and_then(|p| p.as_str());
        let cert = e.get("cert_sha256").and_then(|c| c.as_str());
        match (pkg, cert) {
            (Some(p), Some(c)) if p == package => {
                signers.iter().any(|s| s.eq_ignore_ascii_case(c))
            }
            _ => false,
        }
    })
}

/// `GetInstallerSource` and `SetInstallerSource` (`choice` given).
pub fn handle(ctx: &Context, package: &str, choice: Option<u8>) -> Response {
    if !is_valid_package_name(package) {
        return Response::error(
            ErrorCode::InvalidPackageName,
            format!("`{package}` is not a valid package name"),
        );
    }
    let Some(record) = ctx.store.get(package) else {
        return Response::error(
            ErrorCode::NotInstalled,
            format!("{package} is not installed"),
        );
    };
    let sources = InstallerSources::new(&ctx.layout.root.join("system"));
    if let Some(choice) = choice {
        if !matches!(choice, INSTALLER_DEFAULT | INSTALLER_ON | INSTALLER_OFF) {
            return Response::error(
                ErrorCode::InvalidChoice,
                format!("not an installer choice: {choice}"),
            );
        }
        if let Err(e) = sources.set(package, choice) {
            return Response::error(
                ErrorCode::Internal,
                format!("cannot keep the setting: {e}"),
            );
        }
        crate::info!(
            "installer_source_set",
            package = package,
            choice = choice_word(choice)
        );
        ctx.supervisor.set_installer_source(package, choice);
    }
    let signers = &record.signing.signers;
    Response::InstallerSource {
        choice: sources.get(package),
        listed: listed(crate::framework::INSTALLER_ALLOWLIST, package, signers),
        version_code: record.version_code,
        signers: record.signing.signers.join(","),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let pid = std::process::id();
        let d = std::env::temp_dir().join(format!("andruna-installer-sources-{name}-{pid}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn choices_are_kept_and_forgotten() {
        let d = dir("kept");
        let s = InstallerSources::new(&d);
        assert_eq!(s.get("com.example.a"), INSTALLER_DEFAULT);
        s.set("com.example.a", INSTALLER_ON).unwrap();
        s.set("com.example.b", INSTALLER_OFF).unwrap();
        let again = InstallerSources::new(&d);
        assert_eq!(again.get("com.example.a"), INSTALLER_ON);
        assert_eq!(again.get("com.example.b"), INSTALLER_OFF);
        again.set("com.example.b", INSTALLER_DEFAULT).unwrap();
        assert_eq!(again.get("com.example.b"), INSTALLER_DEFAULT);
        again.forget("com.example.a").unwrap();
        assert_eq!(again.get("com.example.a"), INSTALLER_DEFAULT);
        assert!(again.set("com.example.a", 7).is_err());
        assert_eq!(
            std::fs::read_to_string(d.join("installer-sources.txt")).unwrap(),
            format!("{HEADER}\n")
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_damaged_file_keeps_its_good_lines() {
        let d = dir("damaged");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("installer-sources.txt"),
            format!("{HEADER}\nbad on\ncom.example.y maybe\ncom.example.z on\n"),
        )
        .unwrap();
        let s = InstallerSources::new(&d);
        assert_eq!(s.get("com.example.z"), INSTALLER_ON);
        assert_eq!(s.all().len(), 1);
        let file = d.join("installer-sources.txt");
        std::fs::write(file, "other\ncom.example.z on\n").unwrap();
        assert!(s.all().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_list_entry_applies_only_to_its_certificate() {
        let cert = "ab".repeat(32);
        let json = format!(
            r#"{{"version":1,"entries":[{{"package":"a.b","cert_sha256":"{cert}","date":"2026-12-06","issue":1}}]}}"#
        );
        assert!(listed(&json, "a.b", &[cert.to_uppercase()]));
        assert!(!listed(&json, "a.b", &["cd".repeat(32)]));
        assert!(!listed(&json, "a.c", &[cert.clone()]));
        assert!(!listed("not json", "a.b", &[cert]));
        let shipped = crate::framework::INSTALLER_ALLOWLIST;
        assert!(serde_json::from_str::<serde_json::Value>(shipped).is_ok());
    }

    #[test]
    fn the_control_line() {
        assert_eq!(
            installer_source_line("a.b", INSTALLER_ON),
            "installer-source a.b on\n"
        );
        assert_eq!(
            installer_source_line("a.b", INSTALLER_OFF),
            "installer-source a.b off\n"
        );
        assert_eq!(
            installer_source_line("a.b", INSTALLER_DEFAULT),
            "installer-source a.b default\n"
        );
    }
}
