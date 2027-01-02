pragma ComponentBehavior: Bound
// Game page: over the game's art (and its video, Main's background, which fills the screen with
// its sound after a few seconds without a press), the console and where the game was opened from,
// its name, a few lines about it and what you can do: Play (or Install), the heart (favourites),
// its settings (Y) and its fact sheet (i), which takes the summary's place. On the right its case
// in 3D, a little turned, floating; the right stick (or W A S D) turns it up to 30° and it comes
// back when let go. Under it, the screenshots (A: in large). X: the video in full screen.
//
// Gamepad: left / right through the buttons, down to the screenshots, A to activate, Y for the
// game's settings, X the video, right stick the case, B to go back.
import QtQuick
import QtQuick.Effects
import "ConsoleNeeds.js" as Needs
import "CoreText.js" as CoreText
import "Cases.js" as Cases
import "Devices.js" as Devices
import "Shelf.js" as Shelf
import Borne.Theme

Item {
    id: page
    property Theme theme
    property var row: null             // shown version, as a library row (cover, trailer, states…)
    property var download: null        // its download as it goes (Main.pageDownload), or null
    // The row with its download's progress laid over it: the page follows the download live.
    readonly property var game: row && download && download.rom_id === row.rom_id ? Object.assign({}, row, download) : row
    // Its save states here (GET /api/v1/games/{id}/states), newest first; and the core's address,
    // for their pictures.
    property var saveStates: []
    property bool kid: false           // a child profile's page: no game settings
    property string apiBase: ""
    // Where the player left off (RetroArch writes it when the game ends): Continue.
    readonly property var resumeState: saveStates.find(st => st.slot === "auto") || null
    property var versions: []          // every version of the game (raw API rows)
    property var needs: []             // what its console's games need that is missing here
    property var fileNote: null        // { ok, text }: what the downloaded file says of itself
    // How this machine fares with its console's games ({level, parts, machine}, core/src/perf.rs;
    // null for a console that asks little), and, for a game not here yet, the disk space it
    // lacks ({need, free}, null when there is room).
    property var performance: null
    // Whether its emulator plays with a friend over the network (netplay.rs).
    property bool online: false
    property var compat: null          // its compatibility here: {level, items} (compat.rs)
    property var space: null
    property string emuLanguage: "auto"
    property var gameLanguages: []     // [{ code, version }]: the game's real languages
    property string uiLang: "en"         // the games' language (Settings → Language)
    property string installMode: "download"
    property bool streamAvailable: false
    property string streamError: ""
    property bool trailers: true
    property string trailerUrl: ""         // local file prepared by the core
    property string trailerState: ""       // "", "loading", "ready", "error: …"
    property bool paused: false
    property var facts: null           // GET /api/v1/games/<id>/facts
    property string shotBase: ""       // URL prefix of the screenshots (…/screenshots/)
    property string emulator: ""       // the emulator the game opens in
    property string device: ""         // the controller its console sees ("" when it has no choice)
    property string deviceWanted: ""   // the one the game is known to want
    property bool sound: false
    property string consoleLogo: ""      // the console's logo (url), or ""
    property string consoleName: ""
    property string crumb: ""            // where the game was opened from

    signal action(string id, var payload)

    // Where the selection is: "buttons" or "gallery" (the screenshots).
    property string zone: "buttons"
    property int buttonIndex: 0
    property int galleryIndex: 0
    property bool railFocused: false     // the rail has the focus (Main)
    property bool infoShown: false       // the fact sheet instead of the summary
    property bool shotOpen: false        // a screenshot in large

    readonly property bool busy: game !== null && ["queued", "downloading", "verifying", "extracting"].indexOf(game.dl_state) >= 0
    // The versions a player can choose (an update or a DLC stored as a game of its own is not one).
    readonly property var playable: versions.filter(v => !v.extra)
    readonly property bool hasTrailer: !!(game && game.trailer)
    readonly property color tint: game ? Cases.tint(game.platform_slug) : theme.accent

    function fmtSize(b) {
        return b >= 1073741824 ? qsTr("%1 GB").arg(Number(b / 1073741824).toLocaleString(Qt.locale(), "f", 1))
             : b >= 1048576 ? qsTr("%1 MB").arg(Math.round(b / 1048576)) : qsTr("%1 KB").arg(Math.max(1, Math.round(b / 1024)))
    }

    // ---------- content ----------
    readonly property var actions: {
        const g = game
        if (!g) return []
        if (busy) return [{ id: "cancel", label: qsTr("Cancel download"), primary: true }]
        // Its file is gone from RomM's disk: nothing to download until a scan there finds it again.
        if (g.missing && g.local_state !== "local" && !g.linked)
            return [{ id: "resync", label: qsTr("Ask RomM again"), primary: true },
                    { id: "fav", label: g.favourite ? qsTr("Remove from favourites") : qsTr("Add to favourites") }]
        if (g.dl_state === "failed") return [{ id: "download", label: qsTr("Retry download"), primary: true }, { id: "cancel", label: qsTr("Give up") }]
        if (g.dl_state === "paused") return [{ id: "download", label: qsTr("Resume download"), primary: true }, { id: "cancel", label: qsTr("Cancel download") }]
        // Play (or get the game), the favourite, and the game's own settings (emulator, display,
        // cheats, language, cover, removal: see GameActions.gameSettings).
        const fav = { id: "fav", label: g.favourite ? qsTr("Remove from favourites") : qsTr("Add to favourites") }
        // A child profile has no game settings (emulator, cheats, removal…).
        const set = kid ? null : { id: "settings", label: qsTr("Game settings"), key: "Y", detail: settingsLine }
        if (g.local_state === "local" || g.linked) {
            // Where the player left off first, when there is one; every save state from a menu.
            const more = saveStates.length > (resumeState ? 1 : 0) ? [{ id: "states", label: qsTr("Save states") }] : []
            // Playing together: ask a friend, the session starts once the invitation is accepted.
            const friend = online ? { id: "friend", label: qsTr("Play with a friend") } : null
            return (resumeState ? [{ id: "continue", label: qsTr("Continue"), primary: true }, { id: "play", label: qsTr("Play") }]
                                : [{ id: "play", label: qsTr("Play"), primary: true }]).concat(more, [friend, fav, set].filter(x => x))
        }
        if (g.local_state === "missing") return [{ id: "download", label: qsTr("Download again"), primary: true }, fav, set].filter(x => x)
        const dl = { id: "download", label: qsTr("Download · %1").arg(fmtSize(g.fs_size)) }
        const net = { id: "link", label: qsTr("Play from the network"), disabled: !streamAvailable }
        if (installMode === "stream" && streamAvailable) { net.primary = true; return [net, dl, fav, set].filter(x => x) }
        dl.primary = true
        return [dl, net, fav, set].filter(x => x)
    }
    // Under "Game settings": what this game is set to (version, language, controller).
    readonly property string settingsLine: {
        const g = game
        if (!g) return ""
        const bits = []
        const v = playable.find(x => x.rom_id === g.rom_id)
        if (v && playable.length > 1) bits.push(versionLabel(v))
        if (currentLang) bits.push(languageName(currentLang))
        if (device) bits.push(Devices.label(device, g.platform_slug))
        return bits.join(" · ")
    }
    // Kept for Main (the actions as before).
    readonly property var allActions: actions

    // Summaries can come with HTML entities (&quot;, &amp;, &#39;…): shown as the characters.
    function decodeHtml(t) {
        return t.replace(/&(quot|amp|apos|lt|gt|nbsp|#\d+|#x[0-9a-fA-F]+);/g, (m, e) => {
            const named = { quot: "\"", amp: "&", apos: "'", lt: "<", gt: ">", nbsp: " " }
            if (named[e] !== undefined) return named[e]
            const n = e[1] === "x" || e[1] === "X" ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10)
            return isNaN(n) ? m : String.fromCodePoint(n)
        })
    }
    readonly property string longSummary: game && game.summary ? decodeHtml(game.summary) : ""
    // The language played: the stored choice if it matches the shown version, else the UI
    // language, else the version's first language.
    readonly property string currentLang: {
        const fits = c => gameLanguages.some(l => l.code === c && game && l.version === game.rom_id)
        // Chosen for this game: set in the emulator, whether its file name lists it or not.
        if (emuLanguage && emuLanguage !== "auto") return emuLanguage
        if (fits(uiLang)) return uiLang
        const m = gameLanguages.find(l => game && l.version === game.rom_id)
        return m ? m.code : ""
    }
    function languageName(code) {
        const names = { en: "English", fr: "Français", de: "Deutsch", es: "Español", it: "Italiano", nl: "Nederlands", pt: "Português",
                        ja: "日本語", sv: "Svenska", da: "Dansk", no: "Norsk", fi: "Suomi", pl: "Polski", ru: "Русский", ko: "한국어", zh: "中文" }
        return names[code] || code
    }
    function has(kind) { return !!(game && game.art_kinds && game.art_kinds.indexOf("," + kind + ",") >= 0) }
    function versionLabel(v) {
        const regions = (v.regions || "").split(",").map(x => x.trim()).filter(x => x)
        return regions.length ? regions.map(regionName).join(" / ") : qsTr("Version %1").arg(playable.indexOf(v) + 1)
    }
    function versionDetail(v) {
        const codes = { English: "EN", French: "FR", German: "DE", Spanish: "ES", Italian: "IT", Dutch: "NL", Portuguese: "PT",
                        Japanese: "JA", Swedish: "SV", Danish: "DA", Norwegian: "NO", Finnish: "FI", Polish: "PL", Russian: "RU",
                        Korean: "KO", Chinese: "ZH" }
        const langs = (v.langs || []).map(l => codes[l] || l).join(" ")
        const rev = v.revision ? qsTr("rev %1").arg(v.revision) : ""
        return [langs, rev].filter(x => x).join(" · ")
    }
    function regionName(r) {
        const map = {
            "Europe": qsTr("Europe"), "USA": qsTr("USA"), "Japan": qsTr("Japan"), "World": qsTr("World"),
            "France": qsTr("France"), "Germany": qsTr("Germany"), "Spain": qsTr("Spain"), "Italy": qsTr("Italy"),
            "UK": qsTr("United Kingdom"), "Australia": qsTr("Australia"), "Brazil": qsTr("Brazil"), "Korea": qsTr("Korea"),
            "China": qsTr("China"), "Canada": qsTr("Canada"), "Netherlands": qsTr("Netherlands")
        }
        return map[r] || r
    }
    function stateText() {
        const g = game
        if (!g) return ""
        const dl = g.dl_state
        if (g.missing && g.local_state !== "local" && !g.linked)
            return qsTr("RomM no longer finds its file: scan the library there, then ask again")
        if (dl === "queued") return qsTr("Waiting to download")
        if (dl === "downloading") return qsTr("Downloading… %1%").arg(g.dl_total > 0 ? Math.round(100 * g.dl_received / g.dl_total) : 0)
        if (dl === "verifying") return qsTr("Verifying files…")
        if (dl === "extracting") return qsTr("Extracting…")
        if (dl === "paused") return qsTr("Download paused at %1%").arg(g.dl_total > 0 ? Math.round(100 * g.dl_received / g.dl_total) : 0)
        if (dl === "failed") return qsTr("Download failed: %1").arg(g.dl_error || "")
        if (g.local_state === "local") return qsTr("Installed on this device")
        if (g.linked) return qsTr("Played from the network: nothing stored on this device")
        if (g.local_state === "missing") return qsTr("Local files not found")
        return qsTr("On RomM · %1").arg(fmtSize(g.fs_size))
    }
    function agoText(secs) {
        if (!secs) return qsTr("Never")
        const d = Math.floor((Date.now() / 1000 - secs) / 86400)
        if (d <= 0) return qsTr("Today")
        if (d === 1) return qsTr("Yesterday")
        if (d < 14) return qsTr("%n day(s) ago", "", d)
        if (d < 60) return qsTr("%n week(s) ago", "", Math.round(d / 7))
        return qsTr("%n month(s) ago", "", Math.round(d / 30))
    }
    function playersText(p) {
        if (!p) return ""
        return /^\d+$/.test(p) ? qsTr("%n player(s)", "", Number(p)) : qsTr("%1 players").arg(p)
    }
    // Text from RomM shown as styled text (a studio's name, a summary): escaped, or a file named
    // with markup would render as markup.
    function esc(s) {
        return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;")
    }

    // The table of facts: what RomM and the files say.
    readonly property var factRows: {
        const g = game
        if (!g) return []
        const out = []
        const add = (k, v) => { if (v !== undefined && v !== null && String(v) !== "") out.push({ k: k, v: String(v) }) }
        const list = x => x && x.length ? x.join(", ") : ""
        if (facts) add(qsTr("Studios"), list(facts.companies))
        if (facts) add(qsTr("Series"), list((facts.franchises || []).concat(facts.collections || []).filter((x, i, a) => a.indexOf(x) === i).slice(0, 3)))
        const rel = facts && facts.release ? new Date(facts.release * (facts.release > 1e11 ? 1 : 1000)) : null
        add(qsTr("Released"), rel ? rel.toLocaleDateString(Qt.locale(), Locale.LongFormat) : g.year > 0 ? String(g.year) : "")
        add(qsTr("Players"), playersText(g.players))
        if (facts && facts.rating > 0) add(qsTr("Players' rating"), qsTr("%1 / 100").arg(Math.round(facts.rating)))
        const h = (g.play_seconds || 0) / 3600
        add(qsTr("Your play time"), h > 0 ? Shelf.playTime(g.play_seconds) : qsTr("Not played yet"))
        if (g.last_played) add(qsTr("Last played"), agoText(g.last_played))
        if (facts) add(qsTr("Modes"), list(facts.game_modes))
        if (facts) add(qsTr("Age rating"), list(facts.age_ratings))
        if (g.hack && facts) add(qsTr("Made from"), facts.hack_of)
        add(qsTr("Regions"), (g.regions || "").split(",").map(x => regionName(x.trim())).filter(x => x).join(", "))
        add(qsTr("Languages"), gameLanguages.filter(l => l.version === g.rom_id).map(l => languageName(l.code)).join(", "))
        add(qsTr("Versions"), playable.length > 1 ? String(playable.length) : "")
        add(qsTr("File"), fmtSize(g.fs_size))
        add(qsTr("Emulator"), emulator)
        // Its compatibility here, and how Borne knows it.
        if (compat) add(qsTr("Compatibility"), Needs.compatLevel(compat.level))
        if (device) add(qsTr("Controller"), Devices.label(device, g.platform_slug))
        // This machine, and how it fares with the console's games.
        const p = performance
        if (p && p.machine) {
            const m = p.machine
            const verdict = p.level === "below" ? qsTr("too weak for these games") : p.level === "short" ? qsTr("the heaviest games may slow down")
                          : qsTr("runs these games well")
            add(qsTr("This computer"), verdict)
            add(qsTr("Processor"), m.cpu)
            add(qsTr("Graphics"), m.gpu)
            if (m.ram_gb > 0) add(qsTr("Memory"), qsTr("%1 GB").arg(m.ram_gb))
        }
        return out
    }

    // ---------- the buttons ----------
    // Play (or get the game) in white with its name, the other ways to get it in glass, then the
    // heart, the game's settings and its fact sheet as round buttons.
    readonly property var buttons: {
        const out = []
        for (const a of actions) {
            if (a.id === "fav") {
                out.push({ id: "fav", icon: "heart", filled: !!(game && game.favourite), label: a.label,
                           tip: game && game.favourite ? qsTr("In your favourites · A to remove it") : qsTr("Add to your favourites") })
                // To play, playing, finished, dropped: said here, shared with RomM.
                const at = game ? game.status : ""
                out.push({ id: "status", icon: at === "finished" ? "trophy" : at === "playing" ? "load" : "flag", filled: at === "todo", label: qsTr("Where you are with it"),
                           tip: at ? qsTr("%1 · A to change it").arg(Shelf.statusName(at)) : qsTr("To play, playing, finished…") })
            }
            else if (a.id === "settings") out.push({ id: "settings", icon: "settings", label: a.label,
                                                     tip: settingsLine ? qsTr("Game settings · %1").arg(settingsLine) : qsTr("Game settings") })
            else if (a.id === "states") out.push({ id: "states", icon: "save", label: a.label,
                                                   tip: qsTr("%n save state(s) on this device", "", saveStates.length) })
            else out.push({ id: a.id, icon: a.id === "play" || a.id === "continue" ? "play" : a.id === "download" ? "download" : a.id === "link" ? "link" : a.id === "cancel" ? "close" : a.id === "friend" ? "people" : "",
                            filled: a.id === "play" || a.id === "continue", label: a.label, text: a.label, primary: !!a.primary, disabled: !!a.disabled, tip: tipOf(a) })
        }
        // The game's manual, when RomM has one (read on screen, see ManualViewer).
        if (facts && facts.manual) out.push({ id: "manual", icon: "book", label: qsTr("Manual"), tip: qsTr("Read the manual") })
        // Its RetroAchievements, when RomM lists some (AchievementsView).
        if (facts && facts.achievements) out.push({ id: "achievements", icon: "trophy", label: qsTr("Achievements"),
                                                    tip: qsTr("%n achievement(s)", "", facts.achievements) })
        out.push({ id: "info", icon: "info", label: qsTr("Fact sheet"), tip: infoShown ? qsTr("Back to the summary") : qsTr("Fact sheet") })
        // A long row: the friend's button keeps its sign, its name under the row.
        const f = out.find(b => b.id === "friend")
        if (f && out.length > 6) { f.tip = f.text; f.text = "" }
        return out
    }
    function tipOf(a) {
        const g = game
        if (!g) return ""
        if (a.id === "play") {
            const h = (g.play_seconds || 0) / 3600
            return h > 0 ? qsTr("%1 played · last time %2").arg(Shelf.playTime(g.play_seconds))
                                                             .arg(agoText(g.last_played).toLowerCase())
                         : qsTr("Never played")
        }
        if (a.id === "link") return a.disabled ? streamError : qsTr("Nothing stored on this device")
        if (a.id === "continue" && resumeState.device !== null && resumeState.device !== undefined)
            return Shelf.leftOn(resumeState.device, resumeState.modified, Date.now()).replace(/^./, c => c.toUpperCase())
        if (a.id === "continue") return qsTr("Where you left off · %1").arg(agoText(resumeState.modified).toLowerCase())
        return stateText()
    }
    // The gallery: the screenshots (the video plays behind the page; X shows it in full screen).
    property bool videoShown: false       // the video plays behind the page (Main's background)
    readonly property bool hasVideo: trailers && trailerUrl !== ""
    readonly property int shotCount: facts ? Math.min(12, facts.screenshots || 0) : 0
    readonly property int galleryCount: shotCount
    function shotOf(k) { return k }
    // The footer's buttons (Main's footer shows them).
    readonly property var hints: {
        if (caseOpen && modelledCase)
            return [["RS", qsTr("Turn it"), "", "W A S D"], ["◀ ▶", qsTr("A quarter turn"), "right"], ["A", qsTr("As it came"), "a"], ["B", qsTr("Close"), "b"]]
        if (shotOpen) return [["◀ ▶", qsTr("Screenshots"), "right"], ["B", qsTr("Close"), "b"]]
        const h = []
        if (zone === "buttons") {
            const b = buttons[buttonIndex]
            if (b && !b.disabled) h.push(["A", b.label, "a"])
            if (galleryCount) h.push(["▼", qsTr("Screenshots"), "down"])
        } else {
            h.push(["A", qsTr("View"), "a"])
            h.push(["▲", qsTr("Actions"), "up"])
        }
        if (videoShown) h.push(["X", qsTr("Video"), "x"])
        h.push(["RS", qsTr("Turn the case"), "", "W A S D"])
        if (modelledCase) h.push(["LB RB", qsTr("Turn it over"), "", "Q E"])
        if (actions.some(x => x.id === "settings")) h.push(["Y", qsTr("Game settings"), "y"])
        h.push(["B", qsTr("Back"), "b"])
        return h
    }

    // ---------- input ----------
    function reset() {
        zone = "buttons"
        buttonIndex = 0
        galleryIndex = 0
        infoShown = false
        shotOpen = false
        sound = false
        tiltX = 0; tiltY = 0; keyTilt = ({})
        caseOpen = false; codeKeys = []; turned = false
    }
    // The case's tilt, -1 to 1 on each axis: the right stick, or W A S D (held); back to its
    // resting angle when let go.
    property real tiltX: 0
    property real tiltY: 0
    property real shownYaw: -20      // the case's angle on screen (caseSpring)
    property real shownPitch: 5
    property var keyTilt: ({})
    function stick(x, y) { tiltX = Math.max(-1, Math.min(1, x)); tiltY = Math.max(-1, Math.min(1, y)) }
    function tiltKey(k, down) {
        const t = Object.assign({}, keyTilt)
        t[k] = down
        keyTilt = t
        tiltX = (t.d ? 1 : 0) - (t.a ? 1 : 0)
        tiltY = (t.s ? 1 : 0) - (t.w ? 1 : 0)
    }
    // The Konami code (up up down down left right left right B A) opens the case and shows what
    // it holds; B or the code again closes it. Once up up down down is in, the presses that go on
    // with the code are kept from the page (no move to the rail, no Back, no Download).
    property bool caseOpen: false
    property var codeKeys: []
    readonly property var konami: ["up", "up", "down", "down", "left", "right", "left", "right", "b", "a"]
    // How far into the code a run of presses is.
    function codeAt(seq) {
        for (let n = Math.min(seq.length, konami.length); n > 0; n--)
            if (seq.slice(-n).every((x, i) => x === konami[i])) return n
        return 0
    }
    // Whether the secret code opens the case (off for now).
    property bool secrets: false
    function codeStep(a) {
        if (!secrets) return false
        const seq = codeKeys.concat([a]).slice(-konami.length)
        codeKeys = seq
        const k = codeAt(seq)
        if (k === konami.length) { codeKeys = []; caseOpen = !caseOpen; turned = false; return true }
        return k > 4
    }
    // On a keyboard, the code's own letters too: the arrows, then B and A (A, which also turns the
    // case, counts only as the code's last press).
    function codeKey(k) {
        if (!secrets) return false
        if (k === "b") { codeStep("b"); return true }
        if (k === "a" && codeAt(codeKeys) === konami.length - 1) { codeStep("a"); return true }
        return false
    }
    // The case turned over (LB / RB): its back.
    property bool turned: false
    readonly property bool modelledCase: box3d.modelled
    // Open: what it holds, large, turned every way: the stick or W A S D held (150° a second),
    // the arrows a quarter at a time; A puts it back as it came.
    property real showYaw: 0
    property real showPitch: 0
    Behavior on showYaw { enabled: page.tiltX === 0; NumberAnimation { duration: 350; easing.type: Easing.OutCubic } }
    Behavior on showPitch { enabled: page.tiltY === 0; NumberAnimation { duration: 350; easing.type: Easing.OutCubic } }
    FrameAnimation {
        running: page.caseOpen && (page.tiltX !== 0 || page.tiltY !== 0)
        onTriggered: {
            page.showYaw += page.tiltX * 150 * frameTime
            page.showPitch = Math.max(-89, Math.min(89, page.showPitch + page.tiltY * 150 * frameTime))
        }
    }
    onCaseOpenChanged: { showYaw = 0; showPitch = 0 }
    // Set by the window while a held button repeats.
    property bool repeating: false
    function handle(a) {
        if (codeStep(a)) return
        if (caseOpen && a === "b") { caseOpen = false; return }
        if (caseOpen) {
            if (a === "left") showYaw -= 45
            else if (a === "right") showYaw += 45
            else if (a === "up") showPitch = Math.max(-89, showPitch - 45)
            else if (a === "down") showPitch = Math.min(89, showPitch + 45)
            else if (a === "a") { showYaw = 0; showPitch = 0 }
            return
        }
        // Held down, it turns the case over once, not back and forth with each repeat.
        if ((a === "lb" || a === "rb") && !caseOpen) { if (!repeating) turned = !turned; return }
        if (shotOpen) {
            if (a === "b" || a === "a") shotOpen = false
            else if (a === "left" && galleryIndex > 0) galleryIndex--
            else if (a === "right" && galleryIndex < galleryCount - 1) galleryIndex++
            return
        }
        if (a === "b") { page.action("back", null); return }
        if (a === "y" && actions.some(x => x.id === "settings")) { page.action("settings", null); return }
        if (a === "x") { page.action("watch", null); return }
        if (zone === "buttons") {
            // Left of the first button: the rail.
            if (a === "left" && buttonIndex === 0) page.action("rail", null)
            else if (a === "left") buttonIndex = Math.max(0, buttonIndex - 1)
            else if (a === "right") buttonIndex = Math.min(buttons.length - 1, buttonIndex + 1)
            else if (a === "down" && galleryCount > 0) zone = "gallery"
            else if (a === "a") {
                const b = buttons[buttonIndex]
                if (!b || b.disabled) return
                if (b.id === "info") infoShown = !infoShown
                else page.action(b.id, null)
            }
        } else {
            if (a === "left") galleryIndex = Math.max(0, galleryIndex - 1)
            else if (a === "right") galleryIndex = Math.min(galleryCount - 1, galleryIndex + 1)
            else if (a === "up") zone = "buttons"
            else if (a === "a") shotOpen = true
        }
    }
    onButtonsChanged: buttonIndex = Math.min(buttonIndex, Math.max(0, buttons.length - 1))
    onGalleryCountChanged: { if (galleryIndex >= galleryCount) galleryIndex = Math.max(0, galleryCount - 1); if (!galleryCount && zone === "gallery") zone = "buttons" }
    readonly property real progress: game && game.dl_total > 0 ? Math.min(1, game.dl_received / game.dl_total) : 0

    // ---------- the page ----------
    Item {
        id: body
        anchors.fill: parent
        opacity: page.visible ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: 450 * page.theme.motion } }
        // Rising into place as it opens.
        transform: Translate { y: page.visible ? 0 : 40; Behavior on y { NumberAnimation { duration: 600 * page.theme.motion; easing.type: Easing.OutCubic } } }
        readonly property real leftX: 196
        readonly property real textW: Math.min(820, width * 0.46)

        // Where you are: the console's logo, where the game was opened from, its state.
        Row {
            id: head
            x: body.leftX; y: 112
            spacing: 16
            Item {
                anchors.verticalCenter: parent.verticalCenter
                width: logoImg.status === Image.Ready ? Math.min(160, logoImg.paintedWidth) : nameChip.width
                height: 30
                Image {
                    id: logoImg
                    height: 30; width: 160
                    visible: status === Image.Ready
                    source: page.consoleLogo
                    sourceSize.height: page.theme ? page.theme.px(30) : 96
                    fillMode: Image.PreserveAspectFit
                    horizontalAlignment: Image.AlignLeft
                    asynchronous: true
                    layer.enabled: visible
                    layer.textureSize: page.theme ? page.theme.tex(width, height) : Qt.size(0, 0)
                    layer.effect: MultiEffect { brightness: 1.0; saturation: -1.0 }
                }
                Text {
                    id: nameChip
                    visible: logoImg.status !== Image.Ready
                    anchors.verticalCenter: parent.verticalCenter
                    text: page.consoleName || (page.game ? page.game.platform_short : "")
                    color: "#ffffff"
                    font { family: page.theme.displayFont; pixelSize: 22; weight: Font.ExtraBold }
                }
            }
            Rectangle { visible: hackMark.visible; anchors.verticalCenter: parent.verticalCenter; width: 1.5; height: 22; color: Qt.rgba(1, 1, 1, 0.35) }
            Text {
                id: hackMark
                visible: !!page.game && page.game.hack
                anchors.verticalCenter: parent.verticalCenter
                text: page.facts && page.facts.hack_of ? qsTr("Hack of %1").arg(page.facts.hack_of) : qsTr("Hack")
                color: "#ffffff"
                font { family: page.theme.fontFamily; pixelSize: 17; weight: Font.ExtraBold }
            }
            // Where it was opened from, unless that is its console (already shown).
            readonly property bool crumbShown: page.crumb !== "" && page.crumb !== page.consoleName
                                               && page.crumb !== (page.game ? page.game.platform_short : "")
            // Its state, only while something happens (otherwise said under the buttons).
            readonly property bool stateShown: page.busy || (page.game && page.game.dl_state === "failed")
            Rectangle { visible: head.crumbShown; anchors.verticalCenter: parent.verticalCenter; width: 1.5; height: 22; color: Qt.rgba(1, 1, 1, 0.35) }
            Text {
                visible: head.crumbShown
                anchors.verticalCenter: parent.verticalCenter
                text: page.crumb
                color: Qt.rgba(1, 1, 1, 0.8)
                font { family: page.theme.fontFamily; pixelSize: 17; weight: Font.ExtraBold }
            }
            Rectangle { visible: head.stateShown; anchors.verticalCenter: parent.verticalCenter; width: 1.5; height: 22; color: Qt.rgba(1, 1, 1, 0.35) }
            Text {
                visible: head.stateShown
                anchors.verticalCenter: parent.verticalCenter
                text: page.stateText()
                color: page.game && page.game.dl_state === "failed" ? page.theme.badSoft : Qt.rgba(1, 1, 1, 0.8)
                font { family: page.theme.fontFamily; pixelSize: 17; weight: Font.Bold }
            }
            Rectangle {
                visible: page.busy
                anchors.verticalCenter: parent.verticalCenter
                width: 140; height: 6; radius: 3
                color: Qt.rgba(1, 1, 1, 0.2)
                Rectangle {
                    height: parent.height; radius: 3; color: page.theme.fg
                    width: parent.width * page.progress
                    Behavior on width { NumberAnimation { duration: 300 } }
                }
            }
        }

        // ---------- the name, a few lines, what you can do ----------
        Column {
            id: textCol
            x: body.leftX; y: 170
            width: body.textW
            spacing: 18
            // Everything above the gallery: the summary gets the lines left.
            readonly property real room: (page.galleryCount > 0 ? 760 : 940) - y
            Text {
                id: titleText
                width: parent.width
                text: page.game ? page.game.name : ""
                wrapMode: Text.WordWrap
                maximumLineCount: 2
                elide: Text.ElideRight
                lineHeight: 0.95
                color: page.theme.fg
                font { family: page.theme.displayFont; pixelSize: page.game && page.game.name.length > 24 ? 60 : 78; weight: Font.ExtraBold; letterSpacing: -2.5 }
            }
            Text {
                id: summary
                visible: !page.infoShown
                width: parent.width
                text: page.longSummary || qsTr("No summary for this game yet.")
                wrapMode: Text.WordWrap
                readonly property real others: titleText.height + factLines.height + (note.visible ? note.height + textCol.spacing : 0) + btnRow.height + 3 * textCol.spacing + 10
                maximumLineCount: Math.max(1, Math.min(5, Math.floor((textCol.room - others) / 29)))
                elide: Text.ElideRight
                lineHeight: 1.4
                color: Qt.rgba(1, 1, 1, 0.9)
                font { family: page.theme.fontFamily; pixelSize: 19 }
            }
            Column {
                id: factLines
                visible: !page.infoShown
                spacing: 4
                Repeater {
                    model: {
                        const g = page.game, f = page.facts
                        if (!g) return []
                        const out = []
                        if (f && f.companies && f.companies.length) out.push([qsTr("Studio:"), f.companies[0]])
                        const bits = []
                        if (g.players) bits.push(page.playersText(g.players))
                        if (f && f.rating > 0) bits.push(qsTr("rated %1").arg(Math.round(f.rating)))
                        if (g.year > 0) out.push([qsTr("Released:"), [String(g.year)].concat(bits).join(" · ")])
                        else if (bits.length) out.push([qsTr("Players:"), bits.join(" · ")])
                        return out
                    }
                    Text {
                        required property var modelData
                        text: "<b>" + page.esc(modelData[0]) + "</b> " + page.esc(modelData[1])
                        textFormat: Text.StyledText
                        color: Qt.rgba(1, 1, 1, 0.85)
                        font { family: page.theme.fontFamily; pixelSize: 17; weight: Font.DemiBold }
                    }
                }
            }
            // The fact sheet, in the summary's place.
            Grid {
                id: factGrid
                visible: page.infoShown
                width: parent.width
                columns: 2
                columnSpacing: 34
                Repeater {
                    model: page.factRows.slice(0, 2 * Math.max(3, Math.floor((textCol.room - titleText.height - btnRow.height - 60) / 40)))
                    Item {
                        id: entry
                        required property var modelData
                        width: (factGrid.width - factGrid.columnSpacing) / 2
                        height: 40
                        Text {
                            id: fk
                            anchors.verticalCenter: parent.verticalCenter
                            text: entry.modelData.k
                            color: Qt.rgba(1, 1, 1, 0.7)
                            font { family: page.theme.fontFamily; pixelSize: 16; weight: Font.DemiBold }
                        }
                        Text {
                            anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                            width: parent.width - fk.implicitWidth - 14
                            horizontalAlignment: Text.AlignRight
                            elide: Text.ElideRight
                            text: entry.modelData.v
                            color: page.theme.fg
                            font { family: page.theme.fontFamily; pixelSize: 16; weight: Font.ExtraBold }
                        }
                        Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Qt.rgba(1, 1, 1, 0.14) }
                    }
                }
            }
            // What to know before playing: what is missing here, the file's note, the controller.
            Rectangle {
                id: note
                readonly property string text: {
                    if (page.fileNote && !page.fileNote.ok) return "⚠ " + CoreText.tr(page.fileNote.text)
                    if (page.space) return "⚠ " + qsTr("Not enough room on the disk to download it: %1 needed, %2 free.")
                                                     .arg(page.fmtSize(page.space.need)).arg(page.fmtSize(page.space.free))
                    const perf = Needs.performance(page.performance, page.consoleName)
                    if (perf) return (page.performance.level === "below" ? "⚠ " : "") + perf
                    // A known issue of Borne's rules, or the problem the player reported here.
                    const issue = page.compat ? page.compat.items.find(i => i.code === "rule" || (i.code === "report" && i.level === "known_issue")) : null
                    if (issue) return (issue.level === "documented" ? "" : "⚠ ") + Needs.compatText(issue)
                    if (page.deviceWanted !== "" && page.device === page.deviceWanted)
                        return Devices.wantedNote(page.deviceWanted, page.game ? page.game.platform_slug : "")
                    return ""
                }
                visible: text !== "" && !page.infoShown
                width: Math.min(parent.width, noteText.implicitWidth + 36)
                height: noteText.height + 22
                radius: 14
                color: Qt.rgba(0, 0, 0, 0.45)
                border { width: 1; color: Qt.rgba(1, 1, 1, 0.16) }
                Text {
                    id: noteText
                    x: 18; y: 11
                    width: Math.min(textCol.width - 36, implicitWidth)
                    wrapMode: Text.WordWrap
                    maximumLineCount: 3
                    elide: Text.ElideRight
                    text: note.text
                    color: page.theme.fg
                    font { family: page.theme.fontFamily; pixelSize: 16; weight: Font.Bold }
                }
            }
            // The buttons.
            Item { width: 1; height: 4 }
            Row {
                id: btnRow
                // Wide enough for the focused one's ring and growth to stay off its neighbours;
                // smaller as a whole rather than under the box.
                spacing: page.buttons.length > 8 ? 18 : 26
                scale: Math.min(1, 940 / Math.max(1, implicitWidth))
                transformOrigin: Item.Left
                Repeater {
                    model: page.buttons
                    Item {
                        id: bt
                        required property var modelData
                        required property int index
                        readonly property bool on: page.zone === "buttons" && page.buttonIndex === index && !page.shotOpen && !page.railFocused
                        readonly property bool labelled: !!modelData.text
                        readonly property bool primary: !!modelData.primary
                        width: labelled ? btnLabel.implicitWidth + (modelData.icon ? 30 : 0) + 64 : 64
                        height: 64
                        scale: on ? 1.05 : 1
                        Behavior on scale { NumberAnimation { duration: 250 * page.theme.motion; easing.type: Easing.OutCubic } }
                        opacity: modelData.disabled ? 0.45 : 1
                        Accessible.role: Accessible.Button
                        Accessible.name: modelData.label
                        Rectangle {
                            visible: bt.on
                            anchors { fill: parent; margins: -7 }
                            radius: height / 2
                            color: "transparent"
                            border { width: 3; color: page.theme.fg }
                        }
                        Rectangle {
                            anchors.fill: parent
                            radius: height / 2
                            color: bt.primary || bt.on ? page.theme.fg : Qt.rgba(1, 1, 1, 0.18)
                            border { width: bt.primary || bt.on ? 0 : 1; color: Qt.rgba(1, 1, 1, 0.2) }
                            Behavior on color { ColorAnimation { duration: 200 * page.theme.motion } }
                        }
                        Row {
                            anchors.centerIn: parent
                            spacing: 10
                            Icon {
                                visible: bt.modelData.icon !== ""
                                anchors.verticalCenter: parent.verticalCenter
                                name: bt.modelData.icon
                                size: bt.labelled ? 20 : 24
                                filled: !!bt.modelData.filled
                                stroke: 2.2
                                color: bt.primary || bt.on ? "#121216" : page.theme.fg
                            }
                            Text {
                                id: btnLabel
                                visible: bt.labelled
                                anchors.verticalCenter: parent.verticalCenter
                                text: bt.modelData.text || ""
                                color: bt.primary || bt.on ? "#121216" : page.theme.fg
                                font { family: page.theme.fontFamily; pixelSize: 19; weight: Font.ExtraBold }
                            }
                        }
                    }
                }
            }
            // Continue focused: the picture of where the player left off.
            Image {
                readonly property bool wanted: page.zone === "buttons" && !!page.buttons[page.buttonIndex] && page.buttons[page.buttonIndex].id === "continue"
                                               && !!page.resumeState && page.resumeState.picture && page.apiBase !== ""
                visible: wanted && status === Image.Ready
                width: 240; height: visible ? 180 : 0
                fillMode: Image.PreserveAspectFit
                horizontalAlignment: Image.AlignLeft
                asynchronous: true
                source: wanted ? page.apiBase + "/api/v1/games/" + page.game.rom_id + "/states/" + encodeURIComponent(page.resumeState.name)
                                 + "/picture?v=" + page.resumeState.modified : ""
            }
            Text {
                width: parent.width
                elide: Text.ElideRight
                text: page.zone === "buttons" ? (page.buttons[page.buttonIndex] ? page.buttons[page.buttonIndex].tip : "")
                    : qsTr("Screenshot %1 of %2 · A to see it in large").arg(page.shotOf(page.galleryIndex) + 1).arg(page.shotCount)
                color: Qt.rgba(1, 1, 1, 0.75)
                font { family: page.theme.fontFamily; pixelSize: 16; weight: Font.Bold }
            }
        }

        // Under the case opened over the page: the page dimmed.
        Rectangle {
            anchors.fill: parent
            z: 19
            color: "#000000"
            opacity: caseArea.wide ? 0.85 : 0
            visible: opacity > 0.01
            Behavior on opacity { NumberAnimation { duration: 600 * page.theme.motion } }
        }
        // ---------- the case, in 3D ----------
        Item {
            id: caseArea
            // The page faded out (its video in full screen): nothing is drawn, nor turns, under it.
            visible: page.opacity > 0
            // Open (the secret code): over the whole page, the page dimmed under it.
            readonly property bool wide: page.caseOpen && box3d.modelled
            x: wide ? 0 : body.leftX + body.textW + 40
            y: wide ? 0 : page.galleryCount > 0 ? 120 : 210
            width: wide ? body.width : body.width - (body.leftX + body.textW + 40) - 100
            // One size closed, whether there are screenshots or not (they are known a moment after the
            // page opens): only its place changes, never the picture it is drawn in.
            height: wide ? body.height - 90 : 640
            z: wide ? 20 : 0
            Behavior on x { NumberAnimation { duration: 700 * page.theme.motion; easing.type: Easing.InOutCubic } }
            Behavior on y { NumberAnimation { duration: 700 * page.theme.motion; easing.type: Easing.InOutCubic } }
            Behavior on width { NumberAnimation { duration: 700 * page.theme.motion; easing.type: Easing.InOutCubic } }
            Behavior on height { NumberAnimation { duration: 700 * page.theme.motion; easing.type: Easing.InOutCubic } }
            // Floating a little.
            property real bob
            SequentialAnimation on bob {
                loops: Animation.Infinite
                running: caseArea.visible && page.visible && !page.paused && page.theme.motion > 0.5 && page.theme.live
                NumberAnimation { from: 0; to: -8; duration: 3200; easing.type: Easing.InOutSine }
                NumberAnimation { from: -8; to: 0; duration: 3200; easing.type: Easing.InOutSine }
            }
            // The light it casts behind it, in its own colours: it stands out of the dark room.
            Item {
                anchors.centerIn: parent
                width: box3d.item ? box3d.item.shownW : 0
                height: box3d.item ? box3d.item.shownH : 0
                opacity: caseArea.wide ? 0 : 0.85
                Behavior on opacity { NumberAnimation { duration: 500 * page.theme.motion } }
                FocusGlow {
                    on: caseArea.visible && !!page.game && parent.width > 0 && (!box3d.modelled || box3d.item.shown)
                    ring: false
                    tint: page.tint
                    motion: page.theme.motion
                    source: page.game ? page.game.cover : ""
                }
            }
            // The case modelled in 3D (Case3D, Qt Quick 3D); where Qt Quick 3D is missing, the
            // case drawn with Qt Quick alone (Box3D).
            Loader {
                id: box3d
                anchors.fill: parent
                source: "Case3D.qml"
                onStatusChanged: if (status === Loader.Error && modelled) source = "Box3D.qml"
                readonly property bool modelled: source.toString().indexOf("Case3D") >= 0
                // The drawn case floats whole; the modelled one rises above its reflection (lift).
                transform: Translate { y: box3d.modelled ? 0 : caseArea.bob }
            }
            Binding { target: box3d.item; property: "theme"; value: page.theme; when: box3d.item !== null }
            Binding { target: box3d.item; property: "game"; value: page.game; when: box3d.item !== null }
            Binding { target: box3d.item; property: "boxH"; value: Math.min(620, caseArea.height - 40); when: box3d.item !== null }
            // At rest a little turned; the stick or W A S D turn it up to 30° more, followed frame
            // by frame (caseSpring) rather than by an animation restarted at each move.
            Binding { target: box3d.item; property: "yaw"; value: page.shownYaw; when: box3d.item !== null }
            Binding { target: box3d.item; property: "pitch"; value: page.shownPitch; when: box3d.item !== null }
            Binding { target: box3d.item; property: "lift"; value: -caseArea.bob * 0.5; when: box3d.item !== null && box3d.modelled }
            Binding { target: box3d.item; property: "open"; value: page.caseOpen; when: box3d.item !== null && box3d.modelled }
            Binding { target: box3d.item; property: "turned"; value: page.turned; when: box3d.item !== null && box3d.modelled }
            Binding { target: box3d.item; property: "showYaw"; value: page.showYaw; when: box3d.item !== null && box3d.modelled }
            Binding { target: box3d.item; property: "showPitch"; value: page.showPitch; when: box3d.item !== null && box3d.modelled }
            // A spring towards the stick's angle, every frame: smooth however often the stick
            // reports, and still once it is reached.
            FrameAnimation {
                id: caseSpring
                readonly property real toYaw: -20 + page.tiltX * 30
                readonly property real toPitch: 5 + page.tiltY * 30
                running: page.visible && (Math.abs(toYaw - page.shownYaw) > 0.02 || Math.abs(toPitch - page.shownPitch) > 0.02)
                onTriggered: {
                    const k = 1 - Math.exp(-Math.min(frameTime, 0.05) * 9 / Math.max(0.4, page.theme ? page.theme.motion : 1))
                    page.shownYaw += (toYaw - page.shownYaw) * k
                    page.shownPitch += (toPitch - page.shownPitch) * k
                }
            }
        }

        // ---------- the screenshots ----------
        Item {
            visible: page.galleryCount > 0
            x: body.leftX - 24; y: 766
            width: body.width - x - 90; height: 214
            Text {
                x: 24
                text: qsTr("Screenshots")
                color: Qt.rgba(1, 1, 1, 0.8)
                font { family: page.theme.fontFamily; pixelSize: 18; weight: Font.ExtraBold }
            }
            // A margin round it, so the selected one's light is never cut in a rectangle.
            Item {
                id: shots
                readonly property real pad: 60
                x: -pad; y: 26 - pad
                width: parent.width + pad; height: 188 + 2 * pad
                clip: page.galleryCount * 278 > parent.width - 24
                Row {
                    x: shots.pad + 24 - Math.max(0, (page.galleryIndex + 1) * 278 - (shots.width - shots.pad - 60))
                    y: shots.pad + 22
                    spacing: 22
                    Behavior on x { NumberAnimation { duration: 400 * page.theme.motion; easing.type: Easing.OutCubic } }
                    Repeater {
                        model: page.galleryCount
                        Item {
                            id: ga
                            required property int index
                            readonly property bool on: page.zone === "gallery" && page.galleryIndex === index && !page.shotOpen
                            width: 256; height: 144
                            scale: on ? 1.04 : 1
                            z: on ? 2 : 1
                            Behavior on scale { NumberAnimation { duration: 250 * page.theme.motion; easing.type: Easing.OutCubic } }
                            Accessible.role: Accessible.Button
                            Accessible.name: qsTr("Screenshot %1").arg(index + 1)
                            FocusGlow { on: ga.on; tint: page.tint; ringColor: page.theme.fg; radius: 10; gap: 8; line: 4; motion: page.theme.motion }
                            Item {
                                anchors.fill: parent
                                layer.enabled: true
                                layer.textureSize: page.theme ? page.theme.tex(width, height) : Qt.size(0, 0)
                                layer.effect: MultiEffect { maskEnabled: true; maskSource: gaMask; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
                                Rectangle { anchors.fill: parent; color: Qt.rgba(1, 1, 1, 0.08) }
                                Image {
                                    anchors.fill: parent
                                    source: page.game ? page.shotBase + ga.index : ""
                                    sourceSize: page.theme ? Qt.size(page.theme.px(256, 1280), page.theme.px(144, 720)) : Qt.size(512, 288)
                                    fillMode: Image.PreserveAspectCrop
                                    asynchronous: true
                                }
                                Shine { active: ga.on; motion: page.theme.motion; strength: 0.2 }
                            }
                            Rectangle { id: gaMask; anchors.fill: parent; radius: 10; visible: false; layer.textureSize: page.theme ? page.theme.tex(width, height) : Qt.size(0, 0); layer.enabled: true }
                        }
                    }
                }
            }
        }
    }

    // ---------- a screenshot in large ----------
    Rectangle {
        anchors.fill: parent
        color: Qt.rgba(0.024, 0.02, 0.022, 0.975)
        opacity: page.shotOpen ? 1 : 0
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 300 * page.theme.motion } }
        Image {
            id: bigShot
            anchors { fill: parent; leftMargin: 160; rightMargin: 120; topMargin: 110; bottomMargin: 130 }
            layer.enabled: status === Image.Ready
            layer.textureSize: page.theme ? page.theme.tex(width, height) : Qt.size(0, 0)
            layer.effect: MultiEffect { maskEnabled: true; maskSource: bigMask; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
            source: page.shotOpen && page.shotOf(page.galleryIndex) >= 0 ? page.shotBase + page.shotOf(page.galleryIndex) : ""
            fillMode: Image.PreserveAspectFit
            asynchronous: true
            sourceSize.width: 1600
        }
        // Rounded like the rest, on the picture itself (it keeps its proportions).
        Item {
            id: bigMask
            anchors.fill: bigShot
            visible: false
            layer.enabled: true
            layer.textureSize: page.theme ? page.theme.tex(width, height) : Qt.size(0, 0)
            Rectangle { anchors.centerIn: parent; width: bigShot.paintedWidth; height: bigShot.paintedHeight; radius: 22 }
        }
    }
}
