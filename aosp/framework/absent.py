"""The framework's calls into mainline modules that are not built (ADR 0075).

On Android every mainline module's jar is on the boot class path. The
framework build compiles against some of them only as compile-only API stubs
(sources.toml, `jar = "stub"`) and does not have others at all; at run time
their classes do not exist. Two kinds of call sites would then end the
process for a module the app never asked for:

- **Service registration.** SystemServiceRegistry's static initializer and
  ActivityThread.initializeMainlineModules call each module's initializer
  (`<Module>FrameworkInitializer.registerServiceWrappers()`,
  `.initialize()`, `.set<Name>ServiceManager(..)`). For a module that is not
  built the statement is left out: the module's services are not registered,
  so `getSystemService` answers null for them, which is Android's answer
  for a service the device does not have.
- **Service registrations** (SystemServiceRegistry's `registerService(...)`
  statements, a module initializer's
  `SystemServiceRegistry.register...Service(...)`) whose fetcher uses a
  class that is not built are left out: the service is not registered, as above. Without
  this the repair step turns the whole registry into a "not built"
  exception for one missing manager class.
- **Queries listed in QUERIES**, each with the answer that is true when the
  module is absent (for example: without the SDK sandbox no intent starts a
  sandbox activity).

Each change is recorded (report.json, "absent_modules"). Line numbers are
kept, so stack traces match the sources.

Usage (check): absent.py <java file> <class>...   the classes that are not built
"""

import re
import sys
import os

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from stubgen import tokenize  # noqa: E402

# Methods of a module's initializer class that register its services.
INITIALIZER_CLASS = re.compile(r"\w+Initializer\w*$")
INITIALIZER_METHOD = re.compile(r"^(registerServiceWrappers?|initialize|set\w+)$")

# (class, static method) -> (the value the call has when the module is not
# built, why).
QUERIES = {
    ("android.app.sdksandbox.sandboxactivity.SdkSandboxActivityAuthority",
     "isSdkSandboxActivityIntent"):
        ("false", "the SDK sandbox (AdServices module) is not built: no intent starts a "
                  "sandbox activity"),
    # FileUtils.convertToModernFd, which MediaPlayer.setDataSource(fd) calls
    # for every descriptor (ADR 0114).
    ("android.provider.MediaStore", "getOriginalMediaFormatFileDescriptor"):
        ("null", "the media provider (MediaProvider module) is not built: no descriptor "
                 "has an original-format copy, the descriptor is used as it is"),
}

IMPORT = re.compile(r"^\s*import\s+([\w.]+)\s*;", re.M)
PACKAGE = re.compile(r"^\s*package\s+([\w.]+)\s*;", re.M)


def imports(text):
    """{simple name: qualified name} of the single-type imports, plus the
    file's own package for names it does not import."""
    out = {}
    for m in IMPORT.finditer(text):
        q = m.group(1)
        out[q.rsplit(".", 1)[-1]] = q
    return out


def keep_lines(s):
    """A comment that keeps the line count of `s`."""
    return "\n" * s.count("\n")


# Classes whose `registerService(...)` statements are checked.
REGISTRIES = {"android.app.SystemServiceRegistry"}
REGISTER = re.compile(r"^register\w*Service$")
TYPE_NAME = re.compile(r"[A-Z]\w*[a-z]\w*$")


def transform(text, is_absent, is_built_type=None):
    """(new text or None, [(description, reason)]). `is_absent(qualified
    class name)` says whether a class is not built."""
    imp = imports(text)
    pm = PACKAGE.search(text)
    pkg = pm.group(1) if pm else ""
    toks = tokenize(text)
    edits, done = [], []

    def qualified(simple):
        return imp.get(simple, f"{pkg}.{simple}" if pkg else simple)

    def close_paren(i):
        depth = 0
        for j in range(i, len(toks)):
            v = toks[j][1]
            if v == "(":
                depth += 1
            elif v == ")":
                depth -= 1
                if depth == 0:
                    return j
        return None

    i = 0
    while i + 3 < len(toks):
        kind, v = toks[i][0], toks[i][1]
        if kind != "id" or toks[i + 1][1] != "." or toks[i + 2][0] != "id" or toks[i + 3][1] != "(":
            i += 1
            continue
        if i > 0 and toks[i - 1][1] == ".":
            i += 1
            continue
        cls, method = v, toks[i + 2][1]
        q = qualified(cls)
        end = close_paren(i + 3)
        if end is None:
            break
        query = QUERIES.get((q, method))
        if query and is_absent(q):
            value, why = query
            s, e = toks[i][2], toks[end][3]
            edits.append((s, e, value + keep_lines(text[s:e])))
            done.append((f"{cls}.{method}(..) as {value}", why))
            i = end + 1
            continue
        prev = toks[i - 1][1] if i > 0 else ";"
        if (prev in (";", "{", "}") and end + 1 < len(toks) and toks[end + 1][1] == ";"
                and INITIALIZER_CLASS.match(cls) and INITIALIZER_METHOD.match(method)
                and is_absent(q)):
            s, e = toks[i][2], toks[end + 1][3]
            note = f"/* Andruna: {cls} is not built (ADR 0075) */"
            edits.append((s, e, note + keep_lines(text[s:e])))
            done.append((f"{cls}.{method}(..) left out", f"{q} is not built"))
            i = end + 2
            continue
        i += 1
    this_class = f"{pkg}." + _top_class(text) if pkg else _top_class(text)
    if is_built_type is not None and (this_class in REGISTRIES
                                      or "SystemServiceRegistry.register" in text):
        taken = [(a, b) for a, b, _ in edits]
        # Types declared in this file (nested fetcher classes and the like).
        declared = set(re.findall(r"\b(?:class|interface|enum|record)\s+(\w+)", text))
        # Type parameters of generic methods (<T> void f(...)).
        declared |= set(re.findall(r"<\s*(\w+)\s*(?:extends\s+[\w.<>]+\s*)?>\s+\w", text))
        j = 0
        while j + 1 < len(toks):
            # registerService(..) in the registry, or
            # SystemServiceRegistry.register<Kind>Service(..) in a module's
            # initializer.
            start = j
            if (toks[j][1] == "SystemServiceRegistry" and j + 3 < len(toks)
                    and toks[j + 1][1] == "."):
                j += 2
            if (REGISTER.match(toks[j][1]) and toks[j + 1][1] == "("
                    and start > 0 and toks[start - 1][1] in (";", "{", "}")
                    and (start != j or this_class in REGISTRIES)):
                end = close_paren(j + 1)
                if end is None or end + 1 >= len(toks) or toks[end + 1][1] != ";":
                    j += 1
                    continue
                s0, e0 = toks[start][2], toks[end + 1][3]
                names = {toks[k][1] for k in range(j, end + 1)
                         if toks[k][0] == "id" and TYPE_NAME.match(toks[k][1])
                         and len(toks[k][1]) > 1 and toks[k - 1][1] != "."
                         and toks[k][1] not in declared}
                missing = sorted(q for q in map(qualified, names) if not is_built_type(q))
                overlaps = any(a < e0 and s0 < b for a, b in taken)
                if missing and not overlaps:
                    note = "/* Andruna: service not built (ADR 0075) */"
                    edits.append((s0, e0, note + keep_lines(text[s0:e0])))
                    done.append((f"{toks[j][1]}(..) with {missing[0]} left out",
                                 f"{', '.join(missing)} not built"))
                j = end + 2
                continue
            j = start + 1
        edits.sort()
    if not edits:
        return None, []
    out = []
    last = 0
    for s, e, r in edits:
        out.append(text[last:s])
        out.append(r)
        last = e
    out.append(text[last:])
    return "".join(out), done


def keep_registrations(text, allowed):
    """(new text or None, [(description, reason)]): a module initializer's
    `SystemServiceRegistry.register<Kind>Service(<name>, ..);` statements
    whose service name (the last identifier of the first argument, such as
    CONNECTIVITY_SERVICE) is not in `allowed` are left out. For a module
    compiled into framework.jar whose other services Andruna does not run:
    `getSystemService` answers null for them, as for a service the device
    does not have."""
    toks = tokenize(text)
    edits, done = [], []
    j = 0
    while j + 3 < len(toks):
        if (toks[j][1] == "SystemServiceRegistry" and toks[j + 1][1] == "."
                and REGISTER.match(toks[j + 2][1]) and toks[j + 3][1] == "("
                and j > 0 and toks[j - 1][1] in (";", "{", "}")):
            depth, k, name, end = 0, j + 3, None, None
            while k < len(toks):
                v = toks[k][1]
                if v == "(":
                    depth += 1
                elif v == ")":
                    depth -= 1
                    if depth == 0:
                        end = k
                        break
                elif depth == 1 and v == "," and name is None:
                    name = toks[k - 1][1]
                k += 1
            if end is None or end + 1 >= len(toks) or toks[end + 1][1] != ";":
                break
            if name not in allowed:
                s0, e0 = toks[j][2], toks[end + 1][3]
                note = f"/* Andruna: {name} is not run (ADR 0075) */"
                edits.append((s0, e0, note + keep_lines(text[s0:e0])))
                done.append((f"{toks[j + 2][1]}({name}, ..) left out",
                             f"Andruna does not run {name}"))
            j = end + 2
            continue
        j += 1
    if not edits:
        return None, []
    out, last = [], 0
    for s, e, r in edits:
        out.append(text[last:s])
        out.append(r)
        last = e
    out.append(text[last:])
    return "".join(out), done


def _top_class(text):
    m = re.search(r"\b(?:class|interface|enum)\s+(\w+)", text)
    return m.group(1) if m else ""


def main(argv):
    if len(argv) < 1:
        raise SystemExit(__doc__)
    absent = set(argv[1:])
    with open(argv[0], encoding="utf-8") as f:
        text = f.read()
    new, done = transform(text, lambda q: q in absent)
    for d, why in done:
        print(f"{d}: {why}")
    if new is not None:
        sys.stdout.write(new)


if __name__ == "__main__":
    main(sys.argv[1:])
