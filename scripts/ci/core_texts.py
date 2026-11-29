#!/usr/bin/env python3
"""The core's messages that reach the interface, and whether CoreText.js translates each.

The core writes its errors in English (Err("..."), Err(format!("...")), ok_or("..."), …); the
interface shows them through CoreText.js, which looks each one up exactly or as a pattern ({}
for a part that varies). A message reworded in Rust and not in CoreText.js is shown untranslated:
this lists those. Exit status 1 when one is missing (CI).

Usage: core_texts.py [--list]   (--list: every message found, translated or not)
"""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SRC = os.path.join(ROOT, "core", "src")
CORETEXT = os.path.join(ROOT, "ui", "components", "CoreText.js")

# Where a message leaves for the interface: an error returned, or a reason set in a reply.
PATTERNS = [
    r'Err\(\s*"((?:[^"\\]|\\.)*)"',
    r'Err\(\s*format!\(\s*"((?:[^"\\]|\\.)*)"',
    r'ok_or\(\s*"((?:[^"\\]|\\.)*)"',
    r'ok_or_else\(\|\|\s*"((?:[^"\\]|\\.)*)"',
    r'ok_or_else\(\|\|\s*format!\(\s*"((?:[^"\\]|\\.)*)"',
    r'map_err\(\|_\|\s*"((?:[^"\\]|\\.)*)"',
    r'map_err\(\|\w+\|\s*format!\(\s*"((?:[^"\\]|\\.)*)"',
    r'err\(req,\s*\d+,\s*"((?:[^"\\]|\\.)*)"',
]
# Not for the player: test code, internal plumbing never shown.
SKIP_FILES = set()
INTERNAL = os.path.join(HERE, "core_texts_internal.txt")


def internal():
    if not os.path.exists(INTERNAL):
        return set()
    return {l.rstrip("\n") for l in open(INTERNAL, encoding="utf-8") if l.strip() and not l.startswith("#")}


def rust_messages():
    found = {}
    # Every source file, those of the modules' folders (emulators/, sys/) included.
    names = sorted(os.path.relpath(os.path.join(d, f), SRC) for d, _, fs in os.walk(SRC) for f in fs)
    for name in names:
        if not name.endswith(".rs") or os.path.basename(name) in SKIP_FILES:
            continue
        text = open(os.path.join(SRC, name), encoding="utf-8").read()
        cut = text.find("#[cfg(test)]\nmod tests")
        if cut >= 0:
            text = text[:cut]
        for pat in PATTERNS:
            for m in re.finditer(pat, text):
                msg = m.group(1).encode().decode("unicode_escape") if "\\" in m.group(1) else m.group(1)
                # format! placeholders ({}, {name}, {e:?}) become the pattern's {}.
                msg = re.sub(r"\{[^{}]*\}", "{}", msg)
                if not msg or msg == "{}":
                    continue
                line = text[: m.start()].count("\n") + 1
                found.setdefault(msg, f"{name}:{line}")
    return found


def coretext_keys():
    text = open(CORETEXT, encoding="utf-8").read()
    return [m.group(1).encode().decode("unicode_escape") if "\\" in m.group(1) else m.group(1)
            for m in re.finditer(r'^\s*\["((?:[^"\\]|\\.)*)",\s*qsTr\(', text, re.M)]


def matches(msg, keys):
    for k in keys:
        if k == msg:
            return True
        if "{}" in k:
            rx = "^" + ".*".join(re.escape(p) for p in k.split("{}")) + "$"
            if re.match(rx, msg) or re.match(rx, msg.replace("{}", "x")):
                return True
    return False


def main():
    msgs = rust_messages()
    keys = coretext_keys()
    skip = internal()
    msgs = {m: w for m, w in msgs.items() if m not in skip}
    missing = {m: where for m, where in msgs.items() if not matches(m, keys)}
    if "--list" in sys.argv:
        for m, where in sorted(msgs.items(), key=lambda x: x[1]):
            print(("  " if m not in missing else "✗ ") + where.ljust(26) + m)
    print(f"{len(msgs)} core messages, {len(msgs) - len(missing)} translated, {len(missing)} not")
    if missing and "--list" not in sys.argv:
        for m, where in sorted(missing.items(), key=lambda x: x[1]):
            print(f"  {where}: {m}")
    return 1 if missing else 0


if __name__ == "__main__":
    sys.exit(main())
