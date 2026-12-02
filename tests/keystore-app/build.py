"""Builds keystore_a.apk and keystore_b.apk (packages org.andruna.keystore.a
and org.andruna.keystore.b) from src/ with tests/headless-activity/build.py's
steps (aapt2, javac, d8, zipalign, apksigner with a key made for each run).
The APKs are committed so crates/andruna-sysd/tests/keystore_app.rs needs
no SDK; rerun this script only to change the app.

usage: python tests/keystore-app/build.py
"""

import importlib.util
import os
import shutil
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))


def main():
    spec = importlib.util.spec_from_file_location(
        "headless_build", os.path.join(HERE, "..", "headless-activity", "build.py"))
    b = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(b)
    scratch = os.path.join(HERE, "..", "..", "out", "keystore-app")
    os.makedirs(scratch, exist_ok=True)
    for suffix in ("a", "b"):
        work = tempfile.mkdtemp(prefix="src-", dir=scratch)
        try:
            src = os.path.join(work, "src")
            shutil.copytree(os.path.join(HERE, "src"), src)
            manifest = os.path.join(src, "AndroidManifest.xml")
            with open(manifest, encoding="utf-8") as f:
                text = f.read()
            with open(manifest, "w", encoding="utf-8", newline="\n") as f:
                f.write(text.replace('package="PACKAGE"',
                                     f'package="org.andruna.keystore.{suffix}"'))
            b.build(src, os.path.join(HERE, f"keystore_{suffix}.apk"), f"keystore-app-{suffix}")
        finally:
            shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
