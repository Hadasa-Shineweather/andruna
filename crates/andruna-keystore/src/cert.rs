//! The certificate KeyMint returns with every asymmetric key: X.509 v3
//! with the key's public key, self-signed with the key when it may sign,
//! otherwise with an empty signature (KeyMint's behavior for keys that
//! cannot sign, when no attestation key is given). No attestation
//! extension: Andruna has no attestation keys and never claims to.

use crate::cng::Curve;
use crate::der;
use crate::params::{KeyParam, KsResult};
use crate::params::{Params, purpose, tag};

/// A public key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Public {
    Rsa {
        modulus: Vec<u8>,
        exponent: Vec<u8>,
    },
    Ec {
        curve: Curve,
        x: Vec<u8>,
        y: Vec<u8>,
    },
}

/// The curve's OID arcs.
pub fn curve_oid(c: Curve) -> &'static [u64] {
    match c {
        Curve::P256 => der::OID_P256,
        Curve::P384 => der::OID_P384,
        Curve::P521 => der::OID_P521,
    }
}

/// `SubjectPublicKeyInfo`.
pub fn spki(p: &Public) -> Vec<u8> {
    match p {
        Public::Rsa { modulus, exponent } => {
            let key = der::seq(&[&der::uint(modulus), &der::uint(exponent)]);
            der::seq(&[
                &der::seq(&[&der::oid(der::OID_RSA_ENCRYPTION), &der::null()]),
                &der::bit_string(&key),
            ])
        }
        Public::Ec { curve, x, y } => {
            let mut point = vec![4u8];
            point.extend_from_slice(x);
            point.extend_from_slice(y);
            der::seq(&[
                &der::seq(&[
                    &der::oid(der::OID_EC_PUBLIC_KEY),
                    &der::oid(curve_oid(*curve)),
                ]),
                &der::bit_string(&point),
            ])
        }
    }
}

/// The signature algorithm a key signs its certificate with.
pub fn signature_algorithm(p: &Public) -> Vec<u8> {
    match p {
        Public::Rsa { .. } => der::seq(&[&der::oid(&[1, 2, 840, 113549, 1, 1, 11]), &der::null()]),
        Public::Ec { curve, .. } => {
            let last = match curve {
                Curve::P256 => 2,
                Curve::P384 => 3,
                Curve::P521 => 4,
            };
            der::seq(&[&der::oid(&[1, 2, 840, 10045, 4, 3, last])])
        }
    }
}

/// `KeyUsage` from the key's purposes (minimal DER bit string).
fn key_usage(purposes: &[i32], rsa: bool) -> Option<Vec<u8>> {
    let mut bits = 0u8;
    if purposes.contains(&purpose::SIGN) || purposes.contains(&purpose::VERIFY) {
        bits |= 0x80; // digitalSignature
    }
    if rsa && (purposes.contains(&purpose::ENCRYPT) || purposes.contains(&purpose::DECRYPT)) {
        bits |= 0x20 | 0x10; // keyEncipherment, dataEncipherment
    }
    if purposes.contains(&purpose::AGREE_KEY) {
        bits |= 0x08; // keyAgreement
    }
    if bits == 0 {
        return None;
    }
    let unused = bits.trailing_zeros() as u8;
    let value = der::tlv(0x03, &[unused, bits]);
    Some(der::seq(&[
        &der::oid(&[2, 5, 29, 15]),
        &[0x01, 0x01, 0xFF],
        &der::octet_string(&value),
    ]))
}

/// Signs the to-be-signed bytes of a certificate.
pub type Signer<'a> = &'a dyn Fn(&[u8]) -> KsResult<Vec<u8>>;

/// The default validity end of KeyGenParameterSpec: 2048-01-01.
pub const DEFAULT_NOT_AFTER_MS: i64 = 2_461_449_600_000;

/// Builds the key's certificate. `sign` makes the signature over the
/// to-be-signed bytes (`None`: the key may not sign; empty signature).
pub fn build(params: &[KeyParam], public: &Public, sign: Option<Signer<'_>>) -> KsResult<Vec<u8>> {
    let serial = match params.bytes(tag::CERTIFICATE_SERIAL) {
        Some(b) if !b.is_empty() => der::tlv(0x02, b),
        _ => der::small_uint(1),
    };
    let subject = match params.bytes(tag::CERTIFICATE_SUBJECT) {
        Some(b) if !b.is_empty() => b.to_vec(),
        _ => der::name_cn("Android Keystore Key"),
    };
    let not_before = params.long(tag::CERTIFICATE_NOT_BEFORE).unwrap_or(0);
    let not_after = params
        .long(tag::CERTIFICATE_NOT_AFTER)
        .unwrap_or(DEFAULT_NOT_AFTER_MS);
    let alg = signature_algorithm(public);
    let mut tbs_parts: Vec<Vec<u8>> = vec![
        der::explicit(0, &der::small_uint(2)),
        serial,
        alg.clone(),
        subject.clone(),
        der::seq(&[&der::time(not_before), &der::time(not_after)]),
        subject,
        spki(public),
    ];
    let rsa = matches!(public, Public::Rsa { .. });
    if let Some(ku) = key_usage(&params.ints(tag::PURPOSE), rsa) {
        tbs_parts.push(der::explicit(3, &der::seq(&[&ku])));
    }
    let refs: Vec<&[u8]> = tbs_parts.iter().map(Vec::as_slice).collect();
    let tbs = der::seq(&refs);
    let signature = match sign {
        Some(f) => f(&tbs)?,
        None => Vec::new(),
    };
    Ok(der::seq(&[&tbs, &alg, &der::bit_string(&signature)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsigned_certificate_layout() {
        let p = Public::Ec {
            curve: Curve::P256,
            x: vec![1; 32],
            y: vec![2; 32],
        };
        let params = vec![
            KeyParam::int(tag::PURPOSE, purpose::VERIFY),
            KeyParam::bytes(tag::CERTIFICATE_SERIAL, [0x05]),
        ];
        let c = build(&params, &p, None).unwrap();
        let mut r = der::Reader(&c);
        let mut cert = der::Reader(r.expect(0x30).unwrap());
        let mut tbs = der::Reader(cert.expect(0x30).unwrap());
        assert_eq!(tbs.expect(0xA0), Some(&[2u8, 1, 2][..]));
        assert_eq!(tbs.expect(0x02), Some(&[5u8][..]));
        cert.expect(0x30).unwrap();
        // Empty signature: only the unused-bits byte.
        assert_eq!(cert.expect(0x03), Some(&[0u8][..]));
        assert!(cert.is_empty());
        assert_eq!(
            key_usage(&[purpose::SIGN], false).unwrap()[12..],
            [3, 2, 7, 0x80]
        );
    }
}
