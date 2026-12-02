//! The scan's judgments on small synthetic inputs: references resolved
//! through the app's classes into the platform's, gaps only for what the
//! public API has, native libraries and symbols, class files, ranking.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use andruna_compat::dex::{ClassDef, Dex, MemberRef};
use andruna_compat::{AppReport, Kind, Platform, merge, scan_dex, scan_natives};

fn class(name: &str, sup: Option<&str>, methods: &[(&str, &str)]) -> ClassDef {
    ClassDef {
        name: name.into(),
        superclass: sup.map(Into::into),
        methods: methods
            .iter()
            .map(|(n, s)| (n.to_string(), s.to_string()))
            .collect(),
        ..ClassDef::default()
    }
}

fn index(cs: Vec<ClassDef>) -> HashMap<String, ClassDef> {
    cs.into_iter().map(|c| (c.name.clone(), c)).collect()
}

fn mref(class: &str, name: &str, sig: &str) -> MemberRef {
    MemberRef {
        class: class.into(),
        name: name.into(),
        sig: sig.into(),
    }
}

const OBJ: &str = "Ljava/lang/Object;";
const ACT: &str = "Landroid/app/Activity;";

#[test]
fn references_resolve_through_the_app_into_the_platform() {
    let boot = index(vec![
        class(OBJ, None, &[("toString", "()Ljava/lang/String;")]),
        class(ACT, Some(OBJ), &[("finish", "()V")]),
    ]);
    // The public API has one more method and one more class than we do.
    let sdk = index(vec![
        class(OBJ, None, &[("toString", "()Ljava/lang/String;")]),
        class(
            ACT,
            Some(OBJ),
            &[("finish", "()V"), ("setShowWhenLocked", "(Z)V")],
        ),
        class(
            "Landroid/graphics/ColorMatrix;",
            Some(OBJ),
            &[("<init>", "()V")],
        ),
    ]);
    let p = Platform::from_parts(boot, HashMap::new()).with_sdk(sdk);
    let app = Dex {
        classes: vec![class(
            "Lcom/example/Main;",
            Some(ACT),
            &[("onCreate", "()V")],
        )],
        methods: vec![
            // Found: on the app's class, in the platform's superclass.
            mref("Lcom/example/Main;", "finish", "()V"),
            mref("Lcom/example/Main;", "toString", "()Ljava/lang/String;"),
            // The app's own method.
            mref("Lcom/example/Main;", "onCreate", "()V"),
            // Public API we lack, reached through the app's class.
            mref("Lcom/example/Main;", "setShowWhenLocked", "(Z)V"),
            // A public class we lack.
            mref("Landroid/graphics/ColorMatrix;", "<init>", "()V"),
            // Not in the public API either (hidden or never there): not ours.
            mref(ACT, "secret", "()V"),
            mref("Ljava/beans/Introspector;", "getBeanInfo", "()V"),
            // A library the app does not ship: its own optional code.
            mref("Lcom/other/Lib;", "run", "()V"),
            // Arrays answer Object's methods.
            mref("[I", "clone", "()Ljava/lang/Object;"),
        ],
        ..Dex::default()
    };
    let mut r = AppReport::default();
    scan_dex(&p, &[app], &mut r);
    assert_eq!(
        r.gaps.get(&Kind::Method).cloned().unwrap_or_default(),
        BTreeSet::from(["android.app.Activity.setShowWhenLocked(Z)V".to_string()])
    );
    assert_eq!(
        r.gaps.get(&Kind::Class).cloned().unwrap_or_default(),
        BTreeSet::from(["android.graphics.ColorMatrix".to_string()])
    );
    assert_eq!(r.gaps.len(), 2, "{:?}", r.gaps);
}

/// A minimal 64-bit ELF shared library: `.dynsym`, `.dynstr`, `.dynamic`.
fn elf(needed: &[&str], defined: &[&str], undefined: &[&str]) -> Vec<u8> {
    let mut strtab = vec![0u8];
    let mut name = |s: &str| {
        let o = strtab.len() as u32;
        strtab.extend_from_slice(s.as_bytes());
        strtab.push(0);
        o
    };
    let needed_off: Vec<u32> = needed.iter().map(|s| name(s)).collect();
    let mut syms = vec![0u8; 24];
    for (list, shndx) in [(defined, 1u16), (undefined, 0u16)] {
        for s in list {
            let mut e = [0u8; 24];
            e[0..4].copy_from_slice(&name(s).to_le_bytes());
            e[4] = 0x12; // global function
            e[6..8].copy_from_slice(&shndx.to_le_bytes());
            syms.extend_from_slice(&e);
        }
    }
    let mut dynamic = Vec::new();
    for o in &needed_off {
        dynamic.extend_from_slice(&1u64.to_le_bytes());
        dynamic.extend_from_slice(&u64::from(*o).to_le_bytes());
    }
    dynamic.extend_from_slice(&[0u8; 16]);
    let mut b = vec![0u8; 64];
    b[0..4].copy_from_slice(b"\x7fELF");
    b[4] = 2;
    b[5] = 1;
    b[18..20].copy_from_slice(&62u16.to_le_bytes());
    let str_off = b.len();
    b.extend_from_slice(&strtab);
    let sym_off = b.len();
    b.extend_from_slice(&syms);
    let dyn_off = b.len();
    b.extend_from_slice(&dynamic);
    let sh_off = b.len();
    // Sections: null, dynstr (1), dynsym (2), dynamic (3).
    let sec = |ty: u32, off: usize, size: usize, link: u32, ent: u64| {
        let mut s = [0u8; 64];
        s[4..8].copy_from_slice(&ty.to_le_bytes());
        s[0x18..0x20].copy_from_slice(&(off as u64).to_le_bytes());
        s[0x20..0x28].copy_from_slice(&(size as u64).to_le_bytes());
        s[0x28..0x2c].copy_from_slice(&link.to_le_bytes());
        s[0x38..0x40].copy_from_slice(&ent.to_le_bytes());
        s
    };
    b.extend_from_slice(&[0u8; 64]);
    b.extend_from_slice(&sec(3, str_off, strtab.len(), 0, 0));
    b.extend_from_slice(&sec(11, sym_off, syms.len(), 1, 24));
    b.extend_from_slice(&sec(6, dyn_off, dynamic.len(), 1, 16));
    b[0x28..0x30].copy_from_slice(&(sh_off as u64).to_le_bytes());
    b[0x3a..0x3c].copy_from_slice(&64u16.to_le_bytes());
    b[0x3c..0x3e].copy_from_slice(&4u16.to_le_bytes());
    b
}

#[test]
fn native_libraries_and_symbols() {
    let lib = andruna_compat::elf::parse(&elf(&["liblog.so"], &["f"], &["g"])).unwrap();
    assert_eq!(lib.needed, vec!["liblog.so"]);
    assert!(lib.defined.contains("f") && lib.undefined.contains("g"));
    assert_eq!(lib.machine, 62);

    let natives = HashMap::from([(
        "liblog.so".to_string(),
        BTreeSet::from(["__android_log_print".to_string()]),
    )]);
    let p = Platform::from_parts(HashMap::new(), natives);
    let libs = BTreeMap::from([
        (
            "lib/x86_64/libapp.so".to_string(),
            elf(
                &["liblog.so", "libmissing.so", "libhelper.so"],
                &[],
                &["__android_log_print", "helper", "AMissing_call"],
            ),
        ),
        (
            "lib/x86_64/libhelper.so".to_string(),
            elf(&[], &["helper"], &[]),
        ),
        // Another ABI is not looked at.
        (
            "lib/armeabi-v7a/libapp.so".to_string(),
            elf(&["libnope.so"], &[], &[]),
        ),
    ]);
    let mut r = AppReport::default();
    scan_natives(&p, &libs, &mut r);
    assert_eq!(r.abi.as_deref(), Some("x86_64"));
    assert_eq!(
        r.gaps[&Kind::NativeLibrary],
        BTreeSet::from(["libmissing.so".to_string()])
    );
    assert_eq!(
        r.gaps[&Kind::NativeSymbol],
        BTreeSet::from(["AMissing_call".to_string()])
    );
    assert_eq!(
        r.native_users["AMissing_call"],
        BTreeSet::from(["libapp.so".to_string()])
    );

    // 32-bit only: nothing Andruna can load.
    let mut r = AppReport::default();
    let only32 = BTreeMap::from([("lib/armeabi-v7a/libx.so".to_string(), vec![0u8; 4])]);
    scan_natives(&p, &only32, &mut r);
    assert_eq!(
        r.gaps[&Kind::Abi],
        BTreeSet::from(["only armeabi-v7a".to_string()])
    );
}

#[test]
fn class_files_of_the_sdk() {
    // class a/B extends java/lang/Object { int f; void m(); }
    let mut b = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 52];
    let utf = |b: &mut Vec<u8>, s: &str| {
        b.push(1);
        b.extend_from_slice(&(s.len() as u16).to_be_bytes());
        b.extend_from_slice(s.as_bytes());
    };
    b.extend_from_slice(&9u16.to_be_bytes());
    utf(&mut b, "a/B"); // 1
    b.extend_from_slice(&[7, 0, 1]); // 2
    utf(&mut b, "java/lang/Object"); // 3
    b.extend_from_slice(&[7, 0, 3]); // 4
    utf(&mut b, "f"); // 5
    utf(&mut b, "I"); // 6
    utf(&mut b, "m"); // 7
    utf(&mut b, "()V"); // 8
    b.extend_from_slice(&[0, 1, 0, 2, 0, 4, 0, 0]);
    b.extend_from_slice(&[0, 1, 0, 1, 0, 5, 0, 6, 0, 0]);
    b.extend_from_slice(&[0, 1, 0, 1, 0, 7, 0, 8, 0, 0]);
    b.extend_from_slice(&[0, 0]);
    let c = andruna_compat::classfile::parse(&b).unwrap();
    assert_eq!(c.name, "La/B;");
    assert_eq!(c.superclass.as_deref(), Some("Ljava/lang/Object;"));
    assert_eq!(c.fields, vec![("f".to_string(), "I".to_string())]);
    assert_eq!(c.methods, vec![("m".to_string(), "()V".to_string())]);
}

#[test]
fn gaps_are_ranked_by_apps() {
    let mut a = AppReport {
        package: "a".into(),
        ..AppReport::default()
    };
    let mut b = AppReport {
        package: "b".into(),
        ..AppReport::default()
    };
    a.gaps.entry(Kind::Class).or_default().insert("X".into());
    a.gaps.entry(Kind::Class).or_default().insert("Y".into());
    b.gaps.entry(Kind::Class).or_default().insert("Y".into());
    let m = merge(&[a, b]);
    assert_eq!(m[0].item, "Y");
    assert_eq!(m[0].apps, vec!["a", "b"]);
    assert_eq!(m[1].item, "X");
}
