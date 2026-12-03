//! A minimal protocol buffers reader: enough to walk the fields of a
//! message whose schema the caller knows (the table of contents of an
//! `.apks` archive, [`crate::bundle`]).
//!
//! Wire types 0 (varint), 1 (64-bit), 2 (length-delimited) and 5 (32-bit)
//! are read; groups (3, 4) are refused. Nothing is allocated: fields borrow
//! the message's bytes.

use crate::error::{Code, Error, Result};

/// The value of one field as it is on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value<'a> {
    Varint(u64),
    Fixed64(u64),
    Bytes(&'a [u8]),
    Fixed32(u32),
}

impl<'a> Value<'a> {
    /// The value as an unsigned integer (varints and fixed values).
    pub fn as_u64(&self) -> Option<u64> {
        match *self {
            Self::Varint(v) | Self::Fixed64(v) => Some(v),
            Self::Fixed32(v) => Some(v as u64),
            Self::Bytes(_) => None,
        }
    }

    /// An `int32` field (a negative `int32` is a ten-byte varint).
    pub fn as_i32(&self) -> Option<i32> {
        self.as_u64().map(|v| v as i64 as i32)
    }

    pub fn as_bool(&self) -> Option<bool> {
        self.as_u64().map(|v| v != 0)
    }

    pub fn as_bytes(&self) -> Option<&'a [u8]> {
        match *self {
            Self::Bytes(b) => Some(b),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Result<&'a str> {
        let b = self
            .as_bytes()
            .ok_or_else(|| bad("a string field has a numeric wire type"))?;
        std::str::from_utf8(b).map_err(|_| bad("a string field is not UTF-8"))
    }
}

fn bad(m: &str) -> Error {
    Error::new(Code::InvalidArchive, format!("protocol buffer: {m}"))
}

/// Iterates over the fields of one message.
pub struct Fields<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Fields<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn varint(&mut self) -> Result<u64> {
        let mut v = 0u64;
        for i in 0..10 {
            let b = *self
                .data
                .get(self.pos)
                .ok_or_else(|| bad("a varint runs past the end"))?;
            self.pos += 1;
            v |= ((b & 0x7f) as u64) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(bad("a varint is longer than ten bytes"))
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|&e| e <= self.data.len())
            .ok_or_else(|| bad("a field runs past the end"))?;
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn field(&mut self) -> Result<(u32, Value<'a>)> {
        let key = self.varint()?;
        let number = (key >> 3) as u32;
        if number == 0 || key >> 3 > u32::MAX as u64 {
            return Err(bad("a field number is out of range"));
        }
        let value = match key & 7 {
            0 => Value::Varint(self.varint()?),
            1 => {
                let b = self.take(8)?;
                Value::Fixed64(u64::from_le_bytes(b.try_into().unwrap_or([0; 8])))
            }
            2 => {
                let n = self.varint()?;
                let n = usize::try_from(n).map_err(|_| bad("a length is out of range"))?;
                Value::Bytes(self.take(n)?)
            }
            5 => {
                let b = self.take(4)?;
                Value::Fixed32(u32::from_le_bytes(b.try_into().unwrap_or([0; 4])))
            }
            t => return Err(bad(&format!("wire type {t} is not supported"))),
        };
        Ok((number, value))
    }
}

impl<'a> Iterator for Fields<'a> {
    type Item = Result<(u32, Value<'a>)>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.pos >= self.data.len() {
            return None;
        }
        let r = self.field();
        if r.is_err() {
            // Stop after an error: the position is unknown.
            self.pos = self.data.len();
        }
        Some(r)
    }
}

/// The values of a repeated numeric field, packed (one length-delimited
/// value) or not (one varint).
pub fn packed_varints(v: &Value<'_>) -> Result<Vec<u64>> {
    match *v {
        Value::Bytes(b) => {
            let mut f = Fields::new(b);
            let mut out = Vec::new();
            while f.pos < b.len() {
                out.push(f.varint()?);
            }
            Ok(out)
        }
        other => Ok(other.as_u64().into_iter().collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_wire_type() {
        // 1: varint 300, 2: "hi", 3: fixed32 7, 4: fixed64 9, 5: packed [1, 2].
        let msg = [
            0x08, 0xac, 0x02, 0x12, 0x02, b'h', b'i', 0x1d, 7, 0, 0, 0, 0x21, 9, 0, 0, 0, 0, 0, 0,
            0, 0x2a, 0x02, 1, 2,
        ];
        let f: Vec<_> = Fields::new(&msg).collect::<Result<_>>().unwrap();
        assert_eq!(f[0], (1, Value::Varint(300)));
        assert_eq!(f[1].1.as_str().unwrap(), "hi");
        assert_eq!(f[2], (3, Value::Fixed32(7)));
        assert_eq!(f[3], (4, Value::Fixed64(9)));
        assert_eq!(packed_varints(&f[4].1).unwrap(), [1, 2]);
    }

    #[test]
    fn negative_int32() {
        let msg = [
            0x08, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
        ];
        let (_, v) = Fields::new(&msg).next().unwrap().unwrap();
        assert_eq!(v.as_i32(), Some(-1));
    }

    #[test]
    fn damage_is_an_error_not_a_panic() {
        for msg in [
            &[0x08][..],
            &[0x12, 0x05, 1],
            &[0x0b],
            &[0x00, 0x01],
            &[0xff; 11],
        ] {
            assert!(
                Fields::new(msg).any(|r| r.is_err()),
                "{msg:?} should not parse"
            );
        }
        let mut seed = 0x1234_5678u32;
        for len in 0..200 {
            let bytes: Vec<u8> = (0..len)
                .map(|_| {
                    seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                    (seed >> 16) as u8
                })
                .collect();
            for (_, v) in Fields::new(&bytes).flatten() {
                let _ = packed_varints(&v);
            }
        }
    }
}
