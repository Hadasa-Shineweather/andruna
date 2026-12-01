//! The keystore's files: one file per namespace (package), encrypted and
//! authenticated with AES-256-GCM under the store key. The store key is
//! kept only wrapped by the backend's wrapping key (see `backend`), so the
//! files are unreadable without the TPM (or, for the software backend,
//! without the user's DPAPI keys), and a changed file is detected.
//!
//! A namespace file is
//!
//! ```text
//! "AKS1" | nonce (12) | AES-GCM(entries) | tag (16)
//! ```
//!
//! with the namespace name as associated data, so a file copied to
//! another namespace's name does not decrypt.

use std::path::{Path, PathBuf};

use crate::cert::Public;
use crate::cng::{self, Curve, ProviderKind};
use crate::params::{KeyParam, KsError, KsResult, error};
use crate::ser::{R, Truncated, W};

const MAGIC: &[u8; 4] = b"AKS1";
const AAD_PREFIX: &[u8] = b"andruna-keystore namespace v1\0";

/// Where a key's secret lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Material {
    /// AES or HMAC key bytes (protected by the file encryption).
    Secret(Vec<u8>),
    /// A persisted, non-exportable key in a key storage provider.
    Cng {
        provider: ProviderKind,
        name: String,
    },
}

/// One keystore entry: a key with its certificate, or a certificate
/// alone (`KeyStore.setCertificateEntry`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The `Domain.KEY_ID` namespace number the framework uses after
    /// loading the key.
    pub id: i64,
    pub alias: String,
    pub material: Option<Material>,
    pub public: Option<Public>,
    /// The key's security level (where the key material is).
    pub level: i32,
    /// The key's authorizations (no secrets).
    pub params: Vec<KeyParam>,
    /// SHA-256 over `APPLICATION_ID` and `APPLICATION_DATA` given at
    /// generation (empty when neither was): both must be given again to
    /// use the key.
    pub app_binding: Vec<u8>,
    pub cert: Option<Vec<u8>>,
    pub chain: Option<Vec<u8>>,
    pub modified_ms: i64,
    /// Finished operations, for `USAGE_COUNT_LIMIT`.
    pub uses: u32,
}

fn provider_u8(p: ProviderKind) -> u8 {
    match p {
        ProviderKind::Platform => 1,
        ProviderKind::Software => 2,
    }
}

fn curve_u8(c: Curve) -> u8 {
    match c {
        Curve::P256 => 1,
        Curve::P384 => 2,
        Curve::P521 => 3,
    }
}

fn write_entry(w: &mut W, e: &Entry) {
    w.i64(e.id);
    w.str(&e.alias);
    match &e.material {
        None => w.u8(0),
        Some(Material::Secret(b)) => {
            w.u8(1);
            w.bytes(b);
        }
        Some(Material::Cng { provider, name }) => {
            w.u8(2);
            w.u8(provider_u8(*provider));
            w.str(name);
        }
    }
    match &e.public {
        None => w.u8(0),
        Some(Public::Rsa { modulus, exponent }) => {
            w.u8(1);
            w.bytes(modulus);
            w.bytes(exponent);
        }
        Some(Public::Ec { curve, x, y }) => {
            w.u8(2);
            w.u8(curve_u8(*curve));
            w.bytes(x);
            w.bytes(y);
        }
    }
    w.i32(e.level);
    w.params(&e.params);
    w.bytes(&e.app_binding);
    w.opt_bytes(e.cert.as_deref());
    w.opt_bytes(e.chain.as_deref());
    w.i64(e.modified_ms);
    w.u32(e.uses);
}

fn read_entry(r: &mut R<'_>) -> Result<Entry, Truncated> {
    let id = r.i64()?;
    let alias = r.str()?;
    let material = match r.u8()? {
        0 => None,
        1 => Some(Material::Secret(r.bytes()?)),
        2 => {
            let provider = match r.u8()? {
                1 => ProviderKind::Platform,
                2 => ProviderKind::Software,
                _ => return Err(Truncated),
            };
            Some(Material::Cng {
                provider,
                name: r.str()?,
            })
        }
        _ => return Err(Truncated),
    };
    let public = match r.u8()? {
        0 => None,
        1 => Some(Public::Rsa {
            modulus: r.bytes()?,
            exponent: r.bytes()?,
        }),
        2 => {
            let curve = match r.u8()? {
                1 => Curve::P256,
                2 => Curve::P384,
                3 => Curve::P521,
                _ => return Err(Truncated),
            };
            Some(Public::Ec {
                curve,
                x: r.bytes()?,
                y: r.bytes()?,
            })
        }
        _ => return Err(Truncated),
    };
    Ok(Entry {
        id,
        alias,
        material,
        public,
        level: r.i32()?,
        params: r.params()?,
        app_binding: r.bytes()?,
        cert: r.opt_bytes()?,
        chain: r.opt_bytes()?,
        modified_ms: r.i64()?,
        uses: r.u32()?,
    })
}

/// The encrypted namespace files in a directory.
pub struct Store {
    dir: PathBuf,
    key: Vec<u8>,
}

impl Store {
    pub fn new(dir: &Path, key: Vec<u8>) -> Self {
        Self {
            dir: dir.to_path_buf(),
            key,
        }
    }

    /// The file of namespace `ns`: the first 128 bits of SHA-256 of its
    /// name, so the directory does not list package names.
    fn path(&self, ns: &str) -> KsResult<PathBuf> {
        let h = cng::digest(cng::Hash::Sha256, ns.as_bytes())?;
        let hex: String = h[..16].iter().map(|b| format!("{b:02x}")).collect();
        Ok(self.dir.join(format!("{hex}.ns")))
    }

    fn aad(ns: &str) -> Vec<u8> {
        let mut a = AAD_PREFIX.to_vec();
        a.extend_from_slice(ns.as_bytes());
        a
    }

    /// The entries of `ns` (none when it has no file).
    pub fn load(&self, ns: &str) -> KsResult<Vec<Entry>> {
        let path = self.path(ns)?;
        let data = match std::fs::read(&path) {
            Ok(d) => d,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(KsError::new(error::SYSTEM_ERROR, e.to_string())),
        };
        let corrupt = || {
            KsError::new(
                error::VALUE_CORRUPTED,
                format!("keystore file of {ns} is damaged or was changed"),
            )
        };
        if data.len() < 4 + 12 + 16 || &data[..4] != MAGIC {
            return Err(corrupt());
        }
        let (nonce, rest) = data[4..].split_at(12);
        let (ct, tag) = rest.split_at(rest.len() - 16);
        let plain = cng::aes_gcm_decrypt(&self.key, nonce, &Self::aad(ns), ct, tag)
            .map_err(|_| corrupt())?;
        let mut r = R(&plain);
        let n = r.count(8).map_err(|_| corrupt())?;
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(read_entry(&mut r).map_err(|_| corrupt())?);
        }
        r.end().map_err(|_| corrupt())?;
        Ok(out)
    }

    /// Replaces the entries of `ns` (written to a new file, then moved
    /// over the old one). No entries removes the file.
    pub fn save(&self, ns: &str, entries: &[Entry]) -> KsResult<()> {
        let path = self.path(ns)?;
        let sys = |e: std::io::Error| KsError::new(error::SYSTEM_ERROR, e.to_string());
        if entries.is_empty() {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(sys(e)),
                _ => Ok(()),
            };
        }
        let mut w = W::default();
        w.u32(entries.len() as u32);
        for e in entries {
            write_entry(&mut w, e);
        }
        let nonce = cng::random(12)?;
        let (ct, tag) = cng::aes_gcm_encrypt(&self.key, &nonce, &Self::aad(ns), &w.0, 16)?;
        let mut data = MAGIC.to_vec();
        data.extend_from_slice(&nonce);
        data.extend_from_slice(&ct);
        data.extend_from_slice(&tag);
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, &data).map_err(sys)?;
        std::fs::rename(&tmp, &path).map_err(sys)
    }
}
