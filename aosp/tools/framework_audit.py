#!/usr/bin/env python3
"""Static audit of an app process's startup path in the built framework.

From the built boot class path (framework jars and the ART jars, as dex) and
the built guest native libraries, lists what can stop an app on its way from
ActivityThread.main to onResume and its first traversal:

  native    a `native` method reachable from the startup path that no built
            library registers (RegisterNatives tables, JNINativeMethod
            arrays found in the .so files) or exports as Java_... symbol
  class     a class referenced on the path that is not on the boot class path
  not_built a method on the path whose body the framework build's repair step
            replaced (out/framework/report.json "not_built")
  service   a system service the path looks up by name (ServiceManager.get*,
            Context.getSystemService through SystemServiceRegistry) that the
            Andruna system server (java/services) and sysd's processes do not
            register

Reachability is a rapid type analysis over the dex code: static and direct
calls go to their target, virtual and interface calls to the overrides in the
classes the path instantiates so far, class references run <clinit>. The
path is walked phase by phase (main and attach, bindApplication, the
activity's launch, resume, the first traversal), so each finding carries the
phase that reaches it first and the shortest call chain to it. The analysis
over-approximates (it does not evaluate conditions), so a finding is a
candidate: the chain says whether the condition guarding it holds on Andruna.

Usage:
  python aosp/tools/framework_audit.py [--art-root out/guest/x64/art-root]
      [--lib-dir DIR]... [--report out/framework/report.json]
      [--json OUT.json] [--md OUT.md] [--top N]
"""

from __future__ import annotations

import argparse
import json
import os
import re
import struct
import sys
import zipfile
from array import array
from collections import deque

# --------------------------------------------------------------------------
# dex

ACC_STATIC = 0x8
ACC_NATIVE = 0x100
ACC_ABSTRACT = 0x400
ACC_INTERFACE = 0x200
ACC_CONSTRUCTOR = 0x10000

# Code units of each opcode (payloads handled separately).
_LEN = [1] * 256
for _op, _n in (
    [(0x02, 2), (0x03, 3), (0x05, 2), (0x06, 3), (0x08, 2), (0x09, 3)]
    + [(0x13, 2), (0x14, 3), (0x15, 2), (0x16, 2), (0x17, 3), (0x18, 5), (0x19, 2)]
    + [(0x1A, 2), (0x1B, 3), (0x1C, 2), (0x1F, 2), (0x20, 2), (0x22, 2), (0x23, 2)]
    + [(0x24, 3), (0x25, 3), (0x26, 3), (0x29, 2), (0x2A, 3), (0x2B, 3), (0x2C, 3)]
    + [(o, 2) for o in range(0x2D, 0x3E)]
    + [(o, 2) for o in range(0x44, 0x6E)]
    + [(o, 3) for o in range(0x6E, 0x73)]
    + [(o, 3) for o in range(0x74, 0x79)]
    + [(o, 2) for o in range(0x90, 0xB0)]
    + [(o, 2) for o in range(0xD0, 0xE3)]
    + [(0xFA, 4), (0xFB, 4), (0xFC, 3), (0xFD, 3), (0xFE, 2), (0xFF, 2)]
):
    _LEN[_op] = _n

INVOKE_VIRTUAL = {0x6E, 0x74, 0x72, 0x78}  # virtual, interface
INVOKE_SUPER = {0x6F, 0x75}
INVOKE_DIRECT = {0x70, 0x76}
INVOKE_STATIC = {0x71, 0x77}
INVOKE_RANGE = {0x74, 0x75, 0x76, 0x77, 0x78}


def _uleb(b: bytes, off: int) -> tuple[int, int]:
    r = 0
    shift = 0
    while True:
        x = b[off]
        off += 1
        r |= (x & 0x7F) << shift
        if x < 0x80:
            return r, off
        shift += 7


class Dex:
    def __init__(self, data: bytes, origin: str):
        self.b = data
        self.origin = origin
        u = struct.unpack_from
        (self.n_str, self.o_str, self.n_type, self.o_type, self.n_proto, self.o_proto,
         self.n_field, self.o_field, self.n_meth, self.o_meth, self.n_cls, self.o_cls) = u(
            "<12I", data, 0x38)
        self._str: dict[int, str] = {}
        self.units = None

    def string(self, i: int) -> str:
        s = self._str.get(i)
        if s is None:
            (off,) = struct.unpack_from("<I", self.b, self.o_str + 4 * i)
            _, p = _uleb(self.b, off)
            e = self.b.index(0, p)
            s = self.b[p:e].decode("utf-8", "replace")
            self._str[i] = s
        return s

    def type(self, i: int) -> str:
        (si,) = struct.unpack_from("<I", self.b, self.o_type + 4 * i)
        return self.string(si)

    def proto(self, i: int) -> str:
        _, ret, params = struct.unpack_from("<III", self.b, self.o_proto + 12 * i)
        ps = ""
        if params:
            (n,) = struct.unpack_from("<I", self.b, params)
            ps = "".join(self.type(t) for t in struct.unpack_from(f"<{n}H", self.b, params + 4))
        return f"({ps}){self.type(ret)}"

    def method(self, i: int) -> tuple[str, str, str]:
        c, p, n = struct.unpack_from("<HHI", self.b, self.o_meth + 8 * i)
        return self.type(c), self.string(n), self.proto(p)

    def field(self, i: int) -> tuple[str, str]:
        c, _, n = struct.unpack_from("<HHI", self.b, self.o_field + 8 * i)
        return self.type(c), self.string(n)

    def classes(self):
        u = struct.unpack_from
        for k in range(self.n_cls):
            (cls, flags, sup, ifoff, _src, _ann, data_off, _sv) = u(
                "<8I", self.b, self.o_cls + 32 * k)
            name = self.type(cls)
            superclass = self.type(sup) if sup != 0xFFFFFFFF else None
            ifaces = []
            if ifoff:
                (n,) = u("<I", self.b, ifoff)
                ifaces = [self.type(t) for t in u(f"<{n}H", self.b, ifoff + 4)]
            methods = []
            if data_off:
                p = data_off
                sf, p = _uleb(self.b, p)
                inf, p = _uleb(self.b, p)
                dm, p = _uleb(self.b, p)
                vm, p = _uleb(self.b, p)
                for _ in range(sf + inf):
                    _, p = _uleb(self.b, p)
                    _, p = _uleb(self.b, p)
                for count in (dm, vm):
                    idx = 0
                    for _ in range(count):
                        d, p = _uleb(self.b, p)
                        idx += d
                        acc, p = _uleb(self.b, p)
                        code, p = _uleb(self.b, p)
                        _, mname, mproto = self.method(idx)
                        methods.append((mname, mproto, acc, code))
            yield name, flags, superclass, ifaces, methods

    def code(self, code_off: int):
        """Yields (opcode, kind, value, reg) for the instructions that matter.

        kind: 'm' method ref (value = (class, name, proto)), 'new' new-instance,
        'cls' class ref, 'sf' static field ref, 'str' const-string; reg is the
        argument register of invoke (first, second) or the destination of
        const-string."""
        if self.units is None:
            n = len(self.b) // 2
            self.units = array("H")
            self.units.frombytes(self.b[: n * 2])
            if sys.byteorder != "little":
                self.units.byteswap()
        u = self.units
        (n_insns,) = struct.unpack_from("<I", self.b, code_off + 12)
        pc = (code_off + 16) // 2
        end = pc + n_insns
        while pc < end:
            w = u[pc]
            op = w & 0xFF
            if op == 0 and w != 0:
                if w == 0x0100:
                    size = u[pc + 1]
                    pc += size * 2 + 4
                elif w == 0x0200:
                    size = u[pc + 1]
                    pc += size * 4 + 2
                elif w == 0x0300:
                    width = u[pc + 1]
                    size = u[pc + 2] | (u[pc + 3] << 16)
                    pc += (size * width + 1) // 2 + 4
                else:
                    pc += 1
                continue
            if 0x6E <= op <= 0x78 and op != 0x73:
                idx = u[pc + 1]
                if op in INVOKE_RANGE:
                    r0 = u[pc + 2]
                    regs = (r0, r0 + 1)
                else:
                    x = u[pc + 2]
                    regs = (x & 0xF, (x >> 4) & 0xF)
                yield op, "m", idx, regs
            elif op == 0x1A:
                yield op, "str", u[pc + 1], w >> 8
            elif op == 0x1B:
                yield op, "str", u[pc + 1] | (u[pc + 2] << 16), w >> 8
            elif op == 0x22:
                yield op, "new", u[pc + 1], None
            elif op in (0x1C, 0x1F, 0x20, 0x23, 0x24, 0x25):
                yield op, "cls", u[pc + 1], None
            elif 0x60 <= op <= 0x6D:
                yield op, "sf", u[pc + 1], None
            elif op in (0xFA, 0xFB):
                yield op, "m", u[pc + 1], (0, 0)
            pc += _LEN[op]


class Method:
    __slots__ = ("cls", "name", "proto", "acc", "code", "dex")

    def __init__(self, cls, name, proto, acc, code, dex):
        self.cls, self.name, self.proto, self.acc, self.code, self.dex = (
            cls, name, proto, acc, code, dex)

    @property
    def key(self):
        return (self.cls, self.name, self.proto)


class Class:
    __slots__ = ("name", "flags", "sup", "ifaces", "methods", "origin", "_supers")

    def __init__(self, name, flags, sup, ifaces, origin):
        self.name, self.flags, self.sup, self.ifaces, self.origin = (
            name, flags, sup, ifaces, origin)
        self.methods: dict[tuple[str, str], Method] = {}
        self._supers = None


class ClassPath:
    def __init__(self, jars: list[str]):
        self.classes: dict[str, Class] = {}
        self.jars = []
        for jar in jars:
            if not os.path.exists(jar):
                continue
            self.jars.append(jar)
            with zipfile.ZipFile(jar) as z:
                names = sorted(
                    (n for n in z.namelist() if re.fullmatch(r"classes\d*\.dex", n)),
                    key=lambda n: int(n[7:-4] or 1))
                for n in names:
                    dex = Dex(z.read(n), os.path.basename(jar))
                    for name, flags, sup, ifaces, methods in dex.classes():
                        if name in self.classes:
                            continue  # first on the boot class path wins
                        c = Class(name, flags, sup, ifaces, dex.origin)
                        for mname, mproto, acc, code in methods:
                            c.methods[(mname, mproto)] = Method(name, mname, mproto, acc, code, dex)
                        self.classes[name] = c

    def supers(self, name: str) -> frozenset:
        c = self.classes.get(name)
        if c is None:
            return frozenset((name,))
        if c._supers is None:
            s = {name}
            if c.sup:
                s |= self.supers(c.sup)
            for i in c.ifaces:
                s |= self.supers(i)
            c._supers = frozenset(s)
        return c._supers

    def resolve(self, cls: str, name: str, proto: str):
        """The method a call on `cls` reaches by resolution (class chain, then
        interfaces for default methods)."""
        seen = set()
        c = cls
        while c and c not in seen:
            seen.add(c)
            k = self.classes.get(c)
            if k is None:
                return None
            m = k.methods.get((name, proto))
            if m is not None:
                return m
            c = k.sup
        for s in self.supers(cls):
            k = self.classes.get(s)
            if k is not None and k.flags & ACC_INTERFACE:
                m = k.methods.get((name, proto))
                if m is not None and m.code:
                    return m
        return None


# --------------------------------------------------------------------------
# ELF: JNINativeMethod tables and Java_ exports


def elf_native_tables(path: str):
    """Returns (tables, exports): tables is a list of lists of (name, sig)
    found as consecutive {name, signature, fnPtr} triples in the library's
    relocated data; exports the Java_... dynamic symbols."""
    with open(path, "rb") as f:
        b = f.read()
    if b[:4] != b"\x7fELF" or b[4] != 2:
        return [], set(), set()
    u = struct.unpack_from
    e_shoff, = u("<Q", b, 0x28)
    e_shentsize, e_shnum, e_shstrndx = u("<HHH", b, 0x3A)
    secs = []
    for i in range(e_shnum):
        sh = u("<IIQQQQIIQQ", b, e_shoff + i * e_shentsize)
        secs.append(sh)
    shstr = secs[e_shstrndx]
    def sname(sh):
        o = shstr[4] + sh[0]
        return b[o:b.index(0, o)].decode()
    named = {sname(s): s for s in secs}
    # address -> file offset for allocated sections
    alloc = [(s[3], s[4], s[5], s[1]) for s in secs if s[2] & 2 and s[1] != 8]

    def off_of(addr):
        for a, o, size, _t in alloc:
            if a <= addr < a + size:
                return o + addr - a
        return None

    def cstr(addr):
        o = off_of(addr)
        if o is None:
            return None
        e = b.find(b"\0", o, o + 4096)
        if e < 0:
            return None
        try:
            return b[o:e].decode("ascii")
        except UnicodeDecodeError:
            return None

    ptrs: dict[int, int] = {}
    for s in secs:
        t = s[1]
        if t == 4:  # SHT_RELA
            for k in range(s[5] // 24):
                r_off, r_info, r_add = u("<QQq", b, s[4] + 24 * k)
                typ = r_info & 0xFFFFFFFF
                if typ in (8, 1):  # RELATIVE, 64 (symbol + addend)
                    if typ == 1:
                        ptrs[r_off] = -1  # a pointer to a symbol (a function)
                    else:
                        ptrs[r_off] = r_add
        elif t == 0x60000002 and b[s[4]:s[4] + 4] == b"APS2":  # Android packed RELA
            for r_off, r_info, r_add in _aps2(b, s[4] + 4, s[4] + s[5]):
                typ = r_info & 0xFFFFFFFF
                if typ == 8:
                    ptrs[r_off] = r_add
                elif typ == 1:
                    ptrs[r_off] = -1
        elif t == 19:  # SHT_RELR
            base = 0
            for k in range(s[5] // 8):
                (w,) = u("<Q", b, s[4] + 8 * k)
                if w & 1 == 0:
                    o = off_of(w)
                    ptrs[w] = u("<Q", b, o)[0] if o is not None else 0
                    base = w + 8
                else:
                    w >>= 1
                    i = 0
                    while w:
                        if w & 1:
                            a = base + i * 8
                            o = off_of(a)
                            ptrs[a] = u("<Q", b, o)[0] if o is not None else 0
                        w >>= 1
                        i += 1
                    base += 63 * 8

    text = [(s[3], s[3] + s[5]) for s in secs if s[2] & 4]

    def is_code(v):
        return v == -1 or any(a <= v < e for a, e in text)

    ident = re.compile(r"[A-Za-z_$][A-Za-z0-9_$]*\Z")
    tables = []
    cur = []
    last = None
    for a in sorted(ptrs):
        if a % 8:
            continue
        n = ptrs.get(a)
        s_ = ptrs.get(a + 8)
        fn = ptrs.get(a + 16)
        if n is None or s_ is None or fn is None or n == -1 or s_ == -1:
            continue
        if not is_code(fn):
            continue
        name = cstr(n)
        sig = cstr(s_)
        if sig and sig.startswith("!("):
            sig = sig[1:]  # the legacy fast native marker
        if not name or not sig or not ident.match(name) or not sig.startswith("("):
            continue
        if last is not None and a == last + 24:
            cur.append((name, sig))
        else:
            if cur:
                tables.append(cur)
            cur = [(name, sig)]
        last = a
    if cur:
        tables.append(cur)

    classes = set()
    ro = named.get(".rodata")
    if ro:
        for m in _CLASS_STR.finditer(b, ro[4], ro[4] + ro[5]):
            classes.add(m.group(1).decode())
    exports = set()
    ds = named.get(".dynsym")
    dstr = named.get(".dynstr")
    if ds and dstr:
        for k in range(ds[5] // 24):
            st_name, st_info, _o, shndx, _v, _sz = u("<IBBHQQ", b, ds[4] + 24 * k)
            if shndx == 0:
                continue
            o = dstr[4] + st_name
            nm = b[o:b.index(0, o)].decode("ascii", "replace")
            if nm.startswith("Java_"):
                exports.add(nm)
    return tables, exports, classes


_CLASS_STR = re.compile(
    rb"(?<=\0)((?:android|com/android|dalvik|libcore|java|javax|sun)/[A-Za-z0-9_/$]+)\0")


def _sleb(b: bytes, off: int) -> tuple[int, int]:
    r = 0
    shift = 0
    while True:
        x = b[off]
        off += 1
        r |= (x & 0x7F) << shift
        shift += 7
        if x < 0x80:
            if x & 0x40:
                r -= 1 << shift
            return r, off


def _aps2(b: bytes, p: int, end: int):
    """Decodes Android's packed relocations (APS2) into (offset, info, addend)."""
    n, p = _sleb(b, p)
    r_off, p = _sleb(b, p)
    r_info = 0
    r_add = 0
    while n > 0 and p < end:
        size, p = _sleb(b, p)
        flags, p = _sleb(b, p)
        by_info, by_delta, by_addend, has_addend = (
            flags & 1, flags & 2, flags & 4, flags & 8)
        delta = 0
        if by_delta:
            delta, p = _sleb(b, p)
        if by_info:
            r_info, p = _sleb(b, p)
        if by_addend and has_addend:
            d, p = _sleb(b, p)
            r_add += d
        elif not has_addend:
            r_add = 0
        for _ in range(size):
            if by_delta:
                r_off += delta
            else:
                d, p = _sleb(b, p)
                r_off += d
            if not by_info:
                r_info, p = _sleb(b, p)
            if has_addend and not by_addend:
                d, p = _sleb(b, p)
                r_add += d
            yield r_off & 0xFFFFFFFFFFFFFFFF, r_info & 0xFFFFFFFFFFFFFFFF, r_add
        n -= size


def jni_short_name(cls: str, name: str) -> str:
    def mangle(s):
        out = []
        for ch in s:
            if ch == "/":
                out.append("_")
            elif ch == "_":
                out.append("_1")
            elif ch == ";":
                out.append("_2")
            elif ch == "[":
                out.append("_3")
            elif ch.isalnum() and ord(ch) < 128:
                out.append(ch)
            else:
                out.append("_0%04x" % ord(ch))
        return "".join(out)
    return "Java_" + mangle(cls[1:-1]) + "_" + mangle(name)


class Natives:
    def __init__(self, libs: list[str]):
        self.tables: list[tuple[str, frozenset]] = []
        self.exports: set[str] = set()
        self.libs = []
        self.by_entry: dict[tuple[str, str], list[int]] = {}
        self.class_refs: dict[str, str] = {}  # class looked up by native code -> library
        for lib in libs:
            tables, exports, classes = elf_native_tables(lib)
            if tables or exports:
                self.libs.append(lib)
            for c in sorted(classes):
                self.class_refs.setdefault("L" + c + ";", os.path.basename(lib))
            self.exports |= exports
            for t in tables:
                k = len(self.tables)
                fs = frozenset(t)
                self.tables.append((os.path.basename(lib), fs))
                for e in fs:
                    self.by_entry.setdefault(e, []).append(k)
        self.export_short = {e.split("__")[0] for e in self.exports}

    def registered(self, cls: Class, m: Method, class_natives: set) -> bool:
        # Java_<class>_<method>, or with the overload suffix __<args>
        if jni_short_name(cls.name, m.name) in self.export_short:
            return True
        for k in self.by_entry.get((m.name, m.proto), ()):
            t = self.tables[k][1]
            overlap = len(t & class_natives)
            if overlap >= min(2, len(class_natives), len(t)):
                return True
        return False


# --------------------------------------------------------------------------
# reachability

PHASES = [
    # Filled in by Audit.run: the classes the start's native libraries look
    # up (FindClass, GetMethodID and GetFieldID initialize them).
    ("register", "native registration: classes the runtime's libraries look up", []),
    ("main", "ActivityThread.main, attach, the main looper prepared", [
        ("Landroid/app/ActivityThread;", "main", "([Ljava/lang/String;)V"),
    ]),
    ("bind", "bindApplication: handleBindApplication, the Application", [
        ("Landroid/app/ActivityThread$ApplicationThread;", "bindApplication", None),
        ("Landroid/app/ActivityThread;", "handleBindApplication", None),
    ]),
    ("launch", "the activity's launch: performLaunchActivity, onCreate, onStart", [
        ("Landroid/app/ActivityThread$ApplicationThread;", "scheduleTransaction", None),
        ("Landroid/app/servertransaction/TransactionExecutor;", "execute", None),
        ("Landroid/app/ActivityThread;", "handleLaunchActivity", None),
        ("Landroid/app/ActivityThread;", "performLaunchActivity", None),
        ("Landroid/app/ActivityThread;", "handleStartActivity", None),
    ]),
    ("resume", "handleResumeActivity, onResume, the decor view added", [
        ("Landroid/app/ActivityThread;", "handleResumeActivity", None),
        ("Landroid/app/ActivityThread;", "performResumeActivity", None),
        ("Landroid/view/WindowManagerGlobal;", "addView", None),
    ]),
    ("draw", "ViewRootImpl setView, performTraversals, Choreographer", [
        ("Landroid/view/ViewRootImpl;", "setView", None),
        ("Landroid/view/ViewRootImpl;", "performTraversals", None),
        ("Landroid/view/Choreographer;", "doFrame", None),
        ("Landroid/view/Choreographer$FrameDisplayEventReceiver;", "onVsync", None),
        # The first frame: the renderer and the draw's report.
        ("Landroid/view/ViewRootImpl;", "reportDrawFinished", None),
        ("Landroid/view/ThreadedRenderer;", "create", None),
        ("Landroid/view/ThreadedRenderer;", "initializeIfNeeded", None),
        ("Landroid/view/ThreadedRenderer;", "draw", None),
        ("Landroid/graphics/HardwareRenderer;", "syncAndDrawFrame", None),
    ]),
]

# Calls whose targets would pull the whole looper's work into the phase that
# starts it; each phase seeds its own message handling instead.
STOP = {
    ("Landroid/os/Looper;", "loop"),
    ("Landroid/os/Looper;", "loopOnce"),
    ("Landroid/os/Handler;", "dispatchMessage"),
}

# Classes an app process instantiates by reflection or from native code, by
# the phase that first does.
INSTANTIATED = {
    "main": ["Landroid/app/ActivityThread$ApplicationThread;",
             "Ljava/lang/String;", "Landroid/os/BinderProxy;", "Ljava/lang/Thread;"],
    "bind": ["Landroid/app/Application;", "Landroid/app/AppComponentFactory;",
             "Landroid/app/Instrumentation;"],
    "launch": ["Landroid/app/Activity;"],
    "resume": ["Landroid/view/View;", "Landroid/widget/FrameLayout;",
               "Landroid/widget/LinearLayout;", "Landroid/widget/TextView;"],
}

SERVICE_LOOKUPS = {
    ("Landroid/os/ServiceManager;", "getService"),
    ("Landroid/os/ServiceManager;", "getServiceOrThrow"),
    ("Landroid/os/ServiceManager;", "checkService"),
    ("Landroid/os/ServiceManager;", "waitForService"),
    ("Landroid/os/ServiceManager;", "waitForDeclaredService"),
    ("Landroid/os/ServiceManager;", "getServiceOrThrow"),
}
SYSTEM_SERVICE = ("getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;")


class Audit:
    def __init__(self, cp: ClassPath, natives: Natives, not_built: set):
        self.cp = cp
        self.natives = natives
        self.not_built = not_built
        self.parent: dict = {}  # method key -> (caller key, how)
        self.phase: dict = {}
        self.order: dict = {}
        self.queue = deque()
        self.inst: set[str] = set()
        self.inst_order: list[str] = []
        self.vcalls_by_recv: dict[str, set] = {}  # receiver -> {(name, proto)}
        self.inst_by_super: dict[str, list] = {}
        # Virtual dispatch is off while the native registration phase runs:
        # a class initializer's own calls are followed, the overrides of
        # every instantiated class are left to the phases that call them.
        self.dispatch = True
        self.vcall_site: dict = {}  # (receiver, name, proto) -> caller key
        self.inited: set[str] = set()
        self.findings: dict = {}  # (kind, subject) -> finding
        self.missing_from: dict = {}
        self.cur_phase = None
        self.stop = set(STOP)
        self.service_calls = []  # (caller key, name, how)
        self.registry = None

    # ---- graph

    def reach(self, m: Method, caller, how: str):
        if m.key in self.parent:
            return
        self.parent[m.key] = (caller, how)
        self.phase[m.key] = self.cur_phase
        self.order[m.key] = len(self.order)
        self.queue.append(m)
        if (m.cls, m.name) in self.stop:
            return
        if m.acc & ACC_NATIVE:
            self.check_native(m)

    def missing(self, cls: str, caller, how: str):
        t = cls
        while t.startswith("["):
            t = t[1:]
        if not t.startswith("L"):
            return
        if t in self.cp.classes:
            return
        self.add("class", t, caller, how)

    def init_class(self, cls: str, caller):
        while cls and cls not in self.inited:
            self.inited.add(cls)
            c = self.cp.classes.get(cls)
            if c is None:
                self.missing(cls, caller, "class reference")
                return
            ci = c.methods.get(("<clinit>", "()V"))
            if ci is not None:
                self.reach(ci, caller, "class initialization")
            cls = c.sup

    def instantiate(self, cls: str, caller):
        self.init_class(cls, caller)
        if cls in self.inst:
            return
        if cls not in self.cp.classes:
            return
        self.inst.add(cls)
        for s in self.cp.supers(cls):
            self.inst_by_super.setdefault(s, []).append(cls)
            if not self.dispatch:
                continue
            for (name, proto) in list(self.vcalls_by_recv.get(s, ())):
                m = self.cp.resolve(cls, name, proto)
                if m is not None and not m.acc & ACC_ABSTRACT:
                    self.reach(m, self.vcall_site.get((s, name, proto), caller),
                               f"virtual dispatch to {cls}")

    def vcall(self, recv: str, name: str, proto: str, caller):
        s = self.vcalls_by_recv.setdefault(recv, set())
        if (name, proto) in s:
            return
        s.add((name, proto))
        self.vcall_site[(recv, name, proto)] = caller
        m = self.cp.resolve(recv, name, proto)
        if m is not None and not m.acc & ACC_ABSTRACT and m.cls == recv:
            self.reach(m, caller, "call")
        if not self.dispatch:
            return
        for x in list(self.inst_by_super.get(recv, ())):
            t = self.cp.resolve(x, name, proto)
            if t is not None and not t.acc & ACC_ABSTRACT:
                self.reach(t, caller, f"virtual dispatch to {x}")

    def scan(self, m: Method):
        if (m.cls, m.name) in self.stop or not m.code:
            return
        dex = m.dex
        key = m.key
        strs: dict[int, str] = {}
        for op, kind, val, reg in dex.code(m.code):
            if kind == "str":
                strs[reg] = dex.string(val)
                if strs[reg].startswith("Andruna: not built"):
                    self.add("not_built", key, key, strs[reg][len("Andruna: not built: "):])
            elif kind == "m":
                cls, name, proto = dex.method(val)
                if cls.startswith("["):
                    continue
                if cls not in self.cp.classes:
                    self.missing(cls, key, f"call of {name}")
                    continue
                if (cls, name) in SERVICE_LOOKUPS or (cls == "Landroid/os/ServiceManager;"
                                                      and name.startswith("get")):
                    s = strs.get(reg[0])
                    if s is not None and proto.startswith("(Ljava/lang/String;"):
                        self.service_calls.append((key, s, "ServiceManager." + name))
                elif (name, proto) == SYSTEM_SERVICE:
                    s = strs.get(reg[1])
                    if s is not None:
                        self.service_calls.append((key, s, "getSystemService"))
                if op in INVOKE_STATIC:
                    self.init_class(cls, key)
                    t = self.cp.resolve(cls, name, proto)
                    if t is None:
                        self.add("class", f"{cls}->{name}{proto}", key, "method not found")
                    else:
                        self.reach(t, key, "call")
                elif op in INVOKE_DIRECT or op in INVOKE_SUPER:
                    t = self.cp.resolve(cls, name, proto)
                    if t is None:
                        self.add("class", f"{cls}->{name}{proto}", key, "method not found")
                    else:
                        self.reach(t, key, "call")
                elif op in INVOKE_VIRTUAL:
                    if self.cp.resolve(cls, name, proto) is None and not self._iface_has(cls, name, proto):
                        self.add("class", f"{cls}->{name}{proto}", key, "method not found")
                    self.vcall(cls, name, proto, key)
            elif kind == "new":
                cls = dex.type(val)
                if cls not in self.cp.classes:
                    self.missing(cls, key, "new-instance")
                else:
                    self.instantiate(cls, key)
            elif kind == "cls":
                self.missing(dex.type(val), key, "type reference")
            elif kind == "sf":
                cls, _ = dex.field(val)
                if op >= 0x60:
                    if cls not in self.cp.classes:
                        self.missing(cls, key, "static field")
                    else:
                        self.init_class(cls, key)

    def _iface_has(self, cls, name, proto):
        for s in self.cp.supers(cls):
            k = self.cp.classes.get(s)
            if k is not None and (name, proto) in k.methods:
                return True
        return False

    def run(self):
        for pname, _desc, seeds in PHASES:
            self.cur_phase = pname
            if pname != "register" and not self.dispatch:
                self.dispatch = True
                for recv, calls in list(self.vcalls_by_recv.items()):
                    for name, proto in list(calls):
                        for x in list(self.inst_by_super.get(recv, ())):
                            t = self.cp.resolve(x, name, proto)
                            if t is not None and not t.acc & ACC_ABSTRACT:
                                self.reach(t, self.vcall_site.get((recv, name, proto)),
                                           f"virtual dispatch to {x}")
            for cls in INSTANTIATED.get(pname, ()):
                self.instantiate(cls, None)
            if pname == "register":
                self.dispatch = False
                for cls, lib in self.natives.class_refs.items():
                    if cls in self.cp.classes:
                        self.init_class(cls, None)
                    elif not ("$" in cls and cls.split("$")[0] + ";" in self.cp.classes) and                             cls.startswith(("Landroid/", "Lcom/android/")):
                        self.add("class", cls, None, f"looked up by {lib}")
            for cls, name, proto in seeds:
                c = self.cp.classes.get(cls)
                if c is None:
                    self.missing(cls, None, "phase entry")
                    continue
                for (mn, mp), m in c.methods.items():
                    if mn == name and (proto is None or mp == proto):
                        self.init_class(cls, None)
                        self.reach(m, None, f"{pname} entry")
            self.drain()
        # The looper's work is reached through the phases above.

    def drain(self):
        while self.queue:
            self.scan(self.queue.popleft())

    # ---- findings

    def add(self, kind, subject, at, why):
        k = (kind, subject)
        if k in self.findings:
            return
        self.findings[k] = {
            "kind": kind, "subject": subject, "at": at, "why": why,
            "phase": self.cur_phase, "seq": len(self.findings),
        }

    def check_native(self, m: Method):
        c = self.cp.classes[m.cls]
        nat = {(x.name, x.proto) for x in c.methods.values() if x.acc & ACC_NATIVE}
        if self.natives.registered(c, m, nat):
            return
        self.add("native", m.key, m.key, "no registration in the built libraries")

    def chain(self, key, limit=40):
        out = []
        seen = set()
        while key is not None and key not in seen and len(out) < limit:
            seen.add(key)
            out.append(key)
            p = self.parent.get(key)
            if p is None:
                break
            key = p[0]
        return list(reversed(out))

    def in_clinit(self, key) -> bool:
        return any(k[1] == "<clinit>" for k in self.chain(key)[-6:])


def fmt_m(k) -> str:
    if isinstance(k, tuple):
        cls, name, proto = k
        return f"{java_name(cls)}.{name}{proto}"
    return java_name(k) if k.startswith("L") else k


def java_name(desc: str) -> str:
    if desc.startswith("L") and desc.endswith(";"):
        return desc[1:-1].replace("/", ".")
    return desc


# --------------------------------------------------------------------------
# services


def andruna_services(repo: str) -> set[str]:
    names = {"input", "input_method"}  # andruna_inputd (ADR 0054)
    root = os.path.join(repo, "java", "services", "src")
    for d, _, files in os.walk(root):
        for f in files:
            if f.endswith(".java"):
                with open(os.path.join(d, f), encoding="utf-8") as h:
                    for m in re.finditer(r'static final String NAME = "([^"]+)"', h.read()):
                        names.add(m.group(1))
    return names


def registry_map(cp: ClassPath) -> dict[str, list[str]]:
    """Context service name -> binder service names its fetcher looks up
    (SystemServiceRegistry's static initializer: const-string name, then
    new-instance of the fetcher, then registerService)."""
    out: dict[str, list[str]] = {}
    c = cp.classes.get("Landroid/app/SystemServiceRegistry;")
    if c is None:
        return out
    ci = c.methods.get(("<clinit>", "()V"))
    if ci is None or not ci.code:
        return out
    dex = ci.dex
    pending_name = None
    fetcher = None
    for op, kind, val, reg in dex.code(ci.code):
        if kind == "str":
            pending_name = dex.string(val)
        elif kind == "new":
            fetcher = dex.type(val)
        elif kind == "m":
            _, name, _ = dex.method(val)
            if name == "registerService" and pending_name and fetcher:
                out.setdefault(pending_name, []).extend(fetcher_lookups(cp, fetcher))
                pending_name = None
                fetcher = None
    return out


def fetcher_lookups(cp: ClassPath, fetcher: str) -> list[str]:
    k = cp.classes.get(fetcher)
    if k is None:
        return []
    names = []
    for m in k.methods.values():
        if not m.code:
            continue
        strs = {}
        for op, kind, val, reg in m.dex.code(m.code):
            if kind == "str":
                strs[reg] = m.dex.string(val)
            elif kind == "m":
                cls, name, proto = m.dex.method(val)
                if cls == "Landroid/os/ServiceManager;" and reg and reg[0] in strs:
                    names.append(strs[reg[0]])
    return names


# --------------------------------------------------------------------------
# main


def suggest(f, audit: Audit, registered_libs) -> str:
    kind, subject = f["kind"], f["subject"]
    if kind == "native":
        cls = java_name(subject[0])
        base = cls.split("$")[0].split(".")
        jni = "_".join(base) + ".cpp"
        return (f"register its natives: build `{jni}` (or the JNI file that registers "
                f"`{cls}`) into libandroid_runtime/libhwui, or an honest stub registered "
                f"under ANDRUNA if its library is not built")
    if kind == "class":
        return ("build the class (add its sources or module jar to the framework build) or, "
                "for a module that is not built, an absent.QUERIES answer (ADR 0075)")
    if kind == "not_built":
        return "fix the compile error the repair step worked around (report.json lists it)"
    if kind == "service":
        return "a service in java/services (ADR 0052), or confirm the caller handles null"
    return ""


def main(argv=None) -> int:
    repo = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--art-root", default=os.path.join(repo, "out", "guest", "x64", "art-root"))
    ap.add_argument("--framework-out", default=os.path.join(repo, "out", "framework"),
                    help="the framework build's out directory (jars, report.json)")
    ap.add_argument("--jar", action="append", default=[],
                    help="boot class path jars in order (default: the ART root's, then the framework's)")
    ap.add_argument("--lib-dir", action="append", default=[],
                    help="directories with guest .so files (default: the ART root's lib64 "
                         "and out/guest/x64/hwui/out)")
    ap.add_argument("--report", default=None, help="the framework build's report.json")
    ap.add_argument("--json", help="write all findings as JSON")
    ap.add_argument("--md", help="write the ordered findings as Markdown")
    ap.add_argument("--top", type=int, default=20)
    a = ap.parse_args(argv)

    jars = a.jar
    if not jars:
        fw = os.path.join(a.art_root, "framework")
        for n in ("core-oj", "core-libart", "okhttp", "bouncycastle", "apache-xml",
                  "core-icu4j", "conscrypt"):
            for d in (os.path.join(a.art_root, "javalib"), fw, os.path.join(repo, "out", "s1")):
                p = os.path.join(d, n + ".jar")
                if os.path.exists(p):
                    jars.append(p)
                    break
        d = fw if os.path.exists(os.path.join(fw, "framework.jar")) else a.framework_out
        if os.path.isdir(d):
            fj = sorted(f for f in os.listdir(d)
                        if f.endswith(".jar") and not f.endswith("-classes.jar"))
            fj.sort(key=lambda f: f != "framework.jar")
            jars += [os.path.join(d, f) for f in fj]
    libs = []
    lib_dirs = a.lib_dir or [os.path.join(a.art_root, "lib64"),
                             os.path.join(repo, "out", "guest", "x64", "hwui", "out")]
    for d in lib_dirs:
        for root, _, files in os.walk(d):
            for f in files:
                if f.endswith(".so"):
                    libs.append(os.path.join(root, f))
    report = a.report or os.path.join(a.framework_out, "report.json")

    print(f"jars: {len(jars)}", file=sys.stderr)
    for j in jars:
        print(f"  {j}", file=sys.stderr)
    cp = ClassPath(jars)
    print(f"classes: {len(cp.classes)}", file=sys.stderr)
    nat = Natives(libs)
    print(f"libraries with JNI tables: {len(nat.libs)} of {len(libs)}, "
          f"{len(nat.tables)} tables, {sum(len(t) for _, t in nat.tables)} entries, "
          f"{len(nat.exports)} Java_ exports", file=sys.stderr)

    not_built = load_not_built(report)
    print(f"not_built methods from report.json: {len(not_built)}", file=sys.stderr)

    audit = Audit(cp, nat, not_built)
    audit.run()
    print(f"reached methods: {len(audit.parent)}, instantiated classes: {len(audit.inst)}",
          file=sys.stderr)

    # services
    have = andruna_services(repo)
    reg = registry_map(cp)
    for key, name, how in audit.service_calls:
        prev = audit.cur_phase
        audit.cur_phase = audit.phase.get(key)
        if how == "getSystemService":
            looked = reg.get(name, [])
            for s in looked:
                if s not in have:
                    audit.add("service", s, key, f"getSystemService(\"{name}\") looks up \"{s}\"")
        elif name not in have and not key[0].startswith("Landroid/app/SystemServiceRegistry$"):
            # (a registry fetcher's lookup counts when getSystemService asks
            # for its name, above)
            audit.add("service", name, key, how)
        audit.cur_phase = prev

    phases = [p[0] for p in PHASES]
    fs = list(audit.findings.values())
    for f in fs:
        f["clinit"] = audit.in_clinit(f["at"])
        f["order"] = audit.order.get(f["at"], 10**9)
        f["chain"] = [fmt_m(k) for k in audit.chain(f["at"])]
        f["fix"] = suggest(f, audit, nat.libs)
    kind_rank = {"native": 0, "not_built": 0, "class": 1, "service": 2}
    fs.sort(key=lambda f: (phases.index(f["phase"]) if f["phase"] in phases else 99,
                           not f["clinit"], kind_rank[f["kind"]], f["order"]))
    counts = {}
    for f in fs:
        counts[f["kind"]] = counts.get(f["kind"], 0) + 1
    print("findings: " + ", ".join(f"{k} {v}" for k, v in sorted(counts.items())), file=sys.stderr)

    if a.json:
        with open(a.json, "w", encoding="utf-8") as h:
            json.dump({
                "jars": [os.path.relpath(j, repo) for j in jars],
                "libraries": [os.path.relpath(x, repo) for x in nat.libs],
                "reached_methods": len(audit.parent),
                "findings": [{**f, "subject": fmt_m(f["subject"]), "at": fmt_m(f["at"])}
                             for f in fs],
            }, h, indent=1)
    if a.md:
        with open(a.md, "w", encoding="utf-8") as h:
            h.write(render_md(fs, a.top))
    for i, f in enumerate(fs[: a.top], 1):
        print(f"{i:3}. [{f['phase']}{' clinit' if f['clinit'] else ''}] {f['kind']}: "
              f"{fmt_m(f['subject'])}  ({f['why']})")
    return 0


def load_not_built(path: str) -> set:
    out = set()
    if not os.path.exists(path):
        return out
    with open(path, encoding="utf-8") as h:
        r = json.load(h)
    for e in r.get("not_built", []):
        k = not_built_key(e)
        if k:
            out.add(k)
    return out


def not_built_key(e):
    return None


def render_md(fs, top) -> str:
    """The findings as the generated part of docs/plan/phase2/startup-blockers.md:
    the first `top` in detail, then every native by class and the rest."""
    out = []
    phase_desc = {p[0]: p[1] for p in PHASES}
    cur = None
    for i, f in enumerate(fs[:top], 1):
        if f["phase"] != cur:
            cur = f["phase"]
            out += ["", f"### {cur}: {phase_desc.get(cur, '')}", ""]
        where = " (static initializer)" if f["clinit"] else ""
        out.append(f"{i}. **{f['kind']}** `{fmt_m(f['subject'])}`{where}: {f['why']}.")
        chain = f["chain"]
        if len(chain) > 6:
            chain = chain[:2] + ["..."] + chain[-4:]
        if chain:
            out.append("   Path: " + " > ".join(f"`{c}`" if c != "..." else c for c in chain))
        out.append(f"   Fix: {f['fix']}.")
    by_cls: dict = {}
    for i, f in enumerate(fs, 1):
        if f["kind"] == "native":
            cls = f["subject"][0]
            e = by_cls.setdefault(cls, {"rank": i, "phase": f["phase"], "clinit": False,
                                        "methods": []})
            e["clinit"] |= f["clinit"]
            e["methods"].append(f["subject"][1])
    out += ["", "### Every unregistered native on the path, by class", "",
            "| First rank | Phase | Class | Natives | Methods |", "| ---: | --- | --- | ---: | --- |"]
    for cls, e in sorted(by_cls.items(), key=lambda x: x[1]["rank"]):
        ms = sorted(set(e["methods"]))
        shown = ", ".join(ms[:8]) + (f", ... ({len(ms) - 8} more)" if len(ms) > 8 else "")
        ph = e["phase"] + (", clinit" if e["clinit"] else "")
        out.append(f"| {e['rank']} | {ph} | `{java_name(cls)}` | {len(ms)} | {shown} |")
    for kind, title in (("not_built", "Methods not built on the path"),
                        ("class", "Classes and methods missing on the path"),
                        ("service", "Services looked up that nothing registers")):
        rows = [(i, f) for i, f in enumerate(fs, 1) if f["kind"] == kind]
        if not rows:
            continue
        out += ["", f"### {title}", "", "| Rank | Phase | What | Why |", "| ---: | --- | --- | --- |"]
        for i, f in rows:
            why = f["why"].replace("|", "/")
            out.append(f"| {i} | {f['phase']} | `{fmt_m(f['subject'])}` | {why} |")
    return "\n".join(out) + "\n"


if __name__ == "__main__":
    sys.exit(main())
