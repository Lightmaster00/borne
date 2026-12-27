// The emulator options a game can have (Game settings → Emulator), named in Borne. The keys and
// values are those of the core (gamesettings.rs, EMU_OPTIONS).
.pragma library

function title(k) {
    return { rewind: qsTr("Rewind"), runahead: qsTr("Run-ahead"), widescreen: qsTr("Widescreen"),
             overclock: qsTr("Emulated CPU speed"), renderer: qsTr("Renderer"), pgxp: qsTr("Geometry correction (PGXP)"),
             filtering: qsTr("Texture filtering"), docked: qsTr("Console mode"), colorbuffers: qsTr("Write colour buffers"),
             console: qsTr("Console"), jit: qsTr("JIT recompiler"), license: qsTr("Arcade games"), vsync: qsTr("Vertical sync"),
             pro: qsTr("PS4 Pro mode"), trophies: qsTr("Trophy notifications"), threads: qsTr("Several processor cores"),
             shaders: qsTr("New effects"), fastdisc: qsTr("Fast disc") }[k] || k
}
function desc(k) {
    return { rewind: qsTr("Go back in time during play; uses a little more memory"),
             runahead: qsTr("Cuts input lag by a frame or two; needs a stronger computer"),
             widescreen: qsTr("A 16:9 picture where the game allows it; can show glitches at the edges"),
             overclock: qsTr("Smoother for games that slow down; needs a stronger computer"),
             renderer: qsTr("Software: slower, but exact where the graphics are wrong"),
             pgxp: qsTr("Steadier 3D, without wobbling polygons"),
             filtering: qsTr("Bilinear smooths the textures"),
             docked: qsTr("On a TV (higher resolution) or handheld (faster)"),
             colorbuffers: qsTr("Fixes missing graphics in some games; slower"),
             console: qsTr("DSi: for DSi-only games and their extras; needs the DSi system files"),
             jit: qsTr("Much faster on most computers; turn off if the game misbehaves"),
             license: qsTr("Xbox Live Arcade games as the full version, not the trial"),
             vsync: qsTr("No tearing; off can lower input lag"),
             pro: qsTr("Some games look better on a PS4 Pro; needs a stronger computer"),
             trophies: qsTr("A notice on screen when a trophy is won"),
             threads: qsTr("Faster on a processor with four cores or more; turn it off if a game freezes"),
             shaders: qsTr("The first time an effect is drawn: the game waits for it, a slower stand-in is drawn, or it is left out for a moment"),
             fastdisc: qsTr("Shorter loading times; a few games do not like it") }[k] || ""
}
function label(k, v) {
    if (k === "runahead") return v === "off" ? qsTr("Off") : qsTr("%n frame(s)", "", Number(v))
    if (k === "overclock") return v === "off" ? qsTr("Standard") : v + " %"
    if (k === "renderer") return v === "software" ? qsTr("Software") : v === "opengl" ? "OpenGL" : qsTr("Automatic")
    if (k === "console") return v === "dsi" ? "DSi" : "DS"
    if (k === "license") return v === "full" ? qsTr("Full version") : qsTr("Trial")
    if (k === "trophies") return v === "off" ? qsTr("Hidden") : qsTr("Shown")
    if (k === "filtering") return v === "bilinear" ? qsTr("Bilinear") : qsTr("Nearest")
    if (k === "shaders") return v === "stand-in" ? qsTr("Stand-in") : v === "skip" ? qsTr("Left out") : qsTr("Wait")
    if (k === "docked") return v === "off" ? qsTr("Handheld") : qsTr("TV")
    return v === "on" ? qsTr("On") : qsTr("Off")
}
// Lines of one's own in the emulator's settings (developer mode; core/src/gamesettings/ownlines.rs):
// the rows for what the core gives in "own" (null: none can be given). The buttons' ids:
// "line-add", "line-edit:<n>", "line-remove:<n>".
function lineRows(own, forGame) {
    if (!own) return []
    const rows = [{ id: "group:own-lines", kind: "header", title: qsTr("Lines of your own"), items: [] }]
    own.lines.forEach((l, i) => rows.push({ id: "line:" + i, kind: "buttons", title: l, desc: "",
        items: [{ id: "line-edit:" + i, label: qsTr("Change") }, { id: "line-remove:" + i, label: qsTr("Remove") }] }))
    rows.push({ id: "line-new", kind: "buttons", title: qsTr("Add a line"),
        desc: (forGame ? qsTr("Written in the emulator's settings over Borne's, for this game only.") : qsTr("Written in the emulator's settings over Borne's, for all its games."))
              + " " + qsTr("For example: %1").arg(own.example),
        items: [{ id: "line-add", label: qsTr("Add") }] })
    return rows
}
