//! The certificate authorities apps trust: Windows' trusted root store
//! (the user's `ROOT` store, which includes the machine's), written as
//! Android's system CA store and mounted into every app at
//! `/system/etc/security/cacerts` (ADR 0126). Conscrypt's
//! TrustedCertificateStore reads it as on Android: one file per
//! certificate, named `<hash>.<n>`, where `<hash>` is OpenSSL's
//! `X509_NAME_hash_old` of the subject (the first four bytes of the MD5 of
//! the subject's DER encoding, little-endian, as eight hex digits) and `n`
//! counts certificates with the same hash. The files hold the DER
//! certificates, which Conscrypt's CertificateFactory reads.
//!
//! The store is written once per sysd, before the first app starts, so apps
//! trust what Windows trusts, the user's and the organization's roots
//! included.

use std::collections::HashMap;
use std::io;
use std::path::Path;

/// Where apps find it.
pub const GUEST_DIR: &str = "/system/etc/security/cacerts";

/// The file name hash of a certificate subject (`X509_NAME_hash_old`).
pub fn subject_hash(subject_der: &[u8]) -> io::Result<String> {
    let md = win::md5(subject_der)?;
    let h = u32::from_le_bytes([md[0], md[1], md[2], md[3]]);
    Ok(format!("{h:08x}"))
}

/// Writes `certs` (each the DER certificate and its subject's DER) into
/// `dir` as the store's files, replacing what was there. Their number.
pub fn write_store(dir: &Path, certs: &[(Vec<u8>, Vec<u8>)]) -> io::Result<usize> {
    if dir.is_dir() {
        for e in std::fs::read_dir(dir)?.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    } else {
        std::fs::create_dir_all(dir)?;
    }
    let mut next: HashMap<String, u32> = HashMap::new();
    let mut seen = std::collections::HashSet::new();
    let mut n = 0;
    for (cert, subject) in certs {
        // The logical store lists a root in both the user's and the
        // machine's stores once each.
        if !seen.insert(cert.clone()) {
            continue;
        }
        let hash = subject_hash(subject)?;
        let index = next.entry(hash.clone()).or_insert(0);
        std::fs::write(dir.join(format!("{hash}.{index}")), cert)?;
        *index += 1;
        n += 1;
    }
    Ok(n)
}

/// Writes Windows' trusted roots into `dir`; their number.
pub fn export(dir: &Path) -> io::Result<usize> {
    let certs = win::trusted_roots()?;
    write_store(dir, &certs)
}

/// The Windows calls.
mod win {
    use std::io;

    use windows::Win32::Security::Cryptography::{
        BCRYPT_MD5_ALG_HANDLE, BCryptHash, CertCloseStore, CertEnumCertificatesInStore,
        CertOpenSystemStoreW,
    };
    use windows::core::w;

    pub fn md5(data: &[u8]) -> io::Result<[u8; 16]> {
        let mut out = [0u8; 16];
        // SAFETY: the pseudo-handle needs no setup; input and output are
        // valid slices for the call's duration.
        let status = unsafe { BCryptHash(BCRYPT_MD5_ALG_HANDLE, None, data, &mut out) };
        if status.is_ok() {
            Ok(out)
        } else {
            Err(io::Error::other(format!("BCryptHash: {:#x}", status.0)))
        }
    }

    /// Each certificate of the `ROOT` system store: (DER, subject DER).
    pub fn trusted_roots() -> io::Result<Vec<(Vec<u8>, Vec<u8>)>> {
        // SAFETY: opens a read view of a system store by name; the handle
        // is closed below.
        let store = unsafe { CertOpenSystemStoreW(None, w!("ROOT")) }.map_err(io::Error::other)?;
        let mut out = Vec::new();
        let mut prev = None;
        loop {
            // SAFETY: `store` is open; `prev` is the context the previous
            // call returned (freed by this call), or None for the first.
            let ctx = unsafe { CertEnumCertificatesInStore(store, prev) };
            if ctx.is_null() {
                break;
            }
            // SAFETY: a non-null context from the store is valid until the
            // next enumeration call; its encoded certificate and its info's
            // subject blob are byte ranges it owns.
            let (cert, subject) = unsafe {
                let c = &*ctx;
                let info = &*c.pCertInfo;
                (
                    std::slice::from_raw_parts(c.pbCertEncoded, c.cbCertEncoded as usize).to_vec(),
                    std::slice::from_raw_parts(info.Subject.pbData, info.Subject.cbData as usize)
                        .to_vec(),
                )
            };
            out.push((cert, subject));
            prev = Some(ctx as *const _);
        }
        // SAFETY: the enumeration ended (the last context was freed by it);
        // the store handle is closed once.
        let _ = unsafe { CertCloseStore(Some(store), 0) };
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subject_hash_is_openssls_old_name_hash() {
        // "CN=a": SEQUENCE { SET { SEQUENCE { OID 2.5.4.3, UTF8String "a" } } }.
        let der = [
            0x30, 0x0c, 0x31, 0x0a, 0x30, 0x08, 0x06, 0x03, 0x55, 0x04, 0x03, 0x0c, 0x01, b'a',
        ];
        // MD5 of these bytes, its first four bytes as a little-endian u32.
        let md = win::md5(&der).unwrap();
        let want = format!("{:08x}", u32::from_le_bytes([md[0], md[1], md[2], md[3]]));
        assert_eq!(subject_hash(&der).unwrap(), want);
        // MD5("") = d41d8cd98f00b204e9800998ecf8427e.
        assert_eq!(win::md5(b"").unwrap()[..4], [0xd4, 0x1d, 0x8c, 0xd9]);
        assert_eq!(subject_hash(b"").unwrap(), "d98c1dd4");
    }

    #[test]
    fn the_store_names_files_by_hash_and_counts_collisions() {
        let dir = std::env::temp_dir().join(format!("andruna-cacerts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let certs = vec![
            (b"one".to_vec(), b"".to_vec()),
            (b"two".to_vec(), b"".to_vec()),
            (b"one".to_vec(), b"".to_vec()),
        ];
        assert_eq!(write_store(&dir, &certs).unwrap(), 2);
        assert_eq!(std::fs::read(dir.join("d98c1dd4.0")).unwrap(), b"one");
        assert_eq!(std::fs::read(dir.join("d98c1dd4.1")).unwrap(), b"two");
        // Written again: replaced, not added to.
        assert_eq!(write_store(&dir, &certs[..1]).unwrap(), 1);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn windows_has_trusted_roots() {
        let roots = win::trusted_roots().unwrap();
        assert!(!roots.is_empty());
        assert!(
            roots
                .iter()
                .all(|(c, s)| c.len() > s.len() && !s.is_empty())
        );
    }
}
