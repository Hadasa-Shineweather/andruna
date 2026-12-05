//! The keystore's messages on the broker channel (ADR 0091): the system
//! server's keystore service (`IKeystoreService`, `IKeystoreSecurityLevel`,
//! `IKeystoreOperation`) sends a [`Request`] for each Binder call of an
//! app, inside a broker `KeystoreCall` that names the app; sysd answers
//! with a [`Response`].
//!
//! Encoding (little-endian, as `andruna_ipc::broker`): a `u8` kind and the
//! fields in order; strings and byte strings `u32` length and bytes;
//! options a `u8` flag and the value; lists `u32` count and items. A key
//! reference is `u8` 0 and an alias, or `u8` 1 and a key id (`i64`). A key
//! parameter is its `i32` tag and a value whose form the tag type gives:
//! `i32` for ENUM, ENUM_REP, UINT, UINT_REP; `i64` for ULONG, ULONG_REP,
//! DATE; nothing for BOOL; a byte string for BYTES and BIGNUM.
//!
//! An error carries an `i32` code the framework throws as
//! `ServiceSpecificException`: a KeyMint `ErrorCode` (negative) or a
//! keystore2 `ResponseCode` (positive), as keystore2 does.

use crate::keystore::{KeyRef, Keystore, Metadata, Started};
use crate::params::{KeyParam, KsError, error};
use crate::ser::{R, Truncated, W};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// `IKeystoreService.getKeyEntry`.
    GetKeyEntry { key: KeyRef },
    /// `IKeystoreService.updateSubcomponent`.
    UpdateSubcomponent {
        key: KeyRef,
        cert: Option<Vec<u8>>,
        chain: Option<Vec<u8>>,
    },
    /// `listEntriesBatched` (and `listEntries` with no start).
    List { start_past: Option<String> },
    /// `getNumberOfEntries`.
    Count,
    /// `IKeystoreService.deleteKey` and `IKeystoreSecurityLevel.deleteKey`.
    Delete { key: KeyRef },
    /// `IKeystoreSecurityLevel.generateKey`.
    Generate {
        alias: String,
        attestation_key: bool,
        params: Vec<KeyParam>,
    },
    /// `IKeystoreSecurityLevel.importKey`.
    Import {
        alias: String,
        attestation_key: bool,
        params: Vec<KeyParam>,
        data: Vec<u8>,
    },
    /// `IKeystoreSecurityLevel.createOperation`.
    Begin { key: KeyRef, params: Vec<KeyParam> },
    /// `IKeystoreOperation.updateAad`.
    UpdateAad { op: u64, data: Vec<u8> },
    /// `IKeystoreOperation.update`.
    Update { op: u64, data: Vec<u8> },
    /// `IKeystoreOperation.finish`.
    Finish {
        op: u64,
        input: Option<Vec<u8>>,
        signature: Option<Vec<u8>>,
    },
    /// `IKeystoreOperation.abort`.
    Abort { op: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Response {
    Done,
    Metadata(Metadata),
    Aliases(Vec<String>),
    Count(u32),
    Started(Started),
    /// Output of `update` or `finish` (`None`: no output, which the AIDL
    /// method returns as null).
    Data(Option<Vec<u8>>),
    Error {
        code: i32,
        message: String,
    },
}

impl From<KsError> for Response {
    fn from(e: KsError) -> Self {
        Self::Error {
            code: e.code,
            message: e.message,
        }
    }
}

mod kind {
    pub const GET_KEY_ENTRY: u8 = 1;
    pub const UPDATE_SUBCOMPONENT: u8 = 2;
    pub const LIST: u8 = 3;
    pub const COUNT: u8 = 4;
    pub const DELETE: u8 = 5;
    pub const GENERATE: u8 = 6;
    pub const IMPORT: u8 = 7;
    pub const BEGIN: u8 = 8;
    pub const UPDATE_AAD: u8 = 9;
    pub const UPDATE: u8 = 10;
    pub const FINISH: u8 = 11;
    pub const ABORT: u8 = 12;

    pub const DONE: u8 = 0x80;
    pub const METADATA: u8 = 0x81;
    pub const ALIASES: u8 = 0x82;
    pub const COUNT_REPLY: u8 = 0x83;
    pub const STARTED: u8 = 0x84;
    pub const DATA: u8 = 0x85;
    pub const ERROR: u8 = 0xFF;
}

fn key_ref(w: &mut W, k: &KeyRef) {
    match k {
        KeyRef::Alias(a) => {
            w.u8(0);
            w.str(a);
        }
        KeyRef::Id(i) => {
            w.u8(1);
            w.i64(*i);
        }
    }
}

fn read_key_ref(r: &mut R<'_>) -> Result<KeyRef, Truncated> {
    match r.u8()? {
        0 => Ok(KeyRef::Alias(r.str()?)),
        1 => Ok(KeyRef::Id(r.i64()?)),
        _ => Err(Truncated),
    }
}

impl Request {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = W::default();
        match self {
            Self::GetKeyEntry { key } => {
                w.u8(kind::GET_KEY_ENTRY);
                key_ref(&mut w, key);
            }
            Self::UpdateSubcomponent { key, cert, chain } => {
                w.u8(kind::UPDATE_SUBCOMPONENT);
                key_ref(&mut w, key);
                w.opt_bytes(cert.as_deref());
                w.opt_bytes(chain.as_deref());
            }
            Self::List { start_past } => {
                w.u8(kind::LIST);
                w.opt_str(start_past.as_deref());
            }
            Self::Count => w.u8(kind::COUNT),
            Self::Delete { key } => {
                w.u8(kind::DELETE);
                key_ref(&mut w, key);
            }
            Self::Generate {
                alias,
                attestation_key,
                params,
            } => {
                w.u8(kind::GENERATE);
                w.str(alias);
                w.bool(*attestation_key);
                w.params(params);
            }
            Self::Import {
                alias,
                attestation_key,
                params,
                data,
            } => {
                w.u8(kind::IMPORT);
                w.str(alias);
                w.bool(*attestation_key);
                w.params(params);
                w.bytes(data);
            }
            Self::Begin { key, params } => {
                w.u8(kind::BEGIN);
                key_ref(&mut w, key);
                w.params(params);
            }
            Self::UpdateAad { op, data } => {
                w.u8(kind::UPDATE_AAD);
                w.u64(*op);
                w.bytes(data);
            }
            Self::Update { op, data } => {
                w.u8(kind::UPDATE);
                w.u64(*op);
                w.bytes(data);
            }
            Self::Finish {
                op,
                input,
                signature,
            } => {
                w.u8(kind::FINISH);
                w.u64(*op);
                w.opt_bytes(input.as_deref());
                w.opt_bytes(signature.as_deref());
            }
            Self::Abort { op } => {
                w.u8(kind::ABORT);
                w.u64(*op);
            }
        }
        w.0
    }

    pub fn decode(b: &[u8]) -> Result<Self, Truncated> {
        let mut r = R(b);
        let req = match r.u8()? {
            kind::GET_KEY_ENTRY => Self::GetKeyEntry {
                key: read_key_ref(&mut r)?,
            },
            kind::UPDATE_SUBCOMPONENT => Self::UpdateSubcomponent {
                key: read_key_ref(&mut r)?,
                cert: r.opt_bytes()?,
                chain: r.opt_bytes()?,
            },
            kind::LIST => Self::List {
                start_past: r.opt_str()?,
            },
            kind::COUNT => Self::Count,
            kind::DELETE => Self::Delete {
                key: read_key_ref(&mut r)?,
            },
            kind::GENERATE => Self::Generate {
                alias: r.str()?,
                attestation_key: r.bool()?,
                params: r.params()?,
            },
            kind::IMPORT => Self::Import {
                alias: r.str()?,
                attestation_key: r.bool()?,
                params: r.params()?,
                data: r.bytes()?,
            },
            kind::BEGIN => Self::Begin {
                key: read_key_ref(&mut r)?,
                params: r.params()?,
            },
            kind::UPDATE_AAD => Self::UpdateAad {
                op: r.u64()?,
                data: r.bytes()?,
            },
            kind::UPDATE => Self::Update {
                op: r.u64()?,
                data: r.bytes()?,
            },
            kind::FINISH => Self::Finish {
                op: r.u64()?,
                input: r.opt_bytes()?,
                signature: r.opt_bytes()?,
            },
            kind::ABORT => Self::Abort { op: r.u64()? },
            _ => return Err(Truncated),
        };
        r.end()?;
        Ok(req)
    }
}

impl Response {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = W::default();
        match self {
            Self::Done => w.u8(kind::DONE),
            Self::Metadata(m) => {
                w.u8(kind::METADATA);
                w.i64(m.id);
                w.str(&m.alias);
                w.i32(m.level);
                w.u32(m.authorizations.len() as u32);
                for (level, p) in &m.authorizations {
                    w.i32(*level);
                    w.param(p);
                }
                w.opt_bytes(m.cert.as_deref());
                w.opt_bytes(m.chain.as_deref());
                w.i64(m.modified_ms);
            }
            Self::Aliases(a) => {
                w.u8(kind::ALIASES);
                w.u32(a.len() as u32);
                for s in a {
                    w.str(s);
                }
            }
            Self::Count(n) => {
                w.u8(kind::COUNT_REPLY);
                w.u32(*n);
            }
            Self::Started(s) => {
                w.u8(kind::STARTED);
                w.u64(s.op);
                w.params(&s.params);
                match s.challenge {
                    Some(c) => {
                        w.u8(1);
                        w.u64(c);
                    }
                    None => w.u8(0),
                }
            }
            Self::Data(d) => {
                w.u8(kind::DATA);
                w.opt_bytes(d.as_deref());
            }
            Self::Error { code, message } => {
                w.u8(kind::ERROR);
                w.i32(*code);
                w.str(message);
            }
        }
        w.0
    }

    pub fn decode(b: &[u8]) -> Result<Self, Truncated> {
        let mut r = R(b);
        let resp = match r.u8()? {
            kind::DONE => Self::Done,
            kind::METADATA => {
                let id = r.i64()?;
                let alias = r.str()?;
                let level = r.i32()?;
                let n = r.count(8)?;
                let mut authorizations = Vec::with_capacity(n);
                for _ in 0..n {
                    let l = r.i32()?;
                    authorizations.push((l, r.param()?));
                }
                Self::Metadata(Metadata {
                    id,
                    alias,
                    level,
                    authorizations,
                    cert: r.opt_bytes()?,
                    chain: r.opt_bytes()?,
                    modified_ms: r.i64()?,
                })
            }
            kind::ALIASES => {
                let n = r.count(4)?;
                Self::Aliases((0..n).map(|_| r.str()).collect::<Result<_, _>>()?)
            }
            kind::COUNT_REPLY => Self::Count(r.u32()?),
            kind::STARTED => Self::Started(Started {
                op: r.u64()?,
                params: r.params()?,
                challenge: match r.u8()? {
                    0 => None,
                    1 => Some(r.u64()?),
                    _ => return Err(Truncated),
                },
            }),
            kind::DATA => Self::Data(r.opt_bytes()?),
            kind::ERROR => Self::Error {
                code: r.i32()?,
                message: r.str()?,
            },
            _ => return Err(Truncated),
        };
        r.end()?;
        Ok(resp)
    }
}

/// Answers one request for namespace `ns` (the calling package, which the
/// caller established).
pub fn handle(ks: &Keystore, ns: &str, req: Request) -> Response {
    let r = match req {
        Request::GetKeyEntry { key } => ks.get(ns, &key).map(Response::Metadata),
        Request::UpdateSubcomponent { key, cert, chain } => ks
            .update_subcomponent(ns, &key, cert, chain)
            .map(|()| Response::Done),
        Request::List { start_past } => ks.list(ns, start_past.as_deref()).map(Response::Aliases),
        Request::Count => ks.count(ns).map(|n| Response::Count(n as u32)),
        Request::Delete { key } => ks.delete(ns, &key).map(|()| Response::Done),
        Request::Generate {
            alias,
            attestation_key,
            params,
        } => ks
            .generate(ns, &alias, &params, attestation_key)
            .map(Response::Metadata),
        Request::Import {
            alias,
            attestation_key,
            params,
            data,
        } => ks
            .import(ns, &alias, &params, &data, attestation_key)
            .map(Response::Metadata),
        Request::Begin { key, params } => ks.begin(ns, &key, &params).map(Response::Started),
        Request::UpdateAad { op, data } => ks.update_aad(ns, op, &data).map(|()| Response::Done),
        Request::Update { op, data } => ks
            .update(ns, op, &data)
            .map(|d| Response::Data((!d.is_empty()).then_some(d))),
        Request::Finish {
            op,
            input,
            signature,
        } => ks
            .finish(
                ns,
                op,
                input.as_deref().unwrap_or_default(),
                signature.as_deref(),
            )
            .map(|d| Response::Data((!d.is_empty()).then_some(d))),
        Request::Abort { op } => ks.abort(ns, op).map(|()| Response::Done),
    };
    r.unwrap_or_else(Response::from)
}

/// The answer to bytes that are not a request.
pub fn malformed() -> Response {
    Response::Error {
        code: error::INVALID_ARGUMENT_RESPONSE,
        message: "malformed keystore request".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::tag;

    #[test]
    fn requests_round_trip() {
        let reqs = vec![
            Request::GetKeyEntry {
                key: KeyRef::Alias("a".into()),
            },
            Request::UpdateSubcomponent {
                key: KeyRef::Id(5),
                cert: None,
                chain: Some(vec![1, 2]),
            },
            Request::List {
                start_past: Some("x".into()),
            },
            Request::Count,
            Request::Delete {
                key: KeyRef::Id(-1),
            },
            Request::Generate {
                alias: "k".into(),
                attestation_key: false,
                params: vec![
                    KeyParam::int(tag::PURPOSE, 2),
                    KeyParam::long(tag::CERTIFICATE_NOT_AFTER, 7),
                    KeyParam::flag(tag::NO_AUTH_REQUIRED),
                    KeyParam::bytes(tag::CERTIFICATE_SERIAL, [1]),
                ],
            },
            Request::Import {
                alias: "i".into(),
                attestation_key: true,
                params: vec![],
                data: vec![9; 3],
            },
            Request::Begin {
                key: KeyRef::Id(9),
                params: vec![KeyParam::bytes(tag::NONCE, [0; 12])],
            },
            Request::UpdateAad {
                op: 1,
                data: vec![1],
            },
            Request::Update {
                op: 2,
                data: vec![],
            },
            Request::Finish {
                op: 3,
                input: None,
                signature: Some(vec![4]),
            },
            Request::Abort { op: u64::MAX },
        ];
        for r in reqs {
            assert_eq!(Request::decode(&r.encode()).unwrap(), r);
        }
        assert!(Request::decode(&[0x42]).is_err());
        let mut b = Request::Count.encode();
        b.push(0);
        assert!(Request::decode(&b).is_err());
    }

    #[test]
    fn responses_round_trip() {
        let rs = vec![
            Response::Done,
            Response::Metadata(Metadata {
                id: 1,
                alias: "a".into(),
                level: 1,
                authorizations: vec![(100, KeyParam::int(tag::PURPOSE, 2))],
                cert: Some(vec![1]),
                chain: None,
                modified_ms: 5,
            }),
            Response::Aliases(vec!["a".into(), "b".into()]),
            Response::Count(3),
            Response::Started(Started {
                op: 7,
                params: vec![KeyParam::bytes(tag::NONCE, [1; 12])],
                challenge: None,
            }),
            Response::Started(Started {
                op: 8,
                params: vec![],
                challenge: Some(u64::MAX),
            }),
            Response::Data(None),
            Response::Data(Some(vec![1, 2])),
            Response::Error {
                code: -30,
                message: "no".into(),
            },
        ];
        for r in rs {
            assert_eq!(Response::decode(&r.encode()).unwrap(), r);
        }
    }
}
