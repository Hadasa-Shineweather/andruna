//! Test certificate stores of the current user
//! (`HKCU\Software\Microsoft\SystemCertificates\<name>`, ADR 0148): tests
//! cannot add to Windows' `Root` store without a confirmation dialog, so
//! they give sysd stores of their own (`StoreSet::user_test`). Removed on
//! drop.

#![allow(dead_code)] // Each test uses a part.

use std::ffi::c_void;

use windows::Win32::Security::Cryptography::{
    CERT_OPEN_STORE_FLAGS, CERT_STORE_ADD_REPLACE_EXISTING, CERT_STORE_PROV_SYSTEM_W,
    CERT_SYSTEM_STORE_CURRENT_USER, CertAddEncodedCertificateToStore, CertCloseStore,
    CertDeleteCertificateFromStore, CertEnumCertificatesInStore, CertOpenStore,
    CertUnregisterSystemStore, HCERTSTORE, X509_ASN_ENCODING,
};
use windows::core::HSTRING;

/// `CERT_STORE_DELETE_FLAG`.
const DELETE: u32 = 0x10;

pub struct TestStore {
    pub name: String,
}

impl TestStore {
    /// A new, empty store named `<prefix>.<pid>`.
    pub fn new(prefix: &str) -> TestStore {
        let s = TestStore {
            name: format!("{prefix}.{}", std::process::id()),
        };
        s.unregister();
        s
    }

    fn open(&self) -> HCERTSTORE {
        let name = HSTRING::from(self.name.as_str());
        // SAFETY: opens (creating) the user's store by name; closed by the
        // caller.
        unsafe {
            CertOpenStore(
                CERT_STORE_PROV_SYSTEM_W,
                Default::default(),
                None,
                CERT_OPEN_STORE_FLAGS(CERT_SYSTEM_STORE_CURRENT_USER),
                Some(name.as_ptr() as *const c_void),
            )
        }
        .unwrap()
    }

    pub fn add(&self, der: &[u8]) {
        let h = self.open();
        // SAFETY: a live store and a DER certificate.
        unsafe {
            CertAddEncodedCertificateToStore(
                Some(h),
                X509_ASN_ENCODING,
                der,
                CERT_STORE_ADD_REPLACE_EXISTING,
                None,
            )
        }
        .unwrap();
        // SAFETY: closed once.
        let _ = unsafe { CertCloseStore(Some(h), 0) };
    }

    /// Removes every certificate.
    pub fn clear(&self) {
        let h = self.open();
        loop {
            // SAFETY: a live store; the first certificate, if any.
            let c = unsafe { CertEnumCertificatesInStore(h, None) };
            if c.is_null() {
                break;
            }
            // SAFETY: deletes the certificate and frees its context.
            let _ = unsafe { CertDeleteCertificateFromStore(c) };
        }
        // SAFETY: closed once.
        let _ = unsafe { CertCloseStore(Some(h), 0) };
    }

    fn unregister(&self) {
        let name = HSTRING::from(self.name.as_str());
        // SAFETY: deletes the user's store of that name, if any.
        let _ = unsafe {
            CertUnregisterSystemStore(
                name.as_ptr() as *const c_void,
                CERT_SYSTEM_STORE_CURRENT_USER | DELETE,
            )
        };
    }
}

impl Drop for TestStore {
    fn drop(&mut self) {
        self.unregister();
    }
}
