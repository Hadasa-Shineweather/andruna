#!/usr/bin/env python3
"""Runs build_guest.py steps in a persistent development tree (ADR 0103).

`cargo xtask guest-dev <stage>` mirrors the repository's build glue and the
farm's outputs into a development root (out/guest-dev/<arch> of the main
checkout) and calls this script there:

    python guest_dev.py <dev root>/aosp/tools/build_guest.py --arch x64 input framework

It imports that copy of build_guest.py (so its ROOT is the development
root) and runs the steps as the farm does, with one difference: a CMake
build directory that was configured before with the same command line is
not configured again. Ninja still reruns CMake by itself when a CMake file
it read changed, so an unchanged tree goes straight to the incremental
build. Nothing here is used by the farm.
"""

import importlib.util
import sys
from pathlib import Path

STAMP = "andruna-dev-configure.txt"


def load(path):
    spec = importlib.util.spec_from_file_location("build_guest", path)
    mod = importlib.util.module_from_spec(spec)
    sys.path.insert(0, str(Path(path).parent))
    spec.loader.exec_module(mod)
    return mod


def main():
    if len(sys.argv) < 2:
        sys.exit("usage: guest_dev.py <build_guest.py> [build_guest.py arguments]")
    bg = load(sys.argv[1])
    plain_run = bg.run

    def run(cmd, **kw):
        cmd = [str(c) for c in cmd]
        configure = "-S" in cmd and "-B" in cmd and "--build" not in cmd
        if not configure:
            return plain_run(cmd, **kw)
        b = Path(cmd[cmd.index("-B") + 1])
        stamp = b / STAMP
        line = "\n".join(cmd[1:])
        if (b / "build.ninja").is_file() and stamp.is_file() \
                and stamp.read_text(encoding="utf-8") == line:
            print(f"guest-dev: {b.name} is configured; Ninja reconfigures it if a CMake file changed",
                  flush=True)
            return None
        if stamp.is_file():
            stamp.unlink()
        r = plain_run(cmd, **kw)
        stamp.write_text(line, encoding="utf-8")
        return r

    bg.run = run
    sys.argv = [sys.argv[1]] + sys.argv[2:]
    return bg.main()


if __name__ == "__main__":
    sys.exit(main())
