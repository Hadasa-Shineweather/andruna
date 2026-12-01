"""Builds clipfiles.apk from src/ with the Android SDK's own tools: aapt2
links the manifest, javac and d8 build classes.dex, zipalign aligns, and
apksigner signs (schemes v2 and v3, signed as for API 24) with a key
generated for this run (the key is not kept). The manifest targets API 22,
so the activity may stay without a window while it waits for the picker.
The APK is committed so the clipboard and files test
(crates/andruna-sysd/tests/clipboard_files.rs) needs no SDK; rerun this script
only to change the app.

usage: python tests/clipboard-files/build.py
       (needs ANDROID_HOME or %LOCALAPPDATA%\\Android\\Sdk with build-tools
       34+ and platforms/android-34+, and a JDK)
"""

import glob
import os
import shutil
import subprocess
import sys
import tempfile
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.join(HERE, "src")


def sdk():
    root = os.environ.get("ANDROID_HOME") or os.path.join(
        os.environ.get("LOCALAPPDATA", ""), "Android", "Sdk")
    tools = sorted(glob.glob(os.path.join(root, "build-tools", "*")))
    platforms = sorted(glob.glob(os.path.join(root, "platforms", "android-3[4-6]", "android.jar")))
    if not tools or not platforms:
        sys.exit("Android SDK build-tools or platforms not found")
    return tools[-1], platforms[-1]


def run(*args):
    print(" ".join(str(a) for a in args))
    subprocess.run([str(a) for a in args], check=True, shell=str(args[0]).endswith(".bat"))


def main():
    tools, android_jar = sdk()
    tool = lambda name: os.path.join(tools, name)
    # Inside the checkout's out directory, never outside the repository.
    scratch = os.path.join(HERE, "..", "..", "out", "clipboard-files")
    os.makedirs(scratch, exist_ok=True)
    work = tempfile.mkdtemp(prefix="build-", dir=scratch)
    try:
        linked = os.path.join(work, "linked.apk")
        run(tool("aapt2.exe"), "link", "-o", linked, "-I", android_jar,
            "--manifest", os.path.join(SRC, "AndroidManifest.xml"),
            "--min-sdk-version", "22", "--target-sdk-version", "22",
            "--version-code", "1", "--version-name", "1.0")
        classes = os.path.join(work, "classes")
        java = glob.glob(os.path.join(SRC, "java", "**", "*.java"), recursive=True)
        run("javac", "--release", "11", "-classpath", android_jar, "-d", classes, *java)
        dex_out = os.path.join(work, "dex")
        os.makedirs(dex_out)
        class_files = glob.glob(os.path.join(classes, "**", "*.class"), recursive=True)
        run(tool("d8.bat"), "--release", "--min-api", "22", "--lib", android_jar,
            "--output", dex_out, *class_files)
        with zipfile.ZipFile(linked, "a", zipfile.ZIP_DEFLATED) as z:
            z.write(os.path.join(dex_out, "classes.dex"), "classes.dex")
        aligned = os.path.join(work, "aligned.apk")
        run(tool("zipalign.exe"), "-p", "-f", "4", linked, aligned)
        ks = os.path.join(work, "key.p12")
        run("keytool", "-genkeypair", "-keystore", ks, "-storetype", "PKCS12",
            "-storepass", "clipfiles", "-alias", "clipfiles", "-keyalg", "EC",
            "-groupname", "secp256r1", "-dname", "CN=Andruna clipboard and files test", "-validity", "36500")
        out = os.path.join(HERE, "clipfiles.apk")
        run(tool("apksigner.bat"), "sign", "--ks", ks, "--ks-pass", "pass:clipfiles",
            "--v1-signing-enabled", "false", "--v2-signing-enabled", "true",
            "--v3-signing-enabled", "true", "--v4-signing-enabled", "false",
            "--min-sdk-version", "24", "--out", out, aligned)
        print(f"wrote {out} ({os.path.getsize(out)} bytes)")
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
