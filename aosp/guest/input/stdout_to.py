#!/usr/bin/env python3
"""Runs a Python script and writes its standard output to a file (the
`$(location) $(in) >$(out)` of a Soong genrule, without a shell).

Usage: stdout_to.py <output file> <script.py> [args...]
"""

import runpy
import sys
from pathlib import Path


def main():
    out = Path(sys.argv[1])
    script = sys.argv[2]
    sys.argv = [script] + sys.argv[3:]
    tmp = out.with_suffix(out.suffix + ".tmp")
    with open(tmp, "w", newline="\n") as f:
        old = sys.stdout
        sys.stdout = f
        try:
            runpy.run_path(script, run_name="__main__")
        except SystemExit as e:
            if e.code not in (None, 0):
                raise
        finally:
            sys.stdout = old
    tmp.replace(out)


if __name__ == "__main__":
    main()
