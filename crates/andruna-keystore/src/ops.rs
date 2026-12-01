//! Operations: what `createOperation` checks against the key's
//! authorizations, and the work of `update` and `finish`.
//!
//! Input is buffered until `finish` for ciphers and unhashed signatures
//! (the framework's streamer accepts updates that return no output);
//! digests are computed as input arrives. Public-key operations (RSA
//! encryption, signature verification) are not offered: as with KeyMint,
//! the framework performs them with the public key.

use std::sync::Arc;

use crate::backend::Backend;
use crate::cert::Public;
use crate::cng::{self, Hash, NKey, ProviderKind};
use crate::der;
use crate::pad;
use crate::params::{
    KeyParam, KsError, KsResult, Params, algorithm, block_mode, digest, error, padding, purpose,
    tag,
};
use crate::store::Entry;

/// The most bytes an operation buffers.
pub const MAX_INPUT: usize = 64 * 1024 * 1024;

fn err(code: i32, m: impl Into<String>) -> KsError {
    KsError::new(code, m)
}

/// A KeyMint digest as a CNG hash (`None` for `Digest.NONE`).
pub fn hash_of(d: i32) -> KsResult<Option<Hash>> {
    Ok(match d {
        digest::NONE => None,
        digest::MD5 => Some(Hash::Md5),
        digest::SHA1 => Some(Hash::Sha1),
        digest::SHA_2_256 => Some(Hash::Sha256),
        digest::SHA_2_384 => Some(Hash::Sha384),
        digest::SHA_2_512 => Some(Hash::Sha512),
        _ => {
            return Err(err(
                error::UNSUPPORTED_DIGEST,
                format!("digest {d} is not supported"),
            ));
        }
    })
}

/// A private key ready for use.
pub enum Private {
    Cng {
        key: Arc<NKey>,
        provider: ProviderKind,
    },
    Secret(Vec<u8>),
}

pub enum Op {
    Aes(AesOp),
    Hmac {
        mac: cng::Hasher,
        sign: bool,
        mac_len: usize,
        min_mac_len: usize,
    },
    RsaSign {
        key: Arc<NKey>,
        provider: ProviderKind,
        modulus_len: usize,
        hasher: Option<(Hash, cng::Hasher)>,
        data: Vec<u8>,
        padding: i32,
    },
    RsaDecrypt {
        key: Arc<NKey>,
        provider: ProviderKind,
        modulus_len: usize,
        digest: Option<Hash>,
        mgf: Hash,
        data: Vec<u8>,
        padding: i32,
    },
    EcSign {
        key: Arc<NKey>,
        provider: ProviderKind,
        coord_len: usize,
        hasher: Option<cng::Hasher>,
        data: Vec<u8>,
    },
}

pub struct AesOp {
    key: Vec<u8>,
    mode: i32,
    padding: i32,
    encrypt: bool,
    iv: Vec<u8>,
    mac_len: usize,
    aad: Vec<u8>,
    data: Vec<u8>,
}

/// The single value of `tag` in the operation parameters, which the key
/// must authorize (`incompatible`); `missing` when absent.
fn chosen(
    entry: &Entry,
    params: &[KeyParam],
    tag: i32,
    missing: i32,
    incompatible: i32,
    what: &str,
) -> KsResult<i32> {
    let v = params
        .int(tag)
        .ok_or_else(|| err(missing, format!("no {what} given")))?;
    if !entry.params.ints(tag).contains(&v) {
        return Err(err(
            incompatible,
            format!("{what} {v} is not authorized for this key"),
        ));
    }
    Ok(v)
}

/// What `begin` hands back to the framework (the nonce it chose).
pub struct Begun {
    pub op: Op,
    pub out: Vec<KeyParam>,
}

/// Checks the operation against the key and prepares it.
pub fn begin(
    backend: &Backend,
    entry: &Entry,
    key: Private,
    params: &[KeyParam],
) -> KsResult<Begun> {
    let alg = entry
        .params
        .int(tag::ALGORITHM)
        .ok_or_else(|| err(error::INVALID_KEY_BLOB, "the key has no algorithm"))?;
    let p = params
        .int(tag::PURPOSE)
        .ok_or_else(|| err(error::UNSUPPORTED_PURPOSE, "no purpose given"))?;
    if !entry.params.ints(tag::PURPOSE).contains(&p) {
        return Err(err(
            error::INCOMPATIBLE_PURPOSE,
            format!("purpose {p} is not authorized for this key"),
        ));
    }
    match alg {
        algorithm::AES => begin_aes(entry, key, params, p),
        algorithm::HMAC => begin_hmac(entry, key, params, p),
        algorithm::RSA => begin_rsa(backend, entry, key, params, p),
        algorithm::EC => begin_ec(entry, key, params, p),
        _ => Err(err(error::UNSUPPORTED_ALGORITHM, "unsupported algorithm")),
    }
}

fn secret(key: Private) -> KsResult<Vec<u8>> {
    match key {
        Private::Secret(s) => Ok(s),
        Private::Cng { .. } => Err(err(error::INVALID_KEY_BLOB, "not a secret key")),
    }
}

fn cng_key(key: Private) -> KsResult<(Arc<NKey>, ProviderKind)> {
    match key {
        Private::Cng { key, provider } => Ok((key, provider)),
        Private::Secret(_) => Err(err(error::INVALID_KEY_BLOB, "not a private key")),
    }
}

fn begin_aes(entry: &Entry, key: Private, params: &[KeyParam], p: i32) -> KsResult<Begun> {
    let encrypt = match p {
        purpose::ENCRYPT => true,
        purpose::DECRYPT => false,
        _ => return Err(err(error::UNSUPPORTED_PURPOSE, "AES encrypts and decrypts")),
    };
    let mode = chosen(
        entry,
        params,
        tag::BLOCK_MODE,
        error::UNSUPPORTED_BLOCK_MODE,
        error::INCOMPATIBLE_BLOCK_MODE,
        "block mode",
    )?;
    let pad_mode = params.int(tag::PADDING).unwrap_or(padding::NONE);
    if pad_mode != padding::NONE && !entry.params.ints(tag::PADDING).contains(&pad_mode) {
        return Err(err(
            error::INCOMPATIBLE_PADDING_MODE,
            "padding not authorized",
        ));
    }
    match (mode, pad_mode) {
        (block_mode::ECB | block_mode::CBC, padding::NONE | padding::PKCS7) => {}
        (block_mode::CTR | block_mode::GCM, padding::NONE) => {}
        _ => {
            return Err(err(
                error::INCOMPATIBLE_PADDING_MODE,
                "padding does not fit the block mode",
            ));
        }
    }
    let mut mac_len = 0;
    if mode == block_mode::GCM {
        let bits = params
            .int(tag::MAC_LENGTH)
            .ok_or_else(|| err(error::MISSING_MAC_LENGTH, "GCM needs a MAC length"))?;
        if bits % 8 != 0 || bits > 128 {
            return Err(err(error::UNSUPPORTED_MAC_LENGTH, "MAC length"));
        }
        let min = entry.params.int(tag::MIN_MAC_LENGTH).unwrap_or(128);
        if bits < min || bits < 96 {
            return Err(err(
                error::INVALID_MAC_LENGTH,
                "MAC length below the minimum",
            ));
        }
        mac_len = bits as usize / 8;
    }
    let iv_len = match mode {
        block_mode::ECB => 0,
        block_mode::GCM => 12,
        _ => 16,
    };
    let mut out = Vec::new();
    let iv = if iv_len == 0 {
        Vec::new()
    } else if let Some(n) = params.bytes(tag::NONCE) {
        if encrypt && !entry.params.has(tag::CALLER_NONCE) {
            return Err(err(
                error::CALLER_NONCE_PROHIBITED,
                "the key does not allow a caller nonce",
            ));
        }
        if n.len() != iv_len {
            return Err(err(error::INVALID_NONCE, "nonce length"));
        }
        n.to_vec()
    } else if encrypt {
        let n = cng::random(iv_len)?;
        out.push(KeyParam::bytes(tag::NONCE, n.clone()));
        n
    } else {
        return Err(err(error::MISSING_NONCE, "decryption needs the nonce"));
    };
    Ok(Begun {
        op: Op::Aes(AesOp {
            key: secret(key)?,
            mode,
            padding: pad_mode,
            encrypt,
            iv,
            mac_len,
            aad: Vec::new(),
            data: Vec::new(),
        }),
        out,
    })
}

fn begin_hmac(entry: &Entry, key: Private, params: &[KeyParam], p: i32) -> KsResult<Begun> {
    let sign = match p {
        purpose::SIGN => true,
        purpose::VERIFY => false,
        _ => return Err(err(error::UNSUPPORTED_PURPOSE, "HMAC signs and verifies")),
    };
    let d = entry
        .params
        .int(tag::DIGEST)
        .ok_or_else(|| err(error::INVALID_KEY_BLOB, "HMAC key without digest"))?;
    if let Some(given) = params.int(tag::DIGEST)
        && given != d
    {
        return Err(err(
            error::INCOMPATIBLE_DIGEST,
            "digest differs from the key's",
        ));
    }
    let h = hash_of(d)?.ok_or_else(|| err(error::UNSUPPORTED_DIGEST, "HMAC needs a digest"))?;
    let min_bits = entry.params.int(tag::MIN_MAC_LENGTH).unwrap_or(128) as usize;
    let mut mac_len = h.digest_len();
    if sign {
        let bits = params
            .int(tag::MAC_LENGTH)
            .ok_or_else(|| err(error::MISSING_MAC_LENGTH, "HMAC needs a MAC length"))?
            as usize;
        if !bits.is_multiple_of(8) || bits > h.digest_len() * 8 {
            return Err(err(error::UNSUPPORTED_MAC_LENGTH, "MAC length"));
        }
        if bits < min_bits {
            return Err(err(
                error::INVALID_MAC_LENGTH,
                "MAC length below the minimum",
            ));
        }
        mac_len = bits / 8;
    }
    Ok(Begun {
        op: Op::Hmac {
            mac: cng::Hasher::hmac(h, &secret(key)?)?,
            sign,
            mac_len,
            min_mac_len: min_bits / 8,
        },
        out: Vec::new(),
    })
}

fn begin_rsa(
    _backend: &Backend,
    entry: &Entry,
    key: Private,
    params: &[KeyParam],
    p: i32,
) -> KsResult<Begun> {
    let modulus_len = match &entry.public {
        Some(Public::Rsa { modulus, .. }) => modulus.len(),
        _ => return Err(err(error::INVALID_KEY_BLOB, "RSA key without modulus")),
    };
    let pad_mode = chosen(
        entry,
        params,
        tag::PADDING,
        error::UNSUPPORTED_PADDING_MODE,
        error::INCOMPATIBLE_PADDING_MODE,
        "padding",
    )?;
    let (key, provider) = cng_key(key)?;
    let tpm = provider == ProviderKind::Platform;
    match p {
        purpose::SIGN => {
            if !matches!(
                pad_mode,
                padding::NONE | padding::RSA_PKCS1_1_5_SIGN | padding::RSA_PSS
            ) {
                return Err(err(
                    error::UNSUPPORTED_PADDING_MODE,
                    "not a signature padding",
                ));
            }
            let d = chosen(
                entry,
                params,
                tag::DIGEST,
                error::UNSUPPORTED_DIGEST,
                error::INCOMPATIBLE_DIGEST,
                "digest",
            )?;
            let h = hash_of(d)?;
            if pad_mode == padding::RSA_PSS && h.is_none() {
                return Err(err(error::INCOMPATIBLE_DIGEST, "PSS needs a digest"));
            }
            if pad_mode == padding::NONE && h.is_some() {
                return Err(err(
                    error::INCOMPATIBLE_DIGEST,
                    "unpadded signatures take no digest",
                ));
            }
            if tpm && pad_mode == padding::NONE {
                return Err(err(
                    error::UNSUPPORTED_PADDING_MODE,
                    "the TPM signs padded only",
                ));
            }
            let hasher = match h {
                Some(h) => Some((h, cng::Hasher::new(h)?)),
                None => None,
            };
            Ok(Begun {
                op: Op::RsaSign {
                    key,
                    provider,
                    modulus_len,
                    hasher,
                    data: Vec::new(),
                    padding: pad_mode,
                },
                out: Vec::new(),
            })
        }
        purpose::DECRYPT => {
            if !matches!(
                pad_mode,
                padding::NONE | padding::RSA_PKCS1_1_5_ENCRYPT | padding::RSA_OAEP
            ) {
                return Err(err(
                    error::UNSUPPORTED_PADDING_MODE,
                    "not an encryption padding",
                ));
            }
            let (digest, mgf) = if pad_mode == padding::RSA_OAEP {
                let d = chosen(
                    entry,
                    params,
                    tag::DIGEST,
                    error::UNSUPPORTED_DIGEST,
                    error::INCOMPATIBLE_DIGEST,
                    "digest",
                )?;
                let h = hash_of(d)?
                    .ok_or_else(|| err(error::INCOMPATIBLE_DIGEST, "OAEP needs a digest"))?;
                let mgf_d = params.int(tag::RSA_OAEP_MGF_DIGEST).unwrap_or(digest::SHA1);
                if params.has(tag::RSA_OAEP_MGF_DIGEST)
                    && !entry.params.ints(tag::RSA_OAEP_MGF_DIGEST).contains(&mgf_d)
                {
                    return Err(err(error::INCOMPATIBLE_MGF_DIGEST, "MGF1 digest"));
                }
                let m = hash_of(mgf_d)?
                    .ok_or_else(|| err(error::UNSUPPORTED_MGF_DIGEST, "MGF1 needs a digest"))?;
                if tpm && m != h {
                    return Err(err(
                        error::UNSUPPORTED_MGF_DIGEST,
                        "the TPM uses the OAEP digest for MGF1",
                    ));
                }
                (Some(h), m)
            } else {
                (None, Hash::Sha1)
            };
            if tpm && pad_mode == padding::NONE {
                return Err(err(
                    error::UNSUPPORTED_PADDING_MODE,
                    "the TPM decrypts padded only",
                ));
            }
            Ok(Begun {
                op: Op::RsaDecrypt {
                    key,
                    provider,
                    modulus_len,
                    digest,
                    mgf,
                    data: Vec::new(),
                    padding: pad_mode,
                },
                out: Vec::new(),
            })
        }
        _ => Err(err(
            error::UNSUPPORTED_PURPOSE,
            "public-key operations are done by the framework",
        )),
    }
}

fn begin_ec(entry: &Entry, key: Private, params: &[KeyParam], p: i32) -> KsResult<Begun> {
    if p != purpose::SIGN {
        return Err(err(
            error::UNSUPPORTED_PURPOSE,
            "EC keys sign here; verification is done by the framework",
        ));
    }
    let coord_len = match &entry.public {
        Some(Public::Ec { curve, .. }) => curve.coord_len(),
        _ => return Err(err(error::INVALID_KEY_BLOB, "EC key without a point")),
    };
    let d = chosen(
        entry,
        params,
        tag::DIGEST,
        error::UNSUPPORTED_DIGEST,
        error::INCOMPATIBLE_DIGEST,
        "digest",
    )?;
    let hasher = match hash_of(d)? {
        Some(h) => Some(cng::Hasher::new(h)?),
        None => None,
    };
    let (key, provider) = cng_key(key)?;
    Ok(Begun {
        op: Op::EcSign {
            key,
            provider,
            coord_len,
            hasher,
            data: Vec::new(),
        },
        out: Vec::new(),
    })
}

fn push(buf: &mut Vec<u8>, input: &[u8]) -> KsResult<()> {
    if buf.len() + input.len() > MAX_INPUT {
        return Err(err(error::TOO_MUCH_DATA, "operation input too long"));
    }
    buf.extend_from_slice(input);
    Ok(())
}

impl Op {
    pub fn update_aad(&mut self, aad: &[u8]) -> KsResult<()> {
        match self {
            Op::Aes(a) if a.mode == block_mode::GCM => {
                if !a.data.is_empty() {
                    return Err(err(error::INVALID_ARGUMENT, "AAD after data"));
                }
                push(&mut a.aad, aad)
            }
            _ => Err(err(
                error::INVALID_ARGUMENT,
                "only GCM takes associated data",
            )),
        }
    }

    pub fn update(&mut self, input: &[u8]) -> KsResult<Vec<u8>> {
        match self {
            Op::Aes(a) => push(&mut a.data, input)?,
            Op::Hmac { mac, .. } => mac.update(input)?,
            Op::RsaSign { hasher, data, .. } => match hasher {
                Some((_, h)) => h.update(input)?,
                None => push(data, input)?,
            },
            Op::RsaDecrypt { data, .. } => push(data, input)?,
            Op::EcSign { hasher, data, .. } => match hasher {
                Some(h) => h.update(input)?,
                None => push(data, input)?,
            },
        }
        Ok(Vec::new())
    }

    pub fn finish(mut self, input: &[u8], signature: Option<&[u8]>) -> KsResult<Vec<u8>> {
        if !input.is_empty() {
            self.update(input)?;
        }
        match self {
            Op::Aes(a) => a.finish(),
            Op::Hmac {
                mac,
                sign,
                mac_len,
                min_mac_len,
            } => {
                let full = mac.finish()?;
                if sign {
                    return Ok(full[..mac_len].to_vec());
                }
                let sig = signature
                    .ok_or_else(|| err(error::VERIFICATION_FAILED, "no signature to verify"))?;
                if sig.len() < min_mac_len || sig.len() > full.len() {
                    return Err(err(error::INVALID_MAC_LENGTH, "signature length"));
                }
                let diff = full[..sig.len()]
                    .iter()
                    .zip(sig)
                    .fold(0u8, |a, (x, y)| a | (x ^ y));
                if diff != 0 {
                    return Err(err(error::VERIFICATION_FAILED, "MAC does not match"));
                }
                Ok(Vec::new())
            }
            Op::RsaSign {
                key,
                provider,
                modulus_len,
                hasher,
                data,
                padding: pad_mode,
            } => {
                let crypto = |e: cng::CngError| err(error::UNKNOWN_ERROR, e.to_string());
                match (pad_mode, hasher) {
                    (padding::RSA_PSS, Some((h, hasher))) => {
                        let m = hasher.finish()?;
                        key.rsa_sign_pss(h, &m, h.digest_len()).map_err(crypto)
                    }
                    (padding::RSA_PKCS1_1_5_SIGN, Some((h, hasher))) => {
                        let m = hasher.finish()?;
                        key.rsa_sign_pkcs1(Some(h), &m).map_err(crypto)
                    }
                    (padding::RSA_PKCS1_1_5_SIGN, None) => {
                        if data.len() + 11 > modulus_len {
                            return Err(err(error::INVALID_INPUT_LENGTH, "input too long"));
                        }
                        key.rsa_sign_pkcs1(None, &data).map_err(crypto)
                    }
                    (padding::NONE, None) => {
                        debug_assert_eq!(provider, ProviderKind::Software);
                        if data.len() > modulus_len {
                            return Err(err(error::INVALID_INPUT_LENGTH, "input too long"));
                        }
                        let m = der::left_pad(&data, modulus_len).unwrap();
                        key.rsa_private_raw(&m).map_err(|_| {
                            err(error::INVALID_ARGUMENT, "input not below the modulus")
                        })
                    }
                    _ => Err(err(error::INCOMPATIBLE_DIGEST, "padding and digest")),
                }
            }
            Op::RsaDecrypt {
                key,
                provider,
                modulus_len,
                digest,
                mgf,
                data,
                padding: pad_mode,
            } => {
                if data.len() > modulus_len {
                    return Err(err(error::INVALID_INPUT_LENGTH, "ciphertext too long"));
                }
                let c = der::left_pad(&data, modulus_len).unwrap();
                let bad = |_| err(error::INVALID_ARGUMENT, "decryption failed (padding)");
                if provider == ProviderKind::Platform {
                    return match pad_mode {
                        padding::RSA_OAEP => key.rsa_decrypt_oaep(digest.unwrap(), &c).map_err(bad),
                        _ => key.rsa_decrypt_pkcs1(&c).map_err(bad),
                    };
                }
                let em = key.rsa_private_raw(&c).map_err(|_| {
                    err(error::INVALID_ARGUMENT, "ciphertext not below the modulus")
                })?;
                match pad_mode {
                    padding::RSA_OAEP => pad::oaep_decode(digest.unwrap(), mgf, &em)
                        .map_err(|_| err(error::INVALID_ARGUMENT, "OAEP decoding failed")),
                    padding::RSA_PKCS1_1_5_ENCRYPT => pad::pkcs1_encrypt_decode(&em)
                        .map_err(|_| err(error::INVALID_ARGUMENT, "PKCS#1 decoding failed")),
                    _ => Ok(em),
                }
            }
            Op::EcSign {
                key,
                provider,
                coord_len,
                hasher,
                data,
            } => {
                let digest = match hasher {
                    Some(h) => h.finish()?,
                    None => {
                        // Digest NONE: the leftmost bytes, as ECDSA
                        // truncates a long hash; a short input is the same
                        // integer left-padded.
                        let mut d = data;
                        d.truncate(coord_len);
                        if provider == ProviderKind::Platform {
                            d = der::left_pad(&d, coord_len).unwrap();
                        }
                        d
                    }
                };
                let rs = key
                    .ecdsa_sign(&digest)
                    .map_err(|e| err(error::UNKNOWN_ERROR, e.to_string()))?;
                Ok(der::ecdsa_sig_to_der(&rs))
            }
        }
    }
}

fn pkcs7_pad(mut d: Vec<u8>) -> Vec<u8> {
    let n = 16 - d.len() % 16;
    d.extend(std::iter::repeat_n(n as u8, n));
    d
}

fn pkcs7_unpad(mut d: Vec<u8>) -> KsResult<Vec<u8>> {
    let bad = || err(error::INVALID_ARGUMENT, "bad PKCS#7 padding");
    let n = *d.last().ok_or_else(bad)? as usize;
    if n == 0 || n > 16 || n > d.len() || d[d.len() - n..].iter().any(|&b| b as usize != n) {
        return Err(bad());
    }
    d.truncate(d.len() - n);
    Ok(d)
}

impl AesOp {
    fn finish(self) -> KsResult<Vec<u8>> {
        let crypto = |e: cng::CngError| err(error::UNKNOWN_ERROR, e.to_string());
        match self.mode {
            block_mode::GCM => {
                if self.encrypt {
                    let (mut ct, tag) = cng::aes_gcm_encrypt(
                        &self.key,
                        &self.iv,
                        &self.aad,
                        &self.data,
                        self.mac_len,
                    )
                    .map_err(crypto)?;
                    ct.extend_from_slice(&tag);
                    Ok(ct)
                } else {
                    if self.data.len() < self.mac_len {
                        return Err(err(
                            error::VERIFICATION_FAILED,
                            "input shorter than the tag",
                        ));
                    }
                    let (ct, tag) = self.data.split_at(self.data.len() - self.mac_len);
                    cng::aes_gcm_decrypt(&self.key, &self.iv, &self.aad, ct, tag)
                        .map_err(|_| err(error::VERIFICATION_FAILED, "GCM tag does not verify"))
                }
            }
            block_mode::CTR => {
                let blocks = self.data.len().div_ceil(16);
                let mut counter = u128::from_be_bytes(self.iv[..16].try_into().unwrap());
                let mut ctrs = Vec::with_capacity(blocks * 16);
                for _ in 0..blocks {
                    ctrs.extend_from_slice(&counter.to_be_bytes());
                    counter = counter.wrapping_add(1);
                }
                let stream = cng::aes_ecb(&self.key, &ctrs, true).map_err(crypto)?;
                Ok(self.data.iter().zip(stream).map(|(a, b)| a ^ b).collect())
            }
            _ => {
                let pkcs7 = self.padding == padding::PKCS7;
                let input = if self.encrypt && pkcs7 {
                    pkcs7_pad(self.data)
                } else {
                    self.data
                };
                if input.len() % 16 != 0 {
                    return Err(err(
                        error::INVALID_INPUT_LENGTH,
                        "input is not a multiple of the block size",
                    ));
                }
                let out = if self.mode == block_mode::CBC {
                    let iv: [u8; 16] = self.iv[..16].try_into().unwrap();
                    cng::aes_cbc(&self.key, &iv, &input, self.encrypt)
                } else {
                    cng::aes_ecb(&self.key, &input, self.encrypt)
                }
                .map_err(crypto)?;
                if !self.encrypt && pkcs7 {
                    pkcs7_unpad(out)
                } else {
                    Ok(out)
                }
            }
        }
    }
}
