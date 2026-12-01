//! Android Keystore for Andruna (ADR 0091).
//!
//! Apps use the Android Keystore through the framework's AndroidKeyStore
//! provider, which calls keystore2 (`IKeystoreService`,
//! `IKeystoreSecurityLevel`, `IKeystoreOperation`) with KeyMint's
//! parameters. In Andruna the system server's keystore service forwards
//! those calls to sysd ([`wire`]), and this crate does the work there:
//!
//! - **Private keys** (RSA, EC) are created non-exportable in the TPM
//!   through CNG's Microsoft Platform Crypto Provider when the TPM can do
//!   everything the key's authorizations allow (RSA-2048 with padded
//!   operations, P-256 and P-384), and otherwise in the Microsoft Software
//!   Key Storage Provider, whose keys are encrypted with DPAPI. Each key
//!   reports where it is: `TRUSTED_ENVIRONMENT` for TPM keys, `SOFTWARE`
//!   for the rest.
//! - **Secret keys** (AES, HMAC) are random bytes kept in the keystore's
//!   files, which are encrypted with a store key that only the TPM (or,
//!   without a TPM, DPAPI) can unwrap ([`backend`], [`store`]). Their
//!   operations run in sysd; they report `SOFTWARE`.
//! - **Authorizations** (purposes, digests, paddings, block modes, MAC
//!   lengths, nonces, validity dates, usage limits) are enforced by sysd
//!   as keystore2 and KeyMint do, with KeyMint's error codes ([`params`]).
//! - **Namespaces** are per package; the caller's package comes from its
//!   identity, never from the request ([`keystore`]).
//! - **No attestation**: generation with an attestation challenge fails
//!   with `ATTESTATION_KEYS_NOT_PROVISIONED`; certificates are self-signed
//!   (or unsigned for keys that cannot sign) and carry no attestation
//!   extension ([`cert`]).
//!
//! Every `unsafe` block is in [`cng`].

pub mod backend;
pub mod cert;
pub mod cng;
pub mod der;
pub mod keystore;
pub mod ops;
pub mod pad;
pub mod params;
pub mod ser;
pub mod store;
pub mod wire;

pub use backend::{BackendInfo, Choice, OpenError};
pub use keystore::{KeyRef, Keystore, Metadata, Started};
pub use params::{KeyParam, KsError, KsResult, Value};
