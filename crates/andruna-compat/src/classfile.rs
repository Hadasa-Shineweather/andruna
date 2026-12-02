//! A Java class file reader for the SDK's `android.jar` (the public API):
//! each class's supertypes, methods and fields, in the dex reader's form.

use std::collections::HashMap;

use andruna_pkg::zip::Archive;

use crate::dex::ClassDef;

struct Rd<'a> {
    b: &'a [u8],
    o: usize,
}

impl Rd<'_> {
    fn u8(&mut self) -> Option<u8> {
        let v = *self.b.get(self.o)?;
        self.o += 1;
        Some(v)
    }
    fn u16(&mut self) -> Option<u16> {
        let s = self.b.get(self.o..self.o + 2)?;
        self.o += 2;
        Some(u16::from_be_bytes([s[0], s[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        let s = self.b.get(self.o..self.o + 4)?;
        self.o += 4;
        Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn skip(&mut self, n: usize) -> Option<()> {
        if self.o + n > self.b.len() {
            return None;
        }
        self.o += n;
        Some(())
    }
}

/// Reads one class file.
pub fn parse(b: &[u8]) -> Option<ClassDef> {
    let mut r = Rd { b, o: 0 };
    if r.u32()? != 0xCAFE_BABE {
        return None;
    }
    r.skip(4)?;
    let n = r.u16()? as usize;
    let mut utf8: Vec<Option<String>> = vec![None; n];
    let mut class_name: Vec<Option<u16>> = vec![None; n];
    let mut i = 1;
    while i < n {
        match r.u8()? {
            1 => {
                let len = r.u16()? as usize;
                let s = r.b.get(r.o..r.o + len)?;
                utf8[i] = Some(String::from_utf8_lossy(s).into_owned());
                r.skip(len)?;
            }
            7 => class_name[i] = Some(r.u16()?),
            8 | 16 | 19 | 20 => {
                r.skip(2)?;
            }
            3 | 4 | 9 | 10 | 11 | 12 | 17 | 18 => {
                r.skip(4)?;
            }
            5 | 6 => {
                r.skip(8)?;
                i += 1;
            }
            15 => {
                r.skip(3)?;
            }
            _ => return None,
        }
        i += 1;
    }
    let text = |k: u16| utf8.get(k as usize).cloned().flatten();
    let class = |k: u16| -> Option<String> {
        let n = text(class_name.get(k as usize).copied().flatten()?)?;
        Some(if n.starts_with('[') {
            n
        } else {
            format!("L{n};")
        })
    };
    r.skip(2)?;
    let mut c = ClassDef {
        name: class(r.u16()?)?,
        ..ClassDef::default()
    };
    let sup = r.u16()?;
    if sup != 0 {
        c.superclass = class(sup);
    }
    for _ in 0..r.u16()? {
        let k = r.u16()?;
        c.interfaces.extend(class(k));
    }
    for is_method in [false, true] {
        for _ in 0..r.u16()? {
            r.skip(2)?;
            let name = text(r.u16()?)?;
            let desc = text(r.u16()?)?;
            for _ in 0..r.u16()? {
                r.skip(2)?;
                let len = r.u32()? as usize;
                r.skip(len)?;
            }
            if is_method {
                c.methods.push((name, desc));
            } else {
                c.fields.push((name, desc));
            }
        }
    }
    Some(c)
}

/// The classes of a jar of class files by descriptor.
pub fn read_jar(bytes: &[u8]) -> Result<HashMap<String, ClassDef>, String> {
    let a = Archive::parse(bytes).map_err(|e| e.to_string())?;
    let mut m = HashMap::new();
    for e in a.entries() {
        if !e.name.ends_with(".class") {
            continue;
        }
        let data = a.read(e).map_err(|e| e.to_string())?;
        if let Some(c) = parse(&data) {
            m.insert(c.name.clone(), c);
        }
    }
    Ok(m)
}
