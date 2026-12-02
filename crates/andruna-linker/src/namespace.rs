//! Linker namespaces with bionic's semantics, as libnativeloader uses them
//! for application class loaders (ADR 0112).
//!
//! Every loaded object belongs to one namespace. A library name is
//! resolved in the namespace of the object that needs it (or of the
//! `dlopen` caller, or the one `android_dlopen_ext` names):
//!
//! 1. an object of the namespace already loaded under that name, soname or
//!    path (including the objects it shares with its parent);
//! 2. a file on the namespace's library path (`ld_library_path`, then
//!    `default_library_path`); a path is accepted only when the namespace
//!    may access it (an isolated namespace: the file's directory is on its
//!    library paths, or under a permitted path);
//! 3. each linked namespace in turn, when the link shares that library
//!    name (or all of them), searched without following its own links;
//! 4. for a namespace with the exempt list enabled (apps that target API
//!    23 or lower), the private system libraries Android still lets such
//!    apps open, from the default namespace.
//!
//! Namespace 0 is the process's default namespace: the executable, the
//! libraries it needs and everything the host loads. Its library path is
//! the linker configuration's (`LD_LIBRARY_PATH` and the default path).
//!
//! The global group of a namespace other than the default is what bionic
//! gives it: the executable and the libraries opened with `RTLD_GLOBAL`
//! (or marked `DF_1_GLOBAL`) in its parent when it was created, then its
//! own `RTLD_GLOBAL` libraries. The libraries the executable needs are not
//! in it, so an application library binds its own dependencies first.

use std::collections::BTreeSet;

use crate::object::ObjectId;

/// Index of a namespace in the linker's table; namespaces are never
/// destroyed (as in bionic).
pub type NsId = usize;

/// The process's default namespace.
pub const DEFAULT: NsId = 0;

/// `ANDROID_NAMESPACE_TYPE_*` (bionic's `<android/dlext.h>` and
/// `linker_namespaces.h`).
pub mod ty {
    pub const REGULAR: u64 = 0;
    pub const ISOLATED: u64 = 1;
    pub const SHARED: u64 = 2;
    pub const EXEMPT_LIST_ENABLED: u64 = 0x0800_0000;
    pub const ALSO_USED_AS_ANONYMOUS: u64 = 0x1000_0000;
}

/// A link to another namespace.
#[derive(Clone, Debug)]
pub struct Link {
    pub target: NsId,
    /// The library names shared through the link; `None`: all of them.
    pub libs: Option<BTreeSet<String>>,
}

impl Link {
    /// Whether `name` (a soname or a path, matched by file name) is
    /// shared through this link.
    pub fn allows(&self, name: &str) -> bool {
        match &self.libs {
            None => true,
            Some(s) => s.contains(base_name(name)),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Namespace {
    pub name: String,
    pub isolated: bool,
    pub exempt_list: bool,
    /// Directories, as guest paths (or Windows paths in tests); an entry
    /// may name a directory inside an archive (`base.apk!/lib/x86_64`).
    pub ld_library_paths: Vec<String>,
    pub default_library_paths: Vec<String>,
    pub permitted_paths: Vec<String>,
    pub links: Vec<Link>,
    /// Objects of other namespaces that are loaded in this one too.
    pub shared: Vec<ObjectId>,
    /// The global group (see the module documentation).
    pub global: Vec<ObjectId>,
}

impl Namespace {
    /// Whether an isolated namespace may load the file at `path`
    /// (bionic's `android_namespace_t::is_accessible`).
    pub fn is_accessible(&self, path: &str) -> bool {
        if !self.isolated {
            return true;
        }
        let path = normalize(path);
        let dir = path.rsplit_once('/').map(|x| x.0).unwrap_or("");
        let in_dir = |d: &String| normalize(d).trim_end_matches('/') == dir;
        if self.ld_library_paths.iter().any(in_dir) || self.default_library_paths.iter().any(in_dir)
        {
            return true;
        }
        self.permitted_paths.iter().any(|p| {
            let p = normalize(p);
            let p = p.trim_end_matches('/');
            !p.is_empty() && path.len() > p.len() && path.starts_with(p) && {
                let rest = &path[p.len()..];
                rest.starts_with('/')
            }
        })
    }

    /// The directories searched for a library name, in order.
    pub fn search_dirs(&self) -> impl Iterator<Item = &String> {
        self.ld_library_paths
            .iter()
            .chain(self.default_library_paths.iter())
    }
}

/// The private system libraries that apps targeting API 23 or lower may
/// still open (bionic's exempt list).
pub const EXEMPT_LIBS: &[&str] = &[
    "libandroid_runtime.so",
    "libbinder.so",
    "libcrypto.so",
    "libcutils.so",
    "libexpat.so",
    "libgui.so",
    "libmedia.so",
    "libnativehelper.so",
    "libssl.so",
    "libstagefright.so",
    "libsqlite.so",
    "libui.so",
    "libutils.so",
    "libvorbisidec.so",
];

/// The file name of a path.
pub fn base_name(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

/// Backslashes as slashes (Windows paths in tests).
fn normalize(p: &str) -> String {
    p.replace('\\', "/")
}

/// Splits a `:`-separated path list, dropping empty entries. A Windows
/// drive letter (`C:/x`) is kept whole, for tests that use Windows paths.
pub fn split_paths(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in s.split(':') {
        if let Some(last) = out.last_mut()
            && last.len() == 1
            && last.as_bytes()[0].is_ascii_alphabetic()
            && (part.starts_with('/') || part.starts_with('\\'))
        {
            last.push(':');
            last.push_str(part);
            continue;
        }
        out.push(part.to_string());
    }
    out.retain(|p| !p.is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> Namespace {
        Namespace {
            name: "classloader-namespace".into(),
            isolated: true,
            ld_library_paths: vec![
                "/data/app/p/lib/x86_64".into(),
                "/data/app/p/base.apk!/lib/x86_64".into(),
            ],
            permitted_paths: vec!["/data".into(), "/mnt/expand".into()],
            ..Default::default()
        }
    }

    #[test]
    fn isolated_namespaces_check_paths() {
        let ns = app();
        assert!(ns.is_accessible("/data/app/p/lib/x86_64/libx.so"));
        assert!(ns.is_accessible("/data/app/p/base.apk!/lib/x86_64/libx.so"));
        assert!(ns.is_accessible("/data/user/0/p/files/liby.so"));
        assert!(!ns.is_accessible("/system/lib64/libart.so"));
        assert!(!ns.is_accessible("/database/libx.so"));
        assert!(!ns.is_accessible("/data"));
        let open = Namespace {
            isolated: false,
            ..app()
        };
        assert!(open.is_accessible("/system/lib64/libart.so"));
    }

    #[test]
    fn links_share_listed_names() {
        let all = Link {
            target: DEFAULT,
            libs: None,
        };
        assert!(all.allows("libanything.so"));
        let some = Link {
            target: DEFAULT,
            libs: Some(["libc.so".to_string(), "liblog.so".to_string()].into()),
        };
        assert!(some.allows("libc.so"));
        assert!(some.allows("/system/lib64/libc.so"));
        assert!(!some.allows("libart.so"));
    }

    #[test]
    fn path_lists() {
        assert_eq!(split_paths("/a:/b::/c"), vec!["/a", "/b", "/c"]);
        assert_eq!(
            split_paths("C:/x/lib:/data/y"),
            vec!["C:/x/lib".to_string(), "/data/y".to_string()]
        );
        assert_eq!(split_paths(""), Vec::<String>::new());
    }
}
