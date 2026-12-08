#!/usr/bin/env python3
"""The consoles in 3D on the Store's cards: each console modelled from its parts (build123d), without
any logo or brand mark, exported to glTF and converted by Qt Quick 3D's balsam into the meshes Borne
ships (ui/consoles/<slug>/*.mesh), with ui/components/ConsoleModels.js listing each console's parts,
their place, colour and finish (Console3D.qml draws them).

    python3 -m venv env && env/bin/pip install build123d
    env/bin/python scripts/brand/consoles.py <balsam> [slug ...]

Millimetres, +Z up, the front towards −Y; the real consoles' outside dimensions.
"""
import json, math, os, re, subprocess, sys, tempfile
import build123d as bd

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
A = bd.Align


# ---------- shapes ----------
def box(x, y, z, r=0.0, at=(0, 0, 0), edges=None):
    """A box standing on z = at.z, centred on at's x and y, its edges rounded by r."""
    b = bd.Box(x, y, z, align=(A.CENTER, A.CENTER, A.MIN))
    r = min(r, min(x, y, z) / 2 - 0.05)
    while r > 0.2:
        # The largest rounding the box takes, at most r.
        try:
            b = bd.fillet(edges(b) if edges else b.edges(), r)
            break
        except ValueError:
            r *= 0.7
    return b.moved(bd.Location(at))


def cyl(radius, h, at=(0, 0, 0), axis="z", r=0.0):
    """A cylinder: along z standing on at.z, or along y (a front port, a button) starting at at.y."""
    c = bd.Cylinder(radius, h, align=(A.CENTER, A.CENTER, A.MIN))
    r = min(r, radius - 0.05, h / 2 - 0.05)
    while r > 0.2:
        try:
            c = bd.fillet(c.edges(), r)
            break
        except ValueError:
            r *= 0.7
    if axis == "y":
        c = c.rotate(bd.Axis.X, 90)
    return c.moved(bd.Location(at))


def top_edges(s):
    return s.edges().group_by(bd.Axis.Z)[-1]


def vert_edges(s):
    return s.edges().filter_by(bd.Axis.Z)


def front(D, out=0.0):
    """The front face's y."""
    return -D / 2 - out


# ---------- the consoles: [(label, shape, colour, finish)] ----------
# Finishes: matte (moulded plastic), satin, gloss (lacquer), rubber, glass (a screen), light (glows).
def nes():
    W, D, H = 256, 203, 85
    light, dark, black = "#c3c3c0", "#5b5c5f", "#1c1c1e"
    lower = box(W, D, 40, 2.5, edges=lambda b: b.edges() - top_edges(b))
    upper = box(W, D, 45, 2.5, (0, 0, 40), edges=lambda b: b.edges() - b.edges().group_by(bd.Axis.Z)[0])
    upper = upper - box(W - 40, 110, 12, 0, (0, -D / 2 + 57, H - 6))
    flap = box(W - 46, 105, 6, 1.2, (0, -D / 2 + 57, H - 6))
    ridges = bd.Compound([box(W - 44, 4, 2.4, 0.9, (0, 14 + i * 9.5, H)) for i in range(9)])
    strip = box(W - 8, 3, 15, 1.0, (0, front(D, 1), 13))
    buttons = bd.Compound([box(26, 6, 8, 1.2, (x, front(D, 3), 16.5)) for x in (-98, -66)])
    ports = bd.Compound([box(20, 4, 11, 1.0, (x, front(D, 1.8), 15)) for x in (45, 77)])
    led = box(4, 3, 4, 0.5, (-122, front(D, 1.6), 20))
    return [("lower", lower, dark, "matte"), ("upper", upper, light, "matte"), ("flap", flap, light, "matte"),
            ("ridges", ridges, "#a9a9a6", "matte"), ("strip", strip, black, "satin"), ("buttons", buttons, "#b4b4b1", "matte"),
            ("ports", ports, black, "satin"), ("led", led, "#d0261c", "light")]


def snes():
    # The European / Japanese console: pale grey, rounded, its sliders and eject in lilac and purple.
    W, D, H = 200, 242, 72
    grey, dark = "#cfcfd3", "#77777f"
    body = box(W, D, 52, 16, edges=lambda b: top_edges(b) + vert_edges(b))
    base = box(W - 6, D - 6, 6, 2, (0, 0, -4))
    deck = box(120, 150, 16, 14, (0, 8, 46), edges=lambda b: top_edges(b) + vert_edges(b))
    slot = box(96, 22, 4, 2, (0, 26, 59))
    power = box(18, 12, 7, 2.5, (-38, -66, 58))
    reset = box(18, 12, 7, 2.5, (38, -66, 58))
    eject = box(22, 16, 6, 3, (0, -66, 58))
    ports = bd.Compound([box(26, 4, 14, 3, (x, front(D, 1.5), 14)) for x in (-26, 26)])
    return [("body", body, grey, "matte"), ("base", base, dark, "matte"), ("deck", deck, grey, "matte"),
            ("slot", slot, "#1d1d22", "satin"), ("power", power, "#a39cc6", "satin"), ("reset", reset, "#a39cc6", "satin"),
            ("eject", eject, "#6d5aa6", "satin"), ("ports", ports, dark, "matte")]


def n64():
    W, D, H = 260, 190, 73
    body, dark = "#2a2b2f", "#1b1b1e"
    wings = box(W, D, 38, 14, edges=lambda b: top_edges(b) + vert_edges(b))
    hump = box(120, D, 66, 30, edges=lambda b: top_edges(b))
    hump = hump - box(80, 18, 20, 3, (0, 22, 56))
    slot = box(78, 16, 3, 2, (0, 22, 64))
    nose = box(140, 30, 30, 12, (0, -D / 2 - 4, 4), edges=lambda b: vert_edges(b) + top_edges(b))
    ports = bd.Compound([box(18, 4, 12, 2, (x, front(D, 18), 12)) for x in (-48, -16, 16, 48)])
    sliders = bd.Compound([box(14, 22, 6, 3, (x, -54, 36)) for x in (-96, 96)])
    grill = bd.Compound([box(40, 3, 1.5, 0.6, (x, 40 + i * 9, 38)) for x in (-90, 90) for i in range(4)])
    return [("wings", wings, body, "satin"), ("hump", hump, body, "satin"), ("slot", slot, dark, "matte"),
            ("nose", nose, dark, "satin"), ("ports", ports, "#0f0f11", "matte"), ("sliders", sliders, "#8b8d92", "satin"),
            ("grill", grill, dark, "matte")]


def ngc():
    W, D, H = 150, 161, 110
    indigo, deep = "#544c98", "#3b3572"
    body = box(W, D, H, 9, edges=lambda b: vert_edges(b) + top_edges(b))
    body = body - cyl(58, 6, (0, -6, H - 4))
    lid = cyl(56, 5, (0, -6, H - 4.5), r=1.5)
    handle = box(110, 14, 30, 6, (0, D / 2 + 6, H - 34)) - box(84, 16, 18, 4, (0, D / 2 + 6, H - 34))
    face = box(W - 16, 3, 44, 4, (0, front(D, 1), 8))
    ports = bd.Compound([box(20, 4, 14, 3, (x, front(D, 2.5), 20)) for x in (-48, -16, 16, 48)])
    buttons = bd.Compound([cyl(7, 3, (x, -50, H), r=1) for x in (-48, 48)])
    feet = bd.Compound([box(20, 20, 3, 2, (x, y, -3)) for x in (-56, 56) for y in (-60, 60)])
    return [("body", body, indigo, "satin"), ("lid", lid, indigo, "gloss"), ("handle", handle, indigo, "satin"),
            ("face", face, deep, "matte"), ("ports", ports, "#1a1830", "matte"), ("buttons", buttons, deep, "satin"),
            ("feet", feet, "#151515", "rubber")]


def wii():
    # Standing on its side, as most did: 44 wide, 215 deep, 157 tall.
    W, D, H = 44, 215, 157
    white = "#f2f3f5"
    body = box(W, D, H, 6, (0, 0, 8))
    slot = box(4, 3, 120, 1.5, (2, front(D, 0.4), 26))
    glow = box(1.6, 3.4, 122, 0.8, (2, front(D, 0.6), 25))
    door = box(30, 2, 36, 4, (-4, front(D, 0.6), 108))
    buttons = bd.Compound([box(10, 3, 12, 3, (-6, front(D, 1.2), z)) for z in (16, 132)])
    stand = box(64, 150, 8, 4, (0, 0, 0))
    return [("body", body, white, "satin"), ("slot", slot, "#1c1d20", "matte"), ("glow", glow, "#46c8f5", "light"),
            ("door", door, "#e4e6ea", "gloss"), ("buttons", buttons, "#dfe1e5", "satin"), ("stand", stand, "#c9ccd2", "satin")]


def switch():
    # The console with its Joy-Con, on its stand: neon blue left, neon red right.
    W, H, T = 173, 102, 13.9
    tilt = 14
    tablet = box(W, T, H, 3, edges=lambda b: b.edges().filter_by(bd.Axis.Y))
    screen = box(W - 20, 1.2, H - 10, 1.5, (0, -T / 2 - 0.4, 5))
    jc = lambda sx: box(36, T, H, 7, (sx * (W / 2 + 18), 0, 0), edges=lambda b: b.edges().filter_by(bd.Axis.Y))
    sticks = bd.Compound([cyl(8, 5, (sx, -T / 2, z), axis="y", r=1.5) for sx, z in ((-W / 2 - 18, 74), (W / 2 + 18, 36))])
    dots = bd.Compound([cyl(3.8, 2.4, (sx + dx, -T / 2, z + dz), axis="y", r=0.8)
                        for sx, z in ((-W / 2 - 18, 30), (W / 2 + 18, 74))
                        for dx, dz in ((0, 8), (0, -8), (8, 0), (-8, 0))])
    def stand(p):
        return p.rotate(bd.Axis.X, tilt).moved(bd.Location((0, 0, 14)))
    foot = box(150, 70, 12, 5, (0, 22, 0))
    return [("tablet", stand(tablet), "#2a2b2e", "satin"), ("screen", stand(screen), "#050507", "glass"),
            ("left", stand(jc(-1)), "#00a9e0", "satin"), ("right", stand(jc(1)), "#ff4b3e", "satin"),
            ("sticks", stand(sticks), "#26272a", "rubber"), ("dots", stand(dots), "#26272a", "satin"),
            ("foot", foot, "#2a2b2e", "satin")]


def gb():
    # Upright, its bottom right corner rounded wide.
    W, H, T = 90, 148, 32
    grey = "#c8c6c2"
    body = box(W, T, H, 4, edges=lambda b: b.edges().filter_by(bd.Axis.Y))
    corner = bd.Box(30, T + 2, 30) - bd.Cylinder(30, T + 4, rotation=(90, 0, 0)).moved(bd.Location((-15, 0, 15)))
    body = body - corner.moved(bd.Location((W / 2 - 15, 0, 15)))
    bezel = box(76, 1.5, 58, 4, (0, -T / 2 - 0.5, 80), edges=lambda b: b.edges().filter_by(bd.Axis.Y))
    screen = box(47, 1.2, 43, 0.5, (2, -T / 2 - 1.2, 87))
    pad = (box(22, 4, 7, 1, (-24, -T / 2 - 1.5, 46)) + box(7, 4, 22, 1, (-24, -T / 2 - 1.5, 38.5)))
    ab = bd.Compound([cyl(5, 3, (x, -T / 2, z), axis="y", r=1) for x, z in ((20, 44), (32, 50))])
    startsel = bd.Compound([box(12, 3, 4, 1.6, (x, -T / 2 - 1, 22)) for x in (-10, 6)])
    grill = bd.Compound([box(3, 2, 22, 1.2, (10 + i * 6, -T / 2 - 0.4, 10)) for i in range(5)])
    return [("body", body, grey, "matte"), ("bezel", bezel, "#5a5b63", "satin"), ("screen", screen, "#8a9b3e", "glass"),
            ("pad", pad, "#1c1c1e", "satin"), ("ab", ab, "#8b1f4e", "satin"), ("startsel", startsel, "#8f9094", "rubber"),
            ("grill", grill, "#a9a7a3", "matte")]


def gba():
    W, H, T = 144.5, 82, 24.5
    indigo = "#4f4ea4"
    body = box(W - 60, T, H, 3, edges=lambda b: b.edges().filter_by(bd.Axis.Y))
    ends = bd.Compound([cyl(H / 2, T, (x, T / 2, H / 2), axis="y", r=3) for x in (-W / 2 + H / 2 - 8, W / 2 - H / 2 + 8)])
    bezel = box(78, 1.4, 56, 4, (0, -T / 2 - 0.6, 18), edges=lambda b: b.edges().filter_by(bd.Axis.Y))
    screen = box(62, 1.2, 41, 0.5, (0, -T / 2 - 1.2, 25))
    pad = box(20, 4, 6, 1, (-W / 2 + 24, -T / 2 - 1.5, 44)) + box(6, 4, 20, 1, (-W / 2 + 24, -T / 2 - 1.5, 37))
    ab = bd.Compound([cyl(5, 3, (x, -T / 2, z), axis="y", r=1) for x, z in ((W / 2 - 30, 40), (W / 2 - 18, 48))])
    return [("body", body, indigo, "satin"), ("ends", ends, indigo, "satin"), ("bezel", bezel, "#1d1d24", "gloss"),
            ("screen", screen, "#26323a", "glass"), ("pad", pad, "#2e2c66", "satin"), ("ab", ab, "#bfc0cc", "satin")]


def genesis():
    W, D, H = 280, 212, 70
    black = "#151517"
    body = box(W, D, 44, 10, edges=lambda b: top_edges(b) + vert_edges(b))
    top = box(230, 180, 18, 30, (0, 6, 40), edges=lambda b: top_edges(b) + vert_edges(b))
    ring = cyl(62, 6, (0, -10, 56), r=2) - cyl(52, 8, (0, -10, 55))
    disc = cyl(51, 4, (0, -10, 56), r=1)
    slot = box(110, 20, 4, 3, (0, 64, 57))
    sliders = bd.Compound([box(12, 20, 6, 2.5, (x, -78, 56)) for x in (-90, 90)])
    ports = bd.Compound([box(22, 4, 14, 3, (x, front(D, 1.5), 14)) for x in (-110, -78)])
    return [("body", body, black, "satin"), ("top", top, black, "gloss"), ("ring", ring, "#26262a", "satin"),
            ("disc", disc, "#0d0d0f", "gloss"), ("slot", slot, "#050506", "matte"), ("sliders", sliders, "#3a3a3f", "satin"),
            ("ports", ports, "#2a2a2e", "matte")]


def psx():
    W, D, H = 270, 188, 60
    grey, dark = "#c9c8c4", "#9d9c98"
    body = box(W, D, H, 8, edges=lambda b: top_edges(b) + vert_edges(b))
    body = body - cyl(74, 8, (24, -4, H - 4))
    lid = cyl(72, 6, (24, -4, H - 5), r=2)
    hinge = box(60, 12, 4, 2, (24, 70, H - 2))
    openb = cyl(14, 4, (-92, -40, H - 1.5), r=1.5)
    small = bd.Compound([cyl(7, 3, (-92 + dx, 22, H - 1), r=1) for dx in (-14, 14)])
    ridges = bd.Compound([box(60, 2.5, 1.5, 0.6, (-92, 50 + i * 7, H)) for i in range(4)])
    face = box(W - 20, 3, 30, 4, (0, front(D, 0.8), 6))
    slots = bd.Compound([box(24, 4, 12, 2, (x, front(D, 2), 12)) for x in (-60, -30, 30, 60)])
    return [("body", body, grey, "matte"), ("lid", lid, grey, "satin"), ("hinge", hinge, dark, "matte"),
            ("open", openb, dark, "satin"), ("small", small, dark, "satin"), ("ridges", ridges, dark, "matte"),
            ("face", face, "#b2b1ad", "matte"), ("slots", slots, "#3c3c40", "matte")]


def ps2():
    # The first model, lying flat: its stepped front and fine horizontal grooves.
    W, D, H = 301, 178, 78
    black = "#18181b"
    body = box(W, D, H, 3, edges=lambda b: vert_edges(b))
    step = box(W + 0.2, 30, 26, 0, (0, front(D) + 14, H - 26))
    body = body - step
    grooves = bd.Compound([box(W - 4, 1.2, 1.2, 0.4, (0, front(D, -0.4), z)) for z in range(8, 48, 5)])
    tray = box(150, 2, 3, 1, (-40, front(D, -30.6), H - 14))
    face = box(W - 2, 1.6, 26, 1, (0, front(D, -30.6), H - 26))
    ports = bd.Compound([box(22, 3, 12, 2, (x, front(D, 0.8), 20)) for x in (-110, -80, 80, 110)])
    lights = bd.Compound([box(10, 3, 5, 1.5, (x, front(D, -30.6), H - 12)) for x in (110, 128)])
    feet = bd.Compound([box(20, 20, 3, 2, (x, y, -3)) for x in (-120, 120) for y in (-60, 60)])
    return [("body", body, black, "satin"), ("grooves", grooves, "#0c0c0e", "matte"), ("tray", tray, "#0a0a0c", "matte"),
            ("face", face, "#202024", "gloss"), ("ports", ports, "#0c0c0e", "matte"), ("lights", lights, "#2c63d8", "light"),
            ("feet", feet, "#101012", "rubber")]


def dc():
    W, D, H = 190, 196, 75
    white, grey = "#f1f1ee", "#c9cac7"
    body = box(W, D, H, 12, edges=lambda b: top_edges(b) + vert_edges(b))
    body = body - cyl(70, 8, (0, 6, H - 4))
    lid = cyl(68, 6, (0, 6, H - 5), r=2.5)
    face = box(W - 24, 3, 34, 6, (0, front(D, 1), 8))
    ports = bd.Compound([box(20, 4, 14, 3, (x, front(D, 2.5), 18)) for x in (-60, -20, 20, 60)])
    openb = cyl(9, 3, (-70, -74, H - 1), r=1)
    power = cyl(9, 3, (70, -74, H - 1), r=1)
    led = cyl(2, 2, (70, -88, H), r=0.5)
    return [("body", body, white, "satin"), ("lid", lid, white, "gloss"), ("face", face, grey, "matte"),
            ("ports", ports, "#7e807f", "matte"), ("open", openb, grey, "satin"), ("power", power, grey, "satin"),
            ("led", led, "#ff8a1c", "light")]


CONSOLES = {"nes": nes, "snes": snes, "n64": n64, "ngc": ngc, "wii": wii, "switch": switch, "gb": gb,
            "gba": gba, "genesis": genesis, "psx": psx, "ps2": ps2, "dc": dc}
# Same console, another name.
ALIASES = {"sfam": "snes", "ps": "psx", "megadrive": "genesis", "switch-2": "switch"}


# ---------- export ----------
def export(slug, balsam):
    parts = CONSOLES[slug]()
    shapes = []
    for label, shape, colour, finish in parts:
        shape.label = label
        shape.color = bd.Color(colour)
        shapes.append(shape)
    out = os.path.join(ROOT, "ui", "consoles", slug)
    os.makedirs(out, exist_ok=True)
    for f in os.listdir(out):
        os.remove(os.path.join(out, f))
    with tempfile.TemporaryDirectory() as tmp:
        glb = os.path.join(tmp, slug + ".glb")
        bd.export_gltf(bd.Compound(children=shapes), glb, binary=True, linear_deflection=0.35, angular_deflection=0.45)
        subprocess.run([balsam, "-o", tmp, glb], check=True, capture_output=True)
        qml = next(f for f in os.listdir(tmp) if f.endswith(".qml"))
        text = open(os.path.join(tmp, qml)).read()
        placed = {}
        for m in re.finditer(r"Model \{(.*?)materials:", text, re.S):
            block = m.group(1)
            name = re.search(r'objectName: "([^"]+)"', block).group(1)
            src = re.search(r'source: "meshes/([^"]+)"', block).group(1)
            pos = re.search(r"position: Qt.vector3d\(([^)]*)\)", block)
            rot = re.search(r"rotation: Qt.quaternion\(([^)]*)\)", block)
            os.replace(os.path.join(tmp, "meshes", src), os.path.join(out, name + ".mesh"))
            placed[name] = {"pos": [round(float(v) * 1000, 3) for v in pos.group(1).split(",")] if pos else [0, 0, 0],
                            "rot": [float(v) for v in rot.group(1).split(",")] if rot else [1, 0, 0, 0]}
    bb = bd.Compound(children=shapes).bounding_box()
    entry = {"size": [round(bb.size.X, 1), round(bb.size.Y, 1), round(bb.size.Z, 1)],
             "centre": [round(bb.center().X, 1), round(bb.center().Y, 1), round(bb.center().Z, 1)],
             "parts": [{"name": l, "color": c, "finish": f, **placed[l]} for l, s, c, f in parts]}
    return entry


def main():
    balsam = sys.argv[1]
    slugs = sys.argv[2:] or list(CONSOLES)
    path = os.path.join(ROOT, "ui", "components", "ConsoleModels.js")
    models = {}
    if os.path.exists(path):
        m = re.search(r"const MODELS = (\{.*?\})\n", open(path).read(), re.S)
        if m:
            models = json.loads(m.group(1))
    for slug in slugs:
        models[slug] = export(slug, balsam)
        print(slug, models[slug]["size"], len(models[slug]["parts"]), "parts", flush=True)
    with open(path, "w") as f:
        f.write("// The consoles modelled in 3D (scripts/brand/consoles.py writes this file): each one's size\n"
                "// and middle in millimetres (+Z up, its front towards -Y) and its parts, their mesh\n"
                "// (ui/consoles/<slug>/<name>.mesh), place, colour and finish. Console3D.qml draws them.\n"
                ".pragma library\n\n")
        f.write("const MODELS = " + json.dumps(models, sort_keys=True) + "\n")
        f.write("const ALIASES = " + json.dumps(ALIASES, sort_keys=True) + "\n")
        f.write("function of(slug) { return MODELS[ALIASES[slug] || slug] || null }\n")
        f.write("function dir(slug) { return MODELS[ALIASES[slug] || slug] ? (ALIASES[slug] || slug) : \"\" }\n")


if __name__ == "__main__":
    main()
