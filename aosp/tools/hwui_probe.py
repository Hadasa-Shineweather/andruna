#!/usr/bin/env python3
"""Compiles the probe targets of the hwui stage and reports what compiles.

Usage: python aosp/tools/hwui_probe.py [--arch x64|arm64] [--report FILE] [target...]

The targets default to libhwui_objects, libui_objects, libgui_objects,
libnativewindow_objects and libnativedisplay_objects (the OBJECT libraries
the stage links into libhwui.so, libui.so, libgui.so, libnativewindow.so
and libnativedisplay.so; aosp/modules/hwui.cmake and libgui.cmake), for
finding every source that fails at once after a tag update. The stage is
configured
as build_guest.py's hwui step does, the targets are built with
`ninja -k 0`, and for each target the report lists how many sources
compiled and, for each that did not, its first error. The exit code is 0
whatever compiled: the report is the result.
"""

import argparse
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_guest as bg  # noqa: E402

TARGETS = ("libhwui_objects", "libui_objects", "libgui_objects", "libnativewindow_objects",
           "libnativedisplay_objects")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--arch", default="x64", choices=bg.ARCH)
    ap.add_argument("--report", type=Path)
    ap.add_argument("targets", nargs="*", default=list(TARGETS))
    args = ap.parse_args()
    out = bg.ROOT / "out" / "guest" / args.arch
    b = out / "hwui"
    # Configure only (the default target builds Skia): `cmake -S -B`.
    bg.run(["cmake", "-S", bg.GUEST, "-B", b] + bg.cmake_common(args.arch, out) + [
        "-DANDRUNA_GUEST_STAGE=hwui",
        f"-DANDRUNA_AOSP_DIR={bg.AOSP}",
        f"-DANDRUNA_LLVM_PROJECT={bg.LLVM_PROJECT}",
        f"-DANDRUNA_LIBCXX_DIR={out / 'libcxx-install'}",
        f"-DCMAKE_INSTALL_PREFIX={out / 'sysroot' / 'usr'}",
    ] + bg.hwui_args(args.arch))
    jobs = ["-j", bg.os.environ["ANDRUNA_JOBS"]] if bg.os.environ.get("ANDRUNA_JOBS") else []
    log = subprocess.run(["cmake", "--build", b, "--target", *args.targets, "--", "-k", "0", *jobs],
                         capture_output=True, text=True, errors="replace").stdout

    # FAILED: <object> then the compiler's output up to the next ninja line.
    first_error = {}
    current = None
    for line in log.splitlines():
        m = re.match(r"FAILED: (?:\[code=\d+\] )?(\S+)", line)
        if m:
            current = m.group(1)
            continue
        if line.startswith("["):
            current = None
            continue
        if current and current not in first_error and " error: " in line:
            first_error[current] = line.strip()

    lines = []
    for t in args.targets:
        objdir = b / "aosp" / "modules" / "CMakeFiles" / f"{t}.dir"
        if not objdir.is_dir():
            objdir = next(b.rglob(f"CMakeFiles/{t}.dir"), objdir)
        built = sorted(p for p in objdir.rglob("*.o")) if objdir.is_dir() else []
        failed = {k: v for k, v in first_error.items() if f"/{t}.dir/" in k.replace("\\", "/")}
        lines.append(f"{t}: {len(built)} compiled, {len(failed)} failed")
        for obj, err in sorted(failed.items()):
            src = re.sub(r"^.*?/third_party/aosp/", "", obj.replace("\\", "/"))
            src = re.sub(r"\.o$", "", src)
            err = re.sub(r"^.*?/third_party/aosp/", "", err.replace("\\", "/"))
            lines.append(f"  {src}: {err}")
    text = "\n".join(lines) + "\n"
    print(text)
    if args.report:
        args.report.parent.mkdir(parents=True, exist_ok=True)
        args.report.write_text(text + "\n--- build log ---\n" + log, encoding="utf-8")


if __name__ == "__main__":
    main()
