// Display settings shown in Borne (Settings → Games and saves, a console's page, and a game's own, on its page). The values
// are those of the core (gamesettings.rs).
.pragma library

var KEYS = ["aspect", "upscale", "smooth", "integer", "fps", "bezel"]
// Shown without developer mode.
var BASIC = ["aspect", "upscale", "smooth"]
var VALUES = { aspect: ["auto", "4:3", "16:9", "stretch"], upscale: ["auto", "1", "2", "3", "4"], smooth: ["sharp", "smooth", "crt"], integer: ["off", "on"], fps: ["off", "on"], bezel: ["off", "on"] }

function values(k) { return VALUES[k] || [] }
function title(k) {
    return { aspect: qsTr("Picture shape"), upscale: qsTr("Rendering resolution"), smooth: qsTr("Pixels"),
             integer: qsTr("Whole-number scaling"), fps: qsTr("Frame rate on screen"), bezel: qsTr("Console frame") }[k] || k
}
function desc(k) {
    return { aspect: qsTr("The game's own shape, or forced"), upscale: qsTr("3D consoles (GameCube, Wii, PS1, PS2): sharper, needs a stronger computer. Automatic: what this one can take"),
             smooth: qsTr("2D consoles: crisp pixels, smoothed, or the look of an old TV"), integer: qsTr("2D consoles: even pixels, with borders"),
             fps: qsTr("Shows the frame rate while playing"),
             bezel: qsTr("RetroArch games on a wide screen: a decorative frame around the picture. Off by itself on a 4:3 screen, under a CRT shader or when stretched.") }[k] || ""
}
// auto: what "auto" stands for on this machine, by setting (the core's; none for every console at
// once).
function label(k, v, auto) {
    if (k === "aspect") return { auto: qsTr("Game's own"), "4:3": "4:3", "16:9": "16:9", stretch: qsTr("Fill the screen") }[v]
    if (k === "upscale") return v !== "auto" ? v + "×" : auto && auto.upscale ? qsTr("Automatic (%1)").arg(auto.upscale + "×") : qsTr("Automatic")
    if (k === "smooth") return v === "smooth" ? qsTr("Smoothed") : v === "crt" ? qsTr("CRT TV") : qsTr("Sharp")
    return v === "on" ? qsTr("On") : qsTr("Off")
}
