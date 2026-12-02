"""Builds the native graphics test APKs from src/ and jni/ (ADR 0121):

  native-graphics-cpu.apk  org.andruna.nativegraphics.cpu: the
                           NativeActivity draws with ANativeWindow_lock in
                           RGB_565
  native-graphics-egl.apk  org.andruna.nativegraphics.egl: the same
                           NativeActivity draws with EGL and GLES 2

Both hold lib/x86_64/libnativegraphics.so (jni/nativegraphics.c): buffers
a quarter of the window (ANativeWindow_setBuffersGeometry), frames from
AChoreographer, and an android.graphics.Bitmap filled through
libjnigraphics. The library is an Android ELF object built with
llvm-mingw's clang against the guest sysroot and linked against the
system's libraries by soname, as tests/native-app/build.py does (whose
helpers this script uses). The APKs are committed so
crates/andruna-sysd/tests/native_graphics.rs needs no SDK; rerun this script
only to change the app.

usage: python tests/native-graphics/build.py
  needs what tests/native-app/build.py needs, with libjnigraphics.so and a
  libandroid.so with AChoreographer in out/ (cargo xtask guest-dev
  framework)
"""

import importlib.util
import shutil
import tempfile
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("native_app_build",
                                               HERE.parent / "native-app" / "build.py")
na = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(na)


def build_native(work):
    aosp = na.aosp_dir()
    sysroot = na.GUEST / "sysroot"
    lib = sysroot / "usr" / "lib"
    rt = next((na.LLVM_MINGW / "lib" / "clang").glob("*/lib/linux/libclang_rt.builtins-x86_64.a"))
    links = work / "links"
    links.mkdir()
    for n in ("liblog.so", "libandroid.so", "libEGL.so", "libGLESv2.so", "libjnigraphics.so"):
        shutil.copy2(na.find_lib(n), links / n)
    out = work / "lib"
    out.mkdir()
    inc = [aosp / "libnativehelper" / "include_jni",
           aosp / "system" / "logging" / "liblog" / "include",
           aosp / "frameworks" / "native" / "include",
           aosp / "frameworks" / "native" / "libs" / "nativewindow" / "include",
           aosp / "frameworks" / "native" / "libs" / "nativedisplay" / "include",
           aosp / "frameworks" / "native" / "libs" / "arect" / "include",
           aosp / "frameworks" / "native" / "opengl" / "include"]
    name = "libnativegraphics.so"
    cmd = [na.LLVM_MINGW / "bin" / "clang.exe", "--target=x86_64-linux-android31",
           "-fuse-ld=lld", "-O2", "-fPIC", "-shared", f"--sysroot={sysroot}", "-nostdlib",
           "-Wall", "-Werror", "-Wl,--build-id=sha1", f"-Wl,-soname,{name}",
           "-Wl,-z,max-page-size=16384"]
    for i in inc:
        cmd += ["-I", i]
    cmd += [lib / "crtbegin_so.o", HERE / "jni" / "nativegraphics.c", f"-L{links}", f"-L{lib}",
            "-landroid", "-ljnigraphics", "-llog", "-lEGL", "-lGLESv2", "-lc", "-ldl", rt,
            lib / "crtend_so.o", "-o", out / name]
    na.run(*cmd)
    return out


def build_apk(tools, android_jar, work, natives, mode):
    tool = lambda name: str(Path(tools) / name)
    package = f"org.andruna.nativegraphics.{mode}"
    w = work / mode
    w.mkdir()
    manifest = w / "AndroidManifest.xml"
    manifest.write_text((HERE / "src" / "AndroidManifest.xml").read_text(encoding="utf-8")
                        .replace("${MODE}", mode), encoding="utf-8")
    linked = w / "linked.apk"
    na.run(tool("aapt2.exe"), "link", "-o", linked, "-I", android_jar, "--manifest", manifest,
           "--rename-manifest-package", package,
           "--min-sdk-version", "26", "--target-sdk-version", "36",
           "--version-code", "1", "--version-name", "1.0")
    with zipfile.ZipFile(linked, "a") as z:
        for f in sorted(natives.iterdir()):
            z.write(f, f"lib/x86_64/{f.name}", compress_type=zipfile.ZIP_DEFLATED)
    aligned = w / "aligned.apk"
    na.run(tool("zipalign.exe"), "-p", "-f", "4", linked, aligned)
    ks = w / "key.p12"
    na.run("keytool", "-genkeypair", "-keystore", ks, "-storetype", "PKCS12",
           "-storepass", "native", "-alias", "native", "-keyalg", "EC",
           "-groupname", "secp256r1", "-dname", "CN=Andruna native graphics test",
           "-validity", "36500")
    out = HERE / f"native-graphics-{mode}.apk"
    na.run(tool("apksigner.bat"), "sign", "--ks", ks, "--ks-pass", "pass:native",
           "--v1-signing-enabled", "false", "--v2-signing-enabled", "true",
           "--v3-signing-enabled", "true", "--v4-signing-enabled", "false",
           "--min-sdk-version", "26", "--out", out, aligned)
    print(f"wrote {out} ({out.stat().st_size} bytes)")


def main():
    tools, android_jar = na.sdk()
    # Inside the checkout's out directory, never outside the repository.
    scratch = na.ROOT / "out" / "native-graphics"
    scratch.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="build-", dir=scratch))
    try:
        natives = build_native(work)
        for mode in ("cpu", "egl"):
            build_apk(tools, android_jar, work, natives, mode)
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
