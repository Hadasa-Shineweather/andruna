#!/usr/bin/env python3
"""Builds Andruna's WebView provider, andruna-webkit.jar (ADR 0116).

javac of src/ against the boot class path and the framework's classes
(as java/services/build.py does), then d8 into a dex jar for
/system/framework/andruna-webkit.jar, which WebViewFactory loads in app
processes (patches/frameworks/base/0008).

Usage:
  python java/webkit/build.py [--framework-out DIR] [--out DIR] [--stage ART_ROOT]

Inputs (defaults): out/framework/framework-classes.jar and boot-module,
the boot jars and d8 of spikes/s1/java/build_boot.py (out/s1).
Output: out/webkit/andruna-webkit.jar (and -classes.jar); with --stage,
also <ART root>/framework/andruna-webkit.jar.
"""

import argparse
import shutil
import sys
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "java" / "services"))
sys.dont_write_bytecode = True
import build as services  # noqa: E402

JAR = "andruna-webkit.jar"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--framework-out", type=Path, default=ROOT / "out" / "framework")
    ap.add_argument("--out", type=Path, default=ROOT / "out" / "webkit")
    ap.add_argument("--stage", type=Path, metavar="ART_ROOT",
                    help="also copy the jar to ART_ROOT/framework (out/guest/<arch>/art-root)")
    a = ap.parse_args()
    fw, out = a.framework_out, a.out
    classes_jar = fw / "framework-classes.jar"
    if not classes_jar.is_file():
        sys.exit(f"missing {classes_jar}; cargo xtask fetch-guest --stage framework-java")
    classes = out / "classes"
    if classes.is_dir():
        shutil.rmtree(classes)
    classes.mkdir(parents=True)
    sources = sorted((HERE / "src").rglob("*.java"))
    cp = [classes_jar] + sorted(fw.glob("framework-*-classes.jar"))
    listing = out / "sources.args"
    listing.write_text("\n".join(f'"{s.as_posix()}"' for s in sources), encoding="utf-8")
    services.run(["javac", *services.javac_options(fw), "-proc:none", "-Xlint:-options",
                  "-XDstringConcat=inline", "-classpath",
                  services.os.pathsep.join(str(c) for c in cp), "-d", classes, f"@{listing}"])
    cj = out / "andruna-webkit-classes.jar"
    with zipfile.ZipFile(cj, "w") as z:
        for f in sorted(classes.rglob("*.class")):
            z.write(f, f.relative_to(classes).as_posix())
    tmp = out / "d8"
    if tmp.is_dir():
        shutil.rmtree(tmp)
    tmp.mkdir()
    if not services.D8_JAR.is_file():
        sys.path.insert(0, str(ROOT / "spikes" / "s1" / "java"))
        import build_boot  # noqa: E402
        build_boot.ensure_build_tools()
    cmd = ["java", "-cp", services.D8_JAR, "com.android.tools.r8.D8", "--release",
           "--min-api", "36", "--output", tmp]
    for j in services.BOOT_JARS:
        cmd += ["--lib", j]
    for c in cp:
        cmd += ["--lib", c]
    services.run(cmd + [cj])
    jar = out / JAR
    with zipfile.ZipFile(jar, "w", zipfile.ZIP_STORED) as z:
        for d in sorted(tmp.glob("classes*.dex")):
            # Stored and 4-byte aligned, so ART maps the dex in place.
            info = zipfile.ZipInfo(d.name, date_time=(1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_STORED
            start = z.fp.tell() + 30 + len(info.filename.encode("utf-8"))
            info.extra = bytes(1) * ((4 - start % 4) % 4)
            z.writestr(info, d.read_bytes())
    print(f"wrote {jar}")
    if a.stage:
        dest = a.stage / "framework" / JAR
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(jar, dest)
        print(f"staged {dest}")


if __name__ == "__main__":
    main()
