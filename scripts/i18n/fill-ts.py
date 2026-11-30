#!/usr/bin/env python3
"""Fills a Qt Linguist .ts file from a JSON dictionary {English source: translation}.

Usage: fill-ts.py ui/i18n/borne_fr.ts ui/i18n/fr.json [--partial]
Disambiguated messages use the key "source|comment". Plural messages (%n) take a list of forms in the JSON. Untranslated sources, and
translations no source uses any more, are reported and the script exits with status 1, so CI catches strings added without a
translation and translations left behind.
"""
import json, sys
import xml.etree.ElementTree as ET

ts_path, dict_path = sys.argv[1], sys.argv[2]
partial = "--partial" in sys.argv[3:]
tr = json.load(open(dict_path, encoding="utf-8"))
tree = ET.parse(ts_path)
missing = set()
used = set()
for msg in tree.iter("message"):
    src = msg.find("source").text
    comment = msg.find("comment")
    key = f"{src}|{comment.text}" if comment is not None else src
    t = msg.find("translation")
    used.add(key)
    if key not in tr:
        if not partial or msg.get("numerus") == "yes":
            missing.add(key)
        continue
    value = tr[key]
    t.attrib.pop("type", None)
    if msg.get("numerus") == "yes":
        for c in list(t):
            t.remove(c)
        for form in value:
            ET.SubElement(t, "numerusform").text = form
        t.text = None
    else:
        t.text = value
tree.write(ts_path, encoding="utf-8", xml_declaration=True)
for m in sorted(missing):
    print(f"untranslated: {m!r}")
unused = sorted(set(tr) - used)
for m in unused:
    print(f"unused translation: {m!r}")
sys.exit(1 if missing or unused else 0)
