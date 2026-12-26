pragma ComponentBehavior: Bound
// Settings: sections on the left, their rows on the right, gathered under group titles.
// Overview first (what needs attention, each a step away), then one page per console with
// everything about it (emulator, its options for all its games, picture, system files), then the
// rest by topic. A game can still have its own settings, from its page.
// Gamepad: up/down moves in the focused column (group titles are skipped), right enters a section,
// left goes back to the sections, left/right inside a row of choices, A to choose or open, B back.
import QtQuick
import QtQuick.Effects
import "CoreText.js" as CoreText
import "Display.js" as Display
import "EmuOptions.js" as EmuOptions
import "Controls.js" as Controls
import "ConsoleNeeds.js" as Needs
import Borne.Theme

Item {
    id: page
    property Theme theme
    property var settings: null          // GET /api/v1/settings
    property var status: null            // GET /api/v1/status
    property bool secrets: false         // the secret codes are on (the window's switch)
    property bool parentCodeSet: false   // GET /api/v1/parent-code
    property var raAccount: null         // GET /api/v1/retroachievements: {user, hardcore}
    // The active profile's limits when it is a child's (kids.rs).
    readonly property var kid: status && status.active_profile ? status.active_profile.kid : null
    // The interface's languages, each in its own name (ui/i18n/<code>.json).
    readonly property var uiLanguages: [["en", "English"], ["fr", "Français"], ["es", "Español"], ["it", "Italiano"], ["de", "Deutsch"],
                                        ["pt", "Português"], ["ja", "日本語"], ["zh", "中文（简体）"]]
    // The languages games can be set to (library.rs EMU_LANGUAGES), by their own name.
    readonly property var gameLanguages: [["en", "English"], ["fr", "Français"], ["de", "Deutsch"], ["es", "Español"], ["it", "Italiano"],
                                          ["pt", "Português"], ["nl", "Nederlands"], ["ja", "日本語"], ["ko", "한국어"], ["zh", "中文"],
                                          ["ru", "Русский"], ["pl", "Polski"], ["sv", "Svenska"], ["da", "Dansk"], ["no", "Norsk"], ["fi", "Suomi"]]
    property QtObject prefs: null        // the interface's own preferences (Main.qml, prefs)
    property string version: ""
    property string apiBase: ""          // the core's address, for the pictures shown as choices
    property var reportPaths: []

    signal action(string id, var payload)

    property int section: 0
    property bool inRows: false
    property int row: 0
    property var cols: ({})

    // A console's own page (Consoles section): its slug, and what is fetched for it.
    property string consoleSlug: ""
    property var consoleDisplay: null    // GET /api/v1/display?console=…
    property var consoleOpts: null       // GET /api/v1/emulators/<program>/options
    property var controlsAll: null       // GET /api/v1/controls
    property var consoleControls: null   // GET /api/v1/consoles/<slug>/controls (the console open)
    property var steam: null             // GET /api/v1/steam
    property int consoleRow: 0           // the list's row to come back to

    readonly property var upd: settings && settings.update ? settings.update : null
    readonly property var updState: upd && upd.update ? upd.update : null
    readonly property bool streamAvailable: settings ? settings.stream.available : false
    readonly property string installMode: settings ? settings.install_mode : "download"

    // The system files' names (Borne's list, in English) in the interface's language.
    function fileName(n) {
        const t = {
            "DS ARM7 BIOS": qsTr("DS ARM7 BIOS"), "DS ARM9 BIOS": qsTr("DS ARM9 BIOS"), "DS firmware": qsTr("DS firmware"),
            "Game Boy Advance BIOS": qsTr("Game Boy Advance BIOS"), "Mega-CD / Sega CD BIOS": qsTr("Mega-CD / Sega CD BIOS"),
            "PS3 firmware (PS3UPDAT.PUP)": qsTr("PS3 firmware (PS3UPDAT.PUP)"), "PS4 system modules (.sprx)": qsTr("PS4 system modules (.sprx)"),
            "PlayStation 2 BIOS": qsTr("PlayStation 2 BIOS"), "PlayStation BIOS": qsTr("PlayStation BIOS"), "Saturn BIOS": qsTr("Saturn BIOS"),
            "Switch firmware (archive of .nca files)": qsTr("Switch firmware (archive of .nca files)"),
            "Switch keys (prod.keys)": qsTr("Switch keys (prod.keys)"), "Switch title keys (title.keys)": qsTr("Switch title keys (title.keys)")
        }
        return t[n] || n
    }
    function fmtSize(b) {
        return b >= 1073741824 ? qsTr("%1 GB").arg(Number(b / 1073741824).toLocaleString(Qt.locale(), "f", 1))
             : b >= 1048576 ? qsTr("%1 MB").arg(Math.round(b / 1048576)) : qsTr("%1 KB").arg(Math.max(1, Math.round(b / 1024)))
    }
    function onOff(v) { return [{ id: "on", label: qsTr("On") }, { id: "off", label: qsTr("Off") }] }
    function group(t) { return { id: "group:" + t, kind: "header", title: t, items: [] } }
    // A row setting one of the interface's preferences: key, choices [[value, label]…].
    function pref(key, title, desc, choices) {
        const v = prefs ? prefs[key] : undefined
        return { id: "pref:" + key, kind: "chips", title: title, desc: desc, selected: String(v),
                 items: choices.map(c => ({ id: String(c[0]), label: c[1], value: c[0] })) }
    }
    function secs(n) { return n >= 60 ? qsTr("%1 min").arg(n / 60) : qsTr("%1 s").arg(n) }
    // The library: the consoles' order, the clock, the videos.
    function libraryRows() {
        const on = [[true, qsTr("On")], [false, qsTr("Off")]]
        const rows = [
            group(qsTr("Home")),
            pref("consoleOrder", qsTr("Order of the consoles"), qsTr("In the collections and the Store (also with Y); your own order: LT and RT on a console of the Store"),
                 [["played", qsTr("Most played")], ["count", qsTr("Most games")], ["year", qsTr("Release date")], ["name", qsTr("Name")], ["maker", qsTr("Maker, then release")], ["maker-name", qsTr("Maker, then name")], ["custom", qsTr("Your order")]]),
            pref("background", qsTr("Background"), qsTr("Behind the home and the game pages"),
                 [["lights", qsTr("Lights in the console's colour")], ["art", qsTr("The game's art")]]),
            pref("showClock", qsTr("Clock"), qsTr("The time at the top of the library"), [[true, qsTr("Shown")], [false, qsTr("Hidden")]]),
            group(qsTr("Videos")),
            pref("bgVideo", qsTr("Video behind the library"), qsTr("The selected game's video plays by itself, muted, behind the covers"), on),
            pref("attractDelay", qsTr("Video in full screen"), qsTr("Without a press for this long, the page fades out and leaves the game's video, with its sound on a game's page"),
                 [[5, secs(5)], [15, secs(15)], [30, secs(30)], [60, secs(60)], [0, qsTr("Never")]]),
            pref("pageVideo", qsTr("Videos on the game page"), qsTr("A game's trailer starts on its page after a moment"), on),
            hdVideosRow()
        ]
        return rows
    }
    // Trailers from YouTube in place of coarse videos (core/src/hdvideo.rs): off until chosen.
    function hdVideosRow() {
        const v = settings && settings.hd_videos ? settings.hd_videos : null
        const on = !!(v && v.on && !v.error)
        const desc = v && v.error ? CoreText.tr(v.error)
                   : on && v.state === "preparing" ? qsTr("Getting ready: the programs it needs are being downloaded…")
                   : on && v.state ? qsTr("Not ready: %1").arg(CoreText.tr(v.state))
                   : qsTr("When a game's video is coarse, its trailer is taken from YouTube, up to 1080p, the first time you open its page. YouTube's terms do not allow downloading its videos: this is your choice.")
        return { id: "hdvideos", kind: "chips", title: qsTr("Videos in HD"), desc: desc, selected: on ? "on" : "off",
                 items: v && v.error ? onOff().filter(x => x.id === "off") : onOff() }
    }
    function languageRows() {
        return [
            pref("language", qsTr("Interface"), qsTr("Borne's menus, and the games' titles and summaries"),
                 [["auto", qsTr("As the system")]].concat(page.uiLanguages)),
            pref("gameLanguage", qsTr("Games"), qsTr("The version launched and the language set in the emulator, when the game has it"),
                 [["auto", qsTr("As the interface")]].concat(page.gameLanguages)),
            note("lang-game", qsTr("One game in another version or language: open its page, then Y (Game settings) → Version and language."))
        ]
    }
    function screenRows() {
        const on = [[true, qsTr("On")], [false, qsTr("Off")]]
        const rows = [
            group(qsTr("Screen")),
            pref("uiScale", qsTr("Interface size"), qsTr("Larger text and covers, for a screen seen from afar"),
                 [[100, "100 %"], [115, "115 %"], [130, "130 %"], [145, "145 %"]]),
            pref("motion", qsTr("Animations"), qsTr("Reduced: shorter movements and fades"), [["normal", qsTr("Normal")], ["reduced", qsTr("Reduced")]]),
            group(qsTr("Sound")),
            pref("sounds", qsTr("Interface sounds"), qsTr("Short, quiet sounds when moving and choosing"), on),
            pref("soundVolume", qsTr("Volume"), qsTr("Of the interface sounds only, not of the games"),
                 [["low", qsTr("Low")], ["medium", qsTr("Medium")], ["high", qsTr("High")]])
        ]
        return rows.filter(r => !(prefs && !prefs.sounds && r.id === "pref:soundVolume"))
    }

    readonly property string updateText: {
        if (!upd) return ""
        const st = updState ? updState.state : "idle"
        // The core says why in English; the known reasons are said in the interface's language.
        const reasons = {
            "this copy was built locally; updates come with the builds published on GitHub": qsTr("this copy was built locally; updates come with the builds published on GitHub"),
            "macOS runs Borne from a temporary read-only copy: move Borne.app to Applications and open it again": qsTr("macOS runs Borne from a temporary read-only copy: move Borne.app to Applications and open it again"),
            "installed with Flatpak: update it with Flatpak": qsTr("installed with Flatpak: update it with Flatpak"),
            "installation folder not recognized": qsTr("installation folder not recognized")
        }
        const why = upd.unsupported ? (reasons[upd.unsupported] || upd.unsupported.replace(/ is not writable$/, qsTr(" is not writable"))) : ""
        const manual = upd.unsupported ? qsTr("Borne cannot install it itself here (%1): download it from GitHub.").arg(why) : ""
        if (st === "available") {
            const v = updState.available
            const newer = v.build > upd.current.build
            const what = !updState.size ? "" : updState.parts && updState.parts.length
                ? " " + qsTr("Only what changed is downloaded: %1.").arg(page.fmtSize(updState.size))
                : " " + qsTr("Download: %1.").arg(page.fmtSize(updState.size))
            return (newer ? qsTr("Version %1 is available.").arg(v.version) : qsTr("Latest build of this channel: %1 (the one installed).").arg(v.version)) + what + (manual ? " " + manual : "")
        }
        if (st === "downloading") return qsTr("Downloading the update… %1 of %2").arg(page.fmtSize(updState.received)).arg(page.fmtSize(updState.total))
        if (st === "ready") return qsTr("Downloaded and verified. Borne restarts to install it.")
        if (st === "checking") return qsTr("Checking…")
        if (st === "uptodate") return qsTr("Borne is up to date: version %1 is the latest of this channel.").arg(upd.current.version)
                                      + (updState.checked_at ? " " + qsTr("Checked at %1.").arg(new Date(updState.checked_at * 1000).toLocaleTimeString(Qt.locale(), "HH:mm")) : "")
        if (st === "error") return qsTr("Update failed: %1").arg(CoreText.tr(updState.error || ""))
        return manual || qsTr("Not checked yet: Borne looks by itself shortly after it starts, or press Check now.")
    }
    readonly property var ss: settings && settings.screenscraper ? settings.screenscraper : null
    readonly property var emus: settings && settings.emulators ? settings.emulators : null
    function emuTaskText(id) {
        const t = emus ? emus.task : null
        if (!t || t.id !== id) return ""
        if (t.running) {
            if (t.step === "download" && t.total > 0) return qsTr("Downloading… %1%").arg(Math.round(100 * t.received / t.total))
            if (t.step === "core") return qsTr("Adding the %1 core…").arg(t.core)
            if (t.step === "unpack") return qsTr("Installing…")
            return qsTr("Preparing…")
        }
        if (t.error) return qsTr("Installation failed: %1").arg(CoreText.tr(t.error))
        const d = t.done
        if (d && d.what === "uptodate") return qsTr("Already up to date: version %1 is the latest").arg(d.version)
        if (d && d.what === "updated") return d.version === "flatpak" ? qsTr("Updated with Flathub") : qsTr("Updated to version %1").arg(d.version)
        if (d && d.what === "installed") return d.version === "flatpak" ? qsTr("Installed from Flathub") : qsTr("Installed: version %1").arg(d.version)
        return ""
    }
    function programText(p) {
        const t = emuTaskText(p.id)
        if (t) return t
        if (p.managed) return p.version === "flatpak" ? qsTr("Installed by Borne (Flathub), kept up to date") : qsTr("Version %1, installed by Borne and kept up to date").arg(p.version)
        if (p.found) return qsTr("Found: %1").arg(p.found)
        if (p.user_provided) return qsTr("Not found: choose its program (Borne does not download it)")
        return qsTr("Downloaded by Borne when a console needs it")
    }
    function programButtons(p) {
        const busy = !!(emus && emus.task && emus.task.running)
        const b = []
        const mine = busy && emus.task.id === p.id
        if (p.installable) b.push({ id: "emu-install:" + p.id, label: mine ? (p.managed ? qsTr("Updating…") : qsTr("Installing…")) : p.managed ? qsTr("Update now") : qsTr("Install"), primary: !p.found, disabled: busy })
        if (p.user_provided || p.user_path) b.push({ id: "emu-path:" + p.id, label: p.user_path ? qsTr("Change program") : qsTr("Choose program"), primary: !p.found && !p.installable })
        if (p.user_path) b.push({ id: "emu-forget:" + p.id, label: qsTr("Forget this program") })
        return b
    }
    // ---------- consoles ----------
    readonly property var consoles: emus ? emus.consoles : []
    function consoleOf(slug) { return consoles.find(c => c.slug === slug) || null }
    function chosenOf(c) { return c ? (c.choices.find(x => x.id === c.chosen) || null) : null }
    function programOf(id) { return emus ? (emus.programs.find(p => p.id === id) || null) : null }
    function sysOf(slug) { return sysFiles ? (sysFiles.consoles.find(c => c.slug === slug) || null) : null }
    // What a console still needs: [{text, tone}] ("bad": its games cannot start; "info": done by itself).
    function consoleIssues(c) {
        const out = []
        if (!c.choices.length) { out.push({ text: c.known ? qsTr("Borne has no emulator for these games: add yours below") : qsTr("Not supported by Borne yet"), tone: "info" }); return out }
        if (!c.available) out.push({ text: qsTr("No build of its emulator for this computer"), tone: "bad" })
        const ch = chosenOf(c), p = ch ? programOf(ch.program) : null
        if (ch && !ch.ready && p) {
            if (p.installable && emus.auto_update) out.push({ text: qsTr("%1 is installed by Borne at the first game").arg(p.name), tone: "info" })
            else if (p.installable) out.push({ text: qsTr("%1 is not installed").arg(p.name), tone: "bad" })
            else out.push({ text: qsTr("%1 not found: choose its program").arg(p.name), tone: "bad" })
        }
        const sf = sysOf(c.slug)
        if (sf) sf.items.filter(i => i.required && !i.valid).forEach(i => out.push({ text: qsTr("Missing: %1").arg(fileName(i.name)), tone: "bad" }))
        return out
    }
    function consoleLine(c) {
        const ch = chosenOf(c), p = ch ? programOf(ch.program) : null
        const parts = []
        if (ch) parts.push(ch.name + (p && p.managed && p.version && p.version !== "flatpak" ? " " + p.version : ""))
        const sf = sysOf(c.slug)
        if (sf && sf.items.length) {
            const req = sf.items.filter(i => i.required)
            parts.push(req.every(i => i.valid) ? qsTr("system files ready") : qsTr("%n system file(s) missing", "", req.filter(i => !i.valid).length))
        }
        return parts.join(" · ")
    }
    readonly property var attention: {
        const out = []
        consoles.forEach(c => consoleIssues(c).filter(i => i.tone === "bad").forEach(i =>
            out.push({ id: "go:console:" + c.slug, title: c.name, desc: i.text, badge: qsTr("To fix"), tone: "bad" })))
        const t = emus ? emus.task : null
        if (t && !t.running && t.error) out.push({ id: "emu-dismiss", title: qsTr("Installing %1 failed").arg(t.name || t.id), desc: CoreText.tr(t.error) + " · " + qsTr("Press to put this notice away"), badge: qsTr("Failed"), tone: "bad" })
        if (status && status.server_url && !status.online) out.push({ id: "go:library", title: qsTr("RomM"), desc: qsTr("The server cannot be reached: games already here still play"), badge: qsTr("Offline"), tone: "bad" })
        if (status && status.sync && status.sync.error) out.push({ id: "go:library", title: qsTr("Library"), desc: qsTr("Last sync failed: %1").arg(CoreText.tr(status.sync.error)), badge: qsTr("To fix"), tone: "bad" })
        if (updState && (updState.state === "available" || updState.state === "ready") && updState.available && upd && updState.available.build > upd.current.build)
            out.push({ id: "go:updates", title: qsTr("Borne %1").arg(updState.available.version), desc: updState.state === "ready" ? qsTr("Downloaded: restart to install it") : qsTr("A new version is available"), badge: qsTr("New"), tone: "ok" })
        if (steam && steam.available && !steam.added)
            out.push({ id: "go:help", title: qsTr("Steam"), desc: qsTr("Add Borne to Steam, to start it from the gamepad interface"), badge: qsTr("Suggested"), tone: "info" })
        if (ss && ss.developer_access && !ss.configured) out.push({ id: "go:library", title: qsTr("Game images"), desc: qsTr("Connect a ScreenScraper account for case scans, cartridges and logos"), badge: qsTr("Suggested"), tone: "info" })
        return out
    }
    readonly property int problems: attention.filter(a => a.tone === "bad").length
    function link(id, title, desc, badge, tone) { return { id: id, kind: "link", title: title, desc: desc, badge: badge || "", tone: tone || "", items: [{ id: id }] } }
    function note(id, text) { return { id: id, kind: "note", title: "", desc: text, items: [] } }

    function overviewRows() {
        const rows = []
        if (attention.length) {
            rows.push(group(problems ? qsTr("Needs your attention") : qsTr("Suggestions")))
            attention.forEach(a => rows.push(link(a.id, a.title, a.desc, a.badge, a.tone)))
        } else rows.push(note("all-good", qsTr("Everything is ready: every console of the library has its emulator and the files it needs.")))
        rows.push(group(qsTr("At a glance")))
        const ready = consoles.filter(c => c.choices.length && !consoleIssues(c).some(i => i.tone === "bad")).length
        rows.push(link("go:consoles", qsTr("Consoles"), consoles.length ? qsTr("%1 of %2 ready to play").arg(ready).arg(consoles.length) : qsTr("None yet: sync the library")))
        rows.push(link("go:games", qsTr("Games"), (installMode === "stream" ? qsTr("Played from the network") : qsTr("Downloaded before playing"))
                       + " · " + (settings && settings.save_sync === false ? qsTr("saves stay on this device") : qsTr("saves on RomM"))))
        rows.push(link("go:library", qsTr("RomM"), status && status.server_url ? status.server_url + (status.active_profile ? " · " + status.active_profile.name : "") : qsTr("not configured")))
        rows.push(link("go:updates", qsTr("Updates"), qsTr("Version %1").arg(page.version) + " · " + (upd && upd.channel === "dev" ? qsTr("Development") : qsTr("Stable"))))
        return rows
    }
    function consolesRows() {
        const pick = { id: "pick-consoles", kind: "buttons", title: qsTr("Consoles shown in Borne"),
                       desc: qsTr("Add or leave out consoles of your RomM library; what their games need of this computer is said for each"),
                       items: [{ id: "pick-consoles", label: qsTr("Choose"), primary: true }] }
        if (!consoles.length) return [pick, note("no-consoles", qsTr("The consoles of your library appear here after a sync."))]
        const ask = { id: "needs-ask", kind: "buttons", title: qsTr("Questions before playing"),
                      desc: qsTr("Before a game made for an accessory Borne does not find (a guitar, a Balance Board, PlayStation VR…), or a console's first game when this computer lacks what it needs, Borne asks once. Never a lock: Play anyway is remembered."),
                      items: [{ id: "needs-forget", label: qsTr("Ask again") }] }
        const rows = devOn ? [pick, ask, group(qsTr("In your library"))] : [pick, group(qsTr("In your library"))]
        consoles.forEach(c => {
            const issues = consoleIssues(c)
            const bad = issues.find(i => i.tone === "bad")
            rows.push(link("console:" + c.slug, c.name, bad ? bad.text : (consoleLine(c) || (issues[0] ? issues[0].text : "")),
                           bad ? qsTr("To fix") : c.choices.length ? qsTr("Ready") : "", bad ? "bad" : c.choices.length ? "ok" : ""))
        })
        return rows
    }
    // One console: its emulator, that emulator's options for all its games, its picture, its files.
    function consoleRows(slug) {
        const c = consoleOf(slug)
        if (!c) return [note("gone", qsTr("This console is no longer in the library."))]
        const rows = []
        consoleIssues(c).forEach((i, n) => rows.push(note("issue:" + n, (i.tone === "bad" ? "⚠ " : "") + i.text)))
        // Its picture in the Store: ScreenScraper's (another of them), or one's own.
        const pics = settings && settings.system_pics ? settings.system_pics[c.slug] : null
        if (pics) {
            const kinds = { photo: qsTr("Photo"), illustration: qsTr("Illustration"), BoitierConsole3D: qsTr("Its box"), controller: qsTr("Controller") }
            const items = [{ id: "auto", label: qsTr("Borne's choice") }]
            pics.choices.forEach(p => items.push({ id: String(p.n), label: (kinds[p.type] || p.type) + (p.region ? " (" + String(p.region).toUpperCase() + ")" : "") }))
            if (pics.chosen === "own") items.push({ id: "own", label: qsTr("Yours") })
            rows.push(group(qsTr("Picture in the Store")))
            if (items.length > 1) {
                rows.push({ id: "spic:" + c.slug, kind: "chips", title: qsTr("Picture"), desc: qsTr("Another of ScreenScraper's pictures of this console (a model, a region)"),
                            selected: pics.chosen, items: items })
                // The same choices as pictures, the one shown ringed (moves with the choice above).
                rows.push({ id: "spic-thumbs:" + c.slug, kind: "thumbs", title: "", desc: "", selected: pics.chosen,
                            items: items.filter(x => x.id !== "own").map(x => ({ id: x.id, label: x.label,
                                   url: page.apiBase + "/api/v1/consoles/" + c.slug + "/pic-preview/" + x.id })) })
            }
            rows.push({ id: "spic-own:" + c.slug, kind: "buttons", title: qsTr("Your own picture"), desc: qsTr("A picture file on this computer (PNG with a transparent background looks best)"),
                        items: [{ id: "spic-own:" + c.slug, label: qsTr("Choose a file") }] })
        }
        // A 3D model of it of one's own (from a 3D models site), shown by the Store's secret: hidden
        // while the secrets are off.
        const models = secrets && settings && settings.console_models ? settings.console_models : null
        if (models) {
            const has = !!models.models[c.slug]
            const items = [{ id: "cmodel-own:" + c.slug, label: has ? qsTr("Replace") : qsTr("Choose a file") }]
            if (has) items.push({ id: "cmodel-remove:" + c.slug, label: qsTr("Remove") })
            rows.push({ id: "cmodel:" + c.slug, kind: "buttons", title: qsTr("Your own 3D model"),
                        desc: (has ? qsTr("Shown on its card in the Store: %1").arg(models.models[c.slug].path)
                                   : qsTr("A 3D model of this console (.glb, .gltf or .obj), from a 3D models site, shown on its card in the Store instead of Borne's. Or put it in %1 named %2.glb").arg(models.dir).arg(c.slug)),
                        items: items })
        }
        rows.push(group(qsTr("Emulator")))
        // A choice only when there is one to make.
        if (c.choices.length > 1)
            rows.push({ id: "emu-choice:" + c.slug, kind: "chips", title: qsTr("Plays these games"),
                        desc: c.slug === "switch" ? qsTr("Your favourite. A game that does not run on it starts on the other one by itself")
                                                  : qsTr("A game can use another one, from its page"),
                        selected: c.chosen, items: c.choices.map(x => ({ id: x.id, label: x.name })) })
        const ch = chosenOf(c), p = ch ? programOf(ch.program) : null
        if (p) rows.push({ id: "prog:" + p.id, kind: "buttons", title: c.choices.length > 1 ? p.name : qsTr("%1 plays these games").arg(ch.name),
                           desc: programText(p), items: programButtons(p) })
        // Emulators of the player's own for this console: the only way to play a console Borne
        // has none for (Switch 2, PS5…), beside Borne's in developer mode.
        const mine = (settings && settings.dev ? settings.dev.own : []).filter(o => o.consoles.indexOf(c.slug) >= 0)
        // ("!" only marks a program of its own rather than a RetroArch core: Eden, Dolphin….)
        const builtIn = c.choices.filter(x => !mine.some(o => "!" + o.id === String(x.id))).length
        if (!builtIn || devOn || mine.length) {
            mine.forEach(o => rows.push({ id: "dev-own:" + o.id, kind: "buttons", title: o.name,
                desc: [o.exe + (o.found ? "" : "  ⚠ " + qsTr("not found")), qsTr("Arguments: %1").arg(o.args || "{rom}")].join("\n"),
                items: [{ id: "dev-own-args:" + o.id, label: qsTr("Arguments") }, { id: "dev-own-exe:" + o.id, label: qsTr("Program") },
                        { id: "dev-own-name:" + o.id, label: qsTr("Rename") }, { id: "dev-own-remove:" + o.id, label: qsTr("Remove") }] }))
            rows.push({ id: "own-add:" + c.slug, kind: "buttons", title: qsTr("Add an emulator"),
                desc: builtIn ? qsTr("Any emulator program on this computer, offered beside Borne's for these games")
                              : qsTr("Borne has no emulator for this console. Choose one installed on this computer: it is started with the game's file, and Arguments says how ({rom} stands for the file)."),
                items: [{ id: "own-add:" + c.slug, label: qsTr("Choose its program"), primary: !mine.length }] })
        }
        // The emulator's own options: for every game it runs (other consoles included).
        const opts = (consoleOpts && p && consoleOpts.program === p.id ? consoleOpts.options : []).filter(o => devOn || basicOpts.includes(o.key))
        if (opts.length) {
            const shared = consoles.filter(x => x.slug !== c.slug && chosenOf(x) && chosenOf(x).program === p.id).map(x => x.name)
            rows.push(group(qsTr("%1 options").arg(p.name)))
            if (shared.length) rows.push(note("opts-shared", qsTr("Also used for: %1. A game can have its own, from its page.").arg(shared.join(", "))))
            opts.forEach(o => rows.push({ id: "opt:" + p.id + ":" + o.key, kind: "chips", title: EmuOptions.title(o.key),
                desc: EmuOptions.desc(o.key) + (o.own ? "" : " · " + qsTr("Borne's choice")), selected: o.value,
                items: o.values.map(v => ({ id: v, label: EmuOptions.label(o.key, v) })) }))
            if (opts.some(o => o.own)) rows.push({ id: "opt-reset:" + p.id, kind: "buttons", title: qsTr("Back to Borne's choices"), desc: "",
                                                   items: [{ id: "opt-reset:" + p.id, label: qsTr("Reset") }] })
        }
        // Picture: this console's own values over those for all games.
        if (consoleDisplay && devOn) {
            rows.push(group(qsTr("Picture")))
            Display.KEYS.forEach(k => {
                const own = consoleDisplay.own ? consoleDisplay.own[k] : undefined
                const all = consoleDisplay.global ? consoleDisplay.global[k] : undefined
                const items = Display.values(k).map(v => ({ id: v, label: Display.label(k, v) }))
                items.unshift({ id: "default", label: qsTr("As for all games") + (all !== undefined ? " (" + Display.label(k, all) + ")" : "") })
                rows.push({ id: "cdisp:" + k, kind: "chips", title: Display.title(k), desc: Display.desc(k), selected: own !== undefined ? own : "default", items: items })
            })
        }
        // Controls: this console's own over those for every game.
        if (consoleControls && consoleControls.console === c.slug && (devOn || consoleControls.options.some(o => o.key === "device"))) {
            rows.push(group(qsTr("Controls")))
            if (!consoleControls.applies)
                rows.push(note("ctl-none", qsTr("%1 reads your controller by itself: these buttons change nothing there.").arg(consoleControls.emulator || c.name)))
            Controls.rows(consoleControls, devOn, qsTr("every game")).filter(r => devOn || r.id === "ctl:device").forEach(r => rows.push(r))
        }
        const sf = sysOf(c.slug)
        if (sf && sf.items.length) {
            rows.push(group(qsTr("System files")))
            sysFileRowsOf(sf).forEach(r => rows.push(r))
        }
        return rows
    }
    function programsRows() {
        if (!emus) return []
        const rows = [group(qsTr("Emulators")), { id: "emu-auto", kind: "chips", title: qsTr("Install and update by themselves"),
                        desc: qsTr("Borne installs the emulators your consoles need and their new versions, never during a game"),
                        selected: emus.auto_update ? "on" : "off", items: onOff() }]
        const used = {}
        consoles.forEach(c => { const ch = chosenOf(c); if (ch) used[ch.program] = (used[ch.program] || []).concat([c.name]) })
        const inUse = emus.programs.filter(p => used[p.id])
        const others = devOn ? emus.programs.filter(p => !used[p.id] && (p.managed || p.user_path || p.found)) : []
        inUse.forEach(p => rows.push({ id: "prog:" + p.id, kind: "buttons", title: p.name,
            desc: programText(p) + "\n" + qsTr("For: %1").arg(used[p.id].join(", ")), items: programButtons(p) }))
        if (others.length) rows.push(group(qsTr("Also on this computer")))
        others.forEach(p => rows.push({ id: "prog:" + p.id, kind: "buttons", title: p.name, desc: programText(p), items: programButtons(p) }))
        return rows
    }
    function controlsRows() {
        if (!controlsAll) return [note("loading", qsTr("Loading…"))]
        const pads = controlsAll.pads || []
        const rows = [group(qsTr("Connected")),
                      note("pads", pads.length ? pads.map((n, i) => qsTr("Player %1: %2").arg(i + 1).arg(n)).join("\n")
                                               : qsTr("No controller connected: the keyboard plays.")),
                      group(qsTr("For every game"))]
        Controls.rows(controlsAll, devOn, qsTr("every game")).forEach(r => rows.push(r))
        if (controlsAll.cross !== null && controlsAll.cross !== undefined)
            rows.push({ id: "ctl-cross", kind: "buttons", title: qsTr("PlayStation buttons"),
                        desc: qsTr("Press the button you want for ✕ and the others follow, whatever Steam does with this controller"),
                        items: [{ id: "cross", label: qsTr("Choose ✕") }] })
        // The consoles whose games can be shown another controller (Joy-Con, Wii Remote…).
        const kinds = { switch: qsTr("Pro Controller, Joy-Con pair or handheld"), wii: qsTr("Wii Remote with Nunchuk, alone, sideways, or Classic Controller"), wiiu: qsTr("Wii U GamePad or Pro Controller") }
        const own = consoles.filter(c => kinds[c.slug])
        if (own.length) {
            rows.push(group(qsTr("Controller each console's games see")))
            own.forEach(c => rows.push(link("go:console:" + c.slug, c.name, kinds[c.slug])))
        }
        rows.push(note("ctl-note", devOn ? qsTr("Each console can have its own (Settings → Consoles → the console), and each game its own (its page, Y). Applied the next time a game starts.")
                                         : qsTr("Each game can have its own (its page, Y). Applied the next time a game starts.")))
        return rows
    }

    readonly property bool ssRunning: !!(ss && ss.state && ss.state.running)
    function ssAccountText() {
        if (ss && !ss.developer_access)
            return qsTr("This build of Borne has no ScreenScraper developer access: the official builds include it. Images still come from RomM.")
        if (!ss || !ss.configured)
            return qsTr("Borne asks ScreenScraper itself for each game's case (front, spine, back), cartridge, logo and artwork, without going through RomM. Connect your ScreenScraper account (free on screenscraper.fr).")
        const st = ss.state || {}
        let t = qsTr("Connected as %1").arg(ss.user)
        if (st.max_requests) t += " · " + qsTr("%1 / %2 requests today").arg(st.requests_today || 0).arg(st.max_requests)
        return t
    }
    function ssFetchText() {
        const st = ss && ss.state ? ss.state : null
        if (!st) return ""
        if (st.running && st.paused) return qsTr("Paused: %1 / %2 games, %3 found").arg(st.done).arg(st.total).arg(st.found)
        if (st.running) return qsTr("Asking ScreenScraper… %1 / %2 games, %3 found").arg(st.done).arg(st.total).arg(st.found)
               + (st.threads > 1 ? " · " + qsTr("%1 at a time").arg(st.threads) : "")
        if (st.error) return qsTr("Stopped: %1").arg(CoreText.tr(st.error))
        if (ss.asked) return qsTr("%1 of %2 games found on ScreenScraper (%3 not asked yet). Their images take precedence over RomM's; new games are fetched after each sync.").arg(ss.found).arg(ss.asked).arg(Math.max(0, ss.games - ss.asked))
        return qsTr("Fetched after each sync for new games.")
    }
    readonly property var updateButtons: {
        if (!upd) return []
        const st = updState ? updState.state : "idle"
        const github = { id: "update-github", label: qsTr("Open on GitHub") }
        if (st === "downloading" || st === "checking") return [{ id: "none", label: qsTr("Please wait…"), disabled: true }]
        if (st === "ready") return [{ id: "update-apply", label: qsTr("Restart and install"), primary: true }]
        if (st === "available") {
            const a = updState.available.assets[upd.current.platform]
            if (upd.unsupported) return [{ id: "update-github", label: qsTr("Download from GitHub"), primary: true }]
            // The size actually downloaded (only what changed, when known).
            const size = updState.size || (a ? a.size : 0)
            return [{ id: "update-download", label: qsTr("Install · %1").arg(fmtSize(size)), primary: true }].concat(devOn ? [github] : [])
        }
        // No stable release yet: the way out is one press away.
        if (st === "error" && upd.channel === "stable" && /no stable version/.test(updState.error || ""))
            return [{ id: "update-to-dev", label: qsTr("Switch to the dev channel"), primary: true }].concat(devOn ? [github] : [])
        return [{ id: "update-check", label: qsTr("Check now"), primary: true }].concat(devOn ? [{ id: "update-force", label: qsTr("Reinstall the latest build") }, github] : [])
    }

    readonly property var sysFiles: settings && settings.system_files ? settings.system_files : null
    function sysFileRowsOf(c) {
        const t = sysFiles.task
        return c.items.map(i => {
            const busy = t && t.running && t.console === c.slug && t.item === i.id
            const failed = t && !t.running && t.error && t.console === c.slug && t.item === i.id
            let desc = busy ? qsTr("Adding…")
                     : i.files.length ? qsTr("Here: %1").arg(i.files.join(", "))
                     : i.required ? qsTr("Missing — needed to play") : qsTr("Optional")
            if (failed) desc = qsTr("Not added: %1").arg(CoreText.tr(t.error))
            const key = c.slug + "/" + i.id
            // A valid file is in place: only Remove (another file can be added once it is gone).
            const b = i.valid ? []
                    : [{ id: "sf-romm:" + key, label: qsTr("From RomM"), primary: !i.files.length && i.required, disabled: !!(t && t.running) },
                       { id: "sf-pick:" + key, label: qsTr("Choose a file"), disabled: !!(t && t.running) },
                       { id: "sf-url:" + key, label: qsTr("From a link"), disabled: !!(t && t.running) }]
            if (i.files.length) b.push({ id: "sf-remove:" + key, label: qsTr("Remove") })
            return { id: "sf:" + key, kind: "buttons", title: fileName(i.name), desc: desc, items: b }
        })
    }
    // Picture for all games (a console's own values are on its page).
    readonly property var displayData: settings && settings.display ? settings.display : null
    function displayRows() {
        if (!displayData) return []
        return Display.KEYS.filter(k => devOn || Display.BASIC.includes(k)).map(k => ({ id: "disp:" + k, kind: "chips", title: Display.title(k), desc: Display.desc(k),
                                        selected: displayData.effective[k], items: Display.values(k).map(v => ({ id: v, label: Display.label(k, v) })) }))
    }
    // Each section: its name, a hint under it in the list (warn: something to fix), and a sentence under its title.
    readonly property var sections: [
        { id: "overview", name: qsTr("Overview"), hint: problems ? qsTr("%n to fix", "", problems) : qsTr("Everything is ready"), warn: problems > 0,
          intro: qsTr("What needs your attention, and the main choices at a glance. Press A on a line to go there.") },
        { id: "consoles", name: qsTr("Consoles"), warn: consoles.some(c => consoleIssues(c).some(i => i.tone === "bad")),
          hint: consoles.length ? qsTr("%n console(s)", "", consoles.length) : qsTr("Emulator, picture, BIOS"),
          intro: qsTr("Everything about each console of your library: the emulator that plays it, that emulator's options, the picture and the system files. A game can still have its own settings, from its page.") },
        { id: "shelf", name: qsTr("Library"), hint: qsTr("Consoles' order, videos"),
          intro: qsTr("How your games are shown: the order of the consoles, the clock and the videos.") },
        { id: "controls", name: qsTr("Controllers"), hint: qsTr("Buttons, the consoles' controllers"),
          intro: qsTr("The controllers connected, how their buttons play in every game, and which controller each console's games see.") },
        { id: "language", name: qsTr("Language"),
          hint: [prefs && prefs.language !== "auto" ? ((page.uiLanguages.find(l => l[0] === prefs.language) || [0, prefs.language])[1]) : qsTr("As the system"),
                 prefs && prefs.gameLanguage && prefs.gameLanguage !== "auto" ? qsTr("games: %1").arg((page.gameLanguages.find(l => l[0] === prefs.gameLanguage) || [0, prefs.gameLanguage])[1]) : ""]
                .filter(x => x).join(" · "),
          intro: qsTr("Borne's language, and the language games start in: the same, or each its own.") },
        { id: "games", name: qsTr("Games and saves"), hint: qsTr("Installation, saves, picture"),
          intro: qsTr("How games come to this device, where their saves go, and how every game looks unless its console or the game has its own.") },
        { id: "interface", name: qsTr("Screen and sound"), hint: qsTr("Size, animations, sounds"),
          intro: qsTr("Borne itself: its size, animations and sounds.") },
        { id: "library", name: qsTr("RomM & images"), hint: qsTr("Server, profile, ScreenScraper"), warn: !!(status && status.server_url && !status.online),
          intro: qsTr("The server your games come from, who is playing, and where the case scans come from.") },
        { id: "updates", name: qsTr("Updates"), hint: qsTr("Borne and its emulators"),
          intro: qsTr("New versions of Borne and of the emulators. They never install during a game.") },
        { id: "help", name: qsTr("Help"), hint: steam && steam.available ? qsTr("Steam, diagnostics, quit") : qsTr("Diagnostics, quit"),
          intro: qsTr("When something goes wrong: a report to share. Developer mode shows the technical settings.") }
    ].concat(dev && dev.on ? [
        { id: "dev", name: qsTr("Developer"), hint: qsTr("Emulators opened, your own"),
          intro: qsTr("Open an emulator on its own interface with Borne's setup and change what you like, give it extra arguments, or add emulators of your own. Borne copies an emulator's settings before opening it: Undo my changes puts them back. Turned off (Help), Borne plays as before and keeps what you did here for next time.") }
    ] : [])
    readonly property var dev: settings && settings.dev ? settings.dev : null
    // Developer mode on: the technical settings show too (an emulator's every option, a console's own
    // picture and controls, each button of the controller, the update channel…).
    readonly property bool devOn: !!(dev && dev.on)
    // An emulator's options shown without it; the others are the developer's.
    readonly property var basicOpts: ["rewind", "widescreen", "docked", "console", "trophies"]
    function when(t) { return new Date(t * 1000).toLocaleString(Qt.locale(), Locale.ShortFormat) }
    function devRows() {
        const rows = [group(qsTr("This device")),
                      { id: "diag", kind: "buttons", title: qsTr("Measurements"), desc: qsTr("Graphics, memory and disk speed of this device, to understand a slow game"),
                        items: [{ id: "diag", label: qsTr("Open") }] },
                      group(qsTr("Light and cards")),
                      { id: "dev-tune", kind: "buttons", title: qsTr("Tune live"),
                        desc: qsTr("The background's light and the Store's cards, changed over the Store itself: each value as you like it, and back to Borne's with X. Your values stay as you leave them."),
                        items: [{ id: "dev-tune", label: qsTr("Tune"), primary: true }] },
                      group(qsTr("Borne's emulators"))]
        const progs = dev ? dev.programs : []
        if (!progs.length) rows.push(note("dev-none", qsTr("No emulator is installed yet: they appear here once Borne has installed them (or you gave their program).")))
        progs.forEach(p => {
            const parts = []
            if (p.folder) parts.push(qsTr("Settings in %1").arg(p.folder))
            if (p.args) parts.push(qsTr("Extra arguments: %1").arg(p.args))
            if (p.own_settings) parts.push(qsTr("%n setting(s) of your own on top of Borne's", "", p.own_settings))
            if (p.copies.length) parts.push(qsTr("Copy of its settings from %1").arg(when(p.copies[p.copies.length - 1])))
            const items = [{ id: "dev-open:" + p.id, label: qsTr("Open"), primary: true }, { id: "dev-args:" + p.id, label: qsTr("Arguments") }]
            if (p.copies.length) items.push({ id: "dev-undo:" + p.id, label: qsTr("Undo my changes") })
            rows.push({ id: "dev-prog:" + p.id, kind: "buttons", title: p.name, desc: parts.join("\n"), items: items })
        })
        if (progs.some(p => p.id === "retroarch"))
            rows.push(note("dev-ra", qsTr("RetroArch opens on its menu. What you change there is kept apart and added on top of Borne's configuration before each game (Borne's folders stay Borne's).")))
        rows.push(group(qsTr("Your own emulators")))
        const own = dev ? dev.own : []
        own.forEach(o => {
            const names = o.consoles.map(c => { const k = consoleOf(c); return k ? k.name : c })
            const desc = [o.exe + (o.found ? "" : "  ⚠ " + qsTr("not found")), qsTr("Arguments: %1").arg(o.args || "{rom}"),
                          names.length ? qsTr("Plays: %1").arg(names.join(", ")) : qsTr("Plays no console yet: choose its consoles")].join("\n")
            rows.push({ id: "dev-own:" + o.id, kind: "buttons", title: o.name, desc: desc,
                        items: [{ id: "dev-own-consoles:" + o.id, label: qsTr("Consoles"), primary: !names.length },
                                { id: "dev-own-args:" + o.id, label: qsTr("Arguments") },
                                { id: "dev-own-exe:" + o.id, label: qsTr("Program") },
                                { id: "dev-own-name:" + o.id, label: qsTr("Rename") },
                                { id: "dev-open:" + o.id, label: qsTr("Open") },
                                { id: "dev-own-remove:" + o.id, label: qsTr("Remove") }] })
        })
        rows.push({ id: "dev-own-add", kind: "buttons", title: qsTr("Add an emulator"),
                    desc: qsTr("Any program: give its path, then its arguments ({rom} stands for the game's file) and the consoles it plays. It is offered beside Borne's for those consoles, and for each game."),
                    items: [{ id: "dev-own-add", label: qsTr("Add"), primary: true }] })
        return rows
    }
    readonly property var cacheSizes: [5, 10, 20, 50, 100]
    readonly property string sectionId: sections[section].id
    readonly property var rows: {
        const id = sectionId
        if (id === "overview") return overviewRows()
        if (id === "consoles") return consoleSlug ? consoleRows(consoleSlug) : consolesRows()
        if (id === "controls") return controlsRows()
        if (id === "games") return [
            group(qsTr("Installation")),
            { id: "install", kind: "cards", selected: installMode },
            { id: "background", kind: "chips", title: qsTr("Downloads with Borne closed"),
              desc: settings && settings.background && settings.background.error ? CoreText.tr(settings.background.error)
                    : qsTr("Borne starts quietly with the computer and finishes your downloads, even when it is closed"),
              selected: settings && settings.background && (!settings.background.on || settings.background.error) ? "off" : "on",
              items: settings && settings.background && settings.background.error ? onOff().filter(x => x.id === "off") : onOff() },
            { id: "dlplaying", kind: "chips", title: qsTr("Downloads while you play"), desc: qsTr("Slower by default, so that neither the game nor an online match feels them"),
              selected: settings && settings.downloads_playing ? settings.downloads_playing : "slow",
              items: [{ id: "slow", label: qsTr("Slower") }, { id: "pause", label: qsTr("Paused") }, { id: "full", label: qsTr("Full speed") }] },
            { id: "storage", kind: "buttons", title: qsTr("Storage"), desc: qsTr("What each installed game takes, when you last played it, and removing several at once"),
              items: [{ id: "storage", label: qsTr("Open") }] },
            { id: "cache", kind: "chips", title: qsTr("Space for network play"), desc: qsTr("Disk space Borne keeps for games played from the network (without downloading them), so they start faster next time"),
              selected: settings && settings.stream.cache_limit_mb ? String(Math.round(settings.stream.cache_limit_mb / 1024)) : "20",
              items: cacheSizes.map(g => ({ id: String(g), label: qsTr("%1 GB").arg(g) })) },
            group(qsTr("Saves")),
            { id: "savesync", kind: "chips", title: qsTr("Saves on RomM"), desc: qsTr("Each profile's saves follow it: taken from RomM before a game when newer, sent after it. Replaced saves are archived."),
              selected: settings && settings.save_sync === false ? "off" : "on", items: onOff() },
            { id: "shareplay", kind: "chips", title: qsTr("Play time and screenshots on RomM"), desc: qsTr("After each game, how long you played and the screenshots you took go to your RomM account, for this device"),
              selected: settings && settings.share_play === false ? "off" : "on", items: onOff() },
            group(qsTr("Picture in every game"))
        ].filter(r => r.id !== "cache" || installMode === "stream").concat(displayRows())
        if (id === "updates") return [
            group(qsTr("Borne")),
            { id: "update", kind: "buttons", title: qsTr("Installed version: %1").arg(page.version), desc: updateText, items: updateButtons }
        ].concat(devOn || (upd && upd.channel === "dev") ? [
            { id: "channel", kind: "chips", title: qsTr("Update channel"), desc: qsTr("Stable gets tested releases; Development gets every build"),
              selected: upd ? upd.channel : "stable", items: [{ id: "stable", label: qsTr("Stable") }, { id: "dev", label: qsTr("Development") }] }
        ] : []).concat(programsRows())
        if (id === "interface") return screenRows()
        if (id === "shelf") return libraryRows()
        if (id === "dev") return devRows()
        if (id === "language") return languageRows()
        if (id === "library") return [
            group(qsTr("RomM")),
            { id: "server", kind: "buttons", title: qsTr("RomM server"), desc: status && status.server_url ? status.server_url + (status.online ? "" : " · " + qsTr("offline")) : qsTr("not configured"),
              items: [{ id: "server", label: qsTr("Change server") }] },
            { id: "sync", kind: "buttons", title: qsTr("Library"), desc: syncText(), items: [{ id: "sync", label: qsTr("Sync now"), disabled: !!(status && status.sync && status.sync.running) }] },
            { id: "profile", kind: "buttons", title: qsTr("Profile"), desc: status && status.active_profile ? status.active_profile.name : "",
              items: [{ id: "profile", label: qsTr("Switch profile") }] },
            { id: "repair", kind: "buttons", title: qsTr("Favourites shared with RomM"),
              desc: qsTr("This profile was paired before Borne asked for them: pair it again to share them. They stay on this device meanwhile."),
              items: [{ id: "repair", label: qsTr("Pair again"), primary: true }] },
            { id: "friends-open", kind: "buttons", title: qsTr("Playing together"),
              desc: qsTr("Your friend code and QR, your friends — and playing side by side over the network"),
              items: [{ id: "friends-open", label: qsTr("Open") }] },
            group(qsTr("Child profile")),
            { id: "kid", kind: "chips", title: qsTr("Profile for a child"),
              desc: qsTr("Only the games rated for this age or younger (the strictest rating RomM knows for the game). Leaving the profile, its settings and these limits ask the parent code."),
              selected: kid ? String(kid.max_age) : "off",
              items: [{ id: "off", label: qsTr("Off") }].concat([3, 7, 12, 16].map(a => ({ id: String(a), label: qsTr("Up to age %1").arg(a) }))) },
            { id: "kid-unrated", kind: "chips", title: qsTr("Games without an age rating"),
              desc: qsTr("Many older games have none: shown, or hidden with the games rated too old."),
              selected: kid && !kid.unrated ? "off" : "on", items: [{ id: "on", label: qsTr("Shown") }, { id: "off", label: qsTr("Hidden") }] },
            { id: "kid-time", kind: "chips", title: qsTr("Play time a day"),
              desc: qsTr("Counted from midnight. Five minutes before the end the game pauses to say so; at the end it is saved where it is when the emulator allows, then closed."),
              selected: kid && kid.minutes ? String(kid.minutes) : "off",
              items: [{ id: "off", label: qsTr("No limit") }, { id: "30", label: qsTr("30 min") }, { id: "60", label: qsTr("1 h") },
                      { id: "90", label: qsTr("1 h 30") }, { id: "120", label: qsTr("2 h") }, { id: "180", label: qsTr("3 h") }] },
            { id: "kid-netplay", kind: "chips", title: qsTr("Play with friends"),
              desc: qsTr("Playing together over the network, off until allowed: turning it on asks the parent code."),
              selected: settings && settings.remote_play !== false ? "on" : "off", items: onOff() },
            { id: "parent-code", kind: "buttons", title: qsTr("Parent code"),
              desc: parentCodeSet ? qsTr("Four buttons, asked to leave a child profile, open its settings or change its limits.")
                                  : qsTr("Not chosen yet: Borne asks for one when a profile is first set for a child."),
              items: [{ id: "parent-code", label: parentCodeSet ? qsTr("Change") : qsTr("Choose") }] },
            group(qsTr("RetroAchievements")),
            { id: "ra-account", kind: "buttons", title: qsTr("RetroAchievements account"),
              desc: raAccount ? qsTr("RetroArch's games earn achievements as %1. What you earned shows on each game's page, as RomM reads it.").arg(raAccount.user)
                              : qsTr("Your account on retroachievements.org: RetroArch's games then earn achievements, shown in the game and on its page."),
              items: raAccount ? [{ id: "ra-signin", label: qsTr("Change") }, { id: "ra-signout", label: qsTr("Sign out") }]
                               : [{ id: "ra-signin", label: qsTr("Connect"), primary: true }] },
            { id: "ra-hardcore", kind: "chips", title: qsTr("Hardcore mode"),
              desc: qsTr("Achievements earned the hard way: no save states, rewind or cheats during the game."),
              selected: raAccount && raAccount.hardcore ? "on" : "off", items: onOff() },
            group(qsTr("Game images")),
            { id: "ss-account", kind: "buttons", title: qsTr("ScreenScraper account"), desc: ssAccountText(),
              items: !(ss && ss.developer_access) ? []
                     : ss.configured ? [{ id: "ss-signin", label: qsTr("Change") }, { id: "ss-signout", label: qsTr("Sign out") }]
                     : [{ id: "ss-signin", label: qsTr("Connect"), primary: true }] },
            { id: "ss-fetch", kind: "buttons", title: qsTr("Case scans, cartridges, logos"), desc: ssFetchText(),
              items: ssRunning
                     ? [{ id: ss.state.paused ? "ss-resume" : "ss-pause", label: ss.state.paused ? qsTr("Resume") : qsTr("Pause"), primary: true },
                        { id: "ss-stop", label: qsTr("Stop") }]
                     : [{ id: "ss-fetch", label: qsTr("Fetch missing"), primary: true, disabled: !(ss && ss.configured) }]
                       .concat(devOn ? [{ id: "ss-again", label: qsTr("Fetch everything again"), disabled: !(ss && ss.configured) }] : []) },
            { id: "ss-report", kind: "buttons", title: qsTr("Games found, per console"), desc: qsTr("Which games ScreenScraper recognised, and those it did not: open one to correct its match"),
              items: [{ id: "ss-report", label: qsTr("See the report"), disabled: !(ss && ss.configured) }] }
        ].filter(r => (r.id !== "kid-unrated" || kid) && (r.id !== "kid-netplay" || kid) && (r.id !== "ra-hardcore" || raAccount)
                      && (r.id !== "repair" || (settings && settings.favourites_denied)))
        return steamRows().concat([
            group(qsTr("When something goes wrong")),
            { id: "device-check", kind: "buttons", title: qsTr("Check this device"),
              desc: qsTr("Five short steps: the sound, the picture, every button. What you see goes into the diagnostic report"),
              items: [{ id: "device-check", label: qsTr("Start") }] },
            { id: "report", kind: "buttons", title: qsTr("Diagnostic report"),
              desc: reportPaths.length ? qsTr("Saved: %1").arg(reportPaths[reportPaths.length - 1]) : qsTr("Saves the log and settings, without passwords or tokens, to share when something goes wrong"),
              items: [{ id: "report", label: qsTr("Export the report") }] },
            group(qsTr("Keep your settings")),
            { id: "backup-export", kind: "buttons", title: qsTr("Your settings, in one file"),
              desc: qsTr("One file with everything you set in Borne: the settings, the controllers' bindings, the profiles (to pair again), each game's version and language. Games, saves, BIOS and tokens stay on this machine."),
              items: [{ id: "backup-export", label: qsTr("Export") }] },
            { id: "backup-import", kind: "buttons", title: qsTr("Restore from a backup"),
              desc: qsTr("Puts a backup's settings back. A newer Borne's backup is refused; an older one is migrated."),
              items: [{ id: "backup-import", label: qsTr("Import") }] },
            { id: "quit", kind: "buttons", title: qsTr("Quit Borne"), desc: qsTr("Back to the system"), items: [{ id: "quit", label: qsTr("Quit") }] },
            group(qsTr("For the curious")),
            { id: "dev-mode", kind: "chips", title: qsTr("Developer mode"),
              desc: qsTr("Shows the technical settings (every option of the emulators, a console's own picture and controls, each button of the controller, the update channel) and a Developer section: measurements, the emulators opened on their own interface, emulators of your own. Off, what you set stays applied."),
              selected: dev && dev.on ? "on" : "off", items: onOff() }
        ])
    }
    // Borne in Steam (Linux): added through Chimera on ChimeraOS, else into Steam's shortcuts.
    function steamRows() {
        if (!steam || !steam.available) return []
        const desc = steam.chimera
            ? (steam.added ? qsTr("Added through ChimeraOS: Borne is in your Steam library after the next Steam session start, with its artwork.")
                           : qsTr("ChimeraOS adds Borne to your Steam library, with its artwork, at the next Steam session start."))
            : steam.added ? qsTr("Borne is in your Steam library.")
            : steam.steam_running ? qsTr("Steam rewrites its list when it quits: close Steam, then add Borne (from the desktop).")
            : qsTr("Adds Borne to your Steam library as a non-Steam game, with its artwork.")
        const items = steam.chimera && steam.added ? [{ id: "steam-remove", label: qsTr("Remove from Steam") }]
                    : [{ id: "steam-add", label: steam.added ? qsTr("Add again") : qsTr("Add to Steam"), primary: !steam.added, disabled: !!steam.steam_running }]
        return [group(qsTr("Steam")), { id: "steam", kind: "buttons", title: qsTr("Borne in Steam"), desc: desc, items: items }]
    }
    function syncText() {
        const s = status ? status.sync : null
        if (!s) return ""
        if (s.running) return qsTr("Syncing %1 of %2…").arg(s.done).arg(s.total)
        if (s.error) return qsTr("Last sync failed: %1").arg(CoreText.tr(s.error))
        if (s.last_sync) return qsTr("Synced at %1").arg(new Date(s.last_sync * 1000).toLocaleTimeString(Qt.locale(), Locale.ShortFormat))
        return ""
    }
    readonly property var installItems: [{ id: "download" }, { id: "stream", disabled: !streamAvailable }]

    function itemsOf(r) { return r.kind === "cards" ? installItems : r.items }
    function colOf(id) { return cols[id] !== undefined ? cols[id] : 0 }
    function setCol(id, c) { const n = Object.assign({}, cols); n[id] = c; cols = n }
    // The next row that can be focused from i in direction d (group titles are skipped).
    function step(i, d) {
        for (let j = i + d; j >= 0 && j < rows.length; j += d) if (rows[j].kind !== "header" && rows[j].kind !== "note" && rows[j].kind !== "thumbs") return j
        return i
    }
    function firstRow() { return step(-1, 1) }
    // Rows come and go (a choice can show or hide others): keep the focus on a real row, and give
    // new rows their current choice.
    onRowsChanged: {
        seek()
        if (row >= rows.length || (rows[row] && (rows[row].kind === "header" || rows[row].kind === "note" || rows[row].kind === "thumbs")))
            row = row >= rows.length ? step(rows.length, -1) : step(row, 1) !== row ? step(row, 1) : step(row, -1)
        const c = Object.assign({}, cols)
        let changed = false
        for (const r of rows) if (c[r.id] === undefined) { c[r.id] = Math.max(0, itemsOf(r).findIndex(x => x.id === r.selected)); changed = true }
        if (changed) cols = c
    }
    function selectSection(i) {
        section = i
        row = firstRow()
        const c = {}
        for (const r of rows) c[r.id] = Math.max(0, itemsOf(r).findIndex(x => x.id === r.selected))
        cols = c
    }
    function reset() { closeConsole(); inRows = false; selectSection(0) }
    // Opens a section from the overview (or a console's page), the focus on its rows.
    function go(target) {
        const parts = target.split(":")
        // "console:<slug>": that console's page in Consoles.
        if (parts[0] === "console") parts[0] = "consoles"
        const i = sections.findIndex(x => x.id === parts[0])
        if (i < 0) return
        closeConsole()
        selectSection(i)
        if (parts[0] === "consoles" && parts[1]) openConsole(parts[1])
        inRows = true
        // Come for a file it lacks: straight to that file's line.
        const files = consoleSlug && sysFiles ? sysFiles.consoles.find(c => c.slug === consoleSlug) : null
        const lack = files ? files.items.find(i => i.required && !i.files.length) : null
        wanted = lack ? "sf:" + consoleSlug + "/" + lack.id : ""
        seek()
        if (row < 0 || rows[row] === undefined || rows[row].kind === "header" || rows[row].kind === "note" || rows[row].kind === "thumbs") row = firstRow()
    }
    // A line to select once it is there: a console's options come a moment after its page and move
    // the lines below them. Forgotten at the first button.
    property string wanted: ""
    function seek() {
        const i = wanted !== "" ? rows.findIndex(r => r.id === wanted) : -1
        if (i < 0) return
        row = i
        settle.restart()
    }
    // Brought into view once the lines have their places.
    Timer { id: settle; interval: 80; onTriggered: { const it = lines.itemAt(page.row); if (it) rowsView.ensure(it) } }
    function openConsole(slug) {
        consoleRow = row
        consoleDisplay = null; consoleOpts = null; consoleControls = null
        consoleSlug = slug
        const ch = chosenOf(consoleOf(slug))
        page.action("console-open", { slug: slug, program: ch ? ch.program : "" })
        row = firstRow()
        rowsView.contentY = 0
    }
    function closeConsole() {
        if (!consoleSlug) return
        const slug = consoleSlug
        consoleSlug = ""; consoleDisplay = null; consoleOpts = null; consoleControls = null
        const i = rows.findIndex(r => r.id === "console:" + slug)
        row = i >= 0 ? i : firstRow()
    }
    function activate(r, i) {
        const item = itemsOf(r)[i]
        if (!item || item.disabled || item.id === "none") return
        if (r.id === "install") page.action("install", item.id)
        else if (r.id === "cache") page.action("cache", Number(item.id) * 1024)
        else if (r.id === "channel") page.action("channel", item.id)
        else if (r.id === "auto") page.action("auto", item.id === "on")
        else if (r.id === "dlplaying") page.action("dlplaying", item.id)
        else if (r.id === "background") page.action("background", item.id === "on")
        else if (r.id === "hdvideos") page.action("hdvideos", item.id === "on")
        else if (r.id === "savesync") page.action("savesync", item.id === "on")
        else if (r.id === "shareplay") page.action("shareplay", item.id === "on")
        else if (r.id === "kid" || r.id === "kid-unrated" || r.id === "kid-netplay" || r.id === "ra-hardcore") page.action(r.id, item.id)
        else if (r.id.startsWith("pref:")) page.action("pref", { key: r.id.substring(5), value: item.value })
        else if (r.id.startsWith("disp:")) page.action("display", { console: "", key: r.id.substring(5), value: item.id })
        else if (r.id.startsWith("cdisp:")) page.action("display", { console: page.consoleSlug, key: r.id.substring(6), value: item.id })
        else if (r.id.startsWith("console:")) openConsole(r.id.substring(8))
        else if (r.id.startsWith("go:")) go(r.id.substring(3))
        else if (r.id === "pick-consoles") page.action("pick-consoles", null)
        else if (r.id === "emu-dismiss") page.action("emu-dismiss", null)
        else if (r.id.startsWith("emu-choice:")) page.action("console-emu", { slug: r.id.substring(11), engine: item.id })
        else if (r.id.startsWith("opt:")) { const k = r.id.split(":"); page.action("emu-option", { program: k[1], key: k[2], value: item.id }) }
        else if (r.id.startsWith("opt-reset:")) page.action("emu-options-reset", { program: r.id.substring(10) })
        else if (r.id.startsWith("ctl:")) page.action("controls", { scope: ctlScope(), key: r.id.substring(4), value: item.id })
        else if (r.id === "ctl-cross") page.action("controls-cross", null)
        else if (r.id.startsWith("ctl-btn:")) page.action("controls-capture", { scope: ctlScope(), button: r.id.substring(8), name: r.title })
        else if (r.id === "ctl-reset-buttons") page.action("controls", { scope: ctlScope(), key: "map.*", value: "default" })
        else if (r.id === "ctl-reset") page.action("controls", { scope: ctlScope(), key: "*", value: "default" })
        else if (r.id === "emu-auto") page.action("emu-auto", item.id === "on")
        else if (r.id === "lb") page.action("lb-enabled", item.id === "on")
        else if (r.id === "dev-mode") page.action("dev-mode", item.id)
        else if (r.id.startsWith("spic:")) { if (item.id !== "own") page.action("system-pic", { slug: r.id.substring(5), choice: item.id }) }
        else page.action(item.id, null)
    }
    // Whose controls the rows change: the console open, else every game.
    function ctlScope() { return consoleSlug ? "console:" + consoleSlug : "all" }
    function handle(a) {
        wanted = ""
        if (a === "b" || a === "start") {
            if (inRows && a === "b" && consoleSlug) { closeConsole(); return }
            if (inRows && a === "b") { inRows = false; return }
            page.action("back", null)
            return
        }
        if (!inRows) {
            if (a === "up") { closeConsole(); selectSection(Math.max(0, section - 1)) }
            else if (a === "down") { closeConsole(); selectSection(Math.min(sections.length - 1, section + 1)) }
            else if (a === "right" || a === "a") { inRows = true; row = firstRow() }
            return
        }
        const r = rows[Math.min(row, rows.length - 1)]
        const n = itemsOf(r).length
        // A choice: left and right (and A) change it at once.
        if (r.kind === "chips" && (a === "left" || a === "right" || a === "a")) { cycle(r, a === "left" ? -1 : 1); return }
        if (a === "up") row = step(row, -1)
        else if (a === "down") row = step(row, 1)
        else if (a === "left") { if (colOf(r.id) > 0) setCol(r.id, colOf(r.id) - 1); else if (consoleSlug) closeConsole(); else inRows = false }
        else if (a === "right") setCol(r.id, Math.min(n - 1, colOf(r.id) + 1))
        else if (a === "a") activate(r, colOf(r.id))
    }
    function focused(id, i) { return inRows && rows[row] && rows[row].id === id && colOf(id) === i }
    // The next (d = 1) or previous (-1) choice of a line that can be chosen, applied.
    function cycle(r, d) {
        const items = itemsOf(r)
        const n = items.length
        if (n < 2) return
        let i = Math.max(0, items.findIndex(x => String(x.id) === String(r.selected)))
        for (let k = 0; k < n; k++) {
            i = (i + d + n) % n
            if (!items[i].disabled && items[i].id !== "none") break
        }
        setCol(r.id, i)
        activate(r, i)
    }


    // ---------- sections ----------
    Item {
        id: side
        width: 420
        height: parent.height

        Text {
            x: 56; y: 48
            text: qsTr("Settings")
            color: page.theme.fg
            font { family: page.theme.displayFont; pixelSize: 44; weight: Font.ExtraBold; letterSpacing: -1 }
        }
        Column {
            id: sectionsCol
            x: 40; y: 124
            width: parent.width - 72
            spacing: 6
            Repeater {
                model: page.sections
                Rectangle {
                    id: sec
                    required property var modelData
                    required property int index
                    readonly property bool current: page.section === index
                    // The open section shows its hint under its name; the others, their name alone.
                    width: parent.width; height: current ? 70 : 44
                    Behavior on height { NumberAnimation { duration: 200; easing.type: Easing.OutCubic } }
                    radius: current ? 22 : 16
                    // The open section: a pill, white while the focus is on the list.
                    readonly property bool focusedHere: current && !page.inRows
                    color: focusedHere ? page.theme.fg : current ? Qt.rgba(1, 1, 1, 0.12) : "transparent"
                    Behavior on color { ColorAnimation { duration: page.theme.focusMs } }
                    Accessible.role: Accessible.PageTab
                    Accessible.name: modelData.name
                    clip: true
                    Column {
                        x: 22; anchors.verticalCenter: parent.verticalCenter
                        width: parent.width - 60
                        spacing: 2
                        Text { width: parent.width; elide: Text.ElideRight; text: sec.modelData.name; color: sec.focusedHere ? page.theme.bg : sec.current ? page.theme.fg : page.theme.fgMuted; font { family: page.theme.fontFamily; pixelSize: 21; weight: sec.current ? Font.ExtraBold : Font.DemiBold } }
                        Text { visible: sec.current; width: parent.width; elide: Text.ElideRight; text: sec.modelData.hint; color: sec.modelData.warn ? (sec.focusedHere ? page.theme.badInk : page.theme.bad) : sec.focusedHere ? Qt.rgba(0, 0, 0, 0.6) : page.theme.fgFaint; font { family: page.theme.fontFamily; pixelSize: 16; weight: Font.Medium } }
                    }
                    // Something to fix there.
                    Rectangle {
                        visible: !!sec.modelData.warn
                        anchors { right: parent.right; rightMargin: 18; verticalCenter: parent.verticalCenter }
                        width: 10; height: 10; radius: 5; color: sec.focusedHere ? page.theme.badInk : page.theme.bad
                    }
                }
            }
        }
        // The version and the server, at the foot of the sections (when they leave room).
        readonly property bool footRoom: sectionsCol.y + sectionsCol.height + 24 < footText.y
        Text {
            id: footText
            visible: side.footRoom
            x: 56; anchors { bottom: parent.bottom; bottomMargin: 30 }
            width: parent.width - 88
            text: qsTr("Version %1").arg(page.version) + (page.status && page.status.server_url ? "\n" + page.status.server_url : "")
            wrapMode: Text.WrapAnywhere
            lineHeight: 1.4
            color: page.theme.fgFaint
            font { family: page.theme.fontFamily; pixelSize: 15 }
        }
    }

    // ---------- rows, in a floating panel (scroll to follow the selection when there are many) ----------
    ScrollFade { id: rowsFade; theme: page.theme; view: rowsView }
    Flickable {
        id: rowsView
        layer.enabled: rowsFade.on
        layer.textureSize: page.theme ? page.theme.tex(width, height) : Qt.size(0, 0)
        layer.effect: MultiEffect { maskEnabled: true; maskSource: rowsFade; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
        x: side.width + 40; y: 52
        width: Math.min(1500, parent.width - x - 60)
        height: parent.height - y - 24
        contentHeight: rowsCol.height + 50
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        Behavior on contentY { NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
        function ensure(item) {
            const top = item.y, bottom = item.y + item.height
            if (top - 48 < contentY) contentY = Math.max(0, top - 48)
            else if (bottom + 48 > contentY + height) contentY = Math.max(0, Math.min(contentHeight - height, bottom + 48 - height))
        }
        Connections { target: page; function onSectionChanged() { rowsView.contentY = 0 } function onConsoleSlugChanged() { rowsView.contentY = 0 } }
    Column {
        id: rowsCol
        // A margin all round, for the focus ring (and a focused card's growth) not to be cut.
        x: 14; y: 10
        width: parent.width - 28
        spacing: 18

        Column {
            width: parent.width
            spacing: 10
            // On a console's page: where it comes from, then the console's name.
            Text {
                visible: page.consoleSlug !== ""
                text: "‹  " + qsTr("Consoles")
                color: page.theme.fgFaint
                font { family: page.theme.fontFamily; pixelSize: 18; weight: Font.DemiBold }
            }
            Text {
                text: page.consoleSlug ? (page.consoleOf(page.consoleSlug) ? page.consoleOf(page.consoleSlug).name : "") : page.sections[page.section].name
                color: page.theme.fg; font { family: page.theme.displayFont; pixelSize: 34; weight: Font.Bold }
            }
            Text {
                width: parent.width; wrapMode: Text.WordWrap
                text: page.consoleSlug ? qsTr("These settings apply to every game of this console; a game can have its own, from its page.")
                                       : page.sections[page.section].intro || ""
                color: page.theme.fgMuted; font { family: page.theme.fontFamily; pixelSize: 18 }
            }
        }

        Repeater {
            id: lines
            model: page.rows
            Item {
                id: rowItem
                required property var modelData
                required property int index
                readonly property bool current: page.row === index
                onCurrentChanged: if (current) rowsView.ensure(rowItem)
                // Rows made again (a value changed): the selected one kept in view.
                Component.onCompleted: if (current) Qt.callLater(function () { if (rowItem && rowItem.current && rowItem.parent && rowsView) rowsView.ensure(rowItem) })
                width: parent.width
                height: modelData.kind === "cards" ? cards.height : modelData.kind === "header" ? 58
                        : modelData.kind === "note" ? noteText.height + 8 : modelData.kind === "thumbs" ? thumbs.height + 12 : line.implicitHeight

                // A group title: small capitals, a thin line after it; never focused.
                Item {
                    visible: rowItem.modelData.kind === "header"
                    anchors { left: parent.left; right: parent.right; bottom: parent.bottom; bottomMargin: 6; leftMargin: 8 }
                    height: groupTitle.height
                    Text {
                        id: groupTitle
                        text: (rowItem.modelData.title || "").toUpperCase()
                        color: page.theme.fgFaint
                        font { family: page.theme.fontFamily; pixelSize: 17; weight: Font.Bold; letterSpacing: 1.6 }
                    }
                    Rectangle {
                        anchors { left: groupTitle.right; leftMargin: 16; right: parent.right; rightMargin: 8; verticalCenter: groupTitle.verticalCenter }
                        height: 1; color: Qt.rgba(1, 1, 1, 0.1)
                    }
                }

                // A sentence between rows (a state, an explanation); never focused.
                Text {
                    id: noteText
                    visible: rowItem.modelData.kind === "note"
                    x: 8; width: parent.width - 16
                    text: rowItem.modelData.kind === "note" ? rowItem.modelData.desc : ""
                    wrapMode: Text.WordWrap
                    lineHeight: 1.25
                    color: text.indexOf("⚠") === 0 ? page.theme.bad : page.theme.fgMuted
                    font { family: page.theme.fontFamily; pixelSize: 17 }
                }

                // Choices shown as pictures (a console's pictures), the selected one ringed; never focused.
                ListView {
                    id: thumbs
                    visible: rowItem.modelData.kind === "thumbs"
                    x: 8; width: parent.width - 16; height: visible ? 196 : 0
                    orientation: ListView.Horizontal
                    spacing: 14
                    interactive: false
                    clip: true
                    model: visible ? rowItem.modelData.items : []
                    readonly property int on: visible ? Math.max(0, rowItem.modelData.items.findIndex(x => x.id === rowItem.modelData.selected)) : 0
                    onOnChanged: positionViewAtIndex(on, ListView.Contain)
                    highlightMoveDuration: 250
                    delegate: Column {
                        required property var modelData
                        required property int index
                        readonly property bool sel: index === thumbs.on
                        width: 200; spacing: 8
                        Rectangle {
                            width: parent.width; height: 150; radius: 12
                            color: Qt.rgba(1, 1, 1, 0.05)
                            border { width: parent.sel ? 3 : 0; color: page.theme.fg }
                            Image {
                                id: thumbPic
                                anchors { fill: parent; margins: 10 }
                                source: rowItem.modelData.url
                                sourceSize.height: page.theme ? page.theme.px(130, 520) : 260
                                fillMode: Image.PreserveAspectFit
                                asynchronous: true
                                opacity: status === Image.Ready ? 1 : 0
                                Behavior on opacity { NumberAnimation { duration: 250 } }
                            }
                            Spinner { anchors.centerIn: parent; size: 26; visible: thumbPic.status === Image.Loading }
                        }
                        Text { width: parent.width; horizontalAlignment: Text.AlignHCenter; elide: Text.ElideRight; text: rowItem.modelData.label
                               color: parent.sel ? page.theme.fg : page.theme.fgMuted; font { family: page.theme.fontFamily; pixelSize: 15; weight: parent.sel ? Font.ExtraBold : Font.DemiBold } }
                    }
                }

                // Install method: two explained cards.
                Row {
                    id: cards
                    visible: rowItem.modelData.kind === "cards"
                    width: parent.width
                    spacing: 24
                    OptionCard {
                        width: (parent.width - 24) / 2
                        theme: page.theme
                        title: qsTr("Download")
                        badge: page.installMode === "download" ? qsTr("Current") : ""
                        summary: qsTr("The whole game is copied to this device before you play.")
                        points: [qsTr("Plays offline, even if the server is down"), qsTr("Fastest loading, no network during play"), qsTr("Uses disk space for every installed game")]
                        selected: page.installMode === "download"
                        focused: page.focused("install", 0)
                    }
                    OptionCard {
                        width: (parent.width - 24) / 2
                        theme: page.theme
                        title: qsTr("Mount")
                        badge: page.installMode === "stream" ? qsTr("Current") : page.streamAvailable ? "" : qsTr("Linux only")
                        summary: Qt.platform.os === "osx"
                                 ? qsTr("Borne downloads the game you pick as a temporary copy; the least recently played go first when the cache is full.")
                                 : qsTr("Borne reads the game from RomM while you play. Only games you pick are exposed.")
                        points: Qt.platform.os === "osx"
                                ? [qsTr("Nothing to tidy: the space used stays under the cache size"), qsTr("Games you play often stay ready"), qsTr("The first start waits for the download")]
                                : [qsTr("Starts in seconds, even for large games"), qsTr("Keeps the disk free; a small cache speeds up replays"), qsTr("Needs the server reachable during play")]
                        note: !page.streamAvailable && page.settings && page.settings.stream.error ? qsTr("Unavailable here: %1").arg(CoreText.tr(page.settings.stream.error)) : ""
                        selected: page.installMode === "stream"
                        disabled: !page.streamAvailable
                        focused: page.focused("install", 1)
                    }
                }

                // A setting: its name and sentence, its value, buttons or state on the right.
                SettingRow {
                    id: line
                    visible: rowItem.modelData.kind !== "cards" && rowItem.modelData.kind !== "header" && rowItem.modelData.kind !== "note" && rowItem.modelData.kind !== "thumbs"
                    width: parent.width
                    height: rowItem.height
                    theme: page.theme
                    kind: rowItem.modelData.kind
                    title: rowItem.modelData.title || ""
                    desc: rowItem.modelData.desc || ""
                    items: rowItem.modelData.kind === "chips" || rowItem.modelData.kind === "buttons" ? rowItem.modelData.items : []
                    selected: rowItem.modelData.selected !== undefined ? String(rowItem.modelData.selected) : ""
                    current: rowItem.current && page.inRows
                    focusedCol: page.colOf(rowItem.modelData.id)
                    badge: rowItem.modelData.badge || ""
                    tone: rowItem.modelData.tone || ""
                }
            }
        }
    }
    }

    // The buttons, shown in the app's foot bar, and where you are.
    readonly property var hints: inRows && rows[row] && rows[row].kind === "link"
                                 ? [["A", qsTr("Open"), "a"], ["B", qsTr("Back"), "b"]]
                                 : inRows && rows[row] && rows[row].kind === "chips"
                                   ? [["◀ ▶", qsTr("Change value"), "right"], ["B", qsTr("Back"), "b"]]
                                   : inRows ? [["A", qsTr("Choose"), "a"], ["◀ ▶", qsTr("Move"), "right"], ["B", qsTr("Back"), "b"]]
                                            : [["▲ ▼", qsTr("Sections"), "down"], ["A", qsTr("Open"), "a"], ["B", qsTr("Close"), "b"]]
    readonly property string where: {
        const t = [sections[section] ? sections[section].name : ""]
        if (consoleSlug && consoleOf(consoleSlug)) t.push(consoleOf(consoleSlug).name)
        return t.join("  ›  ")
    }
}
