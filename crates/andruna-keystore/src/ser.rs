//! Little-endian binary encoding for the store files and the wire
//! protocol: integers, `u32`-length byte strings and strings, `u32`-count
//! lists, `u8`-flag options.

use crate::params::{KeyParam, Value, tag_type};

#[derive(Default)]
pub struct W(pub Vec<u8>);

impl W {
    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub fn bool(&mut self, v: bool) {
        self.u8(u8::from(v));
    }
    pub fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn i64(&mut self, v: i64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn bytes(&mut self, b: &[u8]) {
        self.u32(b.len() as u32);
        self.0.extend_from_slice(b);
    }
    pub fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
    }
    pub fn opt_bytes(&mut self, b: Option<&[u8]>) {
        match b {
            Some(b) => {
                self.u8(1);
                self.bytes(b);
            }
            None => self.u8(0),
        }
    }
    pub fn opt_str(&mut self, s: Option<&str>) {
        self.opt_bytes(s.map(str::as_bytes));
    }
    /// A key parameter: the tag, then the value as its tag type says.
    pub fn param(&mut self, p: &KeyParam) {
        self.i32(p.tag);
        match &p.value {
            Value::Int(v) => self.i32(*v),
            Value::Long(v) => self.i64(*v),
            Value::Bool => {}
            Value::Bytes(b) => self.bytes(b),
        }
    }
    pub fn params(&mut self, ps: &[KeyParam]) {
        self.u32(ps.len() as u32);
        for p in ps {
            self.param(p);
        }
    }
}

/// Why bytes could not be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Truncated;

pub struct R<'a>(pub &'a [u8]);

impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Truncated> {
        if self.0.len() < n {
            return Err(Truncated);
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    pub fn u8(&mut self) -> Result<u8, Truncated> {
        Ok(self.take(1)?[0])
    }
    pub fn bool(&mut self) -> Result<bool, Truncated> {
        Ok(self.u8()? != 0)
    }
    pub fn u32(&mut self) -> Result<u32, Truncated> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn i32(&mut self) -> Result<i32, Truncated> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn u64(&mut self) -> Result<u64, Truncated> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn i64(&mut self) -> Result<i64, Truncated> {
        Ok(i64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn bytes(&mut self) -> Result<Vec<u8>, Truncated> {
        let n = self.u32()? as usize;
        Ok(self.take(n)?.to_vec())
    }
    pub fn str(&mut self) -> Result<String, Truncated> {
        String::from_utf8(self.bytes()?).map_err(|_| Truncated)
    }
    pub fn opt_bytes(&mut self) -> Result<Option<Vec<u8>>, Truncated> {
        Ok(if self.bool()? {
            Some(self.bytes()?)
        } else {
            None
        })
    }
    pub fn opt_str(&mut self) -> Result<Option<String>, Truncated> {
        Ok(if self.bool()? {
            Some(self.str()?)
        } else {
            None
        })
    }
    /// A list count, checked against the bytes left (`min` bytes an item).
    pub fn count(&mut self, min: usize) -> Result<usize, Truncated> {
        let n = self.u32()? as usize;
        if n > self.0.len() / min.max(1) {
            return Err(Truncated);
        }
        Ok(n)
    }
    pub fn param(&mut self) -> Result<KeyParam, Truncated> {
        let tag = self.i32()?;
        let value = match tag as u32 & tag_type::MASK {
            tag_type::ENUM | tag_type::ENUM_REP | tag_type::UINT | tag_type::UINT_REP => {
                Value::Int(self.i32()?)
            }
            tag_type::ULONG | tag_type::ULONG_REP | tag_type::DATE => Value::Long(self.i64()?),
            tag_type::BOOL => Value::Bool,
            tag_type::BYTES | tag_type::BIGNUM => Value::Bytes(self.bytes()?),
            _ => return Err(Truncated),
        };
        Ok(KeyParam { tag, value })
    }
    pub fn params(&mut self) -> Result<Vec<KeyParam>, Truncated> {
        let n = self.count(4)?;
        (0..n).map(|_| self.param()).collect()
    }
    pub fn end(&self) -> Result<(), Truncated> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(Truncated)
        }
    }
}
