#!/usr/bin/env python3
"""Fails when two API routes answer the same method and path.

The routers in core/src/api/ are tried in turn and the first match wins: a route added in one file
with a path another file already answers silently swallows it (the games' display settings were
lost that way to the screen-shape route). A path segment bound to a name counts as any value.
"""
import collections
import glob
import re
import sys

ROUTE = re.compile(r"\(Method::(\w+),\s*\[([^\]]*)\]\)")


def main() -> int:
    seen = collections.defaultdict(list)
    for f in sorted(glob.glob("core/src/api/*.rs")):
        for n, line in enumerate(open(f, encoding="utf-8"), 1):
            m = ROUTE.search(line)
            if m:
                parts = tuple(p.strip() if p.strip().startswith('"') else "*" for p in m[2].split(","))
                seen[(m[1], parts)].append(f"{f}:{n}")
    dup = {k: v for k, v in seen.items() if len(v) > 1}
    for (method, parts), where in dup.items():
        print(f"✗ {method} /{'/'.join(p.strip(chr(34)) for p in parts)}: {', '.join(where)}")
    print(f"API routes: {len(seen)}, answered twice: {len(dup)}")
    return 1 if dup else 0


if __name__ == "__main__":
    sys.exit(main())
