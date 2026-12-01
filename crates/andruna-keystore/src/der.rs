//! The DER needed by the keystore: building self-signed certificates and
//! ECDSA signatures, and reading PKCS #8 private keys and ECDSA
//! signatures.

/// Encodes a tag-length-value.
pub fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let n = content.len();
    if n < 0x80 {
        out.push(n as u8);
    } else {
        let bytes = n.to_be_bytes();
        let skip = bytes.iter().take_while(|&&b| b == 0).count();
        out.push(0x80 | (bytes.len() - skip) as u8);
        out.extend_from_slice(&bytes[skip..]);
    }
    out.extend_from_slice(content);
    out
}

pub fn seq(parts: &[&[u8]]) -> Vec<u8> {
    tlv(0x30, &parts.concat())
}

pub fn set(parts: &[&[u8]]) -> Vec<u8> {
    tlv(0x31, &parts.concat())
}

/// A non-negative INTEGER from big-endian magnitude bytes.
pub fn uint(magnitude: &[u8]) -> Vec<u8> {
    let start = magnitude.iter().take_while(|&&b| b == 0).count();
    let m = &magnitude[start..];
    let mut c = Vec::with_capacity(m.len() + 1);
    if m.is_empty() || m[0] & 0x80 != 0 {
        c.push(0);
    }
    c.extend_from_slice(m);
    tlv(0x02, &c)
}

pub fn small_uint(v: u64) -> Vec<u8> {
    uint(&v.to_be_bytes())
}

pub fn null() -> Vec<u8> {
    vec![0x05, 0x00]
}

/// An OBJECT IDENTIFIER from its arcs.
pub fn oid(arcs: &[u64]) -> Vec<u8> {
    let mut c = Vec::new();
    let mut push = |mut v: u64| {
        let mut tmp = vec![(v & 0x7F) as u8];
        v >>= 7;
        while v > 0 {
            tmp.push(0x80 | (v & 0x7F) as u8);
            v >>= 7;
        }
        tmp.reverse();
        c.extend_from_slice(&tmp);
    };
    push(arcs[0] * 40 + arcs[1]);
    for &a in &arcs[2..] {
        push(a);
    }
    tlv(0x06, &c)
}

pub fn bit_string(bytes: &[u8]) -> Vec<u8> {
    let mut c = vec![0u8];
    c.extend_from_slice(bytes);
    tlv(0x03, &c)
}

pub fn octet_string(bytes: &[u8]) -> Vec<u8> {
    tlv(0x04, bytes)
}

/// `[n] EXPLICIT`.
pub fn explicit(n: u8, inner: &[u8]) -> Vec<u8> {
    tlv(0xA0 | n, inner)
}

/// Days since 1970-01-01 to (year, month, day), proleptic Gregorian.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// A certificate validity time: UTCTime for 1950 to 2049, GeneralizedTime
/// otherwise (RFC 5280, 4.1.2.5). Milliseconds since the Unix epoch.
pub fn time(ms: i64) -> Vec<u8> {
    let secs = ms.div_euclid(1000);
    let (y, mo, d) = civil(secs.div_euclid(86400));
    let s = secs.rem_euclid(86400);
    let (h, mi, se) = (s / 3600, s % 3600 / 60, s % 60);
    if (1950..2050).contains(&y) {
        let t = format!("{:02}{mo:02}{d:02}{h:02}{mi:02}{se:02}Z", y % 100);
        tlv(0x17, t.as_bytes())
    } else {
        let t = format!("{:04}{mo:02}{d:02}{h:02}{mi:02}{se:02}Z", y.clamp(0, 9999));
        tlv(0x18, t.as_bytes())
    }
}

/// A Name with one CN (UTF8String).
pub fn name_cn(cn: &str) -> Vec<u8> {
    let atv = seq(&[&oid(&[2, 5, 4, 3]), &tlv(0x0C, cn.as_bytes())]);
    seq(&[&set(&[&atv])])
}

/// A parsed element: tag and content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Elem<'a> {
    pub tag: u8,
    pub content: &'a [u8],
}

/// A reader over consecutive DER elements.
#[derive(Clone, Copy, Debug)]
pub struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn read(&mut self) -> Option<Elem<'a>> {
        let b = self.0;
        if b.len() < 2 {
            return None;
        }
        let tag = b[0];
        let (len, hdr) = if b[1] < 0x80 {
            (b[1] as usize, 2)
        } else {
            let n = (b[1] & 0x7F) as usize;
            if n == 0 || n > 4 || b.len() < 2 + n {
                return None;
            }
            let mut l = 0usize;
            for &x in &b[2..2 + n] {
                l = (l << 8) | x as usize;
            }
            (l, 2 + n)
        };
        if b.len() < hdr + len {
            return None;
        }
        self.0 = &b[hdr + len..];
        Some(Elem {
            tag,
            content: &b[hdr..hdr + len],
        })
    }

    /// The next element, which must have `tag`.
    pub fn expect(&mut self, tag: u8) -> Option<&'a [u8]> {
        let e = self.read()?;
        (e.tag == tag).then_some(e.content)
    }
}

/// The magnitude of an INTEGER content (leading zero bytes removed);
/// `None` for a negative number.
pub fn uint_content(c: &[u8]) -> Option<&[u8]> {
    if c.is_empty() || c[0] & 0x80 != 0 {
        return None;
    }
    let start = c.iter().take_while(|&&b| b == 0).count();
    Some(&c[start..])
}

/// `bytes` left-padded with zeros to `len` (or `None` if longer).
pub fn left_pad(bytes: &[u8], len: usize) -> Option<Vec<u8>> {
    if bytes.len() > len {
        return None;
    }
    let mut v = vec![0u8; len - bytes.len()];
    v.extend_from_slice(bytes);
    Some(v)
}

/// ECDSA `r || s` (each `n` bytes) to `Ecdsa-Sig-Value`.
pub fn ecdsa_sig_to_der(rs: &[u8]) -> Vec<u8> {
    let (r, s) = rs.split_at(rs.len() / 2);
    seq(&[&uint(r), &uint(s)])
}

/// `Ecdsa-Sig-Value` to `r || s`, each `n` bytes.
pub fn ecdsa_sig_from_der(der: &[u8], n: usize) -> Option<Vec<u8>> {
    let mut outer = Reader(der);
    let body = outer.expect(0x30)?;
    if !outer.is_empty() {
        return None;
    }
    let mut r = Reader(body);
    let rv = uint_content(r.expect(0x02)?)?;
    let sv = uint_content(r.expect(0x02)?)?;
    if !r.is_empty() {
        return None;
    }
    let mut out = left_pad(rv, n)?;
    out.extend(left_pad(sv, n)?);
    Some(out)
}

pub const OID_RSA_ENCRYPTION: &[u64] = &[1, 2, 840, 113549, 1, 1, 1];
pub const OID_EC_PUBLIC_KEY: &[u64] = &[1, 2, 840, 10045, 2, 1];
pub const OID_P256: &[u64] = &[1, 2, 840, 10045, 3, 1, 7];
pub const OID_P384: &[u64] = &[1, 3, 132, 0, 34];
pub const OID_P521: &[u64] = &[1, 3, 132, 0, 35];
pub const OID_P224: &[u64] = &[1, 3, 132, 0, 33];

/// A private key read from PKCS #8 (`PrivateKeyInfo`).
#[derive(Debug, PartialEq, Eq)]
pub enum Pkcs8 {
    Rsa {
        modulus: Vec<u8>,
        exponent: Vec<u8>,
        p: Vec<u8>,
        q: Vec<u8>,
    },
    Ec {
        /// The curve's OID content bytes.
        curve: Vec<u8>,
        d: Vec<u8>,
        /// The uncompressed public point, when the key carries it.
        public: Option<Vec<u8>>,
    },
}

/// Content bytes of the OID `arcs` (for comparisons).
pub fn oid_content(arcs: &[u64]) -> Vec<u8> {
    let o = oid(arcs);
    o[2..].to_vec()
}

/// Reads a PKCS #8 RSA or EC private key.
pub fn parse_pkcs8(der: &[u8]) -> Option<Pkcs8> {
    let mut outer = Reader(der);
    let body = outer.expect(0x30)?;
    let mut r = Reader(body);
    r.expect(0x02)?; // version
    let mut alg = Reader(r.expect(0x30)?);
    let alg_oid = alg.expect(0x06)?;
    let key = r.expect(0x04)?;
    if alg_oid == oid_content(OID_RSA_ENCRYPTION).as_slice() {
        let mut k = Reader(Reader(key).expect(0x30)?);
        k.expect(0x02)?; // version
        let mut ints = Vec::new();
        for _ in 0..5 {
            ints.push(uint_content(k.expect(0x02)?)?.to_vec());
        }
        let [modulus, exponent, _d, p, q] = <[Vec<u8>; 5]>::try_from(ints).ok()?;
        Some(Pkcs8::Rsa {
            modulus,
            exponent,
            p,
            q,
        })
    } else if alg_oid == oid_content(OID_EC_PUBLIC_KEY).as_slice() {
        let curve = alg.expect(0x06)?.to_vec();
        let mut k = Reader(Reader(key).expect(0x30)?);
        k.expect(0x02)?; // version 1
        let d = k.expect(0x04)?.to_vec();
        let mut public = None;
        while let Some(e) = k.read() {
            if e.tag == 0xA1 {
                let bits = Reader(e.content).expect(0x03)?;
                if bits.first() == Some(&0) {
                    public = Some(bits[1..].to_vec());
                }
            }
        }
        Some(Pkcs8::Ec { curve, d, public })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodings() {
        assert_eq!(uint(&[0x00, 0x80]), vec![0x02, 0x02, 0x00, 0x80]);
        assert_eq!(uint(&[0, 0]), vec![0x02, 0x01, 0x00]);
        assert_eq!(small_uint(1), vec![0x02, 0x01, 0x01]);
        assert_eq!(
            oid(&[1, 2, 840, 113549, 1, 1, 11]),
            vec![
                0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b
            ]
        );
        let long = tlv(0x04, &[0u8; 300]);
        assert_eq!(&long[..4], &[0x04, 0x82, 0x01, 0x2c]);
        assert_eq!(time(0), tlv(0x17, b"700101000000Z"));
        // 2048-01-01, KeyGenParameterSpec's default end of validity.
        assert_eq!(time(2461449600000), tlv(0x17, b"480101000000Z"));
        assert_eq!(time(2524608000000), tlv(0x18, b"20500101000000Z"));
        assert_eq!(time(951782400000), tlv(0x17, b"000229000000Z"));
    }

    #[test]
    fn ecdsa_signature_round_trip() {
        let mut rs = vec![0u8; 64];
        rs[0] = 0x80;
        rs[63] = 1;
        let der = ecdsa_sig_to_der(&rs);
        assert_eq!(ecdsa_sig_from_der(&der, 32).unwrap(), rs);
        assert!(ecdsa_sig_from_der(&der[..der.len() - 1], 32).is_none());
    }

    #[test]
    fn reader_walks_elements() {
        let s = seq(&[&small_uint(5), &octet_string(b"ab")]);
        let mut r = Reader(&s);
        let mut inner = Reader(r.expect(0x30).unwrap());
        assert_eq!(uint_content(inner.expect(0x02).unwrap()), Some(&[5u8][..]));
        assert_eq!(inner.expect(0x04), Some(&b"ab"[..]));
        assert!(inner.is_empty() && r.is_empty());
    }
}
