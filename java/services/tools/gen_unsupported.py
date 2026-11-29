#!/usr/bin/env python3
"""Generates the unsupported base of each framework AIDL interface a system
server service implements (ADR 0052).

For an interface `p.IFoo`, the base is `org.andruna.server.gen.UnsupportedIFoo`,
an abstract-free subclass of `p.IFoo.Stub` whose every method throws
`UnsupportedOperationException`. A service extends it and overrides the
methods it implements; `org.andruna.server.Coverage` routes every other
transaction to Android's unsupported path before the base's method could
run, so the generated bodies are reached only by local (same-process)
calls.

The method list comes from the `Default` class the AIDL compiler writes
into each generated interface, so the base always matches the framework it
is built against: from the compiled classes (`framework-classes.jar`,
read with javap; what framework.jar holds, the framework build's repairs
included), or from the generated sources (`out/framework/gen/aidl`, made by
aosp/framework/build.py).

Usage: gen_unsupported.py <aidl gen dir> <out dir> <interface>...
       gen_unsupported.py <aidl gen dir> --show <interface> <method>...
       gen_unsupported.py --classes <class path> <out dir> <interface>...
"""

import os
import re
import subprocess
import sys
from pathlib import Path

PACKAGE = "org.andruna.server.gen"


def find_class_body(text, start_re):
    m = re.search(start_re, text)
    if not m:
        return None
    i = text.index("{", m.end() - 1)
    depth = 0
    for j in range(i, len(text)):
        c = text[j]
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return text[i + 1 : j]
    raise ValueError("unbalanced braces")


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def methods(gen_dir, iface):
    """(signature, name) of each method of the Default class of `iface`."""
    path = Path(gen_dir) / (iface.replace(".", "/") + ".java")
    text = strip_comments(path.read_text(encoding="utf-8"))
    simple = iface.rsplit(".", 1)[1]
    body = find_class_body(text, r"public\s+static\s+class\s+Default\s+implements\s+[\w.]*" + simple + r"\s*\{")
    if body is None:
        raise SystemExit(f"{path}: no Default class")
    out = []
    i = 0
    while i < len(body):
        brace = body.find("{", i)
        semi = body.find(";", i)
        if brace < 0:
            break
        if 0 <= semi < brace:
            i = semi + 1
            continue
        sig = body[i:brace].strip()
        # Skip the body.
        depth, j = 0, brace
        while True:
            if body[j] == "{":
                depth += 1
            elif body[j] == "}":
                depth -= 1
                if depth == 0:
                    break
            j += 1
        i = j + 1
        sig = re.sub(r"@Override\s*", "", sig)
        sig = re.sub(r"\s+", " ", sig).strip()
        m = re.search(r"(\w+)\s*\(", sig)
        if not m or m.group(1) == "asBinder":
            continue
        out.append((sig, m.group(1)))
    return out


def has_enforcer(gen_dir, iface):
    """Whether the Stub takes a PermissionEnforcer (interfaces with
    @EnforcePermission methods); its no-argument constructor then needs the
    process's system context, which the system server does not have."""
    path = Path(gen_dir) / (iface.replace(".", "/") + ".java")
    return "public Stub(android.os.PermissionEnforcer enforcer)" in path.read_text(encoding="utf-8")


class Classes:
    """The compiled framework classes: an interface's methods and Stub
    constructors as javap prints them."""

    def __init__(self, classpath):
        self.classpath = os.pathsep.join(str(c) for c in classpath)

    def _javap(self, cls):
        r = subprocess.run(["javap", "-p", "-cp", self.classpath, cls],
                           capture_output=True, text=True, encoding="utf-8")
        if r.returncode != 0:
            raise SystemExit(f"javap {cls}: {r.stderr.strip() or r.stdout.strip()}")
        return r.stdout

    def methods(self, iface):
        out = []
        for line in self._javap(iface + "$Default").splitlines():
            line = line.strip()
            m = re.match(r"public (.+?) (\w+)\((.*)\)( throws [\w.$, ]+)?;$", line)
            if not m or m.group(2) == "asBinder":
                continue
            ret, name, params, throws = m.groups()
            names = [f"a{i}" for i, _ in enumerate(split_params(params))]
            args = ", ".join(f"{source_type(t)} {n}"
                             for t, n in zip(split_params(params), names))
            sig = f"public {source_type(ret)} {name}({args})"
            if throws:
                sig += " throws " + ", ".join(source_type(t.strip())
                                              for t in throws[len(" throws "):].split(","))
            out.append((sig, name))
        return out

    def has_enforcer(self, iface):
        return f"{iface}$Stub(android.os.PermissionEnforcer);" in self._javap(iface + "$Stub")


def split_params(params):
    """The parameter types of a javap parameter list (commas inside type
    arguments do not split)."""
    out, depth, cur = [], 0, ""
    for c in params:
        if c == "<":
            depth += 1
        elif c == ">":
            depth -= 1
        if c == "," and depth == 0:
            out.append(cur.strip())
            cur = ""
        else:
            cur += c
    if cur.strip():
        out.append(cur.strip())
    return out


def source_type(t):
    """A javap type name as Java source writes it (nested classes with a
    dot)."""
    return t.replace("$", ".")


def generate(gen_dir, out_dir, iface):
    simple = iface.rsplit(".", 1)[1]
    name = "Unsupported" + simple
    lines = [
        "// Generated by java/services/tools/gen_unsupported.py; do not edit.",
        f"package {PACKAGE};",
        "",
        f"/** Every method of {iface} as unsupported (ADR 0052). */",
        f"public class {name} extends {iface}.Stub {{",
    ]
    classes = gen_dir if isinstance(gen_dir, Classes) else None
    if (classes.has_enforcer(iface) if classes else has_enforcer(gen_dir, iface)):
        lines += [
            f"    public {name}(android.os.PermissionEnforcer enforcer) {{",
            "        super(enforcer);",
            "    }",
        ]
    for sig, m in (classes.methods(iface) if classes else methods(gen_dir, iface)):
        lines.append(f"    @Override {sig} {{")
        lines.append(f'        throw new UnsupportedOperationException("{simple}.{m}");')
        lines.append("    }")
    lines.append("}")
    path = Path(out_dir) / PACKAGE.replace(".", "/") / f"{name}.java"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return path


def main(argv):
    if len(argv) >= 3 and argv[0] == "--classes":
        classes = Classes(argv[1].split(os.pathsep))
        for iface in argv[3:]:
            print(generate(classes, argv[2], iface))
        return
    if len(argv) >= 3 and argv[1] == "--show":
        want = set(argv[3:])
        for sig, m in methods(argv[0], argv[2]):
            if not want or m in want:
                print(sig)
        return
    if len(argv) < 3:
        raise SystemExit(__doc__)
    for iface in argv[2:]:
        print(generate(argv[0], argv[1], iface))


if __name__ == "__main__":
    main(sys.argv[1:])
