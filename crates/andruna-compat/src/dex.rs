//! A DEX file reader: the identifiers (strings, types, prototypes, fields,
//! methods) and the classes it defines, with their supertypes, defined
//! members and static string values. Enough to resolve references; code is
//! not read.

use std::collections::HashMap;

#[derive(Debug)]
pub struct Malformed(pub &'static str);

type R<T> = Result<T, Malformed>;

fn u16_at(b: &[u8], o: usize) -> R<u16> {
    b.get(o..o + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or(Malformed("truncated"))
}

fn u32_at(b: &[u8], o: usize) -> R<u32> {
    b.get(o..o + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or(Malformed("truncated"))
}

fn uleb(b: &[u8], o: &mut usize) -> R<u32> {
    let mut v: u32 = 0;
    for i in 0..5 {
        let x = *b.get(*o).ok_or(Malformed("truncated uleb128"))?;
        *o += 1;
        v |= u32::from(x & 0x7f) << (7 * i);
        if x & 0x80 == 0 {
            return Ok(v);
        }
    }
    Err(Malformed("uleb128 too long"))
}

/// Modified UTF-8 to a String (surrogate pairs joined, others replaced).
fn mutf8(b: &[u8]) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c & 0x80 == 0 {
            units.push(u16::from(c));
            i += 1;
        } else if c & 0xe0 == 0xc0 && i + 1 < b.len() {
            units.push((u16::from(c & 0x1f) << 6) | u16::from(b[i + 1] & 0x3f));
            i += 2;
        } else if c & 0xf0 == 0xe0 && i + 2 < b.len() {
            units.push(
                (u16::from(c & 0x0f) << 12)
                    | (u16::from(b[i + 1] & 0x3f) << 6)
                    | u16::from(b[i + 2] & 0x3f),
            );
            i += 3;
        } else {
            units.push(0xfffd);
            i += 1;
        }
    }
    String::from_utf16_lossy(&units)
}

/// A class the file defines.
#[derive(Clone, Debug, Default)]
pub struct ClassDef {
    /// Descriptor, `Landroid/app/Activity;`.
    pub name: String,
    pub superclass: Option<String>,
    pub interfaces: Vec<String>,
    /// (name, prototype descriptor `(params)ret`).
    pub methods: Vec<(String, String)>,
    /// (name, type descriptor).
    pub fields: Vec<(String, String)>,
    /// Static final String fields with their values (name, value).
    pub string_constants: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MemberRef {
    /// The class the reference names (descriptor).
    pub class: String,
    pub name: String,
    /// Prototype for a method, type for a field.
    pub sig: String,
}

#[derive(Debug, Default)]
pub struct Dex {
    pub strings: Vec<String>,
    pub types: Vec<String>,
    pub methods: Vec<MemberRef>,
    pub fields: Vec<MemberRef>,
    pub classes: Vec<ClassDef>,
    /// Strings loaded (`const-string`) right before a call of a method
    /// named `getSystemService`: the system services the code asks for.
    pub system_services: std::collections::BTreeSet<String>,
}

/// The strings a method's code passes to `getSystemService`: a
/// `const-string` followed within a few code units by an invoke of a
/// method of that name. (Code units are scanned without decoding every
/// instruction; the pattern is specific enough.)
fn service_strings(
    insns: &[u8],
    strings: &[String],
    methods: &[MemberRef],
    out: &mut std::collections::BTreeSet<String>,
) {
    let units: Vec<u16> = insns
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    for i in 0..units.len().saturating_sub(1) {
        let op = units[i] & 0xff;
        let (idx, len) = match op {
            0x1a => (units[i + 1] as usize, 2),
            0x1b if i + 2 < units.len() => {
                ((units[i + 1] as usize) | ((units[i + 2] as usize) << 16), 3)
            }
            _ => continue,
        };
        let Some(s) = strings.get(idx) else {
            continue;
        };
        let end = (i + len + 8).min(units.len().saturating_sub(1));
        for j in i + len..end {
            let op2 = units[j] & 0xff;
            if matches!(op2, 0x6e | 0x72 | 0x74 | 0x78)
                && methods
                    .get(units[j + 1] as usize)
                    .is_some_and(|m| m.name == "getSystemService")
            {
                out.insert(s.clone());
                break;
            }
        }
    }
}

fn proto_string(b: &[u8], types: &[String], strings_ret: &str, params_off: u32) -> R<String> {
    let mut s = String::from("(");
    if params_off != 0 {
        let o = params_off as usize;
        let n = u32_at(b, o)? as usize;
        for i in 0..n {
            let t = u16_at(b, o + 4 + 2 * i)? as usize;
            s.push_str(types.get(t).ok_or(Malformed("bad type index"))?);
        }
    }
    s.push(')');
    s.push_str(strings_ret);
    Ok(s)
}

/// Reads one encoded value; returns a string when it is one.
fn encoded_value(b: &[u8], o: &mut usize, strings: &[String]) -> R<Option<String>> {
    let head = *b.get(*o).ok_or(Malformed("truncated value"))?;
    *o += 1;
    let ty = head & 0x1f;
    let arg = (head >> 5) as usize;
    match ty {
        0x00 => {
            *o += 1;
            Ok(None)
        }
        0x02..=0x06 | 0x10 | 0x11 | 0x15..=0x1b => {
            if ty == 0x17 {
                // VALUE_STRING
                let mut v: usize = 0;
                for i in 0..=arg {
                    v |= (*b.get(*o + i).ok_or(Malformed("truncated value"))? as usize) << (8 * i);
                }
                *o += arg + 1;
                return Ok(strings.get(v).cloned());
            }
            *o += arg + 1;
            Ok(None)
        }
        0x1c => {
            // VALUE_ARRAY
            let n = uleb(b, o)?;
            for _ in 0..n {
                encoded_value(b, o, strings)?;
            }
            Ok(None)
        }
        0x1d => {
            // VALUE_ANNOTATION
            uleb(b, o)?;
            let n = uleb(b, o)?;
            for _ in 0..n {
                uleb(b, o)?;
                encoded_value(b, o, strings)?;
            }
            Ok(None)
        }
        0x1e | 0x1f => Ok(None),
        _ => Err(Malformed("unknown value type")),
    }
}

pub fn parse(b: &[u8]) -> R<Dex> {
    if b.len() < 0x70 || &b[0..4] != b"dex\n" {
        return Err(Malformed("not a dex file"));
    }
    let count_off = |c: usize| -> R<(usize, usize)> {
        Ok((u32_at(b, c)? as usize, u32_at(b, c + 4)? as usize))
    };
    let (n_str, str_off) = count_off(0x38)?;
    let (n_ty, ty_off) = count_off(0x40)?;
    let (n_proto, proto_off) = count_off(0x48)?;
    let (n_field, field_off) = count_off(0x50)?;
    let (n_method, method_off) = count_off(0x58)?;
    let (n_class, class_off) = count_off(0x60)?;
    let mut d = Dex::default();
    d.strings.reserve(n_str);
    for i in 0..n_str {
        let mut o = u32_at(b, str_off + 4 * i)? as usize;
        let _len = uleb(b, &mut o)?;
        let end = b[o.min(b.len())..]
            .iter()
            .position(|&c| c == 0)
            .ok_or(Malformed("unterminated string"))?;
        d.strings.push(mutf8(&b[o..o + end]));
    }
    for i in 0..n_ty {
        let s = u32_at(b, ty_off + 4 * i)? as usize;
        d.types.push(
            d.strings
                .get(s)
                .cloned()
                .ok_or(Malformed("bad string index"))?,
        );
    }
    let mut protos = Vec::with_capacity(n_proto);
    for i in 0..n_proto {
        let o = proto_off + 12 * i;
        let ret = u32_at(b, o + 4)? as usize;
        let params = u32_at(b, o + 8)?;
        let ret = d.types.get(ret).ok_or(Malformed("bad type index"))?.clone();
        protos.push(proto_string(b, &d.types, &ret, params)?);
    }
    let ty = |i: usize| -> R<String> { d.types.get(i).cloned().ok_or(Malformed("bad type index")) };
    let st = |i: usize| -> R<String> {
        d.strings
            .get(i)
            .cloned()
            .ok_or(Malformed("bad string index"))
    };
    let mut services = std::collections::BTreeSet::new();
    let mut fields = Vec::with_capacity(n_field);
    for i in 0..n_field {
        let o = field_off + 8 * i;
        fields.push(MemberRef {
            class: ty(u16_at(b, o)? as usize)?,
            sig: ty(u16_at(b, o + 2)? as usize)?,
            name: st(u32_at(b, o + 4)? as usize)?,
        });
    }
    let mut methods = Vec::with_capacity(n_method);
    for i in 0..n_method {
        let o = method_off + 8 * i;
        methods.push(MemberRef {
            class: ty(u16_at(b, o)? as usize)?,
            sig: protos
                .get(u16_at(b, o + 2)? as usize)
                .cloned()
                .ok_or(Malformed("bad proto index"))?,
            name: st(u32_at(b, o + 4)? as usize)?,
        });
    }
    for i in 0..n_class {
        let o = class_off + 32 * i;
        let mut c = ClassDef {
            name: ty(u32_at(b, o)? as usize)?,
            ..ClassDef::default()
        };
        let sup = u32_at(b, o + 8)?;
        if sup != u32::MAX {
            c.superclass = Some(ty(sup as usize)?);
        }
        let ifaces = u32_at(b, o + 12)? as usize;
        if ifaces != 0 {
            let n = u32_at(b, ifaces)? as usize;
            for k in 0..n {
                c.interfaces
                    .push(ty(u16_at(b, ifaces + 4 + 2 * k)? as usize)?);
            }
        }
        let data = u32_at(b, o + 24)? as usize;
        let mut static_fields = Vec::new();
        if data != 0 {
            let mut p = data;
            let sf = uleb(b, &mut p)?;
            let inf = uleb(b, &mut p)?;
            let dm = uleb(b, &mut p)?;
            let vm = uleb(b, &mut p)?;
            for (count, is_static) in [(sf, true), (inf, false)] {
                let mut idx = 0usize;
                for _ in 0..count {
                    idx += uleb(b, &mut p)? as usize;
                    let flags = uleb(b, &mut p)?;
                    let f = fields.get(idx).ok_or(Malformed("bad field index"))?;
                    c.fields.push((f.name.clone(), f.sig.clone()));
                    if is_static {
                        static_fields.push((f.name.clone(), f.sig.clone(), flags));
                    }
                }
            }
            for count in [dm, vm] {
                let mut idx = 0usize;
                for _ in 0..count {
                    idx += uleb(b, &mut p)? as usize;
                    uleb(b, &mut p)?;
                    let code = uleb(b, &mut p)? as usize;
                    let m = methods.get(idx).ok_or(Malformed("bad method index"))?;
                    c.methods.push((m.name.clone(), m.sig.clone()));
                    if code != 0 {
                        let n = u32_at(b, code + 12)? as usize;
                        if let Some(insns) = b.get(code + 16..code + 16 + 2 * n) {
                            service_strings(insns, &d.strings, &methods, &mut services);
                        }
                    }
                }
            }
        }
        let values = u32_at(b, o + 28)? as usize;
        if values != 0 {
            let mut p = values;
            let n = uleb(b, &mut p)? as usize;
            for f in static_fields.iter().take(n) {
                let v = encoded_value(b, &mut p, &d.strings)?;
                if let Some(v) = v
                    && f.1 == "Ljava/lang/String;"
                {
                    c.string_constants.push((f.0.clone(), v));
                }
            }
        }
        d.classes.push(c);
    }
    d.system_services = services;
    d.fields = fields;
    d.methods = methods;
    Ok(d)
}

/// `android.app.Activity` for `Landroid/app/Activity;` (arrays keep their
/// brackets).
pub fn java_name(desc: &str) -> String {
    let dims = desc.chars().take_while(|&c| c == '[').count();
    let base = &desc[dims..];
    let mut s = match base.strip_prefix('L').and_then(|b| b.strip_suffix(';')) {
        Some(n) => n.replace('/', "."),
        None => base.to_string(),
    };
    for _ in 0..dims {
        s.push_str("[]");
    }
    s
}

/// The element type of an array descriptor, or the descriptor.
pub fn element(desc: &str) -> &str {
    desc.trim_start_matches('[')
}

/// The classes of several dex files by descriptor.
pub fn index(dexes: &[Dex]) -> HashMap<String, ClassDef> {
    let mut m = HashMap::new();
    for d in dexes {
        for c in &d.classes {
            // The first definition wins, as the class loader's.
            m.entry(c.name.clone()).or_insert_with(|| c.clone());
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(java_name("Landroid/app/Activity;"), "android.app.Activity");
        assert_eq!(java_name("[[I"), "I[][]");
        assert_eq!(element("[[Ljava/lang/String;"), "Ljava/lang/String;");
        let mut o = 0;
        assert_eq!(uleb(&[0xe5, 0x8e, 0x26], &mut o).unwrap(), 624_485);
        assert_eq!(
            mutf8(&[0x61, 0xc0, 0x80, 0xe2, 0x82, 0xac]),
            "a\u{0}\u{20ac}"
        );
    }
}
