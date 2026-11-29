#!/usr/bin/env python3
"""The library's speed on a large collection: 2 000 generated games (2 400 versions), without
RomM. Fails when building the library takes longer than the limit (ROADMAP: under 150 ms on
the machine; the CI runners are slower, hence the margin).

Usage: perf_library.py <core binary> [limit in ms, default 400]
"""
import json
import os
import random
import re
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.request

CORE = sys.argv[1]
LIMIT_MS = float(sys.argv[2]) if len(sys.argv) > 2 else 400.0
GAMES = 2000


def start(data):
    env = dict(os.environ, BORNE_DATA_DIR=data, HOME=data, LANG="C.UTF-8")
    p = subprocess.Popen([CORE, "--no-ui"], env=env, stderr=subprocess.PIPE, text=True)
    deadline = time.time() + 20
    while time.time() < deadline:
        m = re.search(r"API (http://\S+)", p.stderr.readline())
        if m:
            import threading
            threading.Thread(target=lambda: [None for _ in p.stderr], daemon=True).start()
            return p, m.group(1)
    p.kill()
    sys.exit("the core did not start")


def fill(db):
    """2 000 games on 8 consoles, one in five with a second version, a few media rows each, and
    each its ScreenScraper record."""
    c = sqlite3.connect(db)
    consoles = [(1, "nes", "NES"), (2, "snes", "Super Nintendo"), (3, "genesis", "Mega Drive"), (4, "n64", "Nintendo 64"),
                (5, "psx", "PlayStation"), (6, "gba", "Game Boy Advance"), (7, "ps2", "PlayStation 2"), (8, "switch", "Switch")]
    c.executemany("INSERT OR REPLACE INTO platforms(id, slug, fs_slug, name, rom_count) VALUES (?, ?, ?, ?, 0)",
                  [(i, s, s, n) for i, s, n in consoles])
    words = "Ancient Dragon Quest Star Racer Ninja Legend Shadow Crystal Metal Kart Island Castle Mystic Galaxy Tower".split()
    rnd = random.Random(7)
    rom = 1
    for g in range(GAMES):
        pid, slug, pname = rnd.choice(consoles)
        name = " ".join(rnd.sample(words, 3)) + f" {g}"
        extra = json.dumps({"art": {"fanart": "x"}, "screenshots": ["a"]}) if g % 3 == 0 else None
        for region in (["USA", "Europe"] if g % 5 == 0 else ["USA"]):
            c.execute(
                "INSERT INTO games(rom_id, platform_id, platform_slug, platform_name, name, sort_key, fs_name, fs_size, multi_file,"
                " summary, year, genres, regions, players, seen_sync, group_key, extra) VALUES (?,?,?,?,?,?,?,?,0,?,?,?,?,?,0,?,?)",
                (rom, pid, slug, pname, name, name.lower(), f"{name} ({region}).zip", 1 << 20, "A game.", 1990 + g % 30,
                 "Action", region, "1", f"perf-{g}", extra))
            rom += 1
        # Its ScreenScraper record, of a real one's size (~30 KB: titles by region, descriptions by
        # language, the media list), read for the titles in the interface language and the search.
        regions = ["us", "eu", "fr", "de", "jp", "wor", "ss", "es", "it", "br"]
        rec = {"jeu": {
            "noms": [{"region": r, "text": f"{name} ({r})"} for r in regions],
            "synopsis": [{"langue": l, "text": (f"{name}: a story told in {l}. " * 60)} for l in ("en", "fr", "de", "es", "it", "pt")],
            "medias": [{"type": f"m{i}", "region": regions[i % 10], "url": f"https://example.invalid/{g}/{i}.png",
                        "crc": "0" * 8, "md5": "0" * 32, "sha1": "0" * 40, "format": "png", "size": "123456"} for i in range(80)],
        }}
        c.execute("INSERT OR REPLACE INTO ss_records(group_key, json) VALUES (?, ?)", (f"perf-{g}", json.dumps(rec)))
        for kind in ("front", "side") if g % 2 == 0 else ("front",):
            c.execute("INSERT OR REPLACE INTO media(group_key, kind, path, w, h, stamp) VALUES (?,?,?,?,?,?)",
                      (f"perf-{g}", kind, f"/nonexistent/{g}-{kind}.png", 300, 420, "s"))
    c.commit()
    return rom - 1


def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as data:
        p, _ = start(data)          # creates the database and its schema
        p.terminate(); p.wait()
        versions = fill(os.path.join(data, "state.db"))
        p, api = start(data)
        try:
            times = []
            for _ in range(5):
                t = time.time()
                with urllib.request.urlopen(api + "/api/v1/library?lang=en&sort=name", timeout=30) as r:
                    games = json.load(r)
                times.append((time.time() - t) * 1000)
            best = min(times)
            if os.environ.get("PERF_DUMP"):
                with urllib.request.urlopen(api + "/api/v1/library?lang=fr&sort=name", timeout=30) as r:
                    open(os.environ["PERF_DUMP"], "wb").write(r.read())
            print(f"{len(games)} games ({versions} versions): library in {best:.0f} ms (best of 5; {', '.join(f'{x:.0f}' for x in times)})")
            if len(games) != GAMES:
                sys.exit(f"expected {GAMES} games, got {len(games)}")
            if best > LIMIT_MS:
                sys.exit(f"too slow: {best:.0f} ms > {LIMIT_MS:.0f} ms")
        finally:
            p.terminate()
            p.wait(timeout=15)
            # The core's mount point (Linux), if it was set up.
            subprocess.run(["fusermount3", "-u", "-z", os.path.join(data, "mount")], capture_output=True)


main()
