#!/usr/bin/env python3
"""Runs the HWUI tests (tests/hwui) and compares the scene with the reference.

  python tests/hwui/run.py [--arch x64|arm64] [--frames N] [--update] [--window]

  hwui_load    dlopen of libhwui.so with every library it needs
  hwui_scene   a RenderNode display list drawn by HWUI's render thread with
               SkiaOpenGLPipeline on ANGLE into a libgui buffer queue, read
               back by a CPU consumer; its PNG is compared with
               tests/hwui/reference/scene_gl.png (a pixel is different when
               a channel differs by more than 8; at most 0.5% may differ)
  --window     hwui_scene into a window instead (andruna_window_create; a
               harness window here); not compared, for screenshots

Inputs:
  out/guest/<arch>/hwui/out                 aosp/tools/build_guest.py hwui
  out/guest/<arch>/sysroot, libcxx-install  the guest bionic and libc++
  out/gles/<arch>/guest                     andruna-gles' guest libraries
  out/angle/<arch>/bin                      ANGLE (or ANDRUNA_ANGLE_DIR)
  out/fonts/test                            tests/skia/fonts.py
  target/<triple>/release/andruna-gles-run.exe   (or ANDRUNA_RUNNER)

The guest root is out/hwui-test/<arch>/root with the fonts in /system/fonts
and ICU's data where Android's i18n module has it. HWUI renders with
debug.hwui.renderer=skiagl; set ANDRUNA_GLES_DEVICE=warp for the software
rasterizer (CI, and the reference).
"""

import argparse
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "tests" / "skia"))
import pngdiff  # noqa: E402

TOLERANCE = 8
MAX_BAD = 0.005


def runner():
    if os.environ.get("ANDRUNA_RUNNER"):
        return Path(os.environ["ANDRUNA_RUNNER"])
    for profile in ("release", "debug"):
        for triple in ("", "x86_64-pc-windows-gnullvm", "aarch64-pc-windows-gnullvm"):
            p = ROOT / "target" / triple / profile / "andruna-gles-run.exe"
            if p.exists():
                return p
    sys.exit("no runner: cargo build -p andruna-gles --release, or set ANDRUNA_RUNNER")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--arch", default="x64", choices=("x64", "arm64"))
    ap.add_argument("--frames", type=int, default=10)
    ap.add_argument("--update", action="store_true")
    ap.add_argument("--window", action="store_true")
    a = ap.parse_args()

    guest = ROOT / "out" / "guest" / a.arch
    hwui = guest / "hwui" / "out"
    for exe in ("hwui_scene", "hwui_load", "libhwui.so"):
        if not (hwui / exe).exists():
            sys.exit(f"{hwui / exe} is missing; run python aosp/tools/build_guest.py --arch {a.arch} hwui")
    fonts = Path(os.environ.get("ANDRUNA_TEST_FONTS", ROOT / "out" / "fonts" / "test"))
    if not (fonts / "Roboto-Regular.ttf").exists():
        sys.exit(f"fonts missing in {fonts}; run python tests/skia/fonts.py")

    work = ROOT / "out" / "hwui-test" / a.arch
    root = work / "root"
    for d in ("system/fonts", "data/local/tmp"):
        (root / d).mkdir(parents=True, exist_ok=True)
    for f in fonts.glob("*.ttf"):
        shutil.copy2(f, root / "system" / "fonts" / f.name)
    icu = root / "apex" / "com.android.i18n" / "etc" / "icu"
    icu.mkdir(parents=True, exist_ok=True)
    aosp = Path(os.environ.get("ANDRUNA_AOSP_DIR", ROOT / "third_party" / "aosp"))
    dat = next((aosp / "external" / "icu" / "icu4c" / "source" / "stubdata").glob("icudt*l.dat"), None)
    if dat is None:
        sys.exit("ICU data file missing (third_party/aosp/external/icu)")
    if not (icu / dat.name).exists() or (icu / dat.name).stat().st_size != dat.stat().st_size:
        shutil.copy2(dat, icu / dat.name)

    env = dict(os.environ)
    env["ANDRUNA_GUEST_ENV"] = ";".join(filter(None, [
        "ANDROID_I18N_ROOT=/apex/com.android.i18n", "ANDROID_TZDATA_ROOT=/apex/com.android.tzdata",
        env.get("ANDRUNA_GUEST_ENV", "")]))
    angle = ROOT / "out" / "angle" / a.arch / "bin"
    if "ANDRUNA_ANGLE_DIR" not in env and angle.is_dir():
        env["ANDRUNA_ANGLE_DIR"] = str(angle)
    elif "ANDRUNA_ANGLE_DIR" in env:
        env["ANDRUNA_ANGLE_DIR"] = str(Path(env["ANDRUNA_ANGLE_DIR"]).resolve())

    libs = [hwui, guest / "sysroot" / "usr" / "lib", guest / "libcxx-install" / "lib",
            ROOT / "out" / "gles" / a.arch / "guest"]
    base = [str(runner())]
    for d in libs:
        base += ["-L", str(d)]
    base += ["--prop", "debug.hwui.renderer=skiagl", "--root", str(root)]

    print("+ hwui_load", flush=True)
    r = subprocess.run(base + [str(hwui / "hwui_load")], env=env)
    if r.returncode != 0:
        print(f"hwui_load failed with exit code {r.returncode}")
        return 1

    if a.window:
        cmd = base + [str(hwui / "hwui_scene"), "--window", str(a.frames)]
        print("+", " ".join(cmd), flush=True)
        return subprocess.run(cmd, env=env).returncode

    cmd = base + [str(hwui / "hwui_scene"), "/data/local/tmp/hwui.png", str(a.frames)]
    print("+", " ".join(cmd), flush=True)
    r = subprocess.run(cmd, env=env, capture_output=True, text=True, errors="replace")
    sys.stdout.write(r.stdout)
    sys.stderr.write(r.stderr)
    (work / "hwui_scene.log").write_text(r.stdout + r.stderr, encoding="utf-8")
    produced = root / "data" / "local" / "tmp" / "hwui.png"
    out = work / "scene_gl.png"
    if produced.exists():
        shutil.copy2(produced, out)
        produced.unlink()
    if r.returncode != 0 or "hwui_scene: ok" not in r.stdout:
        print(f"hwui_scene failed with exit code {r.returncode}")
        return 1
    m = re.search(r"frames: first ([\d.]+) ms, then median ([\d.]+) ms", r.stdout)
    if m:
        print(f"frame times: first {m.group(1)} ms, median after it {m.group(2)} ms")
    reference = HERE / "reference" / "scene_gl.png"
    if a.update:
        reference.parent.mkdir(exist_ok=True)
        shutil.copy2(out, reference)
        print(f"reference updated: {reference}")
        return 0
    if not reference.exists():
        print(f"no reference {reference}; run with --update after checking {out}")
        return 1
    diff = work / "scene_gl_diff.png"
    ok, msg = pngdiff.compare(out, reference, TOLERANCE, MAX_BAD, diff)
    print(("match: " if ok else "MISMATCH: ") + msg)
    if ok and diff.exists():
        diff.unlink()
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
