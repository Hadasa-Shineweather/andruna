//! `cargo xtask boot-image-writes`: which ART structures a process wrote
//! in the shared boot image view (docs/plan/memory-baseline.md, fix 3).
//!
//! sysd maps the boot image `.art` files read-only and copy-on-write at
//! their `image_begin` (ADR 0035); a page the runtime writes becomes a
//! private copy (`PAGE_WRITECOPY` turns into `PAGE_READWRITE`). For every
//! such page of every `.art` image this reads the process's page, compares
//! it with the file and attributes each changed 32-bit word to the image
//! section it lies in and, in the objects section, to the object and field
//! (lock word, class status, static fields, embedded vtable, `Class.name`,
//! `String.hash`, array elements and so on), walking the objects with the
//! mirror layout of the pinned ART. ArtMethods are attributed to their
//! fields the same way.
//!
//! A page is attributed to the category with the most changed words in it,
//! so the page counts add up to the private pages; the word counts show
//! what else shares the page. The parsing and attribution are plain code
//! (tested everywhere); reading the process is Windows only.

#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::util::{Error, Result};

pub struct Options {
    pub pid: u32,
    pub art_root: PathBuf,
    pub out: Option<PathBuf>,
    /// One line per private page: image, offset, a hash of its contents,
    /// its category; to compare two processes' pages.
    pub pages: Option<PathBuf>,
}

const PAGE: usize = 4096;

/// `ImageHeader::ImageSections` of the pinned ART.
pub const SECTIONS: [&str; 13] = [
    "objects",
    "ArtFields",
    "ArtMethods",
    "ImTables",
    "IMTConflictTables",
    "RuntimeMethods",
    "JniStubMethods",
    "InternedStrings",
    "ClassTable",
    "StringReferenceOffsets",
    "DexCacheArrays",
    "Metadata",
    "ImageBitmap",
];

// mirror::Object, mirror::Class, mirror::String, mirror::Array (compressed
// references, art/runtime/mirror/*.h of the pinned ART).
const OBJ_MONITOR_END: u32 = 8;
const CLASS_COMPONENT_TYPE: u32 = 12;
const CLASS_EXT_DATA: u32 = 20;
const CLASS_NAME: u32 = 28;
const CLASS_FIELDS: u32 = 40;
const CLASS_ACCESS_FLAGS: u32 = 56;
const CLASS_FLAGS: u32 = 60;
const CLASS_SIZE: u32 = 64;
const CLASS_CLINIT_THREAD: u32 = 68;
const CLASS_OBJECT_SIZE: u32 = 88;
const CLASS_PRIMITIVE_TYPE: u32 = 96;
const CLASS_STATUS: u32 = 104;
/// End of `mirror::Class`'s declared fields: `vtable_length_` when the
/// class has an embedded vtable, else the static fields.
const CLASS_END: u32 = 108;
const FLAG_STRING: u32 = 0x4;
const FLAG_CLASS: u32 = 0x10;
const FLAG_DEX_CACHE: u32 = 0x40;
const FLAG_EMBEDDED_VTABLE: u32 = 0x4000;
const STRING_HASH: u32 = 12;
const ARRAY_LENGTH: u32 = 8;
/// `sizeof(ArtMethod)` and the offset of a `LengthPrefixedArray`'s first
/// element, 64-bit.
const ART_METHOD_SIZE: u32 = 32;
const METHOD_ARRAY_HEADER: u32 = 8;
/// `sizeof(ImageHeader)` (9 image methods), rounded to the object
/// alignment: where the first object starts.
const HEADER_END: u32 = 0x108;
/// Offset of `ImageHeader::blocks_count_`.
const HEADER_BLOCKS_COUNT: usize = 256;

/// One `.art` image read from its file.
pub struct Image {
    pub name: String,
    pub begin: u32,
    pub size: u32,
    /// `(offset, size)` of each section, relative to `begin`.
    pub sections: Vec<(u32, u32)>,
    pub bytes: Vec<u8>,
}

fn le32(b: &[u8], off: usize) -> Option<u32> {
    b.get(off..off + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

impl Image {
    pub fn parse(name: &str, bytes: Vec<u8>) -> Result<Image> {
        let bad = |m: &str| Error::msg(format!("{name}: {m}"));
        if !bytes.starts_with(b"art\n") {
            return Err(bad("not an ART image"));
        }
        let begin = le32(&bytes, 16).ok_or_else(|| bad("truncated header"))?;
        let size = le32(&bytes, 20).ok_or_else(|| bad("truncated header"))?;
        // magic, version, 15 words, pointer size: the sections follow.
        let mut sections = Vec::new();
        for i in 0..SECTIONS.len() {
            let o = 72 + i * 8;
            let off = le32(&bytes, o).ok_or_else(|| bad("truncated header"))?;
            let len = le32(&bytes, o + 4).ok_or_else(|| bad("truncated header"))?;
            sections.push((off, len));
        }
        let blocks = le32(&bytes, HEADER_BLOCKS_COUNT).unwrap_or(0);
        if blocks != 0 {
            return Err(bad("the image is compressed"));
        }
        Ok(Image {
            name: name.into(),
            begin,
            size,
            sections,
            bytes,
        })
    }

    fn section_of(&self, off: u32) -> usize {
        // Sections are in address order; the last one that starts at or
        // before `off` and contains it.
        (0..self.sections.len())
            .rev()
            .find(|&i| {
                let (o, l) = self.sections[i];
                off >= o && off < o + l
            })
            .unwrap_or(usize::MAX)
    }
}

/// All images, to read references that point into another image.
pub struct Heap<'a> {
    pub images: &'a [Image],
}

impl Heap<'_> {
    fn u32(&self, addr: u32) -> u32 {
        for im in self.images {
            if addr >= im.begin && addr < im.begin.saturating_add(im.size) {
                return le32(&im.bytes, (addr - im.begin) as usize).unwrap_or(0);
            }
        }
        0
    }

    /// A `java.lang.String`'s text, when it is one in the images.
    fn string(&self, addr: u32) -> Option<String> {
        if addr == 0 {
            return None;
        }
        let count = self.u32(addr + ARRAY_LENGTH);
        let len = (count >> 1) as usize;
        let im = self
            .images
            .iter()
            .find(|im| addr >= im.begin && addr < im.begin + im.size)?;
        let start = (addr - im.begin + 16) as usize;
        if count & 1 == 0 {
            let b = im.bytes.get(start..start + len)?;
            Some(b.iter().map(|&c| c as char).collect())
        } else {
            let b = im.bytes.get(start..start + 2 * len)?;
            let u: Vec<u16> = b
                .chunks(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            Some(String::from_utf16_lossy(&u))
        }
    }

    /// The name of the class at `klass` (`Class.name_` is a cache that
    /// `getName()` fills; unnamed classes are reported by their address).
    pub fn class_name(&self, klass: u32) -> String {
        match self.string(self.u32(klass + CLASS_NAME)) {
            Some(n) => n,
            None => {
                let comp = self.u32(klass + CLASS_COMPONENT_TYPE);
                if comp != 0 {
                    format!("{}[]", self.class_name(comp))
                } else {
                    format!("class@{klass:#x}")
                }
            }
        }
    }
}

/// An object of an image's objects section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Obj {
    pub addr: u32,
    pub size: u32,
    pub klass: u32,
}

/// Walks the objects section of `im`; stops at the first object whose
/// size does not make sense (reported by the caller as unattributed).
pub fn walk_objects(heap: &Heap, im: &Image) -> Vec<Obj> {
    let (off, len) = im.sections[0];
    // The header is part of the objects section; objects follow it,
    // 8-byte aligned.
    let mut a = im.begin + off.max(HEADER_END);
    let end = im.begin + off + len;
    let mut out = Vec::new();
    while a + 8 <= end {
        let klass = heap.u32(a);
        if klass == 0 {
            // Region padding.
            a += 8;
            continue;
        }
        let cflags = heap.u32(klass + CLASS_FLAGS);
        let comp = heap.u32(klass + CLASS_COMPONENT_TYPE);
        let size = if cflags & FLAG_CLASS != 0 {
            heap.u32(a + CLASS_SIZE)
        } else if comp != 0 {
            let shift = heap.u32(comp + CLASS_PRIMITIVE_TYPE) >> 16;
            let n = heap.u32(a + ARRAY_LENGTH);
            let data = 12u32.next_multiple_of(1 << shift);
            data.saturating_add(n.saturating_mul(1 << shift))
        } else if cflags & FLAG_STRING != 0 {
            let count = heap.u32(a + ARRAY_LENGTH);
            let n = count >> 1;
            16 + if count & 1 == 0 { n } else { 2 * n }
        } else {
            heap.u32(klass + CLASS_OBJECT_SIZE)
        };
        if size < 8 || size > len {
            break;
        }
        out.push(Obj {
            addr: a,
            size,
            klass,
        });
        a = a.saturating_add(size.next_multiple_of(8));
    }
    out
}

/// What a changed word of an object is.
pub fn object_field(heap: &Heap, o: &Obj, off: u32) -> String {
    if off < OBJ_MONITOR_END {
        return "lock word (monitor_: thin locks, identity hash)".into();
    }
    let klass = o.klass;
    let cflags = heap.u32(klass + CLASS_FLAGS);
    if cflags & FLAG_CLASS != 0 {
        let own = heap.u32(o.addr + CLASS_FLAGS);
        let field = match off {
            CLASS_NAME => "Class.name_ (getName cache)",
            CLASS_EXT_DATA => "Class.ext_data_",
            x if x < CLASS_FIELDS => "Class references",
            x if x < CLASS_ACCESS_FLAGS => "Class.fields_/methods_",
            CLASS_ACCESS_FLAGS => "Class.access_flags_",
            CLASS_CLINIT_THREAD => "Class.clinit_thread_id_",
            CLASS_STATUS => "Class.status_ (initialization)",
            x if x < CLASS_END => "Class other primitive fields",
            x => {
                let statics = if own & FLAG_EMBEDDED_VTABLE != 0 {
                    let vlen = heap.u32(o.addr + CLASS_END);
                    // vtable_length_, then the IMT pointer and the vtable,
                    // 8-byte aligned.
                    (CLASS_END + 4).next_multiple_of(8) + 8 + 8 * vlen
                } else {
                    CLASS_END
                };
                if x < statics {
                    "Class embedded IMT/vtable"
                } else {
                    "Class static fields"
                }
            }
        };
        return field.into();
    }
    if cflags & FLAG_STRING != 0 {
        return if off == STRING_HASH {
            "String.hash_code_".into()
        } else {
            "String other".into()
        };
    }
    if heap.u32(klass + CLASS_COMPONENT_TYPE) != 0 {
        return format!("array elements: {}", heap.class_name(klass));
    }
    if cflags & FLAG_DEX_CACHE != 0 {
        return "DexCache fields (native arrays)".into();
    }
    format!("instance fields: {}", heap.class_name(klass))
}

/// What a changed word of an ArtMethod is.
pub fn method_field(off_in_method: u32) -> &'static str {
    match off_in_method {
        0 => "ArtMethod.declaring_class_",
        4 => "ArtMethod.access_flags_",
        8 => "ArtMethod.dex_method_index_",
        12 => "ArtMethod.method_index_/hotness_count_",
        16 | 20 => "ArtMethod.data_",
        24 | 28 => "ArtMethod.entry_point_ (quick code)",
        _ => "ArtMethod other",
    }
}

/// The `(start, length)` of each `LengthPrefixedArray<ArtMethod>` in the
/// ArtMethods section; empty when the walk does not end at the section's
/// end (then fields are not attributed).
pub fn method_arrays(im: &Image) -> Vec<(u32, u32)> {
    let (off, len) = im.sections[2];
    let end = off + len;
    let mut a = off;
    let mut out = Vec::new();
    while a < end {
        let n = le32(&im.bytes, a as usize).unwrap_or(u32::MAX);
        let size = n
            .saturating_mul(ART_METHOD_SIZE)
            .saturating_add(METHOD_ARRAY_HEADER);
        if a.saturating_add(size) > end {
            return vec![];
        }
        out.push((a, n));
        a += size;
    }
    out
}

/// Attribution of one image's private pages.
#[derive(Default, Debug)]
pub struct Report {
    /// Per page: offset, FNV-1a hash of the process's bytes, category.
    pub pages: Vec<(u32, u64, String)>,
    /// Category to (pages, changed words).
    pub categories: BTreeMap<String, (u64, u64)>,
    pub private_pages: u64,
    pub unchanged_pages: u64,
}

/// Attributes the private pages of `im` (`pages`: offset in the image and
/// the process's bytes of the page).
pub fn attribute(heap: &Heap, im: &Image, objs: &[Obj], pages: &[(u32, Vec<u8>)]) -> Report {
    let methods = method_arrays(im);
    let mut r = Report::default();
    for (off, now) in pages {
        r.private_pages += 1;
        let mut words: BTreeMap<String, u64> = BTreeMap::new();
        for w in 0..(PAGE / 4) as u32 {
            let o = off + w * 4;
            let old = le32(&im.bytes, o as usize).unwrap_or(0);
            let new = le32(now, (w * 4) as usize).unwrap_or(0);
            if old == new {
                continue;
            }
            let s = im.section_of(o);
            let cat = match s {
                0 => {
                    let addr = im.begin + o;
                    let i = objs.partition_point(|x| x.addr + x.size <= addr);
                    match objs.get(i).filter(|x| x.addr <= addr) {
                        Some(x) => object_field(heap, x, addr - x.addr),
                        None => "objects: outside the walked objects".into(),
                    }
                }
                2 if !methods.is_empty() => {
                    let i = methods.partition_point(|&(a, n)| {
                        a + METHOD_ARRAY_HEADER + n * ART_METHOD_SIZE <= o
                    });
                    match methods.get(i) {
                        Some(&(a, _)) if o >= a + METHOD_ARRAY_HEADER => {
                            method_field((o - a - METHOD_ARRAY_HEADER) % ART_METHOD_SIZE).into()
                        }
                        _ => "ArtMethod array length".into(),
                    }
                }
                usize::MAX => "outside every section".into(),
                s => format!("section {}", SECTIONS[s]),
            };
            *words.entry(cat).or_default() += 1;
        }
        let top = words
            .iter()
            .max_by_key(|(k, v)| (**v, std::cmp::Reverse((*k).clone())))
            .map(|(k, _)| k.clone());
        let hash = now.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        });
        r.pages.push((
            *off,
            hash,
            top.clone().unwrap_or_else(|| "(unchanged)".into()),
        ));
        match top {
            Some(t) => r.categories.entry(t).or_default().0 += 1,
            None => r.unchanged_pages += 1,
        }
        for (k, v) in words {
            r.categories.entry(k).or_default().1 += v;
        }
    }
    r
}

/// The `.art` images under `<art_root>/javalib/x86_64` and
/// `<art_root>/framework/x86_64`, by address.
pub fn load_images(art_root: &Path) -> Result<Vec<Image>> {
    let mut images = Vec::new();
    for dir in ["javalib", "framework"] {
        let d = art_root.join(dir).join("x86_64");
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "art") {
                let name = format!(
                    "{dir}/{}",
                    p.file_name().unwrap_or_default().to_string_lossy()
                );
                let bytes =
                    std::fs::read(&p).map_err(|e| Error::msg(format!("{}: {e}", p.display())))?;
                images.push(Image::parse(&name, bytes)?);
            }
        }
    }
    images.sort_by_key(|i| i.begin);
    if images.is_empty() {
        return Err(Error::msg(format!(
            "no boot image under {}",
            art_root.display()
        )));
    }
    Ok(images)
}

fn mib(pages: u64) -> f64 {
    pages as f64 * PAGE as f64 / (1024.0 * 1024.0)
}

/// The report: per image and section, then by category over all images.
pub fn render(images: &[Image], reports: &[Report], by_section: &[Vec<u64>]) -> String {
    let mut s = String::new();
    let total: u64 = reports.iter().map(|r| r.private_pages).sum();
    let _ = writeln!(
        s,
        "boot image private pages: {total} ({:.2} MiB)",
        mib(total)
    );
    let _ = writeln!(s, "\nimage,section,private pages,MiB");
    for (i, im) in images.iter().enumerate() {
        for (k, &n) in by_section[i].iter().enumerate() {
            if n > 0 {
                let name = SECTIONS.get(k).copied().unwrap_or("past the sections");
                let _ = writeln!(s, "{},{name},{n},{:.2}", im.name, mib(n));
            }
        }
        let u = reports[i].unchanged_pages;
        if u > 0 {
            let _ = writeln!(s, "{},(copied but unchanged),{u},{:.2}", im.name, mib(u));
        }
    }
    let mut all: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
    for r in reports {
        for (k, &(p, w)) in &r.categories {
            let e = all.entry(k.as_str()).or_default();
            e.0 += p;
            e.1 += w;
        }
    }
    let mut v: Vec<_> = all.into_iter().collect();
    v.sort_by_key(|(k, (p, w))| (std::cmp::Reverse(*p), std::cmp::Reverse(*w), *k));
    let _ = writeln!(s, "\ncategory,pages (most changed words),MiB,changed words");
    for (k, (p, w)) in v {
        let k = if k.contains(',') {
            format!("\"{k}\"")
        } else {
            k.to_string()
        };
        let _ = writeln!(s, "{k},{p},{:.2},{w}", mib(p));
    }
    s
}

pub fn run(o: &Options) -> Result<()> {
    let images = load_images(&o.art_root)?;
    let pages = read_private_pages(o.pid, &images)?;
    let heap = Heap { images: &images };
    let mut reports = Vec::new();
    let mut by_section = Vec::new();
    for (im, pages) in images.iter().zip(&pages) {
        let objs = walk_objects(&heap, im);
        let mut secs = vec![0u64; SECTIONS.len() + 1];
        for (off, _) in pages {
            let s = im.section_of(*off);
            secs[s.min(SECTIONS.len())] += 1;
        }
        reports.push(attribute(&heap, im, &objs, pages));
        by_section.push(secs);
    }
    let text = render(&images, &reports, &by_section);
    if let Some(p) = &o.pages {
        let mut t = String::from(
            "image,offset,hash,category
",
        );
        for (im, r) in images.iter().zip(&reports) {
            for (off, h, c) in &r.pages {
                let _ = writeln!(t, "{},{off:#x},{h:016x},\"{c}\"", im.name);
            }
        }
        std::fs::write(p, t).map_err(|e| Error::msg(format!("{}: {e}", p.display())))?;
    }
    match &o.out {
        Some(p) => {
            std::fs::write(p, &text).map_err(|e| Error::msg(format!("{}: {e}", p.display())))?
        }
        None => print!("{text}"),
    }
    Ok(())
}

#[cfg(not(windows))]
fn read_private_pages(_pid: u32, _images: &[Image]) -> Result<Vec<Vec<(u32, Vec<u8>)>>> {
    Err(Error::msg("boot-image-writes runs on Windows only"))
}

/// The private pages of one image: (page index, page bytes).
#[cfg(windows)]
type PrivatePages = Vec<(u32, Vec<u8>)>;

/// For each image, the pages of its view that are private copies in the
/// process (`PAGE_READWRITE` where the view is `PAGE_WRITECOPY`), with
/// their offset in the image and their contents.
#[cfg(windows)]
fn read_private_pages(pid: u32, images: &[Image]) -> Result<Vec<PrivatePages>> {
    use std::ffi::c_void;

    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_READWRITE,
        VirtualQueryEx,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
    };

    struct Handle(HANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle was opened here and is closed once.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    // SAFETY: OpenProcess returns an owned handle, closed by `Handle`.
    let process = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid) }
        .map_err(|e| Error::msg(format!("cannot open process {pid}: {e}")))?;
    let process = Handle(process);
    let mut out = Vec::new();
    for im in images {
        let mut pages = Vec::new();
        let start = im.begin as usize;
        let end = start + (im.size as usize).next_multiple_of(PAGE);
        let mut a = start;
        while a < end {
            let mut mbi = MEMORY_BASIC_INFORMATION::default();
            // SAFETY: mbi is a valid out buffer of the given size.
            let n = unsafe {
                VirtualQueryEx(
                    process.0,
                    Some(a as *const c_void),
                    &mut mbi,
                    std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if n == 0 {
                break;
            }
            let next = (mbi.BaseAddress as usize + mbi.RegionSize).min(end);
            let written = mbi.State == MEM_COMMIT
                && (mbi.Protect == PAGE_READWRITE || mbi.Protect == PAGE_EXECUTE_READWRITE);
            if written {
                let mut p = a;
                while p < next {
                    let mut buf = vec![0u8; PAGE];
                    // SAFETY: buf holds PAGE bytes; the source is read in
                    // the other process.
                    let ok = unsafe {
                        ReadProcessMemory(
                            process.0,
                            p as *const c_void,
                            buf.as_mut_ptr() as *mut c_void,
                            PAGE,
                            None,
                        )
                    };
                    if ok.is_ok() {
                        pages.push(((p - start) as u32, buf));
                    }
                    p += PAGE;
                }
            }
            a = next.max(a + PAGE);
        }
        out.push(pages);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny image: header, java.lang.Class (its own class), a class
    /// `Foo` with one static field, a `Foo` instance and a String.
    fn image() -> Image {
        let begin = 0x6000_0000u32;
        let mut b = vec![0u8; 0x2000];
        b[..4].copy_from_slice(b"art\n");
        let put = |b: &mut Vec<u8>, off: u32, v: u32| {
            b[off as usize..off as usize + 4].copy_from_slice(&v.to_le_bytes())
        };
        put(&mut b, 16, begin);
        put(&mut b, 20, 0x1000);
        // objects section: [0, 0x400)
        put(&mut b, 72, 0);
        put(&mut b, 76, 0x400);
        // ArtMethods section: [0x400, 0x448): one array of two methods.
        put(&mut b, 72 + 16, 0x400);
        put(&mut b, 72 + 20, 8 + 2 * 32);
        put(&mut b, 0x400, 2);
        let class_class = begin + 0x108;
        // java.lang.Class: size 0x80, flags kClassFlagClass.
        put(&mut b, 0x108, class_class);
        put(&mut b, 0x108 + CLASS_FLAGS, FLAG_CLASS);
        put(&mut b, 0x108 + CLASS_SIZE, 0x78);
        put(&mut b, 0x108 + CLASS_OBJECT_SIZE, 0x78);
        // Foo: a class object of size 0x78 (static fields at 108..120).
        let foo = begin + 0x180;
        put(&mut b, 0x180, class_class);
        put(&mut b, 0x180 + CLASS_SIZE, 0x78);
        put(&mut b, 0x180 + CLASS_OBJECT_SIZE, 16);
        // A Foo instance at 0x1f8, 16 bytes.
        put(&mut b, 0x1f8, foo);
        // String class (flags string) and a string at 0x280.
        let string_class = begin + 0x208;
        put(&mut b, 0x208, class_class);
        put(&mut b, 0x208 + CLASS_SIZE, 0x78);
        put(&mut b, 0x208 + CLASS_FLAGS, FLAG_STRING);
        put(&mut b, 0x280, string_class);
        put(&mut b, 0x280 + ARRAY_LENGTH, 3 << 1);
        b[0x290..0x293].copy_from_slice(b"Foo");
        put(&mut b, 0x180 + CLASS_NAME, begin + 0x280);
        Image::parse("t.art", b).unwrap()
    }

    #[test]
    fn walks_and_attributes() {
        let im = image();
        let images = [im];
        let heap = Heap { images: &images };
        let im = &images[0];
        let objs = walk_objects(&heap, im);
        let addrs: Vec<u32> = objs.iter().map(|o| o.addr - im.begin).collect();
        assert_eq!(addrs, vec![0x108, 0x180, 0x1f8, 0x208, 0x280]);
        assert_eq!(heap.class_name(im.begin + 0x180), "Foo");

        let mut page = im.bytes[..PAGE].to_vec();
        let mut set = |off: usize| page[off] ^= 1;
        set(0x180 + CLASS_STATUS as usize);
        set(0x180 + 110);
        set(0x180 + 112);
        set(0x1f8 + 4);
        set(0x1f8 + 8);
        set(0x280 + STRING_HASH as usize);
        set(0x400 + 8 + 32 + 24);
        set(0x400 + 8 + 12);
        let r = attribute(&heap, im, &objs, &[(0, page)]);
        let w = |k: &str| r.categories.get(k).map(|x| x.1).unwrap_or(0);
        assert_eq!(w("Class.status_ (initialization)"), 1);
        assert_eq!(w("Class static fields"), 2);
        assert_eq!(w("lock word (monitor_: thin locks, identity hash)"), 1);
        assert_eq!(w("instance fields: Foo"), 1);
        assert_eq!(w("String.hash_code_"), 1);
        assert_eq!(w("ArtMethod.entry_point_ (quick code)"), 1);
        assert_eq!(w("ArtMethod.method_index_/hotness_count_"), 1);
        assert_eq!(r.private_pages, 1);
        assert_eq!(r.categories.values().map(|x| x.0).sum::<u64>(), 1);
    }

    #[test]
    fn unchanged_page() {
        let im = image();
        let images = [im];
        let heap = Heap { images: &images };
        let page = images[0].bytes[PAGE..2 * PAGE].to_vec();
        let r = attribute(&heap, &images[0], &[], &[(PAGE as u32, page)]);
        assert_eq!(r.unchanged_pages, 1);
    }

    /// Walks a real boot image to the end of every objects section (run
    /// with `ANDRUNA_TEST_ART_ROOT=<art-root> cargo test -- --ignored`).
    #[test]
    #[ignore]
    fn walks_a_real_boot_image() {
        let root = std::env::var_os("ANDRUNA_TEST_ART_ROOT").expect("ANDRUNA_TEST_ART_ROOT");
        let images = load_images(Path::new(&root)).unwrap();
        let heap = Heap { images: &images };
        for im in &images {
            let objs = walk_objects(&heap, im);
            let (off, len) = im.sections[0];
            let end = objs.last().map(|o| o.addr + o.size).unwrap_or(0);
            let classes = objs
                .iter()
                .filter(|o| heap.u32(o.klass + CLASS_FLAGS) & FLAG_CLASS != 0)
                .count();
            eprintln!(
                "{}: {} objects, {classes} classes, walked to {:#x} of {:#x}; methods arrays {}",
                im.name,
                objs.len(),
                end - im.begin,
                off + len,
                method_arrays(im).len()
            );
            assert!(
                off + len - (end - im.begin) < 64,
                "{}: the walk stopped early",
                im.name
            );
            assert!(!method_arrays(im).is_empty() || im.sections[2].1 == 0);
        }
    }
}
