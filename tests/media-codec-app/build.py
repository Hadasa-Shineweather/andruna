"""Builds media_codec.apk from src/ with tests/headless-activity/build.py's steps
(aapt2, javac, d8, zipalign, apksigner with a key made for the run), with
assets/clip.mp4 stored uncompressed. The clip is made by
`cargo run -p andruna-media --bin andruna-audio -- clip <path>` (Windows'
own H.264 and AAC encoders, ADR 0150), so its content is Andruna's own.
The APK is committed so crates/andruna-sysd/tests/media_codec_app.rs needs no
SDK; rerun this script only to change the app.

usage: python tests/media-codec-app/build.py
"""

import importlib.util
import os
import subprocess
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))


def main():
    spec = importlib.util.spec_from_file_location(
        "headless_build", os.path.join(HERE, "..", "headless-activity", "build.py"))
    b = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(b)
    scratch = os.path.join(ROOT, "out", "media-codec-app")
    os.makedirs(scratch, exist_ok=True)
    work = tempfile.mkdtemp(prefix="clip-", dir=scratch)
    clip = os.path.join(work, "clip.mp4")
    subprocess.run(["cargo", "run", "-q", "-p", "andruna-media", "--bin", "andruna-audio", "--",
                    "clip", clip, "--width", "160", "--height", "120", "--fps", "30",
                    "--frames", "30", "--hz", "1000"], cwd=ROOT, check=True)
    b.build(os.path.join(HERE, "src"), os.path.join(HERE, "media_codec.apk"), "media-codec-app",
            extra=[("assets/clip.mp4", clip)])


if __name__ == "__main__":
    main()
