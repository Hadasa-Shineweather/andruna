//! RSA padding schemes of PKCS #1 v2.2 (RFC 8017) around the raw RSA
//! operations: the public operation for encryption and verification, and
//! the private operation of software keys. TPM keys use the TPM's own
//! padding (see `cng`), which offers fewer combinations.

use crate::cng::{self, Hash};

/// Why a padding could not be applied or removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadError {
    /// The message is too long for the key.
    TooLong,
    /// The encoded message is malformed (decryption or verification
    /// failed).
    Invalid,
    /// A CNG hash failed.
    Crypto,
}

impl From<cng::CngError> for PadError {
    fn from(_: cng::CngError) -> Self {
        Self::Crypto
    }
}

type Result<T> = std::result::Result<T, PadError>;

/// The DER prefix of a `DigestInfo` for `hash` (RFC 8017, 9.2 note 1).
pub fn digest_info_prefix(hash: Hash) -> &'static [u8] {
    match hash {
        Hash::Md5 => &[
            0x30, 0x20, 0x30, 0x0c, 0x06, 0x08, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x02, 0x05,
            0x05, 0x00, 0x04, 0x10,
        ],
        Hash::Sha1 => &[
            0x30, 0x21, 0x30, 0x09, 0x06, 0x05, 0x2b, 0x0e, 0x03, 0x02, 0x1a, 0x05, 0x00, 0x04,
            0x14,
        ],
        Hash::Sha256 => &[
            0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02,
            0x01, 0x05, 0x00, 0x04, 0x20,
        ],
        Hash::Sha384 => &[
            0x30, 0x41, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02,
            0x02, 0x05, 0x00, 0x04, 0x30,
        ],
        Hash::Sha512 => &[
            0x30, 0x51, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02,
            0x03, 0x05, 0x00, 0x04, 0x40,
        ],
    }
}

/// MGF1 with `hash`.
pub fn mgf1(hash: Hash, seed: &[u8], len: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(len + hash.digest_len());
    let mut counter = 0u32;
    while out.len() < len {
        let mut h = cng::Hasher::new(hash)?;
        h.update(seed)?;
        h.update(&counter.to_be_bytes())?;
        out.extend_from_slice(&h.finish()?);
        counter += 1;
    }
    out.truncate(len);
    Ok(out)
}

/// EMSA-PKCS1-v1_5 for a `k`-byte modulus. `hash` `None`: `data` is put in
/// as it is (KeyMint's digest NONE), otherwise it is the digest and gets a
/// `DigestInfo`.
pub fn pkcs1_sign_encode(hash: Option<Hash>, data: &[u8], k: usize) -> Result<Vec<u8>> {
    let mut t = Vec::new();
    if let Some(h) = hash {
        t.extend_from_slice(digest_info_prefix(h));
    }
    t.extend_from_slice(data);
    if t.len() + 11 > k {
        return Err(PadError::TooLong);
    }
    let mut em = vec![0xFFu8; k];
    em[0] = 0;
    em[1] = 1;
    em[k - t.len() - 1] = 0;
    em[k - t.len()..].copy_from_slice(&t);
    Ok(em)
}

/// Constant-time equality of two byte strings of the same length.
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Checks an EMSA-PKCS1-v1_5 encoded message.
pub fn pkcs1_sign_check(hash: Option<Hash>, data: &[u8], em: &[u8]) -> bool {
    match pkcs1_sign_encode(hash, data, em.len()) {
        Ok(expected) => ct_eq(&expected, em),
        Err(_) => false,
    }
}

/// EMSA-PSS encoding (RFC 8017, 9.1.1) of digest `mhash` for a modulus of
/// `mod_bits` bits, with `salt`.
pub fn pss_encode(hash: Hash, mhash: &[u8], mod_bits: usize, salt: &[u8]) -> Result<Vec<u8>> {
    let em_bits = mod_bits - 1;
    let em_len = em_bits.div_ceil(8);
    let hlen = hash.digest_len();
    if em_len < hlen + salt.len() + 2 {
        return Err(PadError::TooLong);
    }
    let mut h = cng::Hasher::new(hash)?;
    h.update(&[0u8; 8])?;
    h.update(mhash)?;
    h.update(salt)?;
    let hh = h.finish()?;
    let db_len = em_len - hlen - 1;
    let mut db = vec![0u8; db_len];
    db[db_len - salt.len() - 1] = 1;
    db[db_len - salt.len()..].copy_from_slice(salt);
    let mask = mgf1(hash, &hh, db_len)?;
    for (d, m) in db.iter_mut().zip(mask) {
        *d ^= m;
    }
    db[0] &= 0xFF >> (8 * em_len - em_bits);
    let mut em = db;
    em.extend_from_slice(&hh);
    em.push(0xBC);
    // The caller's raw operation takes a modulus-long input.
    let k = mod_bits.div_ceil(8);
    let mut out = vec![0u8; k - em_len];
    out.extend_from_slice(&em);
    Ok(out)
}

/// EMSA-PSS verification (RFC 8017, 9.1.2). `em` is the modulus-long
/// output of the public operation. `salt_len` `None` accepts any salt
/// length; the salt length found is returned.
pub fn pss_check(
    hash: Hash,
    mhash: &[u8],
    em: &[u8],
    mod_bits: usize,
    salt_len: Option<usize>,
) -> Option<usize> {
    let em_bits = mod_bits - 1;
    let em_len = em_bits.div_ceil(8);
    let hlen = hash.digest_len();
    if em.len() < em_len || em[..em.len() - em_len].iter().any(|&b| b != 0) {
        return None;
    }
    let em = &em[em.len() - em_len..];
    if em_len < hlen + 2 || em[em_len - 1] != 0xBC {
        return None;
    }
    let db_len = em_len - hlen - 1;
    let (masked, rest) = em.split_at(db_len);
    let hh = &rest[..hlen];
    let top = 0xFFu8 >> (8 * em_len - em_bits);
    if masked[0] & !top != 0 {
        return None;
    }
    let mask = mgf1(hash, hh, db_len).ok()?;
    let mut db: Vec<u8> = masked.iter().zip(mask).map(|(a, b)| a ^ b).collect();
    db[0] &= top;
    let one = db.iter().position(|&b| b != 0)?;
    if db[one] != 1 {
        return None;
    }
    let salt = &db[one + 1..];
    if salt_len.is_some_and(|s| s != salt.len()) {
        return None;
    }
    let mut h = cng::Hasher::new(hash).ok()?;
    h.update(&[0u8; 8]).ok()?;
    h.update(mhash).ok()?;
    h.update(salt).ok()?;
    ct_eq(&h.finish().ok()?, hh).then_some(salt.len())
}

/// EME-OAEP encoding (RFC 8017, 7.1.1) with an empty label.
pub fn oaep_encode(hash: Hash, mgf: Hash, msg: &[u8], k: usize) -> Result<Vec<u8>> {
    let hlen = hash.digest_len();
    if k < 2 * hlen + 2 || msg.len() > k - 2 * hlen - 2 {
        return Err(PadError::TooLong);
    }
    let lhash = cng::digest(hash, b"")?;
    let db_len = k - hlen - 1;
    let mut db = Vec::with_capacity(db_len);
    db.extend_from_slice(&lhash);
    db.resize(db_len - msg.len() - 1, 0);
    db.push(1);
    db.extend_from_slice(msg);
    let seed = cng::random(hlen)?;
    let db_mask = mgf1(mgf, &seed, db_len)?;
    for (d, m) in db.iter_mut().zip(db_mask) {
        *d ^= m;
    }
    let seed_mask = mgf1(mgf, &db, hlen)?;
    let mut em = vec![0u8];
    em.extend(seed.iter().zip(seed_mask).map(|(s, m)| s ^ m));
    em.extend_from_slice(&db);
    Ok(em)
}

/// EME-OAEP decoding (RFC 8017, 7.1.2) with an empty label.
pub fn oaep_decode(hash: Hash, mgf: Hash, em: &[u8]) -> Result<Vec<u8>> {
    let k = em.len();
    let hlen = hash.digest_len();
    if k < 2 * hlen + 2 {
        return Err(PadError::Invalid);
    }
    let lhash = cng::digest(hash, b"")?;
    let (masked_seed, masked_db) = em[1..].split_at(hlen);
    let seed_mask = mgf1(mgf, masked_db, hlen)?;
    let seed: Vec<u8> = masked_seed
        .iter()
        .zip(seed_mask)
        .map(|(a, b)| a ^ b)
        .collect();
    let db_mask = mgf1(mgf, &seed, k - hlen - 1)?;
    let db: Vec<u8> = masked_db.iter().zip(db_mask).map(|(a, b)| a ^ b).collect();
    let mut bad = em[0] != 0;
    bad |= !ct_eq(&db[..hlen], &lhash);
    let rest = &db[hlen..];
    let one = rest.iter().position(|&b| b != 0);
    match one {
        Some(i) if rest[i] == 1 && !bad => Ok(rest[i + 1..].to_vec()),
        _ => Err(PadError::Invalid),
    }
}

/// EME-PKCS1-v1_5 encoding (RFC 8017, 7.2.1).
pub fn pkcs1_encrypt_encode(msg: &[u8], k: usize) -> Result<Vec<u8>> {
    if msg.len() + 11 > k {
        return Err(PadError::TooLong);
    }
    let ps_len = k - msg.len() - 3;
    let mut ps = Vec::with_capacity(ps_len);
    while ps.len() < ps_len {
        ps.extend(cng::random(ps_len)?.into_iter().filter(|&b| b != 0));
    }
    ps.truncate(ps_len);
    let mut em = vec![0u8, 2];
    em.extend_from_slice(&ps);
    em.push(0);
    em.extend_from_slice(msg);
    Ok(em)
}

/// EME-PKCS1-v1_5 decoding (RFC 8017, 7.2.2).
pub fn pkcs1_encrypt_decode(em: &[u8]) -> Result<Vec<u8>> {
    if em.len() < 11 || em[0] != 0 || em[1] != 2 {
        return Err(PadError::Invalid);
    }
    match em[2..].iter().position(|&b| b == 0) {
        Some(i) if i >= 8 => Ok(em[2 + i + 1..].to_vec()),
        _ => Err(PadError::Invalid),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oaep_round_trip_with_different_mgf_digest() {
        let em = oaep_encode(Hash::Sha256, Hash::Sha1, b"secret", 256).unwrap();
        assert_eq!(em.len(), 256);
        assert_eq!(
            oaep_decode(Hash::Sha256, Hash::Sha1, &em).unwrap(),
            b"secret"
        );
        assert!(oaep_decode(Hash::Sha256, Hash::Sha256, &em).is_err());
        assert_eq!(
            oaep_encode(Hash::Sha256, Hash::Sha1, &[0; 191], 256),
            Err(PadError::TooLong)
        );
    }

    #[test]
    fn pss_round_trip_and_salt_length() {
        let m = cng::digest(Hash::Sha256, b"abc").unwrap();
        let salt = cng::random(32).unwrap();
        let em = pss_encode(Hash::Sha256, &m, 2048, &salt).unwrap();
        assert_eq!(em.len(), 256);
        assert_eq!(pss_check(Hash::Sha256, &m, &em, 2048, Some(32)), Some(32));
        assert_eq!(pss_check(Hash::Sha256, &m, &em, 2048, None), Some(32));
        assert_eq!(pss_check(Hash::Sha256, &m, &em, 2048, Some(20)), None);
        let other = cng::digest(Hash::Sha256, b"abd").unwrap();
        assert_eq!(pss_check(Hash::Sha256, &other, &em, 2048, None), None);
    }

    #[test]
    fn pkcs1_encodings() {
        let em = pkcs1_encrypt_encode(b"hi", 128).unwrap();
        assert!(em[2..125].iter().all(|&b| b != 0));
        assert_eq!(pkcs1_encrypt_decode(&em).unwrap(), b"hi");
        let d = [7u8; 32];
        let em = pkcs1_sign_encode(Some(Hash::Sha256), &d, 256).unwrap();
        assert!(pkcs1_sign_check(Some(Hash::Sha256), &d, &em));
        assert!(!pkcs1_sign_check(Some(Hash::Sha1), &d, &em));
        assert_eq!(&em[..3], &[0, 1, 0xFF]);
    }
}
