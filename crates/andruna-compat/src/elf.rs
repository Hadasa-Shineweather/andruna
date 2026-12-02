//! A 64-bit little-endian ELF reader: the shared library's name, the
//! libraries it needs and its dynamic symbols (defined and undefined).

use std::collections::BTreeSet;

#[derive(Debug, Default, Clone)]
pub struct Library {
    pub soname: Option<String>,
    /// `DT_NEEDED`.
    pub needed: Vec<String>,
    /// Defined global and weak dynamic symbols.
    pub defined: BTreeSet<String>,
    /// Undefined global (not weak) dynamic symbols.
    pub undefined: BTreeSet<String>,
    /// `e_machine`: 62 x86-64, 183 AArch64.
    pub machine: u16,
}

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}
fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    b.get(o..o + 8).map(|s| {
        let mut a = [0u8; 8];
        a.copy_from_slice(s);
        u64::from_le_bytes(a)
    })
}

fn cstr(b: &[u8], o: usize) -> Option<String> {
    let s = b.get(o..)?;
    let end = s.iter().position(|&c| c == 0)?;
    Some(String::from_utf8_lossy(&s[..end]).into_owned())
}

/// Reads a shared library; `None` when it is not a 64-bit little-endian
/// ELF file with a dynamic symbol table.
pub fn parse(b: &[u8]) -> Option<Library> {
    if b.len() < 64 || &b[0..4] != b"\x7fELF" || b[4] != 2 || b[5] != 1 {
        return None;
    }
    let mut lib = Library {
        machine: u16_at(b, 18)?,
        ..Library::default()
    };
    let shoff = u64_at(b, 0x28)? as usize;
    let shentsize = u16_at(b, 0x3a)? as usize;
    let shnum = u16_at(b, 0x3c)? as usize;
    let section = |i: usize| -> Option<(u32, usize, usize, u32, usize)> {
        let o = shoff + i * shentsize;
        Some((
            u32_at(b, o + 4)?,             // type
            u64_at(b, o + 0x18)? as usize, // offset
            u64_at(b, o + 0x20)? as usize, // size
            u32_at(b, o + 0x28)?,          // link
            u64_at(b, o + 0x38)? as usize, // entsize
        ))
    };
    for i in 0..shnum {
        let (ty, off, size, link, ent) = section(i)?;
        if ty == 11 {
            // SHT_DYNSYM
            let (_, stroff, _, _, _) = section(link as usize)?;
            let ent = if ent == 0 { 24 } else { ent };
            for k in 1..size / ent {
                let o = off + k * ent;
                let name = cstr(b, stroff + u32_at(b, o)? as usize)?;
                if name.is_empty() {
                    continue;
                }
                let info = *b.get(o + 4)?;
                let bind = info >> 4;
                let shndx = u16_at(b, o + 6)?;
                if shndx == 0 {
                    if bind == 1 {
                        lib.undefined.insert(name);
                    }
                } else if bind == 1 || bind == 2 || bind == 10 {
                    lib.defined.insert(name);
                }
            }
        } else if ty == 6 {
            // SHT_DYNAMIC
            let (_, stroff, _, _, _) = section(link as usize)?;
            for k in 0..size / 16 {
                let o = off + k * 16;
                let tag = u64_at(b, o)?;
                let val = u64_at(b, o + 8)? as usize;
                match tag {
                    0 => break,
                    1 => lib.needed.push(cstr(b, stroff + val)?),
                    14 => lib.soname = cstr(b, stroff + val),
                    _ => {}
                }
            }
        }
    }
    Some(lib)
}
