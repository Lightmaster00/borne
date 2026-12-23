// Borne's single look: a dark stage inside the selected console's frame, rounded shapes with an ink
// edge (a touch of cel shading), the console's own colour for what you act on. Type: Bricolage Grotesque for
// titles, Manrope for the rest.
// Focus: a white ring.
// Designed at 1920×1080; the window scales the whole scene.
import QtQuick

QtObject {
    // ---------- Color ----------
    readonly property color bg: "#0C0D10"
    readonly property color fg: "#F4F6FA"
    readonly property color fgSoft: Qt.rgba(0.957, 0.965, 0.98, 0.80)
    readonly property color fgMuted: Qt.rgba(0.957, 0.965, 0.98, 0.70)
    readonly property color fgFaint: Qt.rgba(0.957, 0.965, 0.98, 0.60)
    readonly property color glass: Qt.rgba(1, 1, 1, 0.08)
    readonly property color glassRaised: Qt.rgba(1, 1, 1, 0.14)
    readonly property color glassEdge: Qt.rgba(1, 1, 1, 0.15)
    readonly property color scrim: Qt.rgba(0.047, 0.051, 0.063, 0.92)
    // Ink: the dark line of Borne's touch of cel shading (case outlines, the hard shadow under
    // buttons, chips and panels).
    readonly property color ink: "#05060A"
    readonly property int inkOffset: 4
    readonly property color bad: "#FF7B7B"
    // The same on a light ground (the selected line).
    readonly property color badInk: "#B3261E"
    readonly property color badTint: Qt.rgba(1, 0.48, 0.48, 0.16)

    // Pixels per design unit on screen: the scene's scale times the screen's density (Retina 2).
    // What is drawn into a texture before being scaled (an effect layer, a large picture) is drawn
    // at this density, or it shows blurred once the scene is enlarged. Set by Main.
    property real density: 1
    // Borne is the active application: the decorative loops (a glow breathing, a case floating,
    // the background's slow push) run only then, so a window left behind another app costs no
    // GPU. Set by Main.
    property bool live: true
    // A layer's texture size for an item of w × h design units (layer.textureSize).
    function tex(w, h) { return Qt.size(Math.max(1, Math.ceil(w * density)), Math.max(1, Math.ceil(h * density))) }
    // A picture's decoded size for d design units, at most cap pixels (Image.sourceSize).
    function px(d, cap) { return Math.min(cap || 4096, Math.max(1, Math.ceil(d * density))) }

    // Accent: the colour of the selected console (Cases.js), set by Main.
    property color accent: "#8CCBFF"
    // The input in use ("pad" or "keyboard"): button hints show that device's keys.
    property string input: "pad"
    // The key or button doing an action ("a", "select"…) on the device in use, for texts.
    function key(action) {
        const pad = { a: "A", b: "B", x: "X", y: "Y", start: "Start", select: "Select", lb: "LB", rb: "RB",
                      lt: "LT", rt: "RT", r3: "R3", l3: "L3", up: "▲", down: "▼", left: "◀", right: "▶" }
        if (input !== "keyboard") return pad[action] || action
        const kb = { a: qsTr("Enter"), b: qsTr("Esc"), x: "X", y: "T", start: "M", select: "F2",
                     lb: "Q", rb: "E", lt: "R", rt: "C", r3: "Tab", l3: "I", up: "↑", down: "↓", left: "←", right: "→" }
        return kb[action] || action
    }
    // Text on the accent: white on the consoles' strong colours, dark on light ones.
    readonly property color accentFg: accent.hslLightness > 0.62 ? bg : "#FFFFFF"
    readonly property color halo: Qt.rgba(accent.r, accent.g, accent.b, 0.45)
    // A colour made readable as text on Borne's dark: lightened until it stands out (the deep blue
    // or purple of some consoles does not, as it is).
    function legible(c) {
        let k = Qt.lighter(c, 1.0)
        const lum = x => 0.2126 * Math.pow(x.r, 2.2) + 0.7152 * Math.pow(x.g, 2.2) + 0.0722 * Math.pow(x.b, 2.2)
        for (let l = k.hslLightness; lum(k) < 0.24 && l < 0.86; l += 0.03) k = Qt.hsla(Math.max(0, c.hslHue), c.hslSaturation, l, 1)
        return k
    }
    readonly property color accentInk: legible(accent)
    readonly property color focusRing: fg
    Behavior on accent { ColorAnimation { duration: 600 } }

    // Names kept from the first look, mapped onto Halo.
    readonly property color surface: glass
    readonly property color raised: glassRaised
    readonly property color line: glassEdge
    readonly property color panel: Qt.rgba(0.066, 0.066, 0.084, 0.96)
    readonly property color panelBorder: glassEdge
    readonly property color status: fg
    readonly property color statusSoft: fg
    readonly property color statusTint: glass
    readonly property color accentSoft: Qt.rgba(accent.r, accent.g, accent.b, 0.16)
    readonly property color badSoft: "#FFD0D0"
    readonly property color ok: accentInk
    // The sheet of the panels over the library (a folder, the downloads, the statistics): nearly
    // opaque, so the page behind never reads through their texts.
    readonly property color sheet: Qt.rgba(0.106, 0.104, 0.126, 0.985)
    readonly property color bg2: panel

    // ---------- Type ----------
    readonly property string fontFamily: "Manrope"
    readonly property string displayFont: "Bricolage Grotesque"   // titles: tight, characterful

    // ---------- Shape and motion ----------
    readonly property int radius: 14
    // Animations: 1 normal, less for reduced motion (Settings → Screen and sound).
    property real motion: 1
    readonly property int focusMs: Math.round(160 * motion)
    readonly property int fadeMs: Math.round(600 * motion)
    readonly property int scrollMs: Math.round(220 * motion)
    readonly property int ringWidth: 2
    readonly property int ringGap: 3

    // ---------- Game tiles ----------
    readonly property int tileW: 156
    readonly property int tileH: 234
    readonly property int tileFocusW: 196
    readonly property int tileFocusH: 294
    readonly property int tileGap: 22
    readonly property int tileRadius: 14

    // ---------- Sounds ----------
    readonly property string soundSet: "soft"
    property real soundVolume: 0.45

    /// Placeholder tone for a game without a cover: muted, stable per game.
    function tone(hue) {
        return Qt.hsla(((hue || 0) % 360) / 360, 0.45, 0.32, 1)
    }
}
