//! The backend: which key storage provider holds private keys, and the
//! store key that encrypts the keystore's files.
//!
//! With a TPM 2.0, the Microsoft Platform Crypto Provider holds a
//! per-user RSA-2048 wrapping key created in the TPM (non-exportable),
//! and the store key is kept encrypted to it (RSA-OAEP with SHA-256): a
//! copy of the files and the provider's key file is useless on another
//! machine or after the TPM is cleared. Without a TPM, the Microsoft
//! Software Key Storage Provider holds the wrapping key, encrypted with
//! the user's DPAPI keys in the profile; this is weaker (anyone who can
//! run code as the user, or knows the user's password and has the
//! profile, can unwrap it) and is reported as such.
//!
//! `keystore.meta` records the provider and the wrapping key's name;
//! `store.key` holds the wrapped store key.

use std::path::{Path, PathBuf};

use crate::cng::{self, Hash, KeyAlg, Provider, ProviderKind};
use crate::pad;
use crate::params::{KsError, KsResult, error};

/// Which providers to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// The TPM when it works, otherwise the software provider.
    Auto,
    /// The software provider only (tests; machines whose TPM is not to be
    /// used).
    Software,
    /// The TPM or nothing.
    Tpm,
}

/// What protects the keystore, for diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackendInfo {
    /// Keys in the TPM. `platform` is the provider's description.
    Tpm { platform: String },
    /// Keys in the software provider, encrypted with DPAPI; `reason` says
    /// why the TPM is not used.
    Software { reason: String },
}

impl BackendInfo {
    pub fn is_tpm(&self) -> bool {
        matches!(self, Self::Tpm { .. })
    }
}

/// Why the keystore could not be opened.
#[derive(Debug)]
pub enum OpenError {
    /// The keystore exists but its store key cannot be unwrapped (the
    /// TPM was cleared or replaced, the profile was copied to another
    /// machine, or the wrapping key was deleted). Its keys are lost; the
    /// caller may move the directory aside and start a new keystore.
    Unreadable(String),
    /// [`Choice::Tpm`] and no usable TPM.
    NoTpm(String),
    Io(std::io::Error),
    Crypto(cng::CngError),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreadable(m) => write!(f, "the keystore cannot be unlocked: {m}"),
            Self::NoTpm(m) => write!(f, "no usable TPM: {m}"),
            Self::Io(e) => write!(f, "{e}"),
            Self::Crypto(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for OpenError {}

impl From<std::io::Error> for OpenError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<cng::CngError> for OpenError {
    fn from(e: cng::CngError) -> Self {
        Self::Crypto(e)
    }
}

/// The open providers and the store key.
pub struct Backend {
    pub info: BackendInfo,
    /// The TPM provider, when the backend uses the TPM.
    pub tpm: Option<Provider>,
    pub software: Provider,
    pub store_key: Vec<u8>,
}

impl Backend {
    /// The provider for `kind`.
    pub fn provider(&self, kind: ProviderKind) -> KsResult<&Provider> {
        match kind {
            ProviderKind::Software => Ok(&self.software),
            ProviderKind::Platform => self.tpm.as_ref().ok_or_else(|| {
                KsError::new(
                    error::INVALID_KEY_BLOB,
                    "the key is in a TPM that is not available",
                )
            }),
        }
    }
}

fn wrap_key_name(dir: &Path) -> Result<String, OpenError> {
    // One wrapping key per keystore directory (and so per user profile;
    // tests use their own directories).
    let canon = dir.to_string_lossy().to_lowercase();
    let h = cng::digest(Hash::Sha256, canon.as_bytes())?;
    let hex: String = h[..8].iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("{WRAP_KEY_PREFIX}{hex}"))
}

fn meta_path(dir: &Path) -> PathBuf {
    dir.join("keystore.meta")
}

fn read_meta(dir: &Path) -> Option<(ProviderKind, String)> {
    let text = std::fs::read_to_string(meta_path(dir)).ok()?;
    let mut provider = None;
    let mut name = None;
    for line in text.lines() {
        match line.split_once('=') {
            Some(("provider", "tpm")) => provider = Some(ProviderKind::Platform),
            Some(("provider", "software")) => provider = Some(ProviderKind::Software),
            Some(("wrap", n)) => name = Some(n.to_string()),
            _ => {}
        }
    }
    Some((provider?, name?))
}

/// The TPM provider if it is usable, or why not.
fn open_tpm() -> Result<Provider, String> {
    let p = Provider::open(ProviderKind::Platform).map_err(|e| e.to_string())?;
    match p.platform_type() {
        Some(t) if t.contains("TPM-Version:2.0") => Ok(p),
        Some(t) => Err(format!("the TPM is not version 2.0 ({t})")),
        None => Err("the Platform Crypto Provider reports no TPM".into()),
    }
}

/// Opens the keystore in `dir`, creating it (and its wrapping key) when it
/// does not exist yet.
pub fn open(dir: &Path, choice: Choice) -> Result<Backend, OpenError> {
    std::fs::create_dir_all(dir)?;
    let software = Provider::open(ProviderKind::Software)?;
    let key_file = dir.join("store.key");
    if let (Some((kind, name)), true) = (read_meta(dir), key_file.is_file()) {
        let wrapped = std::fs::read(&key_file)?;
        let tpm = match kind {
            ProviderKind::Platform => Some(open_tpm().map_err(|m| {
                OpenError::Unreadable(format!("the keystore was made with a TPM: {m}"))
            })?),
            ProviderKind::Software => match choice {
                Choice::Software => None,
                // New asymmetric keys may still go to the TPM.
                _ => open_tpm().ok(),
            },
        };
        let wrap_provider = match kind {
            ProviderKind::Platform => tpm.as_ref().unwrap(),
            ProviderKind::Software => &software,
        };
        let wrap = wrap_provider.open_key(&name).map_err(|e| {
            OpenError::Unreadable(format!("the wrapping key `{name}` cannot be opened: {e}"))
        })?;
        let store_key = wrap.rsa_decrypt_oaep(Hash::Sha256, &wrapped).map_err(|e| {
            OpenError::Unreadable(format!("the store key cannot be unwrapped: {e}"))
        })?;
        if store_key.len() != 32 {
            return Err(OpenError::Unreadable(
                "the store key has a wrong size".into(),
            ));
        }
        let info = match (&tpm, kind) {
            (Some(t), ProviderKind::Platform) => BackendInfo::Tpm {
                platform: t.platform_type().unwrap_or_default(),
            },
            _ => BackendInfo::Software {
                reason: "this keystore was created without a TPM".into(),
            },
        };
        if choice == Choice::Tpm && !info.is_tpm() {
            return Err(OpenError::NoTpm(
                "the keystore uses the software provider".into(),
            ));
        }
        return Ok(Backend {
            info,
            tpm,
            software,
            store_key,
        });
    }

    // A new keystore.
    let name = wrap_key_name(dir)?;
    let (tpm, reason) = match choice {
        Choice::Software => (None, "the software provider was chosen".to_string()),
        Choice::Auto | Choice::Tpm => match open_tpm() {
            Ok(p) => (Some(p), String::new()),
            Err(m) => (None, m),
        },
    };
    if choice == Choice::Tpm && tpm.is_none() {
        return Err(OpenError::NoTpm(reason));
    }
    let created = |p: &Provider| -> cng::Result<cng::NKey> {
        p.delete_key(&name)?;
        p.create_key(&name, KeyAlg::Rsa(2048))
    };
    let (tpm, wrap, kind, reason) = match tpm {
        Some(t) => match created(&t) {
            Ok(k) => (Some(t), k, ProviderKind::Platform, String::new()),
            Err(e) if choice == Choice::Tpm => return Err(OpenError::NoTpm(e.to_string())),
            Err(e) => (
                None,
                created(&software)?,
                ProviderKind::Software,
                format!("the TPM refused a key: {e}"),
            ),
        },
        None => (None, created(&software)?, ProviderKind::Software, reason),
    };
    let store_key = cng::random(32)?;
    let (modulus, exponent) = wrap.rsa_public()?;
    let em = pad::oaep_encode(Hash::Sha256, Hash::Sha256, &store_key, modulus.len())
        .map_err(|_| OpenError::Io(std::io::Error::other("OAEP encoding failed")))?;
    let wrapped = cng::rsa_public_raw(&modulus, &exponent, &em)?;
    // Check the round trip before anything depends on it.
    if wrap.rsa_decrypt_oaep(Hash::Sha256, &wrapped)? != store_key {
        return Err(OpenError::Io(std::io::Error::other(
            "the wrapping key does not unwrap the store key",
        )));
    }
    std::fs::write(&key_file, &wrapped)?;
    let provider = match kind {
        ProviderKind::Platform => "tpm",
        ProviderKind::Software => "software",
    };
    std::fs::write(
        meta_path(dir),
        format!("provider={provider}\nwrap={name}\n"),
    )?;
    let info = match &tpm {
        Some(t) => BackendInfo::Tpm {
            platform: t.platform_type().unwrap_or_default(),
        },
        None => BackendInfo::Software { reason },
    };
    Ok(Backend {
        info,
        tpm,
        software,
        store_key,
    })
}

/// Deletes the keystore's wrapping key (tests, and a keystore that is
/// abandoned). The files are left to the caller.
pub fn destroy(dir: &Path) -> Result<(), OpenError> {
    if let Some((kind, name)) = read_meta(dir) {
        let p = match kind {
            ProviderKind::Platform => open_tpm().map_err(OpenError::NoTpm)?,
            ProviderKind::Software => Provider::open(ProviderKind::Software)?,
        };
        p.delete_key(&name)?;
    }
    Ok(())
}

/// The prefix of app keys' names ([`crate::keystore`]).
pub const APP_KEY_PREFIX: &str = "Andruna.ks.";
/// The prefix of wrapping keys' names (one per keystore directory).
pub const WRAP_KEY_PREFIX: &str = "Andruna Keystore ";

/// Whether `name` is the name of a key the keystore creates: an app key
/// or a wrapping key.
pub fn is_keystore_key(name: &str) -> bool {
    name.starts_with(APP_KEY_PREFIX) || name.starts_with(WRAP_KEY_PREFIX)
}

/// What [`remove_all_keys`] did.
#[derive(Debug, Default)]
pub struct Removed {
    /// Keys deleted from the Microsoft Platform Crypto Provider.
    pub tpm: usize,
    /// Keys deleted from the Microsoft Software Key Storage Provider.
    pub software: usize,
    /// Whether the TPM provider was there to look in.
    pub tpm_present: bool,
    /// Keys that matched but could not be deleted, with the error.
    pub failed: Failed,
}

/// Deletes every key of the current user that the keystore created, in
/// both providers: app keys (`Andruna.ks.*`) and wrapping keys
/// (`Andruna Keystore *`). Run by the uninstaller when the user removes
/// Andruna's data; afterwards no keystore of this user can be opened. A
/// missing TPM is skipped. Other keys are not touched.
pub fn remove_all_keys() -> cng::Result<Removed> {
    remove_keys_where(is_keystore_key)
}

/// [`remove_all_keys`] for the keys whose name satisfies `pred` (tests
/// narrow it to their own keys).
pub fn remove_keys_where(pred: impl Fn(&str) -> bool) -> cng::Result<Removed> {
    let mut out = Removed::default();
    if let Ok(tpm) = open_tpm() {
        out.tpm_present = true;
        out.tpm = remove_from(&tpm, &pred, &mut out.failed)?;
    }
    let software = Provider::open(ProviderKind::Software)?;
    out.software = remove_from(&software, &pred, &mut out.failed)?;
    Ok(out)
}

type Failed = Vec<(ProviderKind, String, cng::CngError)>;

fn remove_from(
    p: &Provider,
    pred: &impl Fn(&str) -> bool,
    failed: &mut Failed,
) -> cng::Result<usize> {
    let mut n = 0;
    for name in p.key_names()?.into_iter().filter(|n| pred(n)) {
        match p.open_key(&name).and_then(|k| k.delete()) {
            Ok(()) => n += 1,
            // Deleted meanwhile.
            Err(e) if e.is_missing_key() => {}
            Err(e) => failed.push((p.kind(), name, e)),
        }
    }
    Ok(n)
}
