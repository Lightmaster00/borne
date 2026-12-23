// Each console's games: their retail case (width × height × thickness in millimetres, as sold in
// Europe / North America, and the plastic's or the box's colour), for a cover that has no picture
// or a picture of no sensible shape and for the case in 3D on a game's page; and the console's
// colour (the screen's border, the covers' glow, the badges).
.pragma library

const CASES = {
    nes:       { w: 127, h: 184, d: 32, color: "#26262a" },
    famicom:   { w: 127, h: 92, d: 25, color: "#26262a" },
    snes:      { w: 184, h: 133, d: 38, color: "#26262a" },
    sfam:      { w: 184, h: 133, d: 38, color: "#26262a" },
    n64:       { w: 190, h: 133, d: 38, color: "#26262a" },
    gb:        { w: 114, h: 127, d: 22, color: "#26262a" },
    gbc:       { w: 114, h: 127, d: 22, color: "#26262a" },
    gba:       { w: 127, h: 127, d: 30, color: "#26262a" },
    atari2600: { w: 140, h: 190, d: 30, color: "#26262a" },
    genesis:   { w: 135, h: 184, d: 23, color: "#121214" },
    sms:       { w: 135, h: 184, d: 23, color: "#121214" },
    gamegear:  { w: 112, h: 160, d: 20, color: "#121214" },
    // CD consoles: the square cover insert alone (the core cuts a case hinge out of the scans,
    // media::cut_hinge).
    psx:       { w: 125, h: 125, d: 10, color: "#0b0b0d" },
    ps:        { w: 125, h: 125, d: 10, color: "#0b0b0d" },
    // Saturn, Mega-CD and Dreamcast jewel cases hold the same square insert.
    saturn:    { w: 125, h: 125, d: 10, color: "#0b0b0d" },
    segacd:    { w: 125, h: 125, d: 10, color: "#0b0b0d" },
    "neo-geo-cd": { w: 125, h: 125, d: 10, color: "#0b0b0d" },
    dc:        { w: 125, h: 125, d: 10, color: "#0b0b0d" },
    ngc:       { w: 136, h: 191, d: 14, color: "#151517" },
    ps2:       { w: 135, h: 190, d: 14, color: "#141416" },
    xbox:      { w: 135, h: 190, d: 14, color: "#141416" },
    wii:       { w: 135, h: 190, d: 14, color: "#eceef1" },
    xbox360:   { w: 135, h: 190, d: 14, color: "#4f9a3a" },
    xboxone:   { w: 135, h: 170, d: 12, color: "#2f7d32" },
    "series-x-s": { w: 135, h: 170, d: 12, color: "#2f7d32" },
    wiiu:      { w: 135, h: 170, d: 13, color: "#2a8fd0" },
    ps3:       { w: 135, h: 171, d: 12, color: "#2b4f96" },
    ps4:       { w: 135, h: 171, d: 12, color: "#2b4f96" },
    psp:       { w: 105, h: 180, d: 14, color: "#141416" },
    nds:       { w: 125, h: 137, d: 14, color: "#18181b" },
    "3ds":     { w: 125, h: 137, d: 13, color: "#eceef1" },
    switch:    { w: 105, h: 170, d: 11, color: "#d0202b" },
    "switch-2": { w: 105, h: 170, d: 11, color: "#d0202b" },
    ps5:       { w: 135, h: 171, d: 12, color: "#eceef1" },
    // Neo Geo AES: a big cardboard box.
    neogeoaes: { w: 140, h: 191, d: 42, color: "#26262a" },
    neogeo:    { w: 140, h: 191, d: 42, color: "#26262a" }
}
// Each console's case proportions (width / height) as its front scans show them, from the core
// (GET /platforms, case_ar: one or two shapes, most common first), when the consoles are listed.
let ratios = {}
function setRatios(m) { ratios = m || {} }
// A console's games' proportions: its scans', else its real case's.
function ratio(slug) {
    const r = ratios[slug]
    const v = Array.isArray(r) ? r[0] : r
    if (v >= 0.45 && v <= 2.2) return v
    const c = of(slug)
    return c.w / c.h
}

// How tall a case of these proportions is shown beside a DVD case (1): at one height for all, a
// square CD case took a third more room and a wide Super Nintendo or Nintendo 64 box twice as
// much. Each takes about the same surface instead, as different boxes do on a shelf.
function fair(ar) { return Math.min(1, Math.sqrt(0.72 / Math.max(0.3, ar || 0.72))) }

const TINTS = {
    // Nintendo: the red of the logo and the Switch, each console's own colour otherwise.
    switch: "#E60012", "switch-2": "#E60012", nes: "#E4000F", famicom: "#B8232B", snes: "#5B4B9A", sfam: "#5B4B9A",
    n64: "#009B48", ngc: "#5C4B9E", wii: "#34BEED", wiiu: "#009AC7", virtualboy: "#C8102E",
    gb: "#8B1F4E", gbc: "#8B1F4E", gba: "#4C3F9B", nds: "#7D8590", "3ds": "#D12228",
    // Sony: PlayStation blue, grey for the first console's body.
    psx: "#A3A7AE", ps: "#A3A7AE", ps2: "#1F4BBF", ps3: "#2F5FD0", ps4: "#0070D1", ps5: "#0070D1",
    psp: "#5A6070", psvita: "#1E5AA8",
    // Sega: each logo's colour.
    sms: "#C8102E", genesis: "#D3222A", segacd: "#D3222A", sega32: "#D3222A", gamegear: "#0060A8",
    saturn: "#5B5FC7", dc: "#E26A1B",
    // Others.
    xbox: "#107C10", xbox360: "#107C10", xboxone: "#107C10", "series-x-s": "#107C10", atari2600: "#C46A1E", pce: "#E8612C", neogeo: "#C9A227", neogeoaes: "#C9A227", neogeomvs: "#C9A227", "neo-geo-cd": "#C9A227",
    arcade: "#F2A900"
}
function tint(slug) { return TINTS[slug] || "#5A6DB0" }

// Printed cardboard boxes (their top and bottom printed like the spine), the others plastic cases.
const CARDBOARD = ["nes", "famicom", "snes", "sfam", "n64", "gb", "gbc", "gba", "atari2600", "atari7800", "virtualboy", "neogeo"]
function cardboard(slug) { return CARDBOARD.indexOf(slug) >= 0 }

// How a console's case is made: "card" (a folded box), "jewel" (a CD's: clear plastic round a dark
// tray, its booklet behind the lid), else "keep" (a moulded case under a clear sleeve, its printed
// insert bent round the spine).
const JEWEL = ["psx", "ps", "saturn", "segacd", "dc", "pc-engine-cd", "neo-geo-cd", "3do"]
function build(slug) { return cardboard(slug) ? "card" : JEWEL.indexOf(slug) >= 0 ? "jewel" : "keep" }

function of(slug) {
    return CASES[slug] || { w: 135, h: 190, d: 14, color: "#141416" }
}

// What each console's case holds (the case opened on a game's page, Case3D.qml): a disc
// (diameter in millimetres, its data side's tint) or a cartridge / card (width × height ×
// thickness in millimetres, its plastic's colour; its label's place on the front, as fractions of
// the front from its top left [x, y, width, height]; grip ridges at the "bottom", the "sides" or
// none; its contacts showing at the bottom, "edge"). The label is the game's cover, unless the core
// has a picture of the cartridge itself (the "physical" scan), then laid over the whole front.
const DISC = (d, under) => ({ kind: "disc", d: d, under: under || "#c9ccd2" })
const CART = (w, h, d, color, label, ridges, edge) => ({ kind: "cart", w: w, h: h, d: d, color: color,
                                                        label: label || [0.1, 0.08, 0.8, 0.6], ridges: ridges || "", edge: !!edge })
const MEDIA = {
    nes: CART(120, 133, 20, "#8d8e92", [0.1, 0.06, 0.8, 0.5], "bottom", true),
    famicom: CART(107, 70, 17, "#c9b47a", [0.12, 0.1, 0.76, 0.6], "sides"),
    snes: CART(120, 104, 20, "#8d8e92", [0.14, 0.08, 0.72, 0.62], "sides"),
    sfam: CART(135, 92, 20, "#8d8e92", [0.14, 0.1, 0.72, 0.6], "sides"),
    n64: CART(116, 75, 18, "#7e8084", [0.12, 0.12, 0.76, 0.58], "bottom"),
    gb: CART(57, 65, 8, "#9a9a9e", [0.12, 0.2, 0.76, 0.6], "bottom", true),
    gbc: CART(57, 65, 8, "#26262a", [0.12, 0.2, 0.76, 0.6], "bottom", true),
    gba: CART(57, 35, 8, "#8d8e92", [0.08, 0.12, 0.84, 0.66], "sides"),
    atari2600: CART(80, 105, 23, "#1e1e22", [0.1, 0.06, 0.8, 0.5], "bottom"),
    genesis: CART(109, 124, 18, "#141416", [0.12, 0.08, 0.76, 0.56], "bottom"),
    sms: CART(122, 85, 16, "#141416", [0.1, 0.1, 0.8, 0.62], "sides"),
    gamegear: CART(68, 55, 9, "#141416", [0.1, 0.14, 0.8, 0.62], "bottom"),
    neogeo: CART(180, 125, 26, "#141416", [0.1, 0.1, 0.8, 0.62], "sides"),
    neogeoaes: CART(180, 125, 26, "#141416", [0.1, 0.1, 0.8, 0.62], "sides"),
    nds: CART(35, 33, 4, "#3a3b40", [0.08, 0.2, 0.84, 0.7]),
    "3ds": CART(35, 33, 4, "#4a4b50", [0.08, 0.2, 0.84, 0.7]),
    switch: CART(21, 31, 3.3, "#1a1a1d", [0.08, 0.16, 0.84, 0.78]),
    "switch-2": CART(21, 31, 3.3, "#c41e2a", [0.08, 0.16, 0.84, 0.78]),
    psp: CART(64, 65, 4.2, "#2a2b30", [0.12, 0.12, 0.76, 0.56]),
    ngc: DISC(80, "#b7aee0"), psx: DISC(120, "#2a2a2e"), ps: DISC(120, "#2a2a2e")
}
// A console's games' contents: its own, else a 120 mm disc (CD, DVD, Blu-ray).
function media(slug) { return MEDIA[slug] || DISC(120) }
