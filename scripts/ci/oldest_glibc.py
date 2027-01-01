#!/usr/bin/env python3
"""The Linux package starts on the glibc promised in the guide: no file of it asks for a newer one.

A weak need (Rust's standard library tries a few newer functions and does without) counts too: the
program starts, but an older system complains each time.

Usage: oldest_glibc.py <package> <version, as 2.35>
"""
import os
import re
import subprocess
import sys

root, promised = sys.argv[1], tuple(int(n) for n in sys.argv[2].split("."))
seen, bad = 0, []
for d, _, files in os.walk(root):
    for f in files:
        path = os.path.join(d, f)
        if os.path.islink(path):
            continue
        with open(path, "rb") as h:
            if h.read(4) != b"\x7fELF":
                continue
        seen += 1
        out = subprocess.run(["objdump", "-p", path], capture_output=True, text=True, check=True).stdout
        for version in re.findall(r"^\s+0x[0-9a-f]+ 0x[0-9a-f]+ \d+ GLIBC_([0-9.]+)$", out, re.M):
            if tuple(int(n) for n in version.split(".")) > promised:
                bad.append(f"{os.path.relpath(path, root)} asks for glibc {version}")
if not seen:
    sys.exit(f"no program in {root}")
if bad:
    sys.exit("\n".join(bad))
print(f"{seen} programs and libraries, none asks for more than glibc {sys.argv[2]}")
