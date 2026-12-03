//! The certificate authorities apps trust (ADR 0127, ADR 0148), written
//! as Android's CA stores and mounted into every app:
//!
//! - the system store, `/system/etc/security/cacerts`: every root Windows
//!   trusts for server authentication;
//! - the user-added store, `/data/misc/user/0/cacerts-added`: the roots
//!   among them that the user or an administrator added (a filtering
//!   proxy's root, an organization's), which apps that trust only user
//!   CAs for some domains (`<certificates src="user"/>` in their network
//!   security configuration) need.
//!
//! # Sources
//!
//! - Windows' trusted root stores, each read on its own: the user's own
//!   `Root` store, the machine's `Root` store, the group policy and
//!   enterprise `Root` stores, and the machine's third-party root store
//!   (`AuthRoot`, where Windows' automatic root update puts public roots).
//! - Microsoft's root program list as Windows keeps it (the certificate
//!   trust list in `AuthRoot\AutoUpdate\EncodedCtl`). Windows installs a
//!   listed root only when a program first needs it, so the stores lack
//!   most of them; sysd fetches the missing ones that are trusted for
//!   server authentication from Windows Update's root directory, as
//!   Windows' automatic root update does, checks each against the list's
//!   SHA-1 hash and keeps them in its own cache. Not when an administrator
//!   turned automatic root update off.
//! - The `Disallowed` stores of the user and the machine, and Microsoft's
//!   disallowed list (`DisallowedCertEncodedCtl`).
//!
//! # Rules
//!
//! - A root is trusted for TLS when Windows' combined key usage for it
//!   (the certificate's extension and the properties Windows set) allows
//!   server authentication.
//! - The system store: every such root, minus every disallowed one.
//! - The user-added store: the system store's roots that are in the
//!   user's own `Root` store, or in a machine, group policy or enterprise
//!   `Root` store and not in Microsoft's root program. Without the program
//!   list (a machine that never fetched it), a root outside `AuthRoot` is
//!   taken as added.
//!
//! # Format
//!
//! One file per certificate, named `<hash>.<n>`, where `<hash>` is
//! OpenSSL's `X509_NAME_hash_old` of the subject (the first four bytes of
//! the MD5 of the subject's DER encoding, little-endian, as eight hex
//! digits) and `n` counts certificates with the same hash (in the order of
//! their SHA-1, so that names stay put when the set changes). The files
//! hold the DER certificates, which Conscrypt's CertificateFactory reads.
//!
//! # Refresh
//!
//! [`CaStore::start`] writes both stores and watches the registry keys the
//! certificate stores live in; on a change it writes them again, changing
//! only the files that differ, so running apps see the new set at their
//! next lookup and new apps at once.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::{info, warn};

/// Where apps find the system store.
pub const GUEST_DIR: &str = "/system/etc/security/cacerts";
/// Where apps find the user-added store (Android's
/// `Environment.getUserConfigDirectory(0)/cacerts-added`).
pub const GUEST_USER_DIR: &str = "/data/misc/user/0/cacerts-added";

/// A SHA-1 certificate hash (Windows' thumbprint).
pub type Sha1 = [u8; 20];

/// Where a root was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    /// Windows' third-party root store, or Microsoft's root program
    /// fetched by sysd.
    Public,
    /// The machine's `Root` store, a group policy or enterprise `Root`
    /// store: an administrator's or Windows' own.
    Machine,
    /// The user's own `Root` store.
    User,
}

/// One root certificate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub der: Vec<u8>,
    pub subject: Vec<u8>,
    pub sha1: Sha1,
    /// Trusted for server authentication.
    pub tls: bool,
    pub origin: Origin,
}

/// What Windows trusts and distrusts.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    pub roots: Vec<Root>,
    /// Microsoft's root program list, when Windows has it.
    pub program: Option<HashSet<Sha1>>,
    pub disallowed: HashSet<Sha1>,
}

/// The two stores' certificates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub system: Vec<Root>,
    pub user: Vec<Root>,
}

/// Applies the rules (module documentation) to `s`. Each list is in SHA-1
/// order, each certificate once.
pub fn plan(s: &Sources) -> Plan {
    // One entry per certificate: trusted for TLS by any store that holds
    // it; the strongest origin.
    let mut by_hash: BTreeMap<Sha1, Root> = BTreeMap::new();
    for r in &s.roots {
        by_hash
            .entry(r.sha1)
            .and_modify(|e| {
                e.tls |= r.tls;
                e.origin = e.origin.max(r.origin);
            })
            .or_insert_with(|| r.clone());
    }
    let mut out = Plan::default();
    for r in by_hash.into_values() {
        if !r.tls || s.disallowed.contains(&r.sha1) {
            continue;
        }
        let added = match r.origin {
            Origin::User => true,
            Origin::Machine => s.program.as_ref().is_none_or(|p| !p.contains(&r.sha1)),
            Origin::Public => false,
        };
        if added {
            out.user.push(r.clone());
        }
        out.system.push(r);
    }
    out
}

/// The file name hash of a certificate subject (`X509_NAME_hash_old`).
pub fn subject_hash(subject_der: &[u8]) -> io::Result<String> {
    let md = win::md5(subject_der)?;
    let h = u32::from_le_bytes([md[0], md[1], md[2], md[3]]);
    Ok(format!("{h:08x}"))
}

/// The files of a store holding `certs`: name and contents.
fn files(certs: &[Root]) -> io::Result<BTreeMap<String, Vec<u8>>> {
    let mut sorted: Vec<&Root> = certs.iter().collect();
    sorted.sort_by_key(|r| r.sha1);
    sorted.dedup_by_key(|r| r.sha1);
    let mut next: HashMap<String, u32> = HashMap::new();
    let mut out = BTreeMap::new();
    for r in sorted {
        let hash = subject_hash(&r.subject)?;
        let index = next.entry(hash.clone()).or_insert(0);
        out.insert(format!("{hash}.{index}"), r.der.clone());
        *index += 1;
    }
    Ok(out)
}

/// Makes `dir` hold exactly the store of `certs`, writing only files that
/// differ. Their number and whether anything changed.
pub fn write_store(dir: &Path, certs: &[Root]) -> io::Result<(usize, bool)> {
    std::fs::create_dir_all(dir)?;
    let want = files(certs)?;
    let mut changed = false;
    for e in std::fs::read_dir(dir)?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !want.contains_key(&name) {
            std::fs::remove_file(e.path())?;
            changed = true;
        }
    }
    for (name, der) in &want {
        let p = dir.join(name);
        if std::fs::read(&p).ok().as_deref() != Some(der.as_slice()) {
            std::fs::write(&p, der)?;
            changed = true;
        }
    }
    Ok((want.len(), changed))
}

/// A Windows certificate store sysd reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreRef {
    pub location: Location,
    pub name: String,
}

/// Where a store is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Location {
    /// The user's own store (its registry location only, not the
    /// machine's stores the user's logical store includes).
    UserRegistry,
    /// The machine's store (registry location only).
    MachineRegistry,
    /// The user's logical store (with the machine's and policy stores).
    User,
    MachineGroupPolicy,
    UserGroupPolicy,
    MachineEnterprise,
}

/// The stores and lists sysd builds the CA stores from.
#[derive(Clone, Debug)]
pub struct StoreSet {
    /// Trusted roots and the origin they count as.
    pub roots: Vec<(StoreRef, Origin)>,
    pub disallowed: Vec<StoreRef>,
    /// Read Microsoft's root program and disallowed lists.
    pub microsoft_lists: bool,
}

impl StoreSet {
    /// Windows' stores (module documentation).
    pub fn windows() -> Self {
        let s = |location, name: &str| StoreRef {
            location,
            name: name.into(),
        };
        StoreSet {
            roots: vec![
                (s(Location::UserRegistry, "Root"), Origin::User),
                (s(Location::MachineRegistry, "Root"), Origin::Machine),
                (s(Location::MachineGroupPolicy, "Root"), Origin::Machine),
                (s(Location::UserGroupPolicy, "Root"), Origin::Machine),
                (s(Location::MachineEnterprise, "Root"), Origin::Machine),
                (s(Location::MachineRegistry, "AuthRoot"), Origin::Public),
            ],
            disallowed: vec![
                s(Location::User, "Disallowed"),
                s(Location::MachineRegistry, "Disallowed"),
            ],
            microsoft_lists: true,
        }
    }

    /// Two stores of the user's (`HKCU\Software\Microsoft\
    /// SystemCertificates\<name>`), as the user's own trusted roots and
    /// disallowed certificates, and no Microsoft lists: for tests, which
    /// cannot add to Windows' `Root` store without a confirmation dialog.
    pub fn user_test(root: &str, disallowed: &str) -> Self {
        StoreSet {
            roots: vec![(
                StoreRef {
                    location: Location::UserRegistry,
                    name: root.into(),
                },
                Origin::User,
            )],
            disallowed: vec![StoreRef {
                location: Location::UserRegistry,
                name: disallowed.into(),
            }],
            microsoft_lists: false,
        }
    }

    /// The registry keys the stores live in (to watch).
    fn keys(&self) -> Vec<(windows::Win32::System::Registry::HKEY, &'static str)> {
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        vec![
            (HKEY_CURRENT_USER, r"Software\Microsoft\SystemCertificates"),
            (
                HKEY_CURRENT_USER,
                r"Software\Policies\Microsoft\SystemCertificates",
            ),
            (HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\SystemCertificates"),
            (
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\Policies\Microsoft\SystemCertificates",
            ),
            (
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\Microsoft\EnterpriseCertificates",
            ),
        ]
    }
}

/// Reads the stores of `set` (and sysd's cache of fetched public roots,
/// `fetched`) into [`Sources`].
pub fn collect(set: &StoreSet, fetched: Option<&Path>) -> io::Result<Sources> {
    let mut roots = Vec::new();
    for (store, origin) in &set.roots {
        if let Some(certs) = win::read_store(store)? {
            roots.extend(certs.into_iter().map(|c| Root {
                tls: c.tls,
                der: c.der,
                subject: c.subject,
                sha1: c.sha1,
                origin: *origin,
            }));
        }
    }
    let mut disallowed = HashSet::new();
    for store in &set.disallowed {
        if let Some(certs) = win::read_store(store)? {
            disallowed.extend(certs.into_iter().map(|c| c.sha1));
        }
    }
    let mut program = None;
    if set.microsoft_lists {
        if let Some(l) = win::MicrosoftList::load(win::DISALLOWED_LIST)? {
            disallowed.extend(l.hashes());
        }
        if let Some(l) = win::MicrosoftList::load(win::PROGRAM_LIST)? {
            if let Some(dir) = fetched {
                roots.extend(l.cached_roots(dir));
            }
            program = Some(l.hashes().collect());
        }
    }
    Ok(Sources {
        roots,
        program,
        disallowed,
    })
}

/// The written stores, kept current.
pub struct CaStore {
    system_dir: PathBuf,
    user_dir: PathBuf,
    fetched_dir: PathBuf,
    set: StoreSet,
    /// Serializes rewrites.
    writing: Mutex<()>,
}

impl CaStore {
    /// Writes the stores under `dir` (`cacerts`, `cacerts-added`, and the
    /// cache of fetched roots, `cacerts-public`) from `set`, watches for
    /// changes and, for Windows' own stores, fetches missing public roots
    /// in the background. `prepare` runs on each written directory (to
    /// grant apps access) before it is used.
    pub fn start(
        dir: &Path,
        set: StoreSet,
        prepare: impl Fn(&Path) -> io::Result<()>,
    ) -> io::Result<Arc<CaStore>> {
        let me = Arc::new(CaStore {
            system_dir: dir.join("cacerts"),
            user_dir: dir.join("cacerts-added"),
            fetched_dir: dir.join("cacerts-public"),
            set,
            writing: Mutex::new(()),
        });
        me.refresh("start")?;
        prepare(&me.system_dir)?;
        prepare(&me.user_dir)?;
        let weak = Arc::downgrade(&me);
        if let Err(e) = crate::regwatch::watch(
            "cacerts-watch",
            &me.set.keys(),
            Duration::from_millis(500),
            move || {
                if let Some(s) = weak.upgrade() {
                    let _ = s.refresh("change");
                }
            },
        ) {
            warn!("cacerts_watch_failed", error = e);
        }
        if me.set.microsoft_lists {
            let s = me.clone();
            let _ = std::thread::Builder::new()
                .name("cacerts-fetch".into())
                .spawn(move || s.fetch_public());
        }
        Ok(me)
    }

    /// The system store's directory.
    pub fn system_dir(&self) -> &Path {
        &self.system_dir
    }

    /// The user-added store's directory.
    pub fn user_dir(&self) -> &Path {
        &self.user_dir
    }

    /// Reads the sources and writes both stores.
    pub fn refresh(&self, why: &str) -> io::Result<()> {
        let _g = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let t = std::time::Instant::now();
        let r = collect(&self.set, Some(&self.fetched_dir)).and_then(|s| {
            let p = plan(&s);
            let (system, a) = write_store(&self.system_dir, &p.system)?;
            let (user, b) = write_store(&self.user_dir, &p.user)?;
            Ok((system, user, a || b, s.program.is_some()))
        });
        match &r {
            Ok((system, user, changed, program)) => info!(
                "cacerts_written",
                why = why,
                system = system,
                user_added = user,
                changed = changed,
                program_list = program,
                ms = format!("{:.1}", t.elapsed().as_secs_f64() * 1e3)
            ),
            Err(e) => warn!("cacerts_failed", why = why, error = e),
        }
        r.map(|_| ())
    }

    /// Fetches the program's server authentication roots Windows does not
    /// have yet into the cache, then rewrites the stores.
    fn fetch_public(&self) {
        if win::root_update_disabled() {
            info!(
                "cacerts_fetch_skipped",
                reason = "automatic root update is off"
            );
            return;
        }
        let list = match win::MicrosoftList::load(win::PROGRAM_LIST) {
            Ok(Some(l)) => l,
            Ok(None) => return,
            Err(e) => {
                warn!("cacerts_fetch_failed", error = e);
                return;
            }
        };
        let have: HashSet<Sha1> = match collect(&self.set, Some(&self.fetched_dir)) {
            Ok(s) => s.roots.iter().map(|r| r.sha1).collect(),
            Err(_) => return,
        };
        let _ = std::fs::create_dir_all(&self.fetched_dir);
        let todo: Vec<Sha1> = list
            .entries()
            .into_iter()
            .filter(|(h, server_auth)| *server_auth && !have.contains(h))
            .map(|(h, _)| h)
            .collect();
        drop(list);
        let t = std::time::Instant::now();
        let queue = Mutex::new(todo.into_iter());
        let fetched = std::sync::atomic::AtomicUsize::new(0);
        let failed = std::sync::atomic::AtomicBool::new(false);
        use std::sync::atomic::Ordering::Relaxed;
        std::thread::scope(|scope| {
            for _ in 0..FETCH_THREADS {
                scope.spawn(|| {
                    loop {
                        if failed.load(Relaxed) {
                            return;
                        }
                        let Some(sha1) = queue.lock().unwrap_or_else(|e| e.into_inner()).next()
                        else {
                            return;
                        };
                        match win::fetch_root(&sha1) {
                            Ok(der) => {
                                let name = format!("{}.crt", hex(&sha1));
                                if std::fs::write(self.fetched_dir.join(name), der).is_ok()
                                    && (fetched.fetch_add(1, Relaxed) + 1)
                                        .is_multiple_of(REFRESH_EVERY)
                                {
                                    let _ = self.refresh("fetched");
                                }
                            }
                            Err(e) => {
                                // Offline or blocked: try again at the next
                                // start.
                                warn!("cacerts_fetch_failed", root = hex(&sha1), error = e);
                                failed.store(true, Relaxed);
                            }
                        }
                    }
                });
            }
        });
        let fetched = fetched.into_inner();
        info!(
            "cacerts_fetched",
            roots = fetched,
            s = format!("{:.1}", t.elapsed().as_secs_f64())
        );
        if fetched > 0 {
            let _ = self.refresh("fetched");
        }
    }
}

/// Fetches at the same time (each takes about a second).
const FETCH_THREADS: usize = 4;
/// Rewrites the stores after this many fetched roots, so that apps get
/// them while the rest are fetched.
const REFRESH_EVERY: usize = 50;

/// Upper-case hexadecimal, as Windows names thumbprints.
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect()
}

/// The Windows calls.
pub mod win {
    use std::collections::HashMap;
    use std::ffi::{CStr, c_void};
    use std::io;
    use std::path::Path;

    use windows::Win32::Foundation::{ERROR_SUCCESS, GetLastError};
    use windows::Win32::Security::Cryptography::{
        BCRYPT_ALG_HANDLE, BCRYPT_MD5_ALG_HANDLE, BCRYPT_SHA1_ALG_HANDLE, BCryptHash, CERT_CONTEXT,
        CERT_OPEN_STORE_FLAGS, CERT_STORE_OPEN_EXISTING_FLAG, CERT_STORE_PROV_SYSTEM_REGISTRY_W,
        CERT_STORE_PROV_SYSTEM_W, CERT_STORE_READONLY_FLAG, CERT_SYSTEM_STORE_CURRENT_USER,
        CERT_SYSTEM_STORE_LOCAL_MACHINE, CONTEXT_OID_CERTIFICATE, CTL_CONTEXT, CTL_ENTRY,
        CTL_USAGE, CertCloseStore, CertCreateCTLContext, CertCreateCertificateContext,
        CertEnumCertificatesInStore, CertFreeCTLContext, CertFreeCertificateContext,
        CertGetEnhancedKeyUsage, CertOpenStore, CertSetCertificateContextPropertiesFromCTLEntry,
        CryptRetrieveObjectByUrlW, HCERTSTORE, PKCS_7_ASN_ENCODING, X509_ASN_ENCODING,
    };
    use windows::Win32::System::Registry::{
        HKEY_LOCAL_MACHINE, REG_ROUTINE_FLAGS, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
        RegGetValueW,
    };
    use windows::core::{HSTRING, PCSTR};

    use super::{Location, Sha1, StoreRef};

    const CERT_SYSTEM_STORE_LOCATION_SHIFT: u32 = 16;
    const CURRENT_USER_GROUP_POLICY: u32 = 7 << CERT_SYSTEM_STORE_LOCATION_SHIFT;
    const LOCAL_MACHINE_GROUP_POLICY: u32 = 8 << CERT_SYSTEM_STORE_LOCATION_SHIFT;
    const LOCAL_MACHINE_ENTERPRISE: u32 = 9 << CERT_SYSTEM_STORE_LOCATION_SHIFT;
    /// `CRYPT_E_NOT_FOUND`: no key usage restriction.
    const CRYPT_E_NOT_FOUND: u32 = 0x8009_2004;
    /// `szOID_PKIX_KP_SERVER_AUTH`.
    const SERVER_AUTH: &[u8] = b"1.3.6.1.5.5.7.3.1";
    /// The DER of that object identifier.
    const SERVER_AUTH_DER: &[u8] = &[0x06, 0x08, 0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x01];
    /// `szOID_CERT_PROP_ID_PREFIX` + `CERT_ENHKEY_USAGE_PROP_ID` (9): a
    /// program list entry's key usage restriction.
    const EKU_PROP_OID: &[u8] = b"1.3.6.1.4.1.311.10.11.9";
    const AUTO_UPDATE: &str = r"SOFTWARE\Microsoft\SystemCertificates\AuthRoot\AutoUpdate";
    /// Microsoft's root program list (registry value under [`AUTO_UPDATE`]).
    pub const PROGRAM_LIST: &str = "EncodedCtl";
    /// Microsoft's disallowed certificate list.
    pub const DISALLOWED_LIST: &str = "DisallowedCertEncodedCtl";
    /// Windows Update's root directory when the registry does not name one.
    const ROOT_DIR_URL: &str =
        "http://ctldl.windowsupdate.com/msdownload/update/v3/static/trustedr/en";

    fn hash(alg: BCRYPT_ALG_HANDLE, data: &[u8], out: &mut [u8]) -> io::Result<()> {
        // SAFETY: the pseudo-handle needs no setup; input and output are
        // valid slices for the call's duration.
        let status = unsafe { BCryptHash(alg, None, data, out) };
        if status.is_ok() {
            Ok(())
        } else {
            Err(io::Error::other(format!("BCryptHash: {:#x}", status.0)))
        }
    }

    pub fn md5(data: &[u8]) -> io::Result<[u8; 16]> {
        let mut out = [0u8; 16];
        hash(BCRYPT_MD5_ALG_HANDLE, data, &mut out)?;
        Ok(out)
    }

    pub fn sha1(data: &[u8]) -> io::Result<Sha1> {
        let mut out = [0u8; 20];
        hash(BCRYPT_SHA1_ALG_HANDLE, data, &mut out)?;
        Ok(out)
    }

    /// A certificate as a store holds it.
    pub struct StoreCert {
        pub der: Vec<u8>,
        pub subject: Vec<u8>,
        pub sha1: Sha1,
        pub tls: bool,
    }

    /// Whether Windows' key usage for `ctx` (extension and properties)
    /// allows server authentication.
    fn allows_server_auth(ctx: *const CERT_CONTEXT) -> bool {
        let mut size = 0u32;
        // SAFETY: a live context; the first call only sizes the result.
        if unsafe { CertGetEnhancedKeyUsage(ctx, 0, None, &mut size) }.is_err() {
            // No usage can be computed: treat as unrestricted only when
            // Windows says there is no restriction.
            // SAFETY: reads the thread's last error.
            return unsafe { GetLastError() }.0 == CRYPT_E_NOT_FOUND;
        }
        let words = (size as usize).div_ceil(8).max(1);
        let mut buf = vec![0u64; words];
        let usage = buf.as_mut_ptr() as *mut CTL_USAGE;
        // SAFETY: `buf` is `size` bytes or more, 8-byte aligned.
        if unsafe { CertGetEnhancedKeyUsage(ctx, 0, Some(usage), &mut size) }.is_err() {
            return false;
        }
        // SAFETY: Windows filled the structure and the strings it points
        // to inside `buf`.
        let u = unsafe { &*usage };
        if u.cUsageIdentifier == 0 {
            // No identifiers: all usages when Windows reports "not found",
            // none otherwise.
            // SAFETY: reads the thread's last error.
            return unsafe { GetLastError() }.0 == CRYPT_E_NOT_FOUND;
        }
        (0..u.cUsageIdentifier as usize).any(|i| {
            // SAFETY: `i` is below the count Windows gave; each entry is
            // a NUL-terminated string inside `buf`.
            let oid = unsafe { CStr::from_ptr((*u.rgpszUsageIdentifier.add(i)).0 as *const _) };
            oid.to_bytes() == SERVER_AUTH
        })
    }

    /// The DER encoding and subject of a context.
    fn parts(ctx: *const CERT_CONTEXT) -> (Vec<u8>, Vec<u8>) {
        // SAFETY: a live context; its encoded certificate and its info's
        // subject blob are byte ranges it owns.
        unsafe {
            let c = &*ctx;
            let info = &*c.pCertInfo;
            (
                std::slice::from_raw_parts(c.pbCertEncoded, c.cbCertEncoded as usize).to_vec(),
                std::slice::from_raw_parts(info.Subject.pbData, info.Subject.cbData as usize)
                    .to_vec(),
            )
        }
    }

    fn open(store: &StoreRef) -> Option<HCERTSTORE> {
        let (provider, location) = match store.location {
            Location::UserRegistry => (
                CERT_STORE_PROV_SYSTEM_REGISTRY_W,
                CERT_SYSTEM_STORE_CURRENT_USER,
            ),
            Location::MachineRegistry => (
                CERT_STORE_PROV_SYSTEM_REGISTRY_W,
                CERT_SYSTEM_STORE_LOCAL_MACHINE,
            ),
            Location::User => (CERT_STORE_PROV_SYSTEM_W, CERT_SYSTEM_STORE_CURRENT_USER),
            Location::MachineGroupPolicy => (CERT_STORE_PROV_SYSTEM_W, LOCAL_MACHINE_GROUP_POLICY),
            Location::UserGroupPolicy => (CERT_STORE_PROV_SYSTEM_W, CURRENT_USER_GROUP_POLICY),
            Location::MachineEnterprise => (CERT_STORE_PROV_SYSTEM_W, LOCAL_MACHINE_ENTERPRISE),
        };
        let name = HSTRING::from(store.name.as_str());
        let flags = CERT_OPEN_STORE_FLAGS(
            location | CERT_STORE_READONLY_FLAG.0 | CERT_STORE_OPEN_EXISTING_FLAG.0,
        );
        // SAFETY: opens a read-only view of a system store by name; the
        // name outlives the call; the handle is closed by the caller.
        unsafe {
            CertOpenStore(
                provider,
                Default::default(),
                None,
                flags,
                Some(name.as_ptr() as *const c_void),
            )
        }
        .ok()
    }

    /// The certificates of a store; `None` when it does not exist.
    pub fn read_store(store: &StoreRef) -> io::Result<Option<Vec<StoreCert>>> {
        let Some(h) = open(store) else {
            return Ok(None);
        };
        let mut out = Vec::new();
        let mut prev = None;
        loop {
            // SAFETY: `h` is open; `prev` is the context the previous call
            // returned (freed by this call), or None for the first.
            let ctx = unsafe { CertEnumCertificatesInStore(h, prev) };
            if ctx.is_null() {
                break;
            }
            let (der, subject) = parts(ctx);
            out.push(StoreCert {
                sha1: sha1(&der)?,
                tls: allows_server_auth(ctx),
                der,
                subject,
            });
            prev = Some(ctx as *const _);
        }
        // SAFETY: the enumeration ended (the last context was freed by it);
        // the store handle is closed once.
        let _ = unsafe { CertCloseStore(Some(h), 0) };
        Ok(Some(out))
    }

    fn reg_value(value: &str, flags: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
        let key = HSTRING::from(AUTO_UPDATE);
        let name = HSTRING::from(value);
        let mut size = 0u32;
        // SAFETY: sizes the value; strings outlive the call.
        let r = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                &key,
                &name,
                flags,
                None,
                None,
                Some(&mut size),
            )
        };
        if r != ERROR_SUCCESS || size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        // SAFETY: `buf` holds `size` bytes.
        let r = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                &key,
                &name,
                flags,
                None,
                Some(buf.as_mut_ptr() as *mut c_void),
                Some(&mut size),
            )
        };
        (r == ERROR_SUCCESS).then(|| {
            buf.truncate(size as usize);
            buf
        })
    }

    /// Whether an administrator turned automatic root update off.
    pub fn root_update_disabled() -> bool {
        let key = HSTRING::from(r"SOFTWARE\Policies\Microsoft\SystemCertificates\AuthRoot");
        let name = HSTRING::from("DisableRootAutoUpdate");
        let mut v = 0u32;
        let mut size = 4u32;
        // SAFETY: a DWORD value into `v`; strings outlive the call.
        let r = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                &key,
                &name,
                RRF_RT_REG_DWORD,
                None,
                Some(&mut v as *mut u32 as *mut c_void),
                Some(&mut size),
            )
        };
        r == ERROR_SUCCESS && v != 0
    }

    /// One of Microsoft's certificate trust lists as Windows keeps it.
    pub struct MicrosoftList {
        ctl: *const CTL_CONTEXT,
    }

    impl Drop for MicrosoftList {
        fn drop(&mut self) {
            // SAFETY: the context is owned by this value and freed once.
            let _ = unsafe { CertFreeCTLContext(Some(self.ctl)) };
        }
    }

    impl MicrosoftList {
        /// The list in registry value `value`; `None` when Windows has
        /// none.
        pub fn load(value: &str) -> io::Result<Option<MicrosoftList>> {
            let Some(data) = reg_value(value, RRF_RT_REG_BINARY) else {
                return Ok(None);
            };
            // SAFETY: decodes the bytes into a new context, which copies
            // them.
            let ctl =
                unsafe { CertCreateCTLContext(X509_ASN_ENCODING.0 | PKCS_7_ASN_ENCODING.0, &data) };
            if ctl.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(Some(MicrosoftList { ctl }))
        }

        fn raw_entries(&self) -> &[CTL_ENTRY] {
            // SAFETY: the context is live for `self`'s life; its info's
            // entry array has the count it gives.
            unsafe {
                let info = &*(*self.ctl).pCtlInfo;
                if info.rgCTLEntry.is_null() {
                    return &[];
                }
                std::slice::from_raw_parts(info.rgCTLEntry, info.cCTLEntry as usize)
            }
        }

        fn entry_hash(e: &CTL_ENTRY) -> Option<Sha1> {
            if e.SubjectIdentifier.cbData != 20 {
                return None;
            }
            let mut h = [0u8; 20];
            // SAFETY: the blob holds 20 bytes (checked above).
            h.copy_from_slice(unsafe {
                std::slice::from_raw_parts(e.SubjectIdentifier.pbData, 20)
            });
            Some(h)
        }

        /// The SHA-1 hashes the list names.
        pub fn hashes(&self) -> impl Iterator<Item = Sha1> + '_ {
            self.raw_entries().iter().filter_map(Self::entry_hash)
        }

        /// Each listed hash and whether the list lets the root serve for
        /// server authentication (no key usage restriction, or one that
        /// names it).
        pub fn entries(&self) -> Vec<(Sha1, bool)> {
            self.raw_entries()
                .iter()
                .filter_map(|e| {
                    let h = Self::entry_hash(e)?;
                    let mut server_auth = true;
                    for i in 0..e.cAttribute as usize {
                        // SAFETY: `i` is below the entry's attribute count;
                        // each attribute's identifier is a NUL-terminated
                        // string and its values blobs it owns.
                        let a = unsafe { &*e.rgAttribute.add(i) };
                        // SAFETY: as above, the identifier string.
                        let oid = unsafe { CStr::from_ptr(a.pszObjId.0 as *const _) };
                        if oid.to_bytes() != EKU_PROP_OID {
                            continue;
                        }
                        server_auth = (0..a.cValue as usize).any(|j| {
                            // SAFETY: `j` is below the value count.
                            let v = unsafe { &*a.rgValue.add(j) };
                            // SAFETY: the value blob's bytes, owned by
                            // the list.
                            let b =
                                unsafe { std::slice::from_raw_parts(v.pbData, v.cbData as usize) };
                            b.windows(SERVER_AUTH_DER.len())
                                .any(|w| w == SERVER_AUTH_DER)
                        });
                    }
                    Some((h, server_auth))
                })
                .collect()
        }

        /// The roots in sysd's cache of fetched roots (`<SHA1>.crt`, DER)
        /// that the list names, with the properties the list gives them.
        pub fn cached_roots(&self, dir: &Path) -> Vec<super::Root> {
            let by_hash: HashMap<Sha1, &CTL_ENTRY> = self
                .raw_entries()
                .iter()
                .filter_map(|e| Some((Self::entry_hash(e)?, e)))
                .collect();
            let mut out = Vec::new();
            let Ok(rd) = std::fs::read_dir(dir) else {
                return out;
            };
            for e in rd.flatten() {
                let Ok(der) = std::fs::read(e.path()) else {
                    continue;
                };
                let Ok(h) = sha1(&der) else {
                    continue;
                };
                let Some(entry) = by_hash.get(&h) else {
                    continue;
                };
                // SAFETY: decodes the bytes into a new context, which
                // copies them; freed below.
                let ctx = unsafe { CertCreateCertificateContext(X509_ASN_ENCODING, &der) };
                if ctx.is_null() {
                    continue;
                }
                // SAFETY: a live context not in any store and a live entry
                // of the list; the properties go on this context only.
                let _ = unsafe { CertSetCertificateContextPropertiesFromCTLEntry(ctx, *entry, 0) };
                let (_, subject) = parts(ctx);
                out.push(super::Root {
                    tls: allows_server_auth(ctx),
                    der,
                    subject,
                    sha1: h,
                    origin: super::Origin::Public,
                });
                // SAFETY: freed once.
                let _ = unsafe { CertFreeCertificateContext(Some(ctx)) };
            }
            out
        }
    }

    /// Fetches the root named `sha1` from Windows Update's root directory
    /// (the one the registry names, as Windows' automatic root update
    /// uses) and checks its hash. The DER certificate.
    pub fn fetch_root(sha1_want: &Sha1) -> io::Result<Vec<u8>> {
        let base = reg_value("RootDirUrl", RRF_RT_REG_SZ)
            .map(|b| {
                let w: Vec<u16> = b
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .take_while(|&c| c != 0)
                    .collect();
                String::from_utf16_lossy(&w)
            })
            .filter(|s| s.starts_with("http"))
            .unwrap_or_else(|| ROOT_DIR_URL.into());
        let url = format!(
            "{}/{}.crt",
            base.trim_end_matches('/'),
            super::hex(sha1_want)
        );
        let mut obj: *mut c_void = std::ptr::null_mut();
        // SAFETY: the URL outlives the call; `obj` receives a certificate
        // context (CONTEXT_OID_CERTIFICATE), freed below.
        let ok = unsafe {
            CryptRetrieveObjectByUrlW(
                &HSTRING::from(url.as_str()),
                PCSTR(CONTEXT_OID_CERTIFICATE.0),
                0,
                15_000,
                &mut obj,
                None,
                None,
                None,
                None,
            )
        };
        if !ok.as_bool() || obj.is_null() {
            return Err(io::Error::last_os_error());
        }
        let ctx = obj as *const CERT_CONTEXT;
        let (der, _) = parts(ctx);
        // SAFETY: freed once.
        let _ = unsafe { CertFreeCertificateContext(Some(ctx)) };
        if &sha1(&der)? != sha1_want {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the fetched root does not match the list",
            ));
        }
        Ok(der)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str, tls: bool, origin: Origin) -> Root {
        let der = format!("cert {name}").into_bytes();
        Root {
            sha1: win::sha1(&der).unwrap(),
            subject: format!("subject {name}").into_bytes(),
            der,
            tls,
            origin,
        }
    }

    fn names(v: &[Root]) -> Vec<String> {
        let mut n: Vec<String> = v
            .iter()
            .map(|r| String::from_utf8_lossy(&r.der[5..]).into_owned())
            .collect();
        n.sort();
        n
    }

    #[test]
    fn subject_hash_is_openssls_old_name_hash() {
        // "CN=a": SEQUENCE { SET { SEQUENCE { OID 2.5.4.3, UTF8String "a" } } }.
        let der = [
            0x30, 0x0c, 0x31, 0x0a, 0x30, 0x08, 0x06, 0x03, 0x55, 0x04, 0x03, 0x0c, 0x01, b'a',
        ];
        // MD5 of these bytes, its first four bytes as a little-endian u32.
        let md = win::md5(&der).unwrap();
        let want = format!("{:08x}", u32::from_le_bytes([md[0], md[1], md[2], md[3]]));
        assert_eq!(subject_hash(&der).unwrap(), want);
        // MD5("") = d41d8cd98f00b204e9800998ecf8427e.
        assert_eq!(win::md5(b"").unwrap()[..4], [0xd4, 0x1d, 0x8c, 0xd9]);
        assert_eq!(subject_hash(b"").unwrap(), "d98c1dd4");
        // SHA-1("") = da39a3ee5e6b4b0d3255bfef95601890afd80709.
        assert_eq!(hex(&win::sha1(b"").unwrap()[..4]), "DA39A3EE");
    }

    #[test]
    fn the_system_store_is_the_union_minus_the_disallowed() {
        let public = root("public", true, Origin::Public);
        let machine = root("machine", true, Origin::Machine);
        let user = root("user", true, Origin::User);
        let signing = root("code-signing-only", false, Origin::Machine);
        let banned = root("banned", true, Origin::Machine);
        let s = Sources {
            roots: vec![
                public.clone(),
                machine.clone(),
                user.clone(),
                signing,
                banned.clone(),
                // The same root in two stores counts once.
                Root {
                    origin: Origin::Public,
                    ..machine.clone()
                },
            ],
            program: Some(HashSet::new()),
            disallowed: [banned.sha1].into(),
        };
        let p = plan(&s);
        assert_eq!(names(&p.system), ["machine", "public", "user"]);
    }

    #[test]
    fn added_roots_are_those_outside_microsofts_program() {
        let public = root("public", true, Origin::Public);
        let windows_own = root("windows-own", true, Origin::Machine);
        let filter = root("filtering-proxy", true, Origin::Machine);
        let users = root("users", true, Origin::User);
        let users_public = root("users-public", true, Origin::User);
        let program: HashSet<Sha1> = [public.sha1, windows_own.sha1, users_public.sha1].into();
        let s = Sources {
            roots: vec![public, windows_own, filter, users, users_public],
            program: Some(program),
            disallowed: HashSet::new(),
        };
        let p = plan(&s);
        assert_eq!(p.system.len(), 5);
        // The user's own store counts as added even for a program root.
        assert_eq!(names(&p.user), ["filtering-proxy", "users", "users-public"]);

        // Without the list, every root outside the third-party store.
        let p = plan(&Sources { program: None, ..s });
        assert_eq!(
            names(&p.user),
            ["filtering-proxy", "users", "users-public", "windows-own"]
        );
    }

    #[test]
    fn a_disallowed_added_root_is_in_neither_store() {
        let filter = root("filtering-proxy", true, Origin::Machine);
        let s = Sources {
            roots: vec![filter.clone()],
            program: Some(HashSet::new()),
            disallowed: [filter.sha1].into(),
        };
        assert_eq!(plan(&s), Plan::default());
    }

    #[test]
    fn a_root_any_store_trusts_for_tls_is_kept() {
        let restricted = root("r", false, Origin::Public);
        let open = Root {
            tls: true,
            origin: Origin::Machine,
            ..restricted.clone()
        };
        let s = Sources {
            roots: vec![restricted, open],
            program: None,
            disallowed: HashSet::new(),
        };
        let p = plan(&s);
        assert_eq!(names(&p.system), ["r"]);
        assert_eq!(p.system[0].origin, Origin::Machine);
    }

    fn tmp(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("andruna-cacerts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn the_store_names_files_by_hash_and_keeps_them_stable() {
        let dir = tmp("names");
        let mut a = root("one", true, Origin::Public);
        let mut b = root("two", true, Origin::Public);
        a.subject = vec![];
        b.subject = vec![];
        let (first, second) = if a.sha1 < b.sha1 { (&a, &b) } else { (&b, &a) };
        assert_eq!(
            write_store(&dir, &[a.clone(), b.clone(), a.clone()]).unwrap(),
            (2, true)
        );
        assert_eq!(std::fs::read(dir.join("d98c1dd4.0")).unwrap(), first.der);
        assert_eq!(std::fs::read(dir.join("d98c1dd4.1")).unwrap(), second.der);
        // The same set in another order: nothing changes.
        assert_eq!(
            write_store(&dir, &[b.clone(), a.clone()]).unwrap(),
            (2, false)
        );
        // Fewer: the other file goes.
        assert_eq!(
            write_store(&dir, std::slice::from_ref(first)).unwrap(),
            (1, true)
        );
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn windows_stores_and_lists_are_read() {
        let s = collect(&StoreSet::windows(), None).unwrap();
        assert!(s.roots.iter().any(|r| r.tls), "no root for TLS");
        assert!(s.roots.iter().all(|r| r.der.len() > r.subject.len()));
        // Every machine that ever updated its roots has the list.
        if let Some(p) = &s.program {
            assert!(p.len() > 100, "{} program roots", p.len());
        }
        let p = plan(&s);
        eprintln!(
            "{} roots read, {} in the program list, {} disallowed; system store {}, user-added {}",
            s.roots.len(),
            s.program.as_ref().map_or(0, HashSet::len),
            s.disallowed.len(),
            p.system.len(),
            p.user.len()
        );
        for r in &p.user {
            // The subject's printable bytes are enough to recognize it.
            let text: String = r
                .subject
                .iter()
                .map(|&b| {
                    if b.is_ascii_graphic() || b == b' ' {
                        b as char
                    } else {
                        '.'
                    }
                })
                .collect();
            eprintln!("  user-added: {}", text);
        }
    }
}
