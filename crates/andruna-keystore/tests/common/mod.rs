//! Helpers for the keystore tests: a keystore in its own directory under
//! the target directory, removed with its provider keys on drop, and
//! checks of results with the public key.

#![allow(dead_code)]

use std::path::PathBuf;

use andruna_keystore::cert::Public;
use andruna_keystore::cng::{self, Hash};
use andruna_keystore::params::{Params, tag};
use andruna_keystore::{Choice, KeyParam, KeyRef, Keystore, Metadata, OpenError, der, pad};

pub struct TestStore {
    pub ks: Option<Keystore>,
    pub dir: PathBuf,
}

impl TestStore {
    pub fn ks(&self) -> &Keystore {
        self.ks.as_ref().unwrap()
    }

    /// Opens the same directory again (as after a sysd restart).
    pub fn reopen(&mut self, choice: Choice) {
        self.ks = None;
        self.ks = Some(Keystore::open(&self.dir, choice).unwrap());
    }
}

impl Drop for TestStore {
    fn drop(&mut self) {
        if let Some(ks) = self.ks.take() {
            let _ = ks.destroy();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("keystore-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

pub fn open(name: &str, choice: Choice) -> Result<TestStore, OpenError> {
    let dir = dir(name);
    let ks = Keystore::open(&dir, choice)?;
    Ok(TestStore { ks: Some(ks), dir })
}

pub fn int(t: i32, v: i32) -> KeyParam {
    KeyParam::int(t, v)
}

/// Runs a whole operation: begin, one update, finish.
pub fn run(
    ks: &Keystore,
    ns: &str,
    key: &KeyRef,
    params: &[KeyParam],
    input: &[u8],
    signature: Option<&[u8]>,
) -> Result<(Vec<u8>, Vec<KeyParam>), andruna_keystore::KsError> {
    let s = ks.begin(ns, key, params)?;
    let mut out = ks.update(ns, s.op, input)?;
    out.extend(ks.finish(ns, s.op, &[], signature)?);
    Ok((out, s.params))
}

/// The public key in a key's certificate, as the framework reads it.
pub fn public_of(m: &Metadata) -> Public {
    let cert = m.cert.as_ref().expect("certificate");
    let mut r = der::Reader(cert);
    let mut c = der::Reader(r.expect(0x30).unwrap());
    let mut tbs = der::Reader(c.expect(0x30).unwrap());
    for _ in 0..6 {
        tbs.read().unwrap();
    }
    let mut spki = der::Reader(tbs.expect(0x30).unwrap());
    let mut alg = der::Reader(spki.expect(0x30).unwrap());
    let oid = alg.expect(0x06).unwrap();
    let bits = spki.expect(0x03).unwrap();
    if oid == der::oid_content(der::OID_RSA_ENCRYPTION).as_slice() {
        let mut k = der::Reader(der::Reader(&bits[1..]).expect(0x30).unwrap());
        let n = der::uint_content(k.expect(0x02).unwrap()).unwrap().to_vec();
        let e = der::uint_content(k.expect(0x02).unwrap()).unwrap().to_vec();
        Public::Rsa {
            modulus: n,
            exponent: e,
        }
    } else {
        let curve_oid = alg.expect(0x06).unwrap();
        let curve = [cng::Curve::P256, cng::Curve::P384, cng::Curve::P521]
            .into_iter()
            .find(|&c| der::oid_content(andruna_keystore::cert::curve_oid(c)) == curve_oid)
            .unwrap();
        let n = curve.coord_len();
        let p = &bits[1..];
        Public::Ec {
            curve,
            x: p[1..1 + n].to_vec(),
            y: p[1 + n..].to_vec(),
        }
    }
}

/// Checks that the certificate is signed by its own key.
pub fn cert_is_self_signed(m: &Metadata) -> bool {
    let cert = m.cert.as_ref().unwrap();
    let mut r = der::Reader(cert);
    let body = r.expect(0x30).unwrap();
    let mut c = der::Reader(body);
    let tbs_start = c.0;
    let tbs = c.read().unwrap();
    let tbs_len = tbs_start.len() - c.0.len();
    let tbs_der = &tbs_start[..tbs_len];
    assert_eq!(tbs.tag, 0x30);
    c.expect(0x30).unwrap();
    let sig = &c.expect(0x03).unwrap()[1..];
    match public_of(m) {
        Public::Rsa { modulus, exponent } => {
            let h = cng::digest(Hash::Sha256, tbs_der).unwrap();
            match cng::rsa_public_raw(&modulus, &exponent, sig) {
                Ok(em) => pad::pkcs1_sign_check(Some(Hash::Sha256), &h, &em),
                Err(_) => false,
            }
        }
        Public::Ec { curve, x, y } => {
            let hash = match curve {
                cng::Curve::P256 => Hash::Sha256,
                cng::Curve::P384 => Hash::Sha384,
                cng::Curve::P521 => Hash::Sha512,
            };
            let h = cng::digest(hash, tbs_der).unwrap();
            match der::ecdsa_sig_from_der(sig, curve.coord_len()) {
                Some(rs) => cng::ecdsa_verify(curve, &x, &y, &h, &rs).unwrap(),
                None => false,
            }
        }
    }
}

/// Verifies an RSA or EC signature over `data` with the public key.
pub fn verify(public: &Public, padding: i32, d: Hash, data: &[u8], sig: &[u8]) -> bool {
    let h = cng::digest(d, data).unwrap();
    match public {
        Public::Rsa { modulus, exponent } => {
            let em = cng::rsa_public_raw(modulus, exponent, sig).unwrap();
            if padding == andruna_keystore::params::padding::RSA_PSS {
                pad::pss_check(d, &h, &em, modulus.len() * 8, Some(d.digest_len())).is_some()
            } else {
                pad::pkcs1_sign_check(Some(d), &h, &em)
            }
        }
        Public::Ec { curve, x, y } => {
            let rs = der::ecdsa_sig_from_der(sig, curve.coord_len()).unwrap();
            cng::ecdsa_verify(*curve, x, y, &h, &rs).unwrap()
        }
    }
}

/// The security level of a key's ORIGIN authorization (what the
/// framework's KeyInfo reports).
pub fn origin_level(m: &Metadata) -> i32 {
    m.authorizations
        .iter()
        .find(|(_, p)| p.tag == tag::ORIGIN)
        .map(|(l, _)| *l)
        .unwrap()
}

pub fn has(m: &Metadata, t: i32) -> bool {
    let ps: Vec<KeyParam> = m.authorizations.iter().map(|(_, p)| p.clone()).collect();
    ps.has(t)
}
