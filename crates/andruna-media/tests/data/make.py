"""Makes the sound files of tests/decode.rs: 0.5 s of 1000 Hz at 48 kHz,
mono, in each compressed format, with FFmpeg (a development tool, not
shipped; the files are committed so the tests need no FFmpeg).

usage: python crates/andruna-media/tests/data/make.py
"""

import os
import subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
FORMATS = {
    "mp3": ["-c:a", "libmp3lame", "-b:a", "64k"],
    "m4a": ["-c:a", "aac", "-b:a", "64k"],
    "aac": ["-c:a", "aac", "-b:a", "64k", "-f", "adts"],
    "ogg": ["-c:a", "libvorbis", "-q:a", "2"],
    "opus": ["-c:a", "libopus", "-b:a", "48k"],
    "flac": ["-c:a", "flac"],
}

for ext, args in FORMATS.items():
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi",
                    "-i", "sine=frequency=1000:sample_rate=48000:duration=0.5",
                    "-af", "volume=0.3", "-ac", "1"] + args
                   + [os.path.join(HERE, f"tone.{ext}")], check=True)
