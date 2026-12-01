//! CNG wrappers: key storage providers (NCrypt) for private keys, and the
//! primitives (BCrypt) for hashing, HMAC, AES and public-key operations.
//! All `unsafe` code of the crate is in this module.
//!
//! Private keys live in a key storage provider: the Microsoft Platform
//! Crypto Provider (the TPM) or the Microsoft Software Key Storage Provider
//! (keys in the user profile, encrypted with DPAPI). They are created as
//! persisted, non-exportable keys; the only private-key operations used
//! are the raw RSA private operation and ECDSA signing, and the padding
//! schemes are applied in [`crate::pad`], so both providers behave the
//! same.

use std::ffi::c_void;

use windows::Win32::Foundation::{NTE_BAD_KEYSET, NTE_NO_MORE_ITEMS, NTSTATUS};
use windows::Win32::Security::Cryptography::{
    BCRYPT_AES_CBC_ALG_HANDLE, BCRYPT_AES_ECB_ALG_HANDLE, BCRYPT_AES_GCM_ALG_HANDLE,
    BCRYPT_ALG_HANDLE, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO,
    BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION, BCRYPT_ECCKEY_BLOB, BCRYPT_ECCPUBLIC_BLOB,
    BCRYPT_ECDSA_P256_ALG_HANDLE, BCRYPT_ECDSA_P384_ALG_HANDLE, BCRYPT_ECDSA_P521_ALG_HANDLE,
    BCRYPT_FLAGS, BCRYPT_HASH_HANDLE, BCRYPT_HMAC_SHA1_ALG_HANDLE, BCRYPT_HMAC_SHA256_ALG_HANDLE,
    BCRYPT_HMAC_SHA384_ALG_HANDLE, BCRYPT_HMAC_SHA512_ALG_HANDLE, BCRYPT_KEY_HANDLE,
    BCRYPT_MD5_ALG_HANDLE, BCRYPT_PAD_NONE, BCRYPT_RSA_ALG_HANDLE, BCRYPT_RSAKEY_BLOB,
    BCRYPT_RSAPUBLIC_BLOB, BCRYPT_RSAPUBLIC_MAGIC, BCRYPT_SHA1_ALG_HANDLE,
    BCRYPT_SHA256_ALG_HANDLE, BCRYPT_SHA384_ALG_HANDLE, BCRYPT_SHA512_ALG_HANDLE,
    BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptCreateHash, BCryptDecrypt, BCryptDestroyHash,
    BCryptDestroyKey, BCryptEncrypt, BCryptFinishHash, BCryptGenRandom, BCryptGenerateSymmetricKey,
    BCryptHashData, BCryptImportKeyPair, BCryptVerifySignature, CERT_KEY_SPEC,
    MS_KEY_STORAGE_PROVIDER, MS_PLATFORM_CRYPTO_PROVIDER, NCRYPT_ALLOW_ALL_USAGES,
    NCRYPT_ECDSA_P256_ALGORITHM, NCRYPT_ECDSA_P384_ALGORITHM, NCRYPT_ECDSA_P521_ALGORITHM,
    NCRYPT_EXPORT_POLICY_PROPERTY, NCRYPT_FLAGS, NCRYPT_HANDLE, NCRYPT_KEY_HANDLE,
    NCRYPT_KEY_USAGE_PROPERTY, NCRYPT_LENGTH_PROPERTY, NCRYPT_NO_PADDING_FLAG,
    NCRYPT_PCP_PLATFORM_TYPE_PROPERTY, NCRYPT_PROV_HANDLE, NCRYPT_RSA_ALGORITHM,
    NCRYPT_SILENT_FLAG, NCryptCreatePersistedKey, NCryptDecrypt, NCryptDeleteKey, NCryptEnumKeys,
    NCryptExportKey, NCryptFinalizeKey, NCryptFreeBuffer, NCryptFreeObject, NCryptGetProperty,
    NCryptImportKey, NCryptKeyName, NCryptOpenKey, NCryptOpenStorageProvider, NCryptSetProperty,
    NCryptSignHash,
};
use windows::Win32::Security::Cryptography::{
    BCRYPT_MD5_ALGORITHM, BCRYPT_OAEP_PADDING_INFO, BCRYPT_PKCS1_PADDING_INFO,
    BCRYPT_PSS_PADDING_INFO, BCRYPT_SHA1_ALGORITHM, BCRYPT_SHA256_ALGORITHM,
    BCRYPT_SHA384_ALGORITHM, BCRYPT_SHA512_ALGORITHM, NCRYPT_PAD_OAEP_FLAG, NCRYPT_PAD_PKCS1_FLAG,
    NCRYPT_PAD_PSS_FLAG,
};
use windows::Win32::Security::OBJECT_SECURITY_INFORMATION;
use windows::core::{HSTRING, PCWSTR};

/// A CNG failure: the HRESULT or NTSTATUS and what was being done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CngError {
    pub code: i32,
    pub what: &'static str,
}

impl std::fmt::Display for CngError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} failed: 0x{:08X}", self.what, self.code as u32)
    }
}

impl std::error::Error for CngError {}

impl CngError {
    /// The key does not exist in the provider (`NTE_BAD_KEYSET`).
    pub fn is_missing_key(&self) -> bool {
        self.code == NTE_BAD_KEYSET.0
    }
}

pub type Result<T> = std::result::Result<T, CngError>;

fn hr(what: &'static str) -> impl Fn(windows::core::Error) -> CngError {
    move |e| CngError {
        code: e.code().0,
        what,
    }
}

fn nt(s: NTSTATUS, what: &'static str) -> Result<()> {
    if s.0 >= 0 {
        Ok(())
    } else {
        Err(CngError { code: s.0, what })
    }
}

/// `n` bytes from the system's preferred random generator.
pub fn random(n: usize) -> Result<Vec<u8>> {
    let mut b = vec![0u8; n];
    // SAFETY: the buffer is live and writable for its whole length.
    let s = unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    nt(s, "BCryptGenRandom")?;
    Ok(b)
}

/// The hash functions CNG offers for KeyMint digests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hash {
    Md5,
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

impl Hash {
    pub fn digest_len(self) -> usize {
        match self {
            Self::Md5 => 16,
            Self::Sha1 => 20,
            Self::Sha256 => 32,
            Self::Sha384 => 48,
            Self::Sha512 => 64,
        }
    }

    /// The input block size (for HMAC key handling).
    pub fn block_len(self) -> usize {
        match self {
            Self::Sha384 | Self::Sha512 => 128,
            _ => 64,
        }
    }

    fn alg(self) -> BCRYPT_ALG_HANDLE {
        match self {
            Self::Md5 => BCRYPT_MD5_ALG_HANDLE,
            Self::Sha1 => BCRYPT_SHA1_ALG_HANDLE,
            Self::Sha256 => BCRYPT_SHA256_ALG_HANDLE,
            Self::Sha384 => BCRYPT_SHA384_ALG_HANDLE,
            Self::Sha512 => BCRYPT_SHA512_ALG_HANDLE,
        }
    }

    fn hmac_alg(self) -> Option<BCRYPT_ALG_HANDLE> {
        Some(match self {
            Self::Md5 => return None,
            Self::Sha1 => BCRYPT_HMAC_SHA1_ALG_HANDLE,
            Self::Sha256 => BCRYPT_HMAC_SHA256_ALG_HANDLE,
            Self::Sha384 => BCRYPT_HMAC_SHA384_ALG_HANDLE,
            Self::Sha512 => BCRYPT_HMAC_SHA512_ALG_HANDLE,
        })
    }
}

/// A running hash or HMAC.
pub struct Hasher {
    h: BCRYPT_HASH_HANDLE,
    len: usize,
}

// SAFETY: a CNG hash object may be used from any thread as long as calls
// are not concurrent; `Hasher` is used through `&mut self` only.
unsafe impl Send for Hasher {}

impl Hasher {
    pub fn new(hash: Hash) -> Result<Self> {
        Self::create(hash.alg(), None, hash.digest_len())
    }

    /// HMAC with `key` (any length; CNG hashes long keys as RFC 2104 says).
    pub fn hmac(hash: Hash, key: &[u8]) -> Result<Self> {
        let alg = hash.hmac_alg().ok_or(CngError {
            code: 0,
            what: "HMAC-MD5",
        })?;
        Self::create(alg, Some(key), hash.digest_len())
    }

    fn create(alg: BCRYPT_ALG_HANDLE, secret: Option<&[u8]>, len: usize) -> Result<Self> {
        let mut h = BCRYPT_HASH_HANDLE::default();
        // SAFETY: `h` is an out-pointer to a live local; CNG allocates the
        // hash object itself when no buffer is given; the secret is read
        // during the call only.
        let s = unsafe { BCryptCreateHash(alg, &mut h, None, secret, 0) };
        nt(s, "BCryptCreateHash")?;
        Ok(Self { h, len })
    }

    pub fn update(&mut self, data: &[u8]) -> Result<()> {
        // SAFETY: `self.h` is a live hash object; the input is read during
        // the call only.
        let s = unsafe { BCryptHashData(self.h, data, 0) };
        nt(s, "BCryptHashData")
    }

    pub fn finish(self) -> Result<Vec<u8>> {
        let mut out = vec![0u8; self.len];
        // SAFETY: the output buffer has the hash length; the object is
        // destroyed by Drop afterwards.
        let s = unsafe { BCryptFinishHash(self.h, &mut out, 0) };
        nt(s, "BCryptFinishHash")?;
        Ok(out)
    }
}

impl Drop for Hasher {
    fn drop(&mut self) {
        // SAFETY: the handle came from BCryptCreateHash and is not used
        // after this.
        unsafe {
            let _ = BCryptDestroyHash(self.h);
        }
    }
}

/// The hash of `data`.
pub fn digest(hash: Hash, data: &[u8]) -> Result<Vec<u8>> {
    let mut h = Hasher::new(hash)?;
    h.update(data)?;
    h.finish()
}

/// A BCrypt key object, destroyed on drop.
struct BKey(BCRYPT_KEY_HANDLE);

impl Drop for BKey {
    fn drop(&mut self) {
        // SAFETY: the handle came from BCryptGenerateSymmetricKey or
        // BCryptImportKeyPair and is not used after this.
        unsafe {
            let _ = BCryptDestroyKey(self.0);
        }
    }
}

fn sym_key(alg: BCRYPT_ALG_HANDLE, secret: &[u8]) -> Result<BKey> {
    let mut k = BCRYPT_KEY_HANDLE::default();
    // SAFETY: out-pointer to a live local; CNG copies the secret.
    let s = unsafe { BCryptGenerateSymmetricKey(alg, &mut k, None, secret, 0) };
    nt(s, "BCryptGenerateSymmetricKey")?;
    Ok(BKey(k))
}

/// AES in ECB mode on whole blocks (no padding).
pub fn aes_ecb(key: &[u8], data: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    let k = sym_key(BCRYPT_AES_ECB_ALG_HANDLE, key)?;
    crypt(&k, data, None, None, encrypt, "AES-ECB")
}

/// AES in CBC mode on whole blocks (no padding).
pub fn aes_cbc(key: &[u8], iv: &[u8; 16], data: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    let k = sym_key(BCRYPT_AES_CBC_ALG_HANDLE, key)?;
    let mut iv = *iv;
    crypt(&k, data, None, Some(&mut iv), encrypt, "AES-CBC")
}

fn crypt(
    k: &BKey,
    data: &[u8],
    info: Option<*const c_void>,
    iv: Option<&mut [u8]>,
    encrypt: bool,
    what: &'static str,
) -> Result<Vec<u8>> {
    let mut out = vec![0u8; data.len()];
    let mut n = 0u32;
    let input = (!data.is_empty()).then_some(data);
    let output = (!out.is_empty()).then_some(&mut out[..]);
    // SAFETY: input, output and IV are live buffers of their lengths; the
    // padding info, when given, points to a structure that outlives the
    // call (the caller's local).
    let s = unsafe {
        if encrypt {
            BCryptEncrypt(k.0, input, info, iv, output, &mut n, BCRYPT_FLAGS(0))
        } else {
            BCryptDecrypt(k.0, input, info, iv, output, &mut n, BCRYPT_FLAGS(0))
        }
    };
    nt(s, what)?;
    out.truncate(n as usize);
    Ok(out)
}

fn gcm_info(nonce: &[u8], aad: &[u8], tag: &mut [u8]) -> BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
    BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
        cbSize: std::mem::size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
        dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
        pbNonce: nonce.as_ptr().cast_mut(),
        cbNonce: nonce.len() as u32,
        pbAuthData: if aad.is_empty() {
            std::ptr::null_mut()
        } else {
            aad.as_ptr().cast_mut()
        },
        cbAuthData: aad.len() as u32,
        pbTag: tag.as_mut_ptr(),
        cbTag: tag.len() as u32,
        ..Default::default()
    }
}

/// AES-GCM encryption: ciphertext and a tag of `tag_len` bytes.
pub fn aes_gcm_encrypt(
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    data: &[u8],
    tag_len: usize,
) -> Result<(Vec<u8>, Vec<u8>)> {
    let k = sym_key(BCRYPT_AES_GCM_ALG_HANDLE, key)?;
    let mut tag = vec![0u8; tag_len];
    let info = gcm_info(nonce, aad, &mut tag);
    let ct = crypt(
        &k,
        data,
        Some(std::ptr::from_ref(&info).cast()),
        None,
        true,
        "AES-GCM encrypt",
    )?;
    Ok((ct, tag))
}

/// AES-GCM decryption; `Err` with `STATUS_AUTH_TAG_MISMATCH` when the tag
/// does not verify.
pub fn aes_gcm_decrypt(
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    data: &[u8],
    tag: &[u8],
) -> Result<Vec<u8>> {
    let k = sym_key(BCRYPT_AES_GCM_ALG_HANDLE, key)?;
    let mut tag = tag.to_vec();
    let info = gcm_info(nonce, aad, &mut tag);
    crypt(
        &k,
        data,
        Some(std::ptr::from_ref(&info).cast()),
        None,
        false,
        "AES-GCM decrypt",
    )
}

/// The raw RSA public operation `m^e mod n` (inputs and output as long as
/// the modulus, big-endian).
pub fn rsa_public_raw(modulus: &[u8], exponent: &[u8], input: &[u8]) -> Result<Vec<u8>> {
    let mut blob = Vec::new();
    let head = BCRYPT_RSAKEY_BLOB {
        Magic: BCRYPT_RSAPUBLIC_MAGIC,
        BitLength: (modulus.len() * 8) as u32,
        cbPublicExp: exponent.len() as u32,
        cbModulus: modulus.len() as u32,
        cbPrime1: 0,
        cbPrime2: 0,
    };
    for v in [
        head.Magic.0,
        head.BitLength,
        head.cbPublicExp,
        head.cbModulus,
        0,
        0,
    ] {
        blob.extend_from_slice(&v.to_le_bytes());
    }
    blob.extend_from_slice(exponent);
    blob.extend_from_slice(modulus);
    let mut k = BCRYPT_KEY_HANDLE::default();
    // SAFETY: out-pointer to a live local; the blob is read during the
    // call only.
    let s = unsafe {
        BCryptImportKeyPair(
            BCRYPT_RSA_ALG_HANDLE,
            None,
            BCRYPT_RSAPUBLIC_BLOB,
            &mut k,
            &blob,
            0,
        )
    };
    nt(s, "BCryptImportKeyPair(RSA)")?;
    let k = BKey(k);
    let mut out = vec![0u8; modulus.len()];
    let mut n = 0u32;
    // SAFETY: input and output are live buffers; no padding info.
    let s = unsafe {
        BCryptEncrypt(
            k.0,
            Some(input),
            None,
            None,
            Some(&mut out),
            &mut n,
            BCRYPT_PAD_NONE,
        )
    };
    nt(s, "BCryptEncrypt(RSA raw)")?;
    out.truncate(n as usize);
    Ok(out)
}

/// The NIST curves CNG offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    P256,
    P384,
    P521,
}

impl Curve {
    /// Bytes of one coordinate.
    pub fn coord_len(self) -> usize {
        match self {
            Self::P256 => 32,
            Self::P384 => 48,
            Self::P521 => 66,
        }
    }

    pub fn bits(self) -> u32 {
        match self {
            Self::P256 => 256,
            Self::P384 => 384,
            Self::P521 => 521,
        }
    }

    fn ncrypt_alg(self) -> PCWSTR {
        match self {
            Self::P256 => NCRYPT_ECDSA_P256_ALGORITHM,
            Self::P384 => NCRYPT_ECDSA_P384_ALGORITHM,
            Self::P521 => NCRYPT_ECDSA_P521_ALGORITHM,
        }
    }

    fn bcrypt_alg(self) -> BCRYPT_ALG_HANDLE {
        match self {
            Self::P256 => BCRYPT_ECDSA_P256_ALG_HANDLE,
            Self::P384 => BCRYPT_ECDSA_P384_ALG_HANDLE,
            Self::P521 => BCRYPT_ECDSA_P521_ALG_HANDLE,
        }
    }

    /// `BCRYPT_ECDSA_PUBLIC_P*_MAGIC`.
    fn public_magic(self) -> u32 {
        match self {
            Self::P256 => 0x3153_4345,
            Self::P384 => 0x3353_4345,
            Self::P521 => 0x3553_4345,
        }
    }

    /// `BCRYPT_ECDSA_PRIVATE_P*_MAGIC`.
    fn private_magic(self) -> u32 {
        match self {
            Self::P256 => 0x3253_4345,
            Self::P384 => 0x3453_4345,
            Self::P521 => 0x3653_4345,
        }
    }
}

/// Verifies an ECDSA signature (`r || s`, each a coordinate long) over
/// `hash` with the public point `x`, `y`.
pub fn ecdsa_verify(curve: Curve, x: &[u8], y: &[u8], hash: &[u8], rs: &[u8]) -> Result<bool> {
    let mut blob = Vec::new();
    blob.extend_from_slice(&curve.public_magic().to_le_bytes());
    blob.extend_from_slice(&(curve.coord_len() as u32).to_le_bytes());
    blob.extend_from_slice(x);
    blob.extend_from_slice(y);
    let mut k = BCRYPT_KEY_HANDLE::default();
    // SAFETY: out-pointer to a live local; the blob is read during the
    // call only.
    let s = unsafe {
        BCryptImportKeyPair(
            curve.bcrypt_alg(),
            None,
            BCRYPT_ECCPUBLIC_BLOB,
            &mut k,
            &blob,
            0,
        )
    };
    nt(s, "BCryptImportKeyPair(EC)")?;
    let k = BKey(k);
    // SAFETY: hash and signature are live buffers read during the call.
    let s = unsafe { BCryptVerifySignature(k.0, None, hash, rs, BCRYPT_FLAGS(0)) };
    Ok(s.0 >= 0)
}

/// A key storage provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
    /// Microsoft Platform Crypto Provider: keys in the TPM.
    Platform,
    /// Microsoft Software Key Storage Provider: keys in the user profile,
    /// encrypted with DPAPI.
    Software,
}

/// An open key storage provider.
pub struct Provider {
    h: NCRYPT_PROV_HANDLE,
    kind: ProviderKind,
}

// SAFETY: NCrypt provider handles may be used from any thread.
unsafe impl Send for Provider {}
// SAFETY: as above; NCrypt serializes access to its handles internally.
unsafe impl Sync for Provider {}

impl Drop for Provider {
    fn drop(&mut self) {
        // SAFETY: the handle came from NCryptOpenStorageProvider and is not
        // used after this.
        unsafe {
            let _ = NCryptFreeObject(NCRYPT_HANDLE(self.h.0));
        }
    }
}

/// What kind of private key to create.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAlg {
    Rsa(u32),
    Ec(Curve),
}

/// A persisted key in a provider, closed on drop.
pub struct NKey {
    h: NCRYPT_KEY_HANDLE,
}

// SAFETY: NCrypt key handles may be used from any thread.
unsafe impl Send for NKey {}
// SAFETY: as above.
unsafe impl Sync for NKey {}

impl Drop for NKey {
    fn drop(&mut self) {
        if self.h.0 != 0 {
            // SAFETY: the handle came from NCrypt and is not used after
            // this.
            unsafe {
                let _ = NCryptFreeObject(NCRYPT_HANDLE(self.h.0));
            }
        }
    }
}

fn get_property(h: NCRYPT_HANDLE, name: PCWSTR) -> Result<Vec<u8>> {
    let mut n = 0u32;
    // SAFETY: size query with no output buffer.
    unsafe {
        NCryptGetProperty(h, name, None, &mut n, OBJECT_SECURITY_INFORMATION(0))
            .map_err(hr("NCryptGetProperty"))?;
    }
    let mut b = vec![0u8; n as usize];
    // SAFETY: the buffer has the size the provider asked for.
    unsafe {
        NCryptGetProperty(
            h,
            name,
            Some(&mut b),
            &mut n,
            OBJECT_SECURITY_INFORMATION(0),
        )
        .map_err(hr("NCryptGetProperty"))?;
    }
    b.truncate(n as usize);
    Ok(b)
}

fn wide_to_string(b: &[u8]) -> String {
    let w: Vec<u16> = b
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&c| c != 0)
        .collect();
    String::from_utf16_lossy(&w)
}

impl Provider {
    pub fn open(kind: ProviderKind) -> Result<Self> {
        let name = match kind {
            ProviderKind::Platform => MS_PLATFORM_CRYPTO_PROVIDER,
            ProviderKind::Software => MS_KEY_STORAGE_PROVIDER,
        };
        let mut h = NCRYPT_PROV_HANDLE::default();
        // SAFETY: out-pointer to a live local; static provider name.
        unsafe { NCryptOpenStorageProvider(&mut h, name, 0) }
            .map_err(hr("NCryptOpenStorageProvider"))?;
        Ok(Self { h, kind })
    }

    pub fn kind(&self) -> ProviderKind {
        self.kind
    }

    /// The platform description of the Platform Crypto Provider (for
    /// example `TPM-Version:2.0 -Level:0-Revision:1.59-...`).
    pub fn platform_type(&self) -> Option<String> {
        get_property(NCRYPT_HANDLE(self.h.0), NCRYPT_PCP_PLATFORM_TYPE_PROPERTY)
            .ok()
            .map(|b| wide_to_string(&b))
    }

    /// Creates a persisted, non-exportable key named `name` usable for
    /// signing and decryption.
    pub fn create_key(&self, name: &str, alg: KeyAlg) -> Result<NKey> {
        let mut h = NCRYPT_KEY_HANDLE::default();
        let id = match alg {
            KeyAlg::Rsa(_) => NCRYPT_RSA_ALGORITHM,
            KeyAlg::Ec(c) => c.ncrypt_alg(),
        };
        let n = HSTRING::from(name);
        // SAFETY: out-pointer to a live local; both strings are
        // NUL-terminated and live during the call.
        unsafe {
            NCryptCreatePersistedKey(self.h, &mut h, id, &n, CERT_KEY_SPEC(0), NCRYPT_FLAGS(0))
        }
        .map_err(hr("NCryptCreatePersistedKey"))?;
        let key = NKey { h };
        key.set_u32(NCRYPT_EXPORT_POLICY_PROPERTY, 0)?;
        if let KeyAlg::Rsa(bits) = alg {
            key.set_u32(NCRYPT_LENGTH_PROPERTY, bits)?;
            // Signing and decryption; ECDSA keys sign only (the default).
            key.set_u32(NCRYPT_KEY_USAGE_PROPERTY, NCRYPT_ALLOW_ALL_USAGES)?;
        }
        // SAFETY: the key handle is live and not yet finalized.
        unsafe { NCryptFinalizeKey(key.h, NCRYPT_SILENT_FLAG) }.map_err(hr("NCryptFinalizeKey"))?;
        Ok(key)
    }

    /// Imports a private key as a persisted, non-exportable key named
    /// `name`. `blob` is a `BCRYPT_RSAPRIVATE_BLOB` or a
    /// `BCRYPT_ECCPRIVATE_BLOB` ([`rsa_private_blob`], [`ec_private_blob`]).
    pub fn import_key(&self, name: &str, rsa: bool, blob: &[u8]) -> Result<NKey> {
        use windows::Win32::Security::Cryptography::{
            BCRYPT_ECCPRIVATE_BLOB, BCRYPT_RSAPRIVATE_BLOB, BCryptBuffer, BCryptBufferDesc,
            NCRYPT_DO_NOT_FINALIZE_FLAG, NCRYPTBUFFER_PKCS_KEY_NAME,
        };
        let mut wname: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let mut buf = BCryptBuffer {
            cbBuffer: (wname.len() * 2) as u32,
            BufferType: NCRYPTBUFFER_PKCS_KEY_NAME,
            pvBuffer: wname.as_mut_ptr().cast(),
        };
        let desc = BCryptBufferDesc {
            ulVersion: 0,
            cBuffers: 1,
            pBuffers: &mut buf,
        };
        let kind = if rsa {
            BCRYPT_RSAPRIVATE_BLOB
        } else {
            BCRYPT_ECCPRIVATE_BLOB
        };
        let mut h = NCRYPT_KEY_HANDLE::default();
        // SAFETY: the parameter list points to `buf`, which points to
        // `wname`; both outlive the call; the blob is read during the call.
        unsafe {
            NCryptImportKey(
                self.h,
                None,
                kind,
                Some(&desc),
                &mut h,
                blob,
                NCRYPT_FLAGS(NCRYPT_DO_NOT_FINALIZE_FLAG),
            )
        }
        .map_err(hr("NCryptImportKey"))?;
        let key = NKey { h };
        key.set_u32(NCRYPT_EXPORT_POLICY_PROPERTY, 0)?;
        if rsa {
            key.set_u32(NCRYPT_KEY_USAGE_PROPERTY, NCRYPT_ALLOW_ALL_USAGES)?;
        }
        // SAFETY: the key handle is live and not yet finalized.
        unsafe { NCryptFinalizeKey(key.h, NCRYPT_SILENT_FLAG) }.map_err(hr("NCryptFinalizeKey"))?;
        Ok(key)
    }

    /// Opens the persisted key `name`.
    pub fn open_key(&self, name: &str) -> Result<NKey> {
        let mut h = NCRYPT_KEY_HANDLE::default();
        let n = HSTRING::from(name);
        // SAFETY: out-pointer to a live local; NUL-terminated name.
        unsafe { NCryptOpenKey(self.h, &mut h, &n, CERT_KEY_SPEC(0), NCRYPT_SILENT_FLAG) }
            .map_err(hr("NCryptOpenKey"))?;
        Ok(NKey { h })
    }

    /// The names of the current user's persisted keys in this provider.
    pub fn key_names(&self) -> Result<Vec<String>> {
        let mut names = Vec::new();
        let mut state: *mut c_void = std::ptr::null_mut();
        let r = loop {
            let mut item: *mut NCryptKeyName = std::ptr::null_mut();
            // SAFETY: out-pointers to live locals; `state` is null on the
            // first call and afterwards what the previous call returned.
            let r =
                unsafe { NCryptEnumKeys(self.h, None, &mut item, &mut state, NCRYPT_SILENT_FLAG) };
            match r {
                Ok(()) => {
                    // SAFETY: on success `item` points to a key name
                    // structure the provider allocated, whose `pszName` is
                    // a NUL-terminated string; it is freed once, here.
                    unsafe {
                        if let Ok(n) = (*item).pszName.to_string() {
                            names.push(n);
                        }
                        let _ = NCryptFreeBuffer(item.cast());
                    }
                }
                Err(e) if e.code() == NTE_NO_MORE_ITEMS => break Ok(names),
                Err(e) => break Err(hr("NCryptEnumKeys")(e)),
            }
        };
        if !state.is_null() {
            // SAFETY: the enumeration state came from NCryptEnumKeys and
            // is not used after this.
            unsafe {
                let _ = NCryptFreeBuffer(state);
            }
        }
        r
    }

    /// Deletes the persisted key `name`; a missing key is not an error.
    pub fn delete_key(&self, name: &str) -> Result<()> {
        match self.open_key(name) {
            Ok(k) => k.delete(),
            Err(e) if e.is_missing_key() => Ok(()),
            Err(e) => Err(e),
        }
    }
}

impl NKey {
    fn set_u32(&self, name: PCWSTR, v: u32) -> Result<()> {
        // SAFETY: the key handle is live; the value is read during the call.
        unsafe {
            NCryptSetProperty(
                NCRYPT_HANDLE(self.h.0),
                name,
                &v.to_le_bytes(),
                NCRYPT_FLAGS(0),
            )
        }
        .map_err(hr("NCryptSetProperty"))
    }

    /// Deletes the key from its provider.
    pub fn delete(mut self) -> Result<()> {
        let h = std::mem::take(&mut self.h);
        // SAFETY: the handle is live; NCryptDeleteKey frees it on success,
        // and `self` no longer owns it.
        let r = unsafe { NCryptDeleteKey(h, 0) }.map_err(hr("NCryptDeleteKey"));
        if r.is_err() {
            self.h = h;
        }
        r
    }

    /// Key length in bits.
    pub fn bits(&self) -> Result<u32> {
        let b = get_property(NCRYPT_HANDLE(self.h.0), NCRYPT_LENGTH_PROPERTY)?;
        Ok(u32::from_le_bytes(b[..4].try_into().map_err(|_| {
            CngError {
                code: 0,
                what: "key length",
            }
        })?))
    }

    fn export(&self, kind: PCWSTR) -> Result<Vec<u8>> {
        let mut n = 0u32;
        // SAFETY: size query with no output buffer.
        unsafe { NCryptExportKey(self.h, None, kind, None, None, &mut n, NCRYPT_FLAGS(0)) }
            .map_err(hr("NCryptExportKey"))?;
        let mut b = vec![0u8; n as usize];
        // SAFETY: the buffer has the size the provider asked for.
        unsafe {
            NCryptExportKey(
                self.h,
                None,
                kind,
                None,
                Some(&mut b),
                &mut n,
                NCRYPT_FLAGS(0),
            )
        }
        .map_err(hr("NCryptExportKey"))?;
        b.truncate(n as usize);
        Ok(b)
    }

    /// The RSA public key: (modulus, public exponent), big-endian.
    pub fn rsa_public(&self) -> Result<(Vec<u8>, Vec<u8>)> {
        let b = self.export(BCRYPT_RSAPUBLIC_BLOB)?;
        let bad = CngError {
            code: 0,
            what: "RSA public blob",
        };
        if b.len() < 24 {
            return Err(bad);
        }
        let u = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
        let (e, m) = (u(8), u(12));
        if b.len() < 24 + e + m {
            return Err(bad);
        }
        Ok((b[24 + e..24 + e + m].to_vec(), b[24..24 + e].to_vec()))
    }

    /// The EC public point: (x, y), each a coordinate long.
    pub fn ec_public(&self) -> Result<(Vec<u8>, Vec<u8>)> {
        let b = self.export(BCRYPT_ECCPUBLIC_BLOB)?;
        let head = std::mem::size_of::<BCRYPT_ECCKEY_BLOB>();
        let bad = CngError {
            code: 0,
            what: "EC public blob",
        };
        if b.len() < head {
            return Err(bad);
        }
        let n = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
        if b.len() < head + 2 * n {
            return Err(bad);
        }
        Ok((
            b[head..head + n].to_vec(),
            b[head + n..head + 2 * n].to_vec(),
        ))
    }

    /// The raw RSA private operation `c^d mod n` (input as long as the
    /// modulus, big-endian).
    pub fn rsa_private_raw(&self, input: &[u8]) -> Result<Vec<u8>> {
        let mut n = 0u32;
        let mut out = vec![0u8; input.len()];
        // SAFETY: input and output are live buffers of their lengths.
        unsafe {
            NCryptDecrypt(
                self.h,
                Some(input),
                None,
                Some(&mut out),
                &mut n,
                NCRYPT_NO_PADDING_FLAG | NCRYPT_SILENT_FLAG,
            )
        }
        .map_err(hr("NCryptDecrypt(raw)"))?;
        // A provider may drop leading zero bytes.
        let n = n as usize;
        if n < out.len() {
            out.truncate(n);
            let mut padded = vec![0u8; input.len() - n];
            padded.extend_from_slice(&out);
            out = padded;
        }
        Ok(out)
    }

    /// ECDSA over `hash`: `r || s`, each a coordinate long.
    pub fn ecdsa_sign(&self, hash: &[u8]) -> Result<Vec<u8>> {
        self.sign(None, hash, NCRYPT_SILENT_FLAG)
    }

    fn sign(
        &self,
        info: Option<*const c_void>,
        hash: &[u8],
        flags: NCRYPT_FLAGS,
    ) -> Result<Vec<u8>> {
        let mut n = 0u32;
        // SAFETY: size query; the hash is read during the call; the
        // padding info, when given, is the caller's live local.
        unsafe { NCryptSignHash(self.h, info, hash, None, &mut n, flags) }
            .map_err(hr("NCryptSignHash"))?;
        let mut sig = vec![0u8; n as usize];
        // SAFETY: the buffer has the size the provider asked for.
        unsafe { NCryptSignHash(self.h, info, hash, Some(&mut sig), &mut n, flags) }
            .map_err(hr("NCryptSignHash"))?;
        sig.truncate(n as usize);
        Ok(sig)
    }

    /// RSASSA-PKCS1-v1_5 over `hash` made with `alg` (`None`: `hash` is
    /// signed as it is, without a DigestInfo).
    pub fn rsa_sign_pkcs1(&self, alg: Option<Hash>, hash: &[u8]) -> Result<Vec<u8>> {
        let id = alg.map(hash_name).unwrap_or(PCWSTR::null());
        let info = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: id };
        self.sign(
            Some(std::ptr::from_ref(&info).cast()),
            hash,
            NCRYPT_PAD_PKCS1_FLAG | NCRYPT_SILENT_FLAG,
        )
    }

    /// RSASSA-PSS over `hash` made with `alg`, MGF1 with the same hash and
    /// a salt of `salt` bytes.
    pub fn rsa_sign_pss(&self, alg: Hash, hash: &[u8], salt: usize) -> Result<Vec<u8>> {
        let info = BCRYPT_PSS_PADDING_INFO {
            pszAlgId: hash_name(alg),
            cbSalt: salt as u32,
        };
        self.sign(
            Some(std::ptr::from_ref(&info).cast()),
            hash,
            NCRYPT_PAD_PSS_FLAG | NCRYPT_SILENT_FLAG,
        )
    }

    fn decrypt(
        &self,
        info: Option<*const c_void>,
        input: &[u8],
        flags: NCRYPT_FLAGS,
    ) -> Result<Vec<u8>> {
        let mut n = 0u32;
        let mut out = vec![0u8; input.len()];
        // SAFETY: input and output are live buffers of their lengths; the
        // padding info, when given, is the caller's live local.
        unsafe { NCryptDecrypt(self.h, Some(input), info, Some(&mut out), &mut n, flags) }
            .map_err(hr("NCryptDecrypt"))?;
        out.truncate(n as usize);
        Ok(out)
    }

    /// RSAES-PKCS1-v1_5 decryption.
    pub fn rsa_decrypt_pkcs1(&self, input: &[u8]) -> Result<Vec<u8>> {
        self.decrypt(None, input, NCRYPT_PAD_PKCS1_FLAG | NCRYPT_SILENT_FLAG)
    }

    /// RSAES-OAEP decryption with `alg` for both the label hash and MGF1,
    /// and an empty label.
    pub fn rsa_decrypt_oaep(&self, alg: Hash, input: &[u8]) -> Result<Vec<u8>> {
        let info = BCRYPT_OAEP_PADDING_INFO {
            pszAlgId: hash_name(alg),
            pbLabel: std::ptr::null_mut(),
            cbLabel: 0,
        };
        self.decrypt(
            Some(std::ptr::from_ref(&info).cast()),
            input,
            NCRYPT_PAD_OAEP_FLAG | NCRYPT_SILENT_FLAG,
        )
    }
}

fn hash_name(h: Hash) -> PCWSTR {
    match h {
        Hash::Md5 => BCRYPT_MD5_ALGORITHM,
        Hash::Sha1 => BCRYPT_SHA1_ALGORITHM,
        Hash::Sha256 => BCRYPT_SHA256_ALGORITHM,
        Hash::Sha384 => BCRYPT_SHA384_ALGORITHM,
        Hash::Sha512 => BCRYPT_SHA512_ALGORITHM,
    }
}

/// A `BCRYPT_RSAPRIVATE_BLOB` from the key's parts (big-endian).
pub fn rsa_private_blob(modulus: &[u8], exponent: &[u8], p: &[u8], q: &[u8]) -> Vec<u8> {
    use windows::Win32::Security::Cryptography::BCRYPT_RSAPRIVATE_MAGIC;
    let mut b = Vec::new();
    for v in [
        BCRYPT_RSAPRIVATE_MAGIC.0,
        (modulus.len() * 8) as u32,
        exponent.len() as u32,
        modulus.len() as u32,
        p.len() as u32,
        q.len() as u32,
    ] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(exponent);
    b.extend_from_slice(modulus);
    b.extend_from_slice(p);
    b.extend_from_slice(q);
    b
}

/// A `BCRYPT_ECCPRIVATE_BLOB` (`x`, `y`, `d`, each a coordinate long).
pub fn ec_private_blob(curve: Curve, x: &[u8], y: &[u8], d: &[u8]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&curve.private_magic().to_le_bytes());
    b.extend_from_slice(&(curve.coord_len() as u32).to_le_bytes());
    b.extend_from_slice(x);
    b.extend_from_slice(y);
    b.extend_from_slice(d);
    b
}
