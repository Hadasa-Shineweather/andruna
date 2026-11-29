#!/usr/bin/env python3
"""C++ headers for the enum types of a HIDL types.hal (ADR 0061).

Usage: hidl_types_h.py <out dir> <package@version>=<types.hal>...

Writes <out dir>/<package path>/<version>/types.h for each package, in the
namespace and with the enum declarations hidl-gen gives them:
`enum class <Name> : <underlying type>`, every value of the enums it
extends first (as hidl-gen copies them), then its own, with the constant
expressions evaluated; the bitwise operators hidl-gen generates for enums
(`|`, `&`, `|=`, `&=`, with the underlying type as result) and
`toString`. Only enums are written: structs, unions and typedefs of HIDL
containers (`hidl_array`, `handle`, `vec`) need libhidlbase, which
Andruna does not build. A file with such a declaration lists it in a
comment, so a use of one fails to compile instead of meeting a
different type.

Packages are given in dependency order; a types.hal may extend enums of
the packages before it (`enum X : @1.0::X`).
"""

import re
import sys
from pathlib import Path

INT_TYPES = {
    "int8_t": (8, True), "uint8_t": (8, False), "int16_t": (16, True),
    "uint16_t": (16, False), "int32_t": (32, True), "uint32_t": (32, False),
    "int64_t": (64, True), "uint64_t": (64, False),
}


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", " ", text, flags=re.S)
    return re.sub(r"//[^\n]*", " ", text)


def strip_annotations(text):
    # @export(name="...", value_prefix="...") and similar, possibly spanning lines.
    out, i = [], 0
    while i < len(text):
        m = re.compile(r"@\w+\s*\(").match(text, i) if text[i] == "@" else None
        if m and not re.match(r"@\d", text[i:]):
            depth, j = 1, m.end()
            while depth and j < len(text):
                depth += {"(": 1, ")": -1}.get(text[j], 0)
                j += 1
            i = j
            continue
        out.append(text[i])
        i += 1
    return "".join(out)


class Package:
    def __init__(self, fqname):
        name, ver = fqname.split("@")
        self.name = name
        self.major, self.minor = (int(x) for x in ver.split("."))
        self.ns = name.split(".") + [f"V{self.major}_{self.minor}"]
        self.enums = {}       # name -> (underlying, [(member, value)])
        self.omitted = []

    @property
    def version(self):
        return f"{self.major}.{self.minor}"


def evaluate(expr, scope, bits, signed):
    e = re.sub(r"(@\d+\.\d+::)?\w+:(?=\w)", "", expr)   # Type:MEMBER -> MEMBER
    e = re.sub(r"(0[xX][0-9a-fA-F]+|\d+)(?:[uU]?[lL]{0,2}|[lL]{1,2}[uU]?)\b", r"\1", e)
    e = re.sub(r"\btrue\b", "1", re.sub(r"\bfalse\b", "0", e))

    def name(m):
        if m.group(0) not in scope:
            raise ValueError(f"unknown name {m.group(0)} in '{expr}'")
        return f"({scope[m.group(0)]})"
    e = re.sub(r"\b[A-Za-z_]\w*\b", name, e)
    if not re.fullmatch(r"[\s0-9xXa-fA-F()|&^~<>+\-*/%]*", e):
        raise ValueError(f"cannot evaluate '{expr}'")
    v = eval(e.replace("/", "//"), {"__builtins__": {}})   # noqa: S307 (checked above)
    v &= (1 << bits) - 1
    if signed and v >= 1 << (bits - 1):
        v -= 1 << bits
    return v


def parse(pkg, text, packages):
    text = strip_annotations(strip_comments(text))
    pos = 0
    decl = re.compile(r"\b(enum|struct|union|typedef)\b")
    while True:
        m = decl.search(text, pos)
        if not m:
            break
        kind = m.group(1)
        if kind == "typedef":
            end = text.index(";", m.end())
            pkg.omitted.append("typedef " + " ".join(text[m.end():end].split()))
            pos = end + 1
            continue
        brace = text.index("{", m.end())
        head = text[m.end():brace].strip()
        depth, j = 1, brace + 1
        while depth:
            depth += {"{": 1, "}": -1}.get(text[j], 0)
            j += 1
        body = text[brace + 1:j - 1]
        pos = j
        if kind != "enum":
            pkg.omitted.append(f"{kind} {head.split()[0]}")
            continue
        name, _, base = (s.strip() for s in head.partition(":"))
        members, scope = [], {}
        bm = re.fullmatch(r"@(\d+)\.(\d+)::(\w+)", base)
        if bm:
            parent = next(p for p in packages
                          if (p.major, p.minor) == (int(bm.group(1)), int(bm.group(2))))
            underlying, inherited = parent.enums[bm.group(3)]
            members += inherited
            scope.update(dict(inherited))
        else:
            underlying = base
        bits, signed = INT_TYPES[underlying]
        nxt = 0
        for item in (s.strip() for s in body.split(",")):
            if not item:
                continue
            mname, eq, expr = (s.strip() for s in item.partition("="))
            value = evaluate(expr, scope, bits, signed) if eq else nxt
            members.append((mname, value))
            scope[mname] = value
            nxt = value + 1
        pkg.enums[name] = (underlying, members)


def literal(v, underlying):
    bits, signed = INT_TYPES[underlying]
    if bits == 64:
        return f"{v}ll" if signed else f"{v}ull"
    if not signed:
        return f"{v}u"
    if v == -(1 << 31):
        return "(-2147483647 - 1)"
    return str(v)


def header(pkg, deps):
    q = "::" + "::".join(pkg.ns)
    guard = "HIDL_GENERATED_" + "_".join(s.upper() for s in pkg.ns) + "_TYPES_H"
    out = [
        f"// Generated by aosp/tools/hidl_types_h.py from {pkg.name}@{pkg.version} types.hal.",
        "// The enum types of the package as hidl-gen declares them (ADR 0061).",
    ]
    if pkg.omitted:
        out.append("// Not generated (they need libhidlbase): " + "; ".join(pkg.omitted) + ".")
    out += [f"#ifndef {guard}", f"#define {guard}", "",
            "#include <stdint.h>", "#include <string>", "#include <type_traits>"]
    # As hidl-gen, the types of the packages this one imports come first.
    out += [f"#include <{'/'.join(d.name.split('.'))}/{d.version}/types.h>" for d in deps]
    out.append("")
    out += [f"namespace {n} {{" for n in pkg.ns] + [""]
    for name, (u, members) in pkg.enums.items():
        out.append(f"enum class {name} : {u} {{")
        for mname, v in members:
            out.append(f"    {mname} = {literal(v, u)},")
        out += ["};", ""]
    for name, (u, members) in pkg.enums.items():
        e = f"{q}::{name}"
        out += [
            f"constexpr {u} operator|(const {e} lhs, const {e} rhs) {{",
            f"    return static_cast<{u}>(static_cast<{u}>(lhs) | static_cast<{u}>(rhs));", "}",
            f"constexpr {u} operator|(const {u} lhs, const {e} rhs) {{",
            f"    return static_cast<{u}>(lhs | static_cast<{u}>(rhs));", "}",
            f"constexpr {u} operator|(const {e} lhs, const {u} rhs) {{",
            f"    return static_cast<{u}>(static_cast<{u}>(lhs) | rhs);", "}",
            f"constexpr {u} operator&(const {e} lhs, const {e} rhs) {{",
            f"    return static_cast<{u}>(static_cast<{u}>(lhs) & static_cast<{u}>(rhs));", "}",
            f"constexpr {u} operator&(const {u} lhs, const {e} rhs) {{",
            f"    return static_cast<{u}>(lhs & static_cast<{u}>(rhs));", "}",
            f"constexpr {u} operator&(const {e} lhs, const {u} rhs) {{",
            f"    return static_cast<{u}>(static_cast<{u}>(lhs) & rhs);", "}",
            f"constexpr {u} &operator|=({u}& v, const {e} e) {{",
            f"    v |= static_cast<{u}>(e);", "    return v;", "}",
            f"constexpr {u} &operator&=({u}& v, const {e} e) {{",
            f"    v &= static_cast<{u}>(e);", "    return v;", "}",
            f"static inline std::string toString(const {e} o) {{",
            f"    switch (o) {{",
        ]
        seen = set()
        for mname, v in members:
            if v in seen:
                continue
            seen.add(v)
            out.append(f"        case {e}::{mname}: return \"{mname}\";")
        out += [
            "        default: break;", "    }",
            f"    return std::to_string(static_cast<std::make_signed_t<{u}>>(o));", "}", "",
        ]
    out += [f"}}  // namespace {n}" for n in reversed(pkg.ns)] + ["", f"#endif  // {guard}", ""]
    return "\n".join(out)


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    out = Path(sys.argv[1])
    packages = []
    for arg in sys.argv[2:]:
        fq, _, hal = arg.partition("=")
        pkg = Package(fq)
        parse(pkg, Path(hal).read_text(encoding="utf-8"), packages)
        packages.append(pkg)
        dst = out.joinpath(*pkg.name.split("."), pkg.version, "types.h")
        dst.parent.mkdir(parents=True, exist_ok=True)
        text = header(pkg, [p for p in packages[:-1] if p.name == pkg.name])
        if not dst.exists() or dst.read_text(encoding="utf-8") != text:
            dst.write_text(text, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
