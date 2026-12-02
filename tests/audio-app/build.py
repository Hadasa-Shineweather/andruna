"""Builds audio.apk from src/ with tests/headless-activity/build.py's steps
(aapt2, javac, d8, zipalign, apksigner with a key made for the run), plus
lib/x86_64/libaudiotest.so: src/jni/audio_test.c compiled with
llvm-mingw's clang against the guest sysroot and the framework stage's
libaaudio.so and libOpenSLES.so (cargo xtask stage-dev or guest-dev
framework). The APK is
committed so crates/andruna-sysd/tests/audio_app.rs needs no SDK; the
files of src/assets (an MP3 and an Ogg Vorbis tone, made with FFmpeg) go
in uncompressed. Rerun
this script only to change the app.

usage: python tests/audio-app/build.py
"""

import glob
import importlib.util
import os
import subprocess
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
LLVM_MINGW = os.environ.get("ANDRUNA_LLVM_MINGW", "C:/tools/llvm-mingw")


def native_lib(work):
    guest = os.path.join(ROOT, "out", "guest", "x64")
    sysroot = os.path.join(guest, "sysroot")
    lib = os.path.join(sysroot, "usr", "lib")
    builtins = glob.glob(os.path.join(LLVM_MINGW, "lib", "clang", "*", "lib", "linux",
                                      "libclang_rt.builtins-x86_64.a"))[0]
    # jni.h of the shared AOSP checkout (cargo xtask guest-dev).
    jni = os.path.join(ROOT, "..", "..", "..", "out", "guest-dev", "aosp", "libnativehelper",
                       "include_jni")
    if not os.path.isdir(jni):
        jni = os.path.join(ROOT, "out", "guest-dev", "aosp", "libnativehelper", "include_jni")
    out = os.path.join(work, "libaudiotest.so")
    cmd = [os.path.join(LLVM_MINGW, "bin", "clang.exe"), "--target=x86_64-linux-android26",
           f"--sysroot={sysroot}", "-shared", "-fPIC", "-O2", "-I", jni,
           os.path.join(HERE, "src", "jni", "audio_test.c"),
           "-L" + os.path.join(guest, "art-root", "lib64"), "-laaudio", "-lOpenSLES", "-lm",
           "-Wl,-soname,libaudiotest.so", "-Wl,--no-undefined", "-nostdlib",
           os.path.join(lib, "crtbegin_so.o"), "-lc", "-ldl", builtins,
           os.path.join(lib, "crtend_so.o"), "-fuse-ld=lld", "-s", "-o", out]
    print(" ".join(cmd))
    subprocess.run(cmd, check=True)
    return out


def main():
    spec = importlib.util.spec_from_file_location(
        "headless_build", os.path.join(HERE, "..", "headless-activity", "build.py"))
    b = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(b)
    scratch = os.path.join(ROOT, "out", "audio-app")
    os.makedirs(scratch, exist_ok=True)
    work = tempfile.mkdtemp(prefix="jni-", dir=scratch)
    lib = native_lib(work)
    assets = [(f"assets/{n}", os.path.join(HERE, "src", "assets", n))
              for n in sorted(os.listdir(os.path.join(HERE, "src", "assets")))]
    b.build(os.path.join(HERE, "src"), os.path.join(HERE, "audio.apk"), "audio-app",
            extra=[("lib/x86_64/libaudiotest.so", lib)] + assets)


if __name__ == "__main__":
    main()
