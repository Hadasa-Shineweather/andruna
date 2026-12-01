//! I/O cost of encrypting app data at rest (ADR 0092).
//!
//! Three ways an app's data directory could be stored, measured with the
//! same access patterns:
//!
//! - `plain`: NTFS as today.
//! - `efs`: the directory is marked encrypted with `EncryptFileW`, so
//!   every file created in it is encrypted by NTFS (the file system does
//!   the work below the page cache).
//! - `xts`: a user-mode file layer as andruna-lx would need it: every
//!   4 KiB block is encrypted with XTS-AES-256 (CNG) before it is written
//!   and decrypted after it is read, and every new file gets a 64-byte
//!   header (its wrapped file key). Only the crypto and the extra header
//!   I/O are modeled, not the bookkeeping a real layer would add.
//!
//! Patterns: sequential write of a 256 MiB file in 1 MiB writes with one
//! flush at the end; sequential reads from the cache and unbuffered (from
//! the disk, `FILE_FLAG_NO_BUFFERING`); 4 KiB random writes with a flush
//! every 8 writes (a database with a journal); 4 KiB random unbuffered
//! reads; creating, writing and reading 2000 files of 4 KiB.
//!
//! ```text
//! cargo run --release -- <empty directory on the disk to measure>
//! ```
//!
//! Each case runs 3 times; the median is printed as a Markdown table.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Instant;

use windows::Win32::Security::Cryptography::{
    BCRYPT_ALG_HANDLE, BCRYPT_FLAGS, BCRYPT_KEY_HANDLE, BCRYPT_MESSAGE_BLOCK_LENGTH,
    BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS, BCRYPT_XTS_AES_ALGORITHM, BCryptDecrypt,
    BCryptDestroyKey, BCryptEncrypt, BCryptGenerateSymmetricKey, BCryptOpenAlgorithmProvider,
    BCryptSetProperty,
};
use windows::Win32::Storage::FileSystem::EncryptFileW;
use windows::core::PCWSTR;

const MIB: usize = 1024 * 1024;
const BLOCK: usize = 4096;
const SEQ_BYTES: usize = 256 * MIB;
const RAND_FILE: usize = 64 * MIB;
const RAND_WRITES: usize = 4000;
const RAND_READS: usize = 8000;
const SMALL_FILES: usize = 2000;
const FILE_FLAG_NO_BUFFERING: u32 = 0x2000_0000;

/// XTS-AES-256 with 4 KiB data units, the block number as the tweak.
struct Xts {
    key: BCRYPT_KEY_HANDLE,
}

impl Xts {
    fn new() -> Self {
        let mut alg = BCRYPT_ALG_HANDLE::default();
        let mut key = BCRYPT_KEY_HANDLE::default();
        let secret = [0x5Au8; 64];
        let unit = (BLOCK as u32).to_le_bytes();
        // SAFETY: out-pointers to live locals; the algorithm name is a
        // static wide string; the key handle is used only through `self`.
        unsafe {
            BCryptOpenAlgorithmProvider(
                &mut alg,
                BCRYPT_XTS_AES_ALGORITHM,
                None,
                BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
            )
            .ok()
            .expect("XTS-AES provider");
            BCryptGenerateSymmetricKey(alg, &mut key, None, &secret, 0)
                .ok()
                .expect("XTS key");
            BCryptSetProperty(key.into(), BCRYPT_MESSAGE_BLOCK_LENGTH, &unit, 0)
                .ok()
                .expect("data unit size");
        }
        Self { key }
    }

    fn crypt(&self, buf: &mut [u8], first_block: u64, encrypt: bool) {
        for (i, chunk) in buf.chunks_mut(BLOCK).enumerate() {
            let mut iv = (first_block + i as u64).to_le_bytes();
            let mut out = [0u8; BLOCK];
            let mut n = 0u32;
            // SAFETY: input, output and IV are live buffers of the given
            // lengths; XTS works in place on whole data units.
            unsafe {
                let r = if encrypt {
                    BCryptEncrypt(
                        self.key,
                        Some(chunk),
                        None,
                        Some(&mut iv),
                        Some(&mut out[..chunk.len()]),
                        &mut n,
                        BCRYPT_FLAGS(0),
                    )
                } else {
                    BCryptDecrypt(
                        self.key,
                        Some(chunk),
                        None,
                        Some(&mut iv),
                        Some(&mut out[..chunk.len()]),
                        &mut n,
                        BCRYPT_FLAGS(0),
                    )
                };
                r.ok().expect("XTS");
            }
            chunk.copy_from_slice(&out[..chunk.len()]);
        }
    }
}

impl Drop for Xts {
    fn drop(&mut self) {
        // SAFETY: the key was created by BCryptGenerateSymmetricKey.
        unsafe {
            let _ = BCryptDestroyKey(self.key);
        }
    }
}

#[repr(C, align(4096))]
struct Page([u8; BLOCK]);

/// A zeroed buffer aligned for unbuffered I/O.
fn aligned(len: usize) -> Vec<Page> {
    (0..len / BLOCK).map(|_| Page([0x33; BLOCK])).collect()
}

fn bytes(v: &mut [Page]) -> &mut [u8] {
    // SAFETY: `Page` is plain bytes with no padding; the slice covers
    // exactly the vector's elements.
    unsafe { std::slice::from_raw_parts_mut(v.as_mut_ptr().cast::<u8>(), v.len() * BLOCK) }
}

/// A small deterministic generator for offsets.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

fn seq_write(dir: &Path, x: Option<&Xts>) -> f64 {
    let mut buf = vec![0x42u8; MIB];
    let mut f = File::create(dir.join("seq.bin")).unwrap();
    let t = Instant::now();
    for i in 0..SEQ_BYTES / MIB {
        if let Some(x) = x {
            buf.fill(0x42);
            x.crypt(&mut buf, (i * MIB / BLOCK) as u64, true);
        }
        f.write_all(&buf).unwrap();
    }
    f.sync_all().unwrap();
    (SEQ_BYTES / MIB) as f64 / t.elapsed().as_secs_f64()
}

fn seq_read(dir: &Path, x: Option<&Xts>, unbuffered: bool) -> f64 {
    let mut o = OpenOptions::new();
    o.read(true);
    if unbuffered {
        o.custom_flags(FILE_FLAG_NO_BUFFERING);
    }
    let mut f = o.open(dir.join("seq.bin")).unwrap();
    let mut pages = aligned(MIB);
    let buf = bytes(&mut pages);
    let t = Instant::now();
    for i in 0..SEQ_BYTES / MIB {
        f.read_exact(buf).unwrap();
        if let Some(x) = x {
            x.crypt(buf, (i * MIB / BLOCK) as u64, false);
        }
    }
    (SEQ_BYTES / MIB) as f64 / t.elapsed().as_secs_f64()
}

fn rand_write(dir: &Path, x: Option<&Xts>) -> f64 {
    let path = dir.join("rand.bin");
    {
        let mut f = File::create(&path).unwrap();
        let chunk = vec![0x11u8; MIB];
        for _ in 0..RAND_FILE / MIB {
            f.write_all(&chunk).unwrap();
        }
        f.sync_all().unwrap();
    }
    let mut f = OpenOptions::new().read(true).write(true).open(&path).unwrap();
    let mut rng = Lcg(7);
    let mut buf = [0x77u8; BLOCK];
    let t = Instant::now();
    for i in 0..RAND_WRITES {
        let block = rng.next() % (RAND_FILE / BLOCK) as u64;
        if let Some(x) = x {
            buf.fill(0x77);
            x.crypt(&mut buf, block, true);
        }
        f.seek(SeekFrom::Start(block * BLOCK as u64)).unwrap();
        f.write_all(&buf).unwrap();
        if i % 8 == 7 {
            f.sync_data().unwrap();
        }
    }
    f.sync_data().unwrap();
    RAND_WRITES as f64 / t.elapsed().as_secs_f64()
}

fn rand_read(dir: &Path, x: Option<&Xts>) -> f64 {
    let mut f = OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_NO_BUFFERING)
        .open(dir.join("rand.bin"))
        .unwrap();
    let mut rng = Lcg(11);
    let mut pages = aligned(BLOCK);
    let buf = bytes(&mut pages);
    let t = Instant::now();
    for _ in 0..RAND_READS {
        let block = rng.next() % (RAND_FILE / BLOCK) as u64;
        f.seek(SeekFrom::Start(block * BLOCK as u64)).unwrap();
        f.read_exact(buf).unwrap();
        if let Some(x) = x {
            x.crypt(buf, block, false);
        }
    }
    RAND_READS as f64 / t.elapsed().as_secs_f64()
}

/// (files created per second, files read per second).
fn small_files(dir: &Path, x: Option<&Xts>) -> (f64, f64) {
    let d = dir.join("small");
    std::fs::create_dir_all(&d).unwrap();
    let header = [0x99u8; 64];
    let mut buf = [0x55u8; BLOCK];
    let t = Instant::now();
    for i in 0..SMALL_FILES {
        let mut f = File::create(d.join(format!("f{i}"))).unwrap();
        if let Some(x) = x {
            f.write_all(&header).unwrap();
            buf.fill(0x55);
            x.crypt(&mut buf, 0, true);
        }
        f.write_all(&buf).unwrap();
    }
    let created = SMALL_FILES as f64 / t.elapsed().as_secs_f64();
    let t = Instant::now();
    for i in 0..SMALL_FILES {
        let mut f = File::open(d.join(format!("f{i}"))).unwrap();
        if x.is_some() {
            let mut h = [0u8; 64];
            f.read_exact(&mut h).unwrap();
        }
        f.read_exact(&mut buf).unwrap();
        if let Some(x) = x {
            x.crypt(&mut buf, 0, false);
        }
    }
    let read = SMALL_FILES as f64 / t.elapsed().as_secs_f64();
    (created, read)
}

fn encrypt_dir(dir: &Path) {
    let w: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: NUL-terminated path.
    unsafe { EncryptFileW(PCWSTR(w.as_ptr())) }.expect("EncryptFileW");
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

struct Row {
    mode: &'static str,
    seq_write: f64,
    seq_read_cached: f64,
    seq_read_disk: f64,
    rand_write: f64,
    rand_read: f64,
    small_create: f64,
    small_read: f64,
}

fn run(root: &Path, mode: &'static str) -> Row {
    let xts = (mode == "xts").then(Xts::new);
    let x = xts.as_ref();
    let mut s = [vec![], vec![], vec![], vec![], vec![], vec![], vec![]];
    for round in 0..3 {
        let dir: PathBuf = root.join(format!("{mode}-{round}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if mode == "efs" {
            encrypt_dir(&dir);
        }
        s[0].push(seq_write(&dir, x));
        s[1].push(seq_read(&dir, x, false));
        s[2].push(seq_read(&dir, x, true));
        s[3].push(rand_write(&dir, x));
        s[4].push(rand_read(&dir, x));
        let (c, r) = small_files(&dir, x);
        s[5].push(c);
        s[6].push(r);
        std::fs::remove_dir_all(&dir).unwrap();
    }
    let [a, b, c, d, e, f, g] = s;
    Row {
        mode,
        seq_write: median(a),
        seq_read_cached: median(b),
        seq_read_disk: median(c),
        rand_write: median(d),
        rand_read: median(e),
        small_create: median(f),
        small_read: median(g),
    }
}

fn main() {
    let root = PathBuf::from(std::env::args().nth(1).expect("usage: <directory>"));
    std::fs::create_dir_all(&root).unwrap();
    let rows: Vec<Row> = ["plain", "efs", "xts"]
        .into_iter()
        .map(|m| run(&root, m))
        .collect();
    println!(
        "| Mode | Seq write MiB/s | Seq read cached MiB/s | Seq read disk MiB/s | 4K write+flush/8 ops/s | 4K read disk ops/s | 4K files created/s | 4K files read/s |"
    );
    println!("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    for r in &rows {
        println!(
            "| {} | {:.0} | {:.0} | {:.0} | {:.0} | {:.0} | {:.0} | {:.0} |",
            r.mode,
            r.seq_write,
            r.seq_read_cached,
            r.seq_read_disk,
            r.rand_write,
            r.rand_read,
            r.small_create,
            r.small_read
        );
    }
}
