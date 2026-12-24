#!/usr/bin/env python3
"""The table of docs/guide/consoles.md, made from what Borne really does: core/src/emulators.json
and core/src/systemfiles.json. Without argument it checks that the page is up to date (CI);
--write rewrites it. Also read by build.py for the website's list of consoles."""
import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
PAGE = ROOT / "docs/guide/consoles.md"
BEGIN, END = "<!-- consoles: written by scripts/website/consoles.py -->", "<!-- end of consoles -->"

# RomM's names for a console → the one shown, family by family. A console Borne plays that is not
# here stops the check: name it.
FAMILIES = [
    ("Nintendo", [
        ("NES / Famicom", "nes famicom"), ("Famicom Disk System", "fds"), ("Super Nintendo", "snes sfam"),
        ("Satellaview", "satellaview"), ("Sufami Turbo", "sufami-turbo"), ("Nintendo 64", "n64"), ("GameCube", "ngc"),
        ("Wii", "wii"), ("Wii U", "wiiu"), ("Switch", "switch"), ("Game & Watch", "g-and-w"), ("Game Boy", "gb"),
        ("Super Game Boy", "sgb"), ("Game Boy Color", "gbc"), ("Game Boy Advance", "gba"), ("Virtual Boy", "virtualboy"),
        ("Pokémon mini", "pokemon-mini"), ("Nintendo DS", "nds"), ("Nintendo 3DS", "3ds"),
    ]),
    ("Sony", [
        ("PlayStation", "psx"), ("PlayStation 2", "ps2"), ("PlayStation 3", "ps3"), ("PlayStation 4", "ps4 ps4--1"),
        ("PSP", "psp"), ("PS Vita", "psvita"),
    ]),
    ("Sega", [
        ("SG-1000", "sg1000"), ("Master System", "sms"), ("Mega Drive / Genesis", "genesis megadrive genesis-slash-megadrive"),
        ("Mega-CD / Sega CD", "segacd"), ("32X", "sega32"), ("Saturn", "saturn"), ("Dreamcast", "dc"), ("Game Gear", "gamegear"),
    ]),
    ("Microsoft", [("Xbox 360", "xbox360")]),
    ("SNK and arcade", [
        ("Arcade", "arcade"), ("CPS-1, CPS-2, CPS-3", "cps1 cps2 cps3"), ("Neo Geo", "neogeo neogeoaes neogeomvs"),
        ("Neo Geo CD", "neo-geo-cd"), ("Neo Geo Pocket, Color", "ngp ngpc neo-geo-pocket neo-geo-pocket-color"),
    ]),
    ("NEC, Bandai and others", [
        ("PC Engine / TurboGrafx-16", "tg16 pc-engine turbografx16--1"), ("PC Engine CD", "turbografx-cd"),
        ("SuperGrafx", "supergrafx"), ("PC-FX", "pc-fx"), ("WonderSwan, Color", "wonderswan wonderswan-color"), ("3DO", "3do"),
        ("ColecoVision", "colecovision"), ("Intellivision", "intellivision"),
        ("Odyssey² / Videopac", "videopac odyssey-2 odyssey-2-slash-videopac-g7000"), ("Vectrex", "vectrex"),
        ("Channel F", "fairchild-channel-f"), ("Supervision", "supervision"), ("Mega Duck", "mega-duck-slash-cougar-boy"),
        ("Arduboy", "arduboy"), ("TIC-80", "tic-80"),
    ]),
    ("Atari", [
        ("Atari 2600", "atari2600"), ("Atari 5200", "atari5200"), ("Atari 7800", "atari7800"), ("Jaguar", "jaguar"),
        ("Lynx", "lynx"),
    ]),
    ("Computers", [
        ("DOS", "dos"), ("Commodore 64", "c64"), ("Commodore 128", "c128"), ("VIC-20", "vic-20"), ("Amiga", "amiga"),
        ("Atari 8-bit", "atari800 atari8bit"), ("Atari ST", "atari-st"), ("Amstrad CPC", "acpc"), ("ZX Spectrum", "zxs"),
        ("ZX81", "zx81"), ("MSX, MSX2", "msx msx2"),
    ]),
]


def families():
    """[(family, [(console, [emulator], [required file], [optional file])])]"""
    emulators = json.loads((ROOT / "core/src/emulators.json").read_text())["consoles"]
    files = json.loads((ROOT / "core/src/systemfiles.json").read_text())["consoles"]
    known, out = set(), []
    for family, consoles in FAMILIES:
        rows = []
        for name, slugs in consoles:
            slugs = slugs.split()
            known.update(slugs)
            plays = {tuple(e[1] for e in emulators[s]) for s in slugs}
            assert len(plays) == 1, f"{name}: its names in RomM are not played by the same emulators ({plays})"
            needs = next((files[s] for s in slugs if s in files), [])
            rows.append((name, list(plays.pop()), [i["name"] for i in needs if i.get("required")],
                         [i["name"] for i in needs if not i.get("required")]))
        out.append((family, rows))
    missing = sorted(s for s, e in emulators.items() if e and s not in known)
    assert not missing, f"consoles Borne plays without a name in {__file__}: {', '.join(missing)}"
    return out


def table():
    lines = []
    for family, rows in families():
        lines += [f"### {family}", "", "| Console | Emulator | System files |", "|---|---|---|"]
        for name, plays, required, optional in rows:
            needs = "; ".join([f"**{r}**" for r in required] + [f"{o} (optional)" for o in optional]) or "None"
            lines.append(f"| {name} | {', '.join(plays)} | {needs} |")
        lines.append("")
    return "\n".join(lines).rstrip()


def main():
    page = PAGE.read_text()
    head, rest = page.split(BEGIN)
    new = f"{head}{BEGIN}\n\n{table()}\n\n{END}{rest.split(END)[1]}"
    if "--write" in sys.argv:
        PAGE.write_text(new)
    elif new != page:
        sys.exit("docs/guide/consoles.md is not up to date: python3 scripts/website/consoles.py --write")
    print(f"{sum(len(r) for _, r in families())} consoles")


if __name__ == "__main__":
    main()
