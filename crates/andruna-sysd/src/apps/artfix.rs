//! The start-up fixup of the boot image's ArtMethods, done once by sysd in
//! the view file ([ADR 0173](../../../../docs/decisions/0173-boot-image-shared-pages.md)).
//!
//! Every process that is not zygote runs a loop over the boot image's
//! ArtMethods in `ClassLinker::AddImageSpace`. It turns `data_` from a
//! code item offset into a pointer into the dex file, clears the
//! memory-shared flag and resets the hotness counter, and replaces the
//! nterp trampoline entry point. Each write makes a private copy of a
//! shared view page (about 13 MiB per process).
//!
//! The view places the boot class path `.vdex` files, which hold the dex
//! files, at fixed addresses (lx maps them there), so sysd can write the
//! final `data_` here. ART's patch
//! `patches/art/0007-boot-image-fixup-writes-only-changes.patch` writes a
//! field only when its value changes and keeps the memory-shared flag, as
//! a zygote child does, so the flags and hotness counters dex2oat wrote
//! are already final.
//!
//! libart has no fixed address (ADR 0171 is not in place), so the nterp
//! entry point cannot be written ahead. Where the runtime uses nterp
//! (arm64), the oat file's nterp trampoline stays as the entry point.
//! Where it does not (x86_64, patch 0003), the entry point becomes the oat
//! file's quick-to-interpreter bridge trampoline, as the ART patch does.
//!
//! The layouts are those of the pinned ART (`android-17.0.0_r1`). An image
//! of another version, or one whose structures do not check out, is left
//! as it is; ART then fixes it up itself, a private page per write, as
//! before. A pointer written for a dex file that a process maps elsewhere
//! is caught by the ART patch, which then reads the offset from the file.

use std::collections::HashMap;
use std::io;

/// Whether the runtime of this build runs boot image methods in nterp.
pub const NTERP: bool = !cfg!(target_arch = "x86_64");

const PAGE: usize = 0x1000;
/// ART's segment alignment for images (`kElfSegmentAlignment`).
const IMAGE_ALIGN: usize = 0x4000;

// ImageHeader (art/runtime/oat/image.h).
const IMAGE_MAGIC: &[u8; 4] = b"art\n";
const IMAGE_VERSION: &[u8; 4] = b"119\0";
const H_IMAGE_BEGIN: usize = 16;
const H_IMAGE_SIZE: usize = 20;
const H_OAT_DATA_BEGIN: usize = 36;
const H_IMAGE_ROOTS: usize = 64;
const H_POINTER_SIZE: usize = 68;
const H_SECTIONS: usize = 72;
const SECTION_ART_METHODS: usize = 2;
const H_BLOCKS_COUNT: usize = 256;

// OatHeader (art/runtime/oat/oat.h).
const OAT_MAGIC: &[u8; 4] = b"oat\n";
const OAT_VERSION: &[u8; 4] = b"275\0";
const OAT_QUICK_TO_INTERPRETER_BRIDGE: usize = 60;
const OAT_NTERP_TRAMPOLINE: usize = 64;
/// The fixed part of the header that the fixup reads.
pub const OAT_HEADER_LEN: usize = 68;

// VdexFile (art/runtime/vdex_file.h).
const VDEX_MAGIC: &[u8; 4] = b"vdex";
const VDEX_VERSION: &[u8; 4] = b"027\0";
const VDEX_SECTION_COUNT: usize = 8;
const VDEX_SECTIONS: usize = 12;
const VDEX_SECTION_HEADER: usize = 12;
const VDEX_CHECKSUM_SECTION: u32 = 0;
const VDEX_DEX_SECTION: u32 = 1;

// DexFile::Header and HeaderV41 (art/libdexfile/dex/dex_file.h).
const DEX_MAGIC: &[u8; 4] = b"dex\n";
const DEX_FILE_SIZE: usize = 32;
const DEX_HEADER_SIZE: usize = 36;
const DEX_CONTAINER_SIZE: usize = 112;
const DEX_HEADER_OFFSET: usize = 116;
const DEX_HEADER_LEN: usize = 0x70;
const DEX_HEADER_V41_LEN: usize = 0x78;

// mirror::ObjectArray and mirror::Class, compressed references.
const ARRAY_LENGTH: u32 = 8;
const ARRAY_DATA: u32 = 12;
const CLASS_DEX_CACHE: u32 = 16;
const CLASS_ACCESS_FLAGS: u32 = 56;

// ArtMethod, 64-bit, in `LengthPrefixedArray`s; `declaring_class_` is the
// first field.
const METHOD_SIZE: usize = 32;
const METHOD_ARRAY_DATA: usize = 8;
const M_ACCESS_FLAGS: usize = 4;
const M_DATA: usize = 16;
const M_ENTRY_POINT: usize = 24;

// Access flags (art/libdexfile/dex/modifiers.h).
const ACC_NATIVE: u32 = 0x0100;
const ACC_ABSTRACT: u32 = 0x0400;
const ACC_CLASS_IS_PROXY: u32 = 0x0004_0000;

fn u32_at(b: &[u8], off: usize) -> Option<u32> {
    b.get(off..off.checked_add(4)?)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u64_at(b: &[u8], off: usize) -> Option<u64> {
    let s = b.get(off..off.checked_add(8)?)?;
    let mut a = [0u8; 8];
    a.copy_from_slice(s);
    Some(u64::from_le_bytes(a))
}

/// The data of one dex file as ART sees it once the `.vdex` file is mapped
/// (`DexFile::DataBegin`, `DataSize`): code item offsets are relative to
/// `data_begin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dex {
    pub data_begin: u64,
    pub data_size: u64,
}

/// The dex files of a `.vdex` file mapped at `addr`, in order, as ART
/// opens them (`VdexFile::GetNextDexFileData`, `DexFile::GetDataRange`);
/// `read(offset, len)` reads the file and may return fewer bytes at its
/// end. `None` when the file holds no dex files or is not of the pinned
/// version.
pub fn vdex_dex_files(
    addr: u64,
    read: &mut dyn FnMut(u64, usize) -> io::Result<Vec<u8>>,
) -> io::Result<Option<Vec<Dex>>> {
    let h = read(0, VDEX_SECTIONS + 4 * VDEX_SECTION_HEADER)?;
    if !h.starts_with(VDEX_MAGIC) || h.get(4..8) != Some(&VDEX_VERSION[..]) {
        return Ok(None);
    }
    let section = |kind: u32| -> Option<(u64, u64)> {
        let at = VDEX_SECTIONS + kind as usize * VDEX_SECTION_HEADER;
        if kind >= u32_at(&h, VDEX_SECTION_COUNT)? || u32_at(&h, at)? != kind {
            return None;
        }
        Some((
            u64::from(u32_at(&h, at + 4)?),
            u64::from(u32_at(&h, at + 8)?),
        ))
    };
    let (Some((_, checksums)), Some((start, size))) =
        (section(VDEX_CHECKSUM_SECTION), section(VDEX_DEX_SECTION))
    else {
        return Ok(None);
    };
    let count = checksums / 4;
    if count == 0 || size == 0 {
        return Ok(None);
    }
    let end = start + size;
    let mut cursor = start;
    let mut out = Vec::new();
    for _ in 0..count {
        let d = read(cursor, DEX_HEADER_V41_LEN)?;
        if cursor + DEX_HEADER_LEN as u64 > end || d.len() < DEX_HEADER_LEN {
            return Ok(None);
        }
        if !d.starts_with(DEX_MAGIC) {
            return Ok(None);
        }
        let file_size = u64::from(u32_at(&d, DEX_FILE_SIZE).unwrap_or(0));
        let header_size = u32_at(&d, DEX_HEADER_SIZE).unwrap_or(0) as usize;
        let (begin, len) = if header_size >= DEX_HEADER_V41_LEN && d.len() >= DEX_HEADER_V41_LEN {
            let header_offset = u64::from(u32_at(&d, DEX_HEADER_OFFSET).unwrap_or(0));
            let container = u64::from(u32_at(&d, DEX_CONTAINER_SIZE).unwrap_or(0));
            match cursor.checked_sub(header_offset) {
                Some(b) if b >= start => (b, container),
                _ => return Ok(None),
            }
        } else {
            (cursor, file_size)
        };
        if file_size == 0 || begin + len > end {
            return Ok(None);
        }
        out.push(Dex {
            data_begin: addr + begin,
            data_size: len,
        });
        cursor = (cursor + file_size).next_multiple_of(4);
    }
    Ok(Some(out))
}

/// The oat file trampolines the fixup writes or replaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trampolines {
    pub quick_to_interpreter_bridge: u64,
    pub nterp: u64,
}

/// The trampolines of the oat file whose header (`OAT_HEADER_LEN` bytes
/// or more) is at `oat_data_begin`; `None` when it is not of the pinned
/// version or has none.
pub fn oat_trampolines(oat_data_begin: u64, header: &[u8]) -> Option<Trampolines> {
    if !header.starts_with(OAT_MAGIC) || header.get(4..8) != Some(&OAT_VERSION[..]) {
        return None;
    }
    let bridge = u32_at(header, OAT_QUICK_TO_INTERPRETER_BRIDGE)?;
    let nterp = u32_at(header, OAT_NTERP_TRAMPOLINE)?;
    (bridge != 0 && nterp != 0).then(|| Trampolines {
        quick_to_interpreter_bridge: oat_data_begin + u64::from(bridge),
        nterp: oat_data_begin + u64::from(nterp),
    })
}

/// `(image_begin, oat_data_begin)` of an `.art` image's header.
pub fn image_addresses(header: &[u8]) -> Option<(u64, u64)> {
    if !header.starts_with(IMAGE_MAGIC) {
        return None;
    }
    Some((
        u64::from(u32_at(header, H_IMAGE_BEGIN)?),
        u64::from(u32_at(header, H_OAT_DATA_BEGIN)?),
    ))
}

/// One `.art` image as it goes into the view: its bytes from the image
/// begin, and the dex files of its `.vdex` file at their place in the view
/// (`None` when they are not there).
pub struct Image {
    pub bytes: Vec<u8>,
    pub dex: Option<Vec<Dex>>,
}

/// What [`fix`] wrote into one image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fixed {
    pub code_items: usize,
    pub entry_points: usize,
}

/// The writes planned for one image, `(offset, value, is a code item)`,
/// or why it is left as it is.
type Plan = Result<Vec<(usize, u64, bool)>, &'static str>;

/// An image parsed for the fixup.
struct Parsed {
    begin: u64,
    /// Where lx compares the view with the file (the first and the last
    /// page that ART maps): nothing is written there.
    guard_end: usize,
    dex_caches: Vec<u32>,
    methods: Vec<usize>,
}

fn parse(b: &[u8]) -> Result<Parsed, &'static str> {
    if !b.starts_with(IMAGE_MAGIC) || b.len() < PAGE {
        return Err("not an ART image");
    }
    if b.get(4..8) != Some(&IMAGE_VERSION[..]) {
        return Err("an image of another ART version");
    }
    if u32_at(b, H_POINTER_SIZE) != Some(8) {
        return Err("not a 64-bit image");
    }
    if u32_at(b, H_BLOCKS_COUNT) != Some(0) {
        return Err("a compressed image");
    }
    let begin = u64::from(u32_at(b, H_IMAGE_BEGIN).ok_or("truncated header")?);
    let size = u32_at(b, H_IMAGE_SIZE).ok_or("truncated header")? as usize;
    let guard_end = size.next_multiple_of(IMAGE_ALIGN).saturating_sub(PAGE);
    let obj = |addr: u32| -> Option<u32> {
        let off = u64::from(addr).checked_sub(begin)?;
        u32_at(b, usize::try_from(off).ok()?)
    };
    let roots = u32_at(b, H_IMAGE_ROOTS).ok_or("truncated header")?;
    // `ImageHeader::kDexCaches` is the first image root.
    let caches = obj(roots.wrapping_add(ARRAY_DATA));
    let caches = caches.ok_or("no image roots")?;
    let n = obj(caches.wrapping_add(ARRAY_LENGTH));
    let n = n.ok_or("no dex caches")?;
    let first = caches.wrapping_add(ARRAY_DATA);
    let dex_caches = (0..n)
        .map(|i| obj(first.wrapping_add(i.wrapping_mul(4))))
        .collect::<Option<Vec<u32>>>()
        .ok_or("a dex cache is outside the image")?;
    let at = H_SECTIONS + 8 * SECTION_ART_METHODS;
    let off = u32_at(b, at).ok_or("truncated header")? as usize;
    let end = off + u32_at(b, at + 4).ok_or("truncated header")? as usize;
    if end > b.len() {
        return Err("the ArtMethods section is outside the file");
    }
    let mut methods = Vec::new();
    let mut a = off;
    while a < end {
        let count = u32_at(b, a).ok_or("truncated ArtMethods")? as usize;
        let len = METHOD_ARRAY_DATA + count * METHOD_SIZE;
        if a + len > end {
            return Err("the ArtMethod arrays do not fill their section");
        }
        methods.extend((0..count).map(|i| a + METHOD_ARRAY_DATA + i * METHOD_SIZE));
        a += len;
    }
    Ok(Parsed {
        begin,
        guard_end,
        dex_caches,
        methods,
    })
}

/// Writes the final `data_` and entry points into `images` (all of the
/// boot image's, so that a method's declaring class and dex cache can be
/// in another one); `trampolines` are those of the primary boot image's
/// oat file. Returns, per image, what was written, or why it was left as
/// it is.
pub fn fix(
    images: &mut [Image],
    trampolines: Option<Trampolines>,
) -> Vec<Result<Fixed, &'static str>> {
    let parsed: Vec<Result<Parsed, &'static str>> =
        images.iter().map(|im| parse(&im.bytes)).collect();
    // A dex cache's image and index, to find a method's dex file.
    let mut caches: HashMap<u32, (usize, usize)> = HashMap::new();
    for (i, p) in parsed.iter().enumerate() {
        if let Ok(p) = p {
            for (j, c) in p.dex_caches.iter().enumerate() {
                caches.insert(*c, (i, j));
            }
        }
    }
    // The word at `addr + off` of whichever image holds it.
    let read = |addr: u32, off: u32| -> Option<u32> {
        let addr = u64::from(addr) + u64::from(off);
        parsed.iter().zip(images.iter()).find_map(|(p, im)| {
            let p = p.as_ref().ok()?;
            let off = usize::try_from(addr.checked_sub(p.begin)?).ok()?;
            u32_at(&im.bytes, off)
        })
    };
    let mut plans: Vec<Plan> = Vec::new();
    for (i, p) in parsed.iter().enumerate() {
        let p = match p {
            Ok(p) => p,
            Err(e) => {
                plans.push(Err(*e));
                continue;
            }
        };
        let b = &images[i].bytes;
        let mut writes = Vec::new();
        let mut bad = None;
        for &m in &p.methods {
            let (klass, flags) = match (u32_at(b, m), u32_at(b, m + M_ACCESS_FLAGS)) {
                (Some(k), Some(f)) => (k, f),
                _ => {
                    bad = Some("truncated ArtMethod");
                    break;
                }
            };
            if klass == 0 {
                // A runtime method.
                continue;
            }
            if let Some(t) = trampolines
                && !NTERP
                && u64_at(b, m + M_ENTRY_POINT) == Some(t.nterp)
            {
                writes.push((m + M_ENTRY_POINT, t.quick_to_interpreter_bridge, false));
            }
            // `ArtMethod::HasCodeItem`.
            if flags & (ACC_NATIVE | ACC_ABSTRACT) != 0 {
                continue;
            }
            let Some(class_flags) = read(klass, CLASS_ACCESS_FLAGS) else {
                // The declaring class is in no image here: left to ART.
                continue;
            };
            if class_flags & ACC_CLASS_IS_PROXY != 0 {
                continue;
            }
            let data = u64_at(b, m + M_DATA).unwrap_or(0);
            if data == 0 {
                continue;
            }
            let cache = read(klass, CLASS_DEX_CACHE);
            let Some(&(ci, cj)) = cache.and_then(|c| caches.get(&c)) else {
                continue;
            };
            let Some(dex) = images[ci].dex.as_ref().and_then(|d| d.get(cj)) else {
                continue;
            };
            if data >= dex.data_size {
                bad = Some("a code item offset is outside its dex file");
                break;
            }
            writes.push((m + M_DATA, dex.data_begin + data, true));
        }
        plans.push(match bad {
            Some(e) => Err(e),
            None => Ok(writes),
        });
    }
    let mut out = Vec::new();
    for (i, plan) in plans.into_iter().enumerate() {
        let writes = match plan {
            Ok(w) => w,
            Err(e) => {
                out.push(Err(e));
                continue;
            }
        };
        let guard_end = parsed[i].as_ref().map(|p| p.guard_end).unwrap_or(0);
        let b = &mut images[i].bytes;
        let mut fixed = Fixed::default();
        for (off, value, code_item) in writes {
            if off < PAGE || off + 8 > guard_end {
                continue;
            }
            b[off..off + 8].copy_from_slice(&value.to_le_bytes());
            if code_item {
                fixed.code_items += 1;
            } else {
                fixed.entry_points += 1;
            }
        }
        out.push(Ok(fixed));
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn put32(b: &mut [u8], off: usize, v: u32) {
        b[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn put64(b: &mut [u8], off: usize, v: u64) {
        b[off..off + 8].copy_from_slice(&v.to_le_bytes());
    }

    /// A `.vdex` file with dex files of `sizes` bytes (classic headers;
    /// with `v41`, the second and third share one container).
    pub(crate) fn vdex(sizes: &[u32], v41: bool) -> Vec<u8> {
        let start = 0x100usize;
        let mut dex = Vec::new();
        for (i, &s) in sizes.iter().enumerate() {
            let mut d = vec![0u8; s as usize];
            d[..8].copy_from_slice(b"dex\n041\0");
            put32(&mut d, DEX_FILE_SIZE, s);
            if v41 && i > 0 {
                put32(&mut d, DEX_HEADER_SIZE, DEX_HEADER_V41_LEN as u32);
                let first = sizes[1];
                let container = first + sizes[2..].iter().sum::<u32>();
                put32(&mut d, DEX_CONTAINER_SIZE, container);
                put32(&mut d, DEX_HEADER_OFFSET, if i == 1 { 0 } else { first });
            } else {
                put32(&mut d, DEX_HEADER_SIZE, DEX_HEADER_LEN as u32);
            }
            dex.extend_from_slice(&d);
            while dex.len() % 4 != 0 {
                dex.push(0);
            }
        }
        let mut b = vec![0u8; start];
        b[..8].copy_from_slice(b"vdex027\0");
        put32(&mut b, VDEX_SECTION_COUNT, 4);
        let sections = [
            (0u32, 0x80u32, 4 * sizes.len() as u32),
            (1, start as u32, dex.len() as u32),
            (2, 0, 0),
            (3, 0, 0),
        ];
        for (k, (kind, off, len)) in sections.iter().enumerate() {
            let at = VDEX_SECTIONS + k * VDEX_SECTION_HEADER;
            put32(&mut b, at, *kind);
            put32(&mut b, at + 4, *off);
            put32(&mut b, at + 8, *len);
        }
        b.extend_from_slice(&dex);
        b
    }

    pub(crate) fn reader(b: &[u8]) -> impl FnMut(u64, usize) -> io::Result<Vec<u8>> + '_ {
        move |off, len| {
            let s = (off as usize).min(b.len());
            Ok(b[s..(s + len).min(b.len())].to_vec())
        }
    }

    #[test]
    fn dex_files_of_a_vdex() {
        let v = vdex(&[0x90, 0x75, 0x80], false);
        let d = vdex_dex_files(0x7000_0000, &mut reader(&v))
            .unwrap()
            .unwrap();
        assert_eq!(
            d,
            vec![
                Dex {
                    data_begin: 0x7000_0100,
                    data_size: 0x90
                },
                Dex {
                    data_begin: 0x7000_0190,
                    data_size: 0x75
                },
                // 4-byte aligned after the previous one.
                Dex {
                    data_begin: 0x7000_0208,
                    data_size: 0x80
                },
            ]
        );
        // Container dex files: the data starts at the container's first.
        let v = vdex(&[0x90, 0x80, 0x88], true);
        let d = vdex_dex_files(0x7000_0000, &mut reader(&v))
            .unwrap()
            .unwrap();
        assert_eq!(d[1], d[2]);
        assert_eq!(
            d[1],
            Dex {
                data_begin: 0x7000_0190,
                data_size: 0x108
            }
        );
        // Not a vdex of this version, or no dex files.
        let mut other = v.clone();
        other[4..8].copy_from_slice(b"026\0");
        assert_eq!(vdex_dex_files(0, &mut reader(&other)).unwrap(), None);
        assert_eq!(vdex_dex_files(0, &mut reader(&v[..0x40])).unwrap(), None);
    }

    #[test]
    fn trampolines_of_an_oat_header() {
        let mut h = vec![0u8; OAT_HEADER_LEN];
        h[..8].copy_from_slice(b"oat\n275\0");
        put32(&mut h, OAT_QUICK_TO_INTERPRETER_BRIDGE, 0x1040);
        put32(&mut h, OAT_NTERP_TRAMPOLINE, 0x1080);
        assert_eq!(
            oat_trampolines(0x6100_0000, &h),
            Some(Trampolines {
                quick_to_interpreter_bridge: 0x6100_1040,
                nterp: 0x6100_1080
            })
        );
        put32(&mut h, OAT_NTERP_TRAMPOLINE, 0);
        assert_eq!(oat_trampolines(0x6100_0000, &h), None);
        h[4..8].copy_from_slice(b"274\0");
        assert_eq!(oat_trampolines(0x6100_0000, &h), None);
    }

    /// An image for [`fix`] with one class.
    pub(crate) struct ImageSpec {
        pub begin: u32,
        pub size: u32,
        /// The methods, `(access flags, data, entry point)`.
        pub methods: Vec<(u32, u64, u64)>,
        /// The declaring class of every method: `None` for this image's
        /// class, else an address.
        pub declaring: Option<u32>,
        /// How many dex caches the image roots list.
        pub dex_caches: u32,
        /// The class's dex cache (an address).
        pub class_dex_cache: u32,
        pub class_flags: u32,
    }

    pub(crate) const ROOTS: u32 = 0x200;
    pub(crate) const CACHES: u32 = 0x220;
    pub(crate) const CLASS: u32 = 0x300;
    pub(crate) const CACHE0: u32 = 0x400;
    pub(crate) const METHODS: usize = 0x1000;

    /// An image: header, image roots at `ROOTS`, the dex caches array at
    /// `CACHES` (caches at `CACHE0 + 0x10 * i`), one class at `CLASS`, and
    /// one ArtMethod array at `METHODS`.
    pub(crate) fn image(s: &ImageSpec) -> Vec<u8> {
        let mut b = vec![0u8; s.size.next_multiple_of(IMAGE_ALIGN as u32) as usize];
        b[..8].copy_from_slice(b"art\n119\0");
        put32(&mut b, H_IMAGE_BEGIN, s.begin);
        put32(&mut b, H_IMAGE_SIZE, s.size);
        put32(&mut b, H_IMAGE_ROOTS, s.begin + ROOTS);
        put32(&mut b, H_POINTER_SIZE, 8);
        put32(&mut b, ROOTS as usize + ARRAY_LENGTH as usize, 3);
        put32(&mut b, (ROOTS + ARRAY_DATA) as usize, s.begin + CACHES);
        put32(&mut b, (CACHES + ARRAY_LENGTH) as usize, s.dex_caches);
        for i in 0..s.dex_caches {
            put32(
                &mut b,
                (CACHES + ARRAY_DATA + 4 * i) as usize,
                s.begin + CACHE0 + 0x10 * i,
            );
        }
        put32(
            &mut b,
            (CLASS + CLASS_DEX_CACHE) as usize,
            s.class_dex_cache,
        );
        put32(&mut b, (CLASS + CLASS_ACCESS_FLAGS) as usize, s.class_flags);
        let n = s.methods.len();
        let at = H_SECTIONS + 8 * SECTION_ART_METHODS;
        put32(&mut b, at, METHODS as u32);
        put32(&mut b, at + 4, (METHOD_ARRAY_DATA + n * METHOD_SIZE) as u32);
        put32(&mut b, METHODS, n as u32);
        for (i, (flags, data, entry)) in s.methods.iter().enumerate() {
            let m = METHODS + METHOD_ARRAY_DATA + i * METHOD_SIZE;
            put32(&mut b, m, s.declaring.unwrap_or(s.begin + CLASS));
            put32(&mut b, m + M_ACCESS_FLAGS, *flags);
            put64(&mut b, m + M_DATA, *data);
            put64(&mut b, m + M_ENTRY_POINT, *entry);
        }
        b
    }

    pub(crate) fn method(b: &[u8], i: usize) -> (u64, u64) {
        let m = METHODS + METHOD_ARRAY_DATA + i * METHOD_SIZE;
        (
            u64_at(b, m + M_DATA).unwrap(),
            u64_at(b, m + M_ENTRY_POINT).unwrap(),
        )
    }

    const T: Trampolines = Trampolines {
        quick_to_interpreter_bridge: 0x6200_0040,
        nterp: 0x6200_0080,
    };
    const COMPILED: u64 = 0x6200_4000;

    fn spec(begin: u32, methods: Vec<(u32, u64, u64)>) -> ImageSpec {
        ImageSpec {
            begin,
            size: 0x5000,
            methods,
            declaring: None,
            dex_caches: 2,
            class_dex_cache: begin + CACHE0 + 0x10,
            class_flags: 0,
        }
    }

    fn dexes() -> Option<Vec<Dex>> {
        Some(vec![
            Dex {
                data_begin: 0x7000_0100,
                data_size: 0x1000,
            },
            Dex {
                data_begin: 0x7000_2000,
                data_size: 0x800,
            },
        ])
    }

    #[test]
    fn fixes_code_items_and_entry_points() {
        let bridge_or_nterp = if NTERP {
            T.nterp
        } else {
            T.quick_to_interpreter_bridge
        };
        let mut images = vec![Image {
            bytes: image(&spec(
                0x6000_0000,
                vec![
                    // An interpreted method: both change.
                    (0x1, 0x123, T.nterp),
                    // Compiled code: only the code item.
                    (0x9, 0x7f0, COMPILED),
                    // Native and abstract methods have no code item.
                    (ACC_NATIVE, 0, COMPILED),
                    (ACC_ABSTRACT, 0x55, T.nterp),
                ],
            )),
            dex: dexes(),
        }];
        let r = fix(&mut images, Some(T));
        let b = &images[0].bytes;
        assert_eq!(method(b, 0), (0x7000_2000 + 0x123, bridge_or_nterp));
        assert_eq!(method(b, 1), (0x7000_2000 + 0x7f0, COMPILED));
        assert_eq!(method(b, 2), (0, COMPILED));
        assert_eq!(method(b, 3), (0x55, bridge_or_nterp));
        let entries = if NTERP { 0 } else { 2 };
        assert_eq!(
            r,
            vec![Ok(Fixed {
                code_items: 2,
                entry_points: entries
            })]
        );
    }

    #[test]
    fn leaves_what_it_cannot_fix() {
        // No dex files in the view: the code items stay offsets.
        let mut images = vec![Image {
            bytes: image(&spec(0x6000_0000, vec![(0x1, 0x123, COMPILED)])),
            dex: None,
        }];
        assert_eq!(fix(&mut images, Some(T)), vec![Ok(Fixed::default())]);
        assert_eq!(method(&images[0].bytes, 0), (0x123, COMPILED));
        // An offset beyond its dex file: the whole image is left alone.
        let mut images = vec![Image {
            bytes: image(&spec(
                0x6000_0000,
                vec![(0x1, 0x100, T.nterp), (0x1, 0x900, COMPILED)],
            )),
            dex: dexes(),
        }];
        let before = images[0].bytes.clone();
        assert!(fix(&mut images, Some(T))[0].is_err());
        assert_eq!(images[0].bytes, before);
        // Another image version, and a compressed image.
        let mut other = image(&spec(0x6000_0000, vec![(0x1, 0x10, COMPILED)]));
        other[4..8].copy_from_slice(b"118\0");
        let mut compressed = image(&spec(0x6000_0000, vec![(0x1, 0x10, COMPILED)]));
        put32(&mut compressed, H_BLOCKS_COUNT, 1);
        for bytes in [other, compressed] {
            let mut images = vec![Image {
                bytes: bytes.clone(),
                dex: dexes(),
            }];
            assert!(fix(&mut images, Some(T))[0].is_err());
            assert_eq!(images[0].bytes, bytes);
        }
        // A proxy class's methods have no code item.
        let mut s = spec(0x6000_0000, vec![(0x1, 0x10, COMPILED)]);
        s.class_flags = ACC_CLASS_IS_PROXY;
        let mut images = vec![Image {
            bytes: image(&s),
            dex: dexes(),
        }];
        fix(&mut images, None);
        assert_eq!(method(&images[0].bytes, 0), (0x10, COMPILED));
    }

    /// Nothing is written in the first and last page ART maps, which lx
    /// compares with the file.
    #[test]
    fn keeps_the_compared_pages() {
        let mut s = spec(0x6000_0000, vec![(0x1, 0x10, COMPILED); 300]);
        s.size = 0x2000;
        let mut images = vec![Image {
            bytes: image(&s),
            dex: dexes(),
        }];
        let r = fix(&mut images, None);
        // ART maps 0x4000 bytes; the last page starts at 0x3000. Method
        // 255's `data_` ends there (0x1008 + 255 * 32 + 16 + 8).
        assert_eq!(
            r,
            vec![Ok(Fixed {
                code_items: 256,
                entry_points: 0
            })]
        );
        assert_eq!(method(&images[0].bytes, 255).0, 0x7000_2000 + 0x10);
        assert_eq!(method(&images[0].bytes, 256).0, 0x10);
    }

    /// A method whose declaring class and dex cache are in another image
    /// (a default method copied into an extension's class) uses that
    /// image's dex files.
    #[test]
    fn across_images() {
        let core = spec(0x6000_0000, vec![]);
        let mut ext = spec(0x6001_0000, vec![(0x1, 0x40, COMPILED)]);
        ext.declaring = Some(0x6000_0000 + CLASS);
        ext.dex_caches = 1;
        let mut images = vec![
            Image {
                bytes: image(&core),
                dex: dexes(),
            },
            Image {
                bytes: image(&ext),
                dex: Some(vec![Dex {
                    data_begin: 0x7100_0000,
                    data_size: 0x100,
                }]),
            },
        ];
        fix(&mut images, None);
        assert_eq!(method(&images[1].bytes, 0).0, 0x7000_2000 + 0x40);
    }
}
