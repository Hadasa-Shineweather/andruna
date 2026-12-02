"""The framework's compatibility changes for the system server: every
`static final long` field annotated `@ChangeId` in the framework's and
libcore's classes, with when it is enabled for an app (`@Disabled`,
`@EnabledAfter(targetSdkVersion=N)`: target > N, `@EnabledSince(N)`:
target >= N, otherwise always). Android's build writes the same table as
the compat config XML that PlatformCompat reads; here it becomes the
generated class `org.andruna.server.gen.CompatTable`, from which
ActivityManagerService sends each app its disabled changes in
bindApplication.

The annotations have CLASS retention: they are read from the class files'
RuntimeInvisibleAnnotations, with a small class file reader (no
dependencies).
"""

import struct
import zipfile
from pathlib import Path

CHANGE_ID = "Landroid/compat/annotation/ChangeId;"
DISABLED = "Landroid/compat/annotation/Disabled;"
ENABLED_AFTER = "Landroid/compat/annotation/EnabledAfter;"
ENABLED_SINCE = "Landroid/compat/annotation/EnabledSince;"

# The kinds in CompatTable.
ALWAYS, NEVER, AFTER, SINCE = 0, 1, 2, 3


class _Reader:
    def __init__(self, b):
        self.b = b
        self.i = 0

    def u1(self):
        v = self.b[self.i]
        self.i += 1
        return v

    def u2(self):
        v = struct.unpack_from(">H", self.b, self.i)[0]
        self.i += 2
        return v

    def u4(self):
        v = struct.unpack_from(">I", self.b, self.i)[0]
        self.i += 4
        return v

    def skip(self, n):
        self.i += n


def _constant_pool(r):
    """The pool: index -> (tag, value) for Utf8, Integer and Long."""
    pool = {}
    n = r.u2()
    i = 1
    while i < n:
        tag = r.u1()
        if tag == 1:
            ln = r.u2()
            pool[i] = (1, r.b[r.i:r.i + ln].decode("utf-8", "replace"))
            r.skip(ln)
        elif tag == 3:
            pool[i] = (3, struct.unpack_from(">i", r.b, r.i)[0])
            r.skip(4)
        elif tag == 4:
            r.skip(4)
        elif tag == 5:
            pool[i] = (5, struct.unpack_from(">q", r.b, r.i)[0])
            r.skip(8)
            i += 1
        elif tag == 6:
            r.skip(8)
            i += 1
        elif tag in (7, 8, 16, 19, 20):
            r.skip(2)
        elif tag in (9, 10, 11, 12, 17, 18):
            r.skip(4)
        elif tag == 15:
            r.skip(3)
        else:
            raise ValueError(f"constant pool tag {tag}")
        i += 1
    return pool


def _element_value(r, pool):
    """One element value: an int for constants, else None."""
    tag = chr(r.u1())
    if tag in "BCDFIJSZs":
        idx = r.u2()
        v = pool.get(idx)
        return v[1] if v and v[0] in (3, 5) else None
    if tag == "e":
        r.skip(4)
    elif tag == "c":
        r.skip(2)
    elif tag == "@":
        _annotation(r, pool)
    elif tag == "[":
        for _ in range(r.u2()):
            _element_value(r, pool)
    return None


def _annotation(r, pool):
    """(type descriptor, {element name: int value})."""
    desc = pool[r.u2()][1]
    values = {}
    for _ in range(r.u2()):
        name = pool[r.u2()][1]
        values[name] = _element_value(r, pool)
    return desc, values


def changes_of_class(data):
    """The compat changes a class file declares: [(id, kind, sdk)]."""
    r = _Reader(data)
    if r.u4() != 0xCAFEBABE:
        return []
    r.skip(4)
    pool = _constant_pool(r)
    r.skip(6)
    r.skip(2 * r.u2())
    out = []
    for _ in range(r.u2()):
        r.skip(2)
        r.u2()
        desc = pool[r.u2()][1]
        value = None
        annotations = {}
        for _ in range(r.u2()):
            name = pool[r.u2()][1]
            ln = r.u4()
            end = r.i + ln
            if name == "ConstantValue":
                v = pool.get(r.u2())
                value = v[1] if v and v[0] == 5 else None
            elif name == "RuntimeInvisibleAnnotations":
                for _ in range(r.u2()):
                    d, vals = _annotation(r, pool)
                    annotations[d] = vals
            r.i = end
        if desc != "J" or value is None or CHANGE_ID not in annotations:
            continue
        if DISABLED in annotations:
            out.append((value, NEVER, 0))
        elif ENABLED_AFTER in annotations:
            out.append((value, AFTER, annotations[ENABLED_AFTER].get("targetSdkVersion") or 0))
        elif ENABLED_SINCE in annotations:
            out.append((value, SINCE, annotations[ENABLED_SINCE].get("targetSdkVersion") or 0))
        else:
            out.append((value, ALWAYS, 0))
    # Methods are not read: changes are fields.
    return out


def collect(jars, dirs):
    """The changes of the classes in `jars` and `dirs`, by id."""
    found = {}

    def add(data):
        for cid, kind, sdk in changes_of_class(data):
            found[cid] = (kind, sdk)

    for j in jars:
        with zipfile.ZipFile(j) as z:
            for n in z.namelist():
                if n.endswith(".class"):
                    add(z.read(n))
    for d in dirs:
        for f in Path(d).rglob("*.class"):
            add(f.read_bytes())
    return found


def write_java(found, out_dir):
    """Writes gen/org/andruna/server/gen/CompatTable.java."""
    ids = sorted(found)
    path = Path(out_dir) / "org" / "andruna" / "server" / "gen" / "CompatTable.java"
    path.parent.mkdir(parents=True, exist_ok=True)

    def rows(values, per_line=6):
        lines = []
        for i in range(0, len(values), per_line):
            lines.append("        " + " ".join(f"{v}," for v in values[i:i + per_line]))
        return "\n".join(lines)

    text = f"""// Generated by java/services/tools/gen_compat.py from the framework's classes; do not edit.
package org.andruna.server.gen;

/** The framework's compatibility changes and when each is enabled for an app. */
public final class CompatTable {{
    private CompatTable() {{}}

    public static final int ALWAYS = {ALWAYS};
    public static final int NEVER = {NEVER};
    /** Enabled when the app's target SDK is above {{@link #SDK}}. */
    public static final int AFTER = {AFTER};
    /** Enabled when the app's target SDK is at least {{@link #SDK}}. */
    public static final int SINCE = {SINCE};

    /** The change ids, sorted. */
    public static final long[] IDS = {{
{rows([f"{i}L" for i in ids])}
    }};

    public static final int[] KIND = {{
{rows([str(found[i][0]) for i in ids], 20)}
    }};

    public static final int[] SDK = {{
{rows([str(found[i][1]) for i in ids], 20)}
    }};
}}
"""
    path.write_text(text, encoding="utf-8", newline="\n")
    return len(ids)
