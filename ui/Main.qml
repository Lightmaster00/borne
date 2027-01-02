pragma ComponentBehavior: Bound
// Borne — QML UI.
// All data comes from the Rust core through the local API (HTTP); events
// (gamepads, pairing, sync, downloads) through the WebSocket. No business logic here.
// The scene is laid out at 1920×1080 and scaled to the window.
import QtQuick
import QtQuick.Window
import QtCore
import QtWebSockets
import QtMultimedia
import Borne.Theme
import "components"
import "components/Cases.js" as Cases
import "components/Shelf.js" as Shelf
import "components/Criteria.js" as Criteria
import "components/ConsoleNeeds.js" as ConsoleNeeds
import "components/CoreText.js" as CoreText
import "components/PadBattery.js" as PadBattery
import "components/When.js" as When

Window {
    id: win
    width: 1280
    height: 720
    visible: true
    title: "Borne"
    color: theme.bg

    // Provided by the launcher (environment variables set by the core)
    property string apiBase: ""
    property string wsUrl: ""
    property bool safeMode: false
    property int uiRestarts: 0
    // A handheld (Steam Deck…): the window fills the screen, in Game Mode as on its desktop.
    property bool handheld: false
    visibility: handheld ? Window.FullScreen : Window.Windowed
    property string uiRoot: ""
    property string qtVersion: ""

    // ---------- State ----------
    property string view: "boot"       // boot | welcome | server | profiles | pairing | library
    // The first start, guided from the welcome to the consoles (StepBar): which step is under way.
    property bool onboarding: false
    readonly property int onboardingStep: view === "welcome" ? 0 : view === "server" ? 1
                                          : view === "profiles" || view === "pairing" ? 2
                                          : consolePicker.visible ? 4 : 3
    function finishOnboarding() {
        if (!onboarding) return
        onboarding = false
        prefs.welcomed = true
        toasts.show(qsTr("Everything is ready. Have fun!"), "ok")
    }
    property var status: null
    property int focusIndex: 0           // the selected cover on the shelf (layout.tiles)
    property int focusRom: -1            // its game: kept when the shelf is laid out again
    property string overlay: ""          // "", "diag", "launch", "game", "settings"
    property bool hud: false
    property bool ready: false
    property string fatal: ""
    property int loadMs: 0
    property bool coreOnline: false
    property string lastInput: "—"
    property var inputCounts: ({ keyboard: 0, pad: 0 })
    property bool gameMode: false        // game running: UI unloaded, GPU freed
    // The pads' batteries (GET /api/v1/pads), by place; the alerts already made for each pad, and
    // those held back during a game to be shown on the return to Borne.
    property var padPower: []
    property var padNames: []
    property var batteryAlerted: ({})    // place -> "low" | "critical" already toasted
    property var pendingBattery: []      // {place, level, percent}, shown when the game ends
    // The alerts held back during a game are shown on the return to Borne.
    onGameModeChanged: if (!gameMode) flushBatteryAlerts()

    // A game starting (DevTools' game-mode test, or any launch): the interface's videos step
    // aside so the game gets the decoder and the GPU's memory. The visible bindings hide the
    // rest; the video players are the only thing still holding a picture.
    function releaseResources() {
        pageTrailer = ""
        bgVideo = ""
    }

    // ---------- Pads' batteries ----------
    function loadPads() {
        api("GET", "/api/v1/pads", null, function (p) {
            if (!p) return
            padPower = p.power || []
            padNames = p.pads || []
            checkPadBatteries()
        })
    }
    function batteryText(place, level, percent) {
        const name = padNames[place] || qsTr("Controller")
        return level === "critical"
            ? qsTr("%1 is almost out of battery (%2 %)").arg(name).arg(percent)
            : qsTr("%1 is low on battery (%2 %)").arg(name).arg(percent)
    }
    // One toast per pad and per passage under 15 % (a second one under 5 %); never during a game:
    // it waits for the return to Borne. A pad that tells no level is never alerted.
    function checkPadBatteries() {
        const alerted = Object.assign({}, batteryAlerted)
        for (let i = 0; i < padPower.length; i++) {
            const pw = padPower[i]
            if (!pw || pw.percent === null || pw.percent === undefined) continue
            const dec = PadBattery.nextAlert(pw.percent, alerted[i] || null)
            alerted[i] = dec.alerted
            if (!dec.toast) continue
            if (gameMode) pendingBattery.push({ place: i, level: dec.toast, percent: pw.percent })
            else toasts.show(batteryText(i, dec.toast, pw.percent), dec.toast === "critical" ? "error" : "info")
        }
        batteryAlerted = alerted
    }
    function flushBatteryAlerts() {
        if (!pendingBattery.length) return
        for (const a of pendingBattery) toasts.show(batteryText(a.place, a.level, a.percent), a.level === "critical" ? "error" : "info")
        pendingBattery = []
    }
    property int libRevision: 0
    property var pairing: null
    property var pairingProfile: null
    property int qrRevision: 0
    property var indexByRom: ({})
    property string coreVersion: ""
    property var reportPaths: []
    property double clock: Date.now()

    ListModel { id: libModel }
    // The hints show the keys of the last device used, unless the settings choose one.
    property string inputSeen: "pad"
    Theme {
        id: graphite
        input: prefs.prompts === "auto" ? win.inputSeen : prefs.prompts
        motion: prefs.motion === "reduced" ? 0.4 : 1
        // In half steps, so resizing the window does not reload every picture at each pixel.
        density: Math.ceil(scene.k * Screen.devicePixelRatio * 2) / 2
        live: Qt.application.state === Qt.ApplicationActive
        soundVolume: prefs.soundVolume === "low" ? 0.22 : prefs.soundVolume === "high" ? 0.7 : 0.45
    }
    readonly property QtObject theme: graphite

    // ---------- The shelf ----------
    // Every game of the library (one row per game), loaded once; the shelf shows My library (the
    // games ready here) or the Store (the others), filtered, sorted and grouped by Shelf.js.
    property var rows: []
    // The consoles with games: [{ slug, name, logo, ready, total }], RomM's order.
    property var consoles: []
    property string libTab: "home"       // "home" | "store"
    // Where the selection is on the home: "rail" (the menu on the left), "row" (the recent games),
    // "shelf" (the collections); on the Store: "rail" or "wall" (its consoles).
    property string homeZone: "row"
    property int railIndex: 1
    // The library's side: the games, or the hack-ROMs (X on the home and the Store), each with its
    // own home, collections and Store. Only the games when the library has no hack-ROM.
    property bool hackWanted: false
    readonly property bool hasHacks: rows.some(g => g.hack)
    readonly property bool hackSide: hackWanted && hasHacks
    readonly property var sideRows: Shelf.sideOf(rows, hackSide)
    onSideRowsChanged: relayout()
    function switchSide() {
        if (!hasHacks) return
        sfx.play("accept")
        rowIndex = 0; shelfIndex = 0; wallIndex = 0; focusRom = -1
        // The row or the consoles again: the other side may have no collection where this one had.
        homeZone = libTab === "store" ? "wall" : "row"
        hackWanted = !hackSide
    }
    // A profile's library opens on the side of the game played last.
    property bool sideDue: false
    // A game put on the other side (its settings): found there once the library says so.
    property var sideMove: null
    function moveSide(romId, hack) { sideMove = { rom: romId, hack: hack }; loadLibrary(false) }
    function followSide() {
        if (sideDue) {
            sideDue = false
            const last = rows.reduce((a, g) => (g.last_played || 0) > (a ? a.last_played : 0) ? g : a, null)
            hackWanted = !!last && !!last.hack
        }
        if (!sideMove) return
        const g = rows[indexByRom[sideMove.rom]]
        if (!g || !!g.hack !== sideMove.hack) return
        sideMove = null
        showGame(g.rom_id)
    }
    property int rowIndex: 0
    property int shelfIndex: 0
    // A folder open over the home: a collection, every game, or a console of the Store.
    // { kind: "all" | "fav" | "multi" | "console" | "store", slug (the Store: "" for every game), name } or null.
    property var folder: null
    // The Store's filters (X in its folders): the criteria picked (Criteria.offered's), for as long
    // as the folder is open.
    property var filters: []
    onFolderChanged: filters = []
    readonly property bool canFilter: !!folder && folder.kind === "store"
    readonly property var shelfOptions: ({ tab: libTab, hacks: hackSide, console: consoleFilter, quick: quick, collection: folderCollection, genre: "", now: hourClock })
    readonly property string consoleFilter: folder && folder.slug ? folder.slug : ""
    readonly property var quick: ({})
    // The collection a folder shows (a home collection: Favourites, Two players, a RomM one…).
    readonly property var folderCollection: folder && ["all", "console", "store"].indexOf(folder.kind) < 0
                                            ? { kind: folder.kind, groups: folder.groups || [] } : null
    readonly property string sortId: {
        const ids = Shelf.sortsFor(libTab).map(s => s.id)
        const want = libTab === "store" ? prefs.sortStore : prefs.sortHome
        return ids.indexOf(want) >= 0 ? want : ids[0]
    }
    // A folder's grid, laid out again only when what it shows changes (a download's progress
    // changes a row, not the grid): an unchanged grid keeps its covers as they are.
    property var layout: ({ tiles: [], groups: [], total: 0, count: 0 })
    readonly property double hourClock: Math.floor(clock / 3600000) * 3600000
    function relayout() {
        const l = folder ? Shelf.build(rows, Object.assign({}, shelfOptions, {
                                               sort: sortId, mixed: canFilter && !consoleFilter,
                                               passes: filters.length ? g => Criteria.passes(filters, g) : null,
                                               layout: "grid", consoles: orderedConsoles, fmtSize: fmtSize,
                                               width: home.folderWidth, height: home.folderHeight, tileH: home.folderTileH, justify: true }))
                         : { tiles: [], groups: [], total: 0, totalH: 0, vertical: true, count: 0 }
        if (JSON.stringify(l) !== JSON.stringify(layout)) layout = l
        refreshHome()
    }
    // The consoles in the order chosen (Y on the home or the Store), and the player's own order.
    readonly property var customOrder: { try { return JSON.parse(prefs.consoleCustom || "[]") } catch (e) { return [] } }
    readonly property var orderedConsoles: Shelf.orderConsoles(consoles, prefs.consoleOrder, sideRows, libTab, customOrder)
    readonly property var homeConsoles: Shelf.orderConsoles(consoles, prefs.consoleOrder, sideRows, "home", customOrder)
    readonly property var storeConsoles: Shelf.orderConsoles(consoles, prefs.consoleOrder, sideRows, "store", customOrder)
    onOrderedConsolesChanged: relayout()
    // The home's row, its collections and the Store's cards: set only when they change, so the
    // covers stay as they are while a download moves.
    property var recents: []
    property var collections: []
    property var wall: []
    // The profile's RomM collections (GET /api/v1/collections), loaded with the library.
    property var rommCollections: []
    onRommCollectionsChanged: refreshHome()
    function refreshHome() {
        const set = (k, v) => { if (JSON.stringify(v) !== JSON.stringify(win[k])) win[k] = v }
        set("recents", Shelf.recents(sideRows, 12))
        set("collections", Shelf.collections(sideRows, homeConsoles, rommCollections, hourClock))
        set("wall", Shelf.storeCards(sideRows, storeConsoles))
    }

    // ---------- Resume from the home ----------
    // The last game played within 30 days, and where it left off: its newest save state when there
    // is one ("Resume" — A relaunches the game at that spot), else "Continue" (the game starts
    // normally). B hides the offer until the next game.
    property var resumeCard: null        // { rom_id, state: string|null, modified, picture }
    property bool resumeDismissed: false
    // A game just ended: the offer read again with the library, even when it was already the first.
    property bool resumeDue: false
    function loadResumeCard() {
        const prevRom = resumeCard ? resumeCard.rom_id : -1
        resumeCard = null
        const first = recents.length ? rows[indexByRom[recents[0]]] : null
        if (!first || !first.last_played) return
        const now = Math.floor(Date.now() / 1000)
        if (now - first.last_played > 30 * 86400) return
        const rom = first.rom_id
        api("GET", "/api/v1/games/" + rom + "/states", null, function (list) {
            // The answer may come after the row moved on: only for the game still first.
            if (!recents.length || recents[0] !== rom) return
            const offer = Shelf.resumeOffer(first, list, now)
            if (!offer) return
            if (prevRom !== rom) resumeDismissed = false
            resumeCard = {
                rom_id: offer.rom_id,
                state: offer.state,
                modified: offer.modified,
                device: offer.device,   // where it was left off (null: here)
                picture: offer.picture ? apiBase + "/api/v1/games/" + rom + "/states/" + encodeURIComponent(offer.state) + "/picture?v=" + offer.modified : ""
            }
        })
    }
    // The offer is on the home's first card, not dismissed.
    function resumeActive() {
        return libTab === "home" && !folder && homeZone === "row" && rowIndex === 0
            && resumeCard !== null && !resumeDismissed && recents.length > 0 && recents[0] === resumeCard.rom_id
    }
    readonly property bool wallMode: libTab === "store" && !folder
    property int wallIndex: 0
    onWallChanged: if (wallIndex >= wall.length) wallIndex = Math.max(0, wall.length - 1)
    // The game selected on the row (-1: the first, or the last card): the row follows what is
    // played on other devices, and A must never land on another game than the one looked at.
    property int rowRom: -1
    onRowIndexChanged: rowRom = rowIndex > 0 && rowIndex < recents.length ? recents[rowIndex] : -1
    onRecentsChanged: {
        const at = rowRom >= 0 ? recents.indexOf(rowRom) : -1
        if (at >= 0) rowIndex = at
        else if (rowIndex > recents.length) rowIndex = recents.length
        loadResumeCard()
    }
    onCollectionsChanged: if (shelfIndex >= collections.length) shelfIndex = Math.max(0, collections.length - 1)
    function openFolder(f) {
        if (!f) return
        sfx.play("accept")
        focusRom = -1
        folder = f
        relayout()
    }
    function closeFolder() {
        sfx.play("back")
        picking = false
        folder = null
        relayout()
    }
    // ---------- Several games at once ----------
    // In a console of the Store (or the games to pick up here), L3 starts a selection: A marks a game, X marks them all, Y
    // downloads them, B gives up.
    property bool picking: false
    property var picked: ({})
    onPickingChanged: picked = ({})
    readonly property bool canPick: !!folder && (libTab === "store" || folder.kind === "elsewhere") && layout.tiles.some(t => pickable(rows[t.idx]))
    function pickable(g) { return !!g && !Shelf.gone(g) && ["queued", "downloading", "verifying", "extracting"].indexOf(g.dl_state) < 0 }
    readonly property var pickedGames: picking ? layout.tiles.map(t => rows[t.idx]).filter(g => pickable(g) && picked[g.rom_id]) : []
    function handlePick(a) {
        const all = layout.tiles.map(t => rows[t.idx]).filter(pickable)
        if (a === "b" || a === "l3") { sfx.play("back"); picking = false }
        else if (a === "a") {
            const g = focusedGame
            if (!pickable(g)) return
            sfx.play("move")
            const m = Object.assign({}, picked)
            if (m[g.rom_id]) delete m[g.rom_id]; else m[g.rom_id] = true
            picked = m
        } else if (a === "x") {
            sfx.play("move")
            const m = {}
            if (pickedGames.length < all.length) for (const g of all) m[g.rom_id] = true
            picked = m
        } else if (a === "y") { if (pickedGames.length) { const l = pickedGames; picking = false; downloadAll(l) } }
        else if (["up", "down", "left", "right"].indexOf(a) >= 0) move(a)
        else if (a === "lt") jumpGroup(-1)
        else if (a === "rt") jumpGroup(1)
    }
    function sizeOf(games) { return fmtSize(games.reduce((s, g) => s + (g.fs_size || 0), 0)) }
    function downloadAll(games) {
        sfx.play("accept")
        api("POST", "/api/v1/downloads", { roms: games.map(g => g.rom_id) }, function (r, err) {
            if (err) toasts.show(CoreText.tr(err), "error")
            else toasts.show(qsTr("%n game(s) added to your downloads.", "", r.queued.length), "info")
        }, 60000)
    }
    // A RomM collection's games not here yet (L3 in its folder).
    readonly property var folderRest: folderCollection && folderCollection.kind === "romm"
                                      ? sideRows.filter(g => !Shelf.ready(g) && pickable(g) && Shelf.inCollection(folderCollection, g, hourClock)) : []
    function askRest() {
        const l = folderRest
        menu.open(qsTr("Download the rest of “%1”?").arg(folder.name), qsTr("%n game(s)", "", l.length) + " · " + sizeOf(l),
                  [{ id: "yes", label: qsTr("Download") }, { id: "no", label: qsTr("Cancel") }], function (c) { if (c === "yes") downloadAll(l) })
    }

    // ---------- Sleep, turn off ----------
    property var power: null           // GET /api/v1/power: { sleep, off, after_downloads }
    property int offIn: 0              // the computer turns off in that many seconds
    function askQuit() {
        // Asked first: what this computer allows.
        api("GET", "/api/v1/power", null, function (p) {
            power = p
            const busy = rows.some(g => ["queued", "downloading", "verifying", "extracting"].indexOf(g.dl_state) >= 0)
            const l = [{ id: "quit", label: qsTr("Quit Borne") }]
            if (p && p.sleep) l.push({ id: "sleep", label: qsTr("Sleep") })
            if (p && p.off) l.push({ id: "off", label: qsTr("Turn off the computer") })
            if (p && p.after_downloads) l.push({ id: "cancel", label: qsTr("No longer turn off after the downloads") })
            else if (p && p.off && busy) l.push({ id: "off_after_downloads", label: qsTr("Turn off once the downloads are finished") })
            l.push({ id: "no", label: qsTr("Cancel") })
            menu.open(l.length > 2 ? qsTr("Quit or turn off?") : qsTr("Quit Borne?"), quitNote(), l, function (c) {
                if (c === "quit") Qt.quit()
                else if (c !== "no" && c) askPower(c)
            })
        })
    }
    function askPower(action) {
        api("POST", "/api/v1/power", { action: action }, function (r, err) {
            if (err) { toasts.show(CoreText.tr(err), "error"); return }
            power = r
            if (action === "off_after_downloads") toasts.show(qsTr("The computer will turn off once your downloads are finished. Leave Borne open."), "ok")
            else if (action === "cancel") toasts.show(qsTr("The computer stays on."), "info")
        }, 30000)
    }
    function onPower(m) {
        offIn = m.seconds || 0
        if (m.error) toasts.show(CoreText.tr(m.error), "error")
    }

    function enterConsole(slug) {
        const c = wall.find(x => x.slug === slug)
        if (c) openFolder({ kind: "store", slug: slug, name: c.name })
    }
    // A collection opens as a folder; Surprise me opens a game of the home at random.
    function openCollection(c) {
        if (!c) return
        if (c.kind === "random") { const r = Shelf.surprise(sideRows); if (r >= 0) openGame(r); return }
        openFolder({ kind: c.kind, slug: c.slug, name: c.name, groups: c.groups })
    }
    onLibTabChanged: relayout()
    onSortIdChanged: relayout()
    onHourClockChanged: relayout()
    onConsolesChanged: relayout()
    readonly property var focusedTile: folder ? layout.tiles[Math.min(focusIndex, layout.tiles.length - 1)] || null : null
    readonly property var rowGame: libTab === "home" && rowIndex < recents.length && indexByRom[recents[rowIndex]] !== undefined ? rows[indexByRom[recents[rowIndex]]] : null
    // The game selected: in a folder, its cover; on the home's row, its cover.
    readonly property var focusedGame: folder ? (focusedTile ? rows[focusedTile.idx] || null : null)
                                              : homeZone === "row" ? rowGame : null
    // The game behind everything: the one selected, else the collection's or the console's first.
    readonly property var ambientGame: {
        if (focusedGame) return focusedGame
        if (folder) return null
        const byRom = r => indexByRom[r] !== undefined ? rows[indexByRom[r]] : null
        if (libTab === "store") return wall[wallIndex] ? byRom(wall[wallIndex].first) : null
        if (homeZone === "shelf") {
            const c = collections[shelfIndex]
            const list = c ? sideRows.filter(g => Shelf.ready(g) && Shelf.inCollection(c, g, hourClock)) : []
            if (list.length) return list.sort((a, b) => (b.last_played || 0) - (a.last_played || 0))[0]
        }
        return rowGame || (recents.length ? byRom(recents[0]) : null)
    }
    // The grid laid out again (other folder or order): the same game stays selected when it is
    // still there, else the first.
    onLayoutChanged: {
        const t = layout.tiles
        const j = focusRom >= 0 ? t.findIndex(x => rows[x.idx] && rows[x.idx].rom_id === focusRom) : -1
        focusIndex = j >= 0 ? j : 0
        if (j < 0) focusRom = t.length ? rows[t[0].idx].rom_id : -1
    }
    function focusTile(j) {
        if (j < 0 || j >= layout.tiles.length) return
        if (j !== focusIndex) sfx.play("move")
        focusIndex = j
        focusRom = rows[layout.tiles[j].idx].rom_id
    }
    readonly property var shortNames: ({ "nes": "NES", "snes": "Super Nintendo", "n64": "Nintendo 64", "gb": "Game Boy", "gbc": "Game Boy Color",
                                         "gba": "Game Boy Advance", "nds": "Nintendo DS", "genesis": "Mega Drive", "sms": "Master System",
                                         "ngc": "GameCube", "wii": "Wii", "wiiu": "Wii U", "switch": "Switch", "switch-2": "Switch 2", "ps": "PlayStation", "psx": "PlayStation",
                                         "ps2": "PS2", "ps3": "PS3", "ps4": "PS4", "ps5": "PS5", "psp": "PSP", "psvita": "PS Vita", "dc": "Dreamcast", "saturn": "Saturn",
                                         "arcade": "Arcade", "neo-geo-cd": "Neo Geo CD", "3ds": "3DS", "n3ds": "New 3DS" })
    // Videos: the selected game's behind the library (it plays by itself) and those on a game page.
    // Safe mode (the interface crashed several times in a row) holds videos back for this run
    // only: the player's own settings stay as they are.
    readonly property bool bgVideos: prefs.bgVideo && !safeMode
    readonly property bool trailers: prefs.pageVideo && !safeMode
    readonly property bool anyVideo: bgVideos || trailers
    readonly property var activeProfile: status ? status.active_profile : null
    readonly property bool textEntry: view === "server" || nameEntry.visible
    // The interface's language: chosen in Settings → Language, else the system's.
    readonly property string uiLang: prefs.language !== "auto" ? prefs.language : Qt.locale().name.substring(0, 2)
    // The games' language (Settings → Language): the version launched and the language set in the
    // emulator, the interface's unless chosen apart.
    readonly property string gameLang: prefs.gameLanguage !== "auto" ? prefs.gameLanguage : uiLang
    property var settings: ({ install_mode: "download", stream: { available: false, error: "" } })
    // Game page
    property var page: null              // API answer for the open game
    property var pageGame: null          // its shown version, as a library row
    // Its download as it goes ({rom_id, dl_state, dl_received, dl_total, dl_error}, from the
    // core's events), laid over pageGame by the page; null when none since the page was read.
    property var pageDownload: null

    // ---------- Local API ----------
    // Calls to the core still waiting, each with its deadline (apiWatch): a core that does not
    // answer ends the call in an error, never in a screen waiting forever.
    property var apiPending: []
    Timer {
        id: apiWatch
        interval: 1000; repeat: true
        running: win.apiPending.length > 0
        onTriggered: {
            const now = Date.now()
            const late = win.apiPending.filter(e => now > e.deadline)
            if (!late.length) return
            win.apiPending = win.apiPending.filter(e => now <= e.deadline)
            for (const e of late) {
                if (e.done) continue
                e.done = true
                e.xhr.abort()
                if (e.cb) e.cb(null, qsTr("Borne's core did not answer in time"))
            }
        }
    }
    // cb(data, error, xhr); headers: extra request headers ({name: value}). A 304 ("nothing new",
    // asked with If-None-Match) comes as a success with no data: the caller reads xhr.status.
    function api(method, path, body, cb, timeoutMs, headers) {
        const xhr = new XMLHttpRequest()
        const entry = { xhr: xhr, cb: cb, done: false, deadline: Date.now() + (timeoutMs || 60000) }
        apiPending = apiPending.concat([entry])
        xhr.onreadystatechange = function () {
            if (xhr.readyState !== XMLHttpRequest.DONE) return
            if (entry.done) return
            entry.done = true
            apiPending = apiPending.filter(e => e !== entry)
            let data = null
            try { data = xhr.responseText ? JSON.parse(xhr.responseText) : null } catch (e) { data = null }
            if (xhr.status === 304 || (xhr.status >= 200 && xhr.status < 300)) cb && cb(data, null, xhr)
            else cb && cb(null, data && data.error ? CoreText.tr(data.error) : (xhr.status === 0 ? qsTr("core unreachable") : qsTr("error %1").arg(xhr.status)), xhr)
        }
        xhr.open(method, apiBase + path)
        if (headers) for (const h in headers) xhr.setRequestHeader(h, headers[h])
        if (body !== null && body !== undefined) xhr.setRequestHeader("Content-Type", "application/json")
        xhr.send(body === null || body === undefined ? null : JSON.stringify(body))
    }
    // The core's own words for an error (`api` gives them in the interface's language), to tell one
    // from another.
    function coreError(xhr) {
        try { return JSON.parse(xhr.responseText).error || "" } catch (e) { return "" }
    }
    function fileUrl(path, version) {
        return path ? apiBase + "/file?path=" + encodeURIComponent(path) + (version ? "&v=" + encodeURIComponent(version) : "") : ""
    }
    function fmtSize(b) {
        return b >= 1073741824 ? qsTr("%1 GB").arg(Number(b / 1073741824).toLocaleString(Qt.locale(), "f", 1))
             : b >= 1048576 ? qsTr("%1 MB").arg(Math.round(b / 1048576)) : qsTr("%1 KB").arg(Math.max(1, Math.round(b / 1024)))
    }

    function refreshStatus(cb) {
        api("GET", "/api/v1/status", null, function (s) { if (s) status = s; if (cb) cb(s) })
    }

    // ---------- Library ----------
    function toRow(g) {
        const server = status && status.server_url ? status.server_url : ""
        // The cover: ScreenScraper's front scan when there is one (CD cases without their hinge,
        // the whole box), else RomM's; its proportions with it.
        const artBase = apiBase + "/api/v1/games/" + g.rom_id + "/art/" + (artRevs[g.group_key] || 0) + "/"
        const front = (g.art_kinds || []).indexOf("front") >= 0
        const frontAr = g.media_sizes && g.media_sizes.front ? g.media_sizes.front[0] / g.media_sizes.front[1] : 0
        return {
            rom_id: g.rom_id, name: g.name, platform_name: g.platform_name, platform_slug: g.platform_slug,
            platform_short: shortNames[Shelf.tabOf(g.platform_slug)] || g.platform_name,
            play_seconds: g.play_seconds || 0, released: g.released || 0,
            year: g.year || 0, genres: g.genres || "", regions: g.regions || "", players: g.players || "",
            summary: g.summary || "", fs_size: g.fs_size || 0,
            cover: front ? artBase + "front" : g.cover_local ? fileUrl(g.cover_local, g.cover_stamp) : "",
            trailer: g.video_remote && server ? server + encodeURI(g.video_remote) : "",
            local_state: g.local_state, dl_state: g.download_state || "", dl_received: g.download_received || 0,
            dl_total: g.download_total || 0, dl_error: g.download_error || "", hue: (g.rom_id * 47) % 360,
            hack: !!g.hack, missing: !!g.missing, status: g.status || "",
            linked: !!g.linked, version_count: g.version_count || 1, other_installed: !!g.other_installed,
            group_key: g.group_key || "",
            favourite: !!g.favourite, last_played: g.last_played || 0, alt_names: g.alt_names || "",
            // What the game is like, for the search's criteria (core/src/criteria.rs).
            players_max: g.players_max || 0, criteria: "," + (g.criteria || []).join(",") + ",", themes: g.themes || "",
            // The revision changes when a game's images are corrected, so they are asked again.
            art: apiBase + "/api/v1/games/" + g.rom_id + "/art/" + (artRevs[g.group_key] || 0) + "/",
            art_kinds: "," + (g.art_kinds || []).join(",") + ",",
            // Pixel sizes of the case scans: the box is shaped before the images load.
            front_ar: g.media_sizes && g.media_sizes.front ? g.media_sizes.front[0] / g.media_sizes.front[1] : 0,
            side_ar: g.media_sizes && g.media_sizes.side ? g.media_sizes.side[0] / g.media_sizes.side[1] : 0,
            cover_ar: front && frontAr > 0 ? frontAr : g.cover_ar || 0,
            spine_color: g.spine_color || ""   // the spine scan's dominant colour: the case's top and bottom
        }
    }
    // The console the screen is dressed in: the open game's, else the selected console tab's, else
    // the selected game's. Its colour is the accent; its blank Steam grid frames the screen.
    // The console the screen is dressed in (border, accent): the open game's, else the one
    // previewed in Filter, else the selected game's, else the console filtered.
    readonly property string consoleSlug: {
        if (overlay === "game" && pageGame) return Shelf.tabOf(pageGame.platform_slug)
        if (view !== "library") return ""
        if (folder) return consoleFilter || (focusedGame ? Shelf.tabOf(focusedGame.platform_slug) : "")
        if (wallMode) return homeZone === "rail" ? "" : wall[wallIndex] ? wall[wallIndex].slug : ""
        if (homeZone === "shelf") { const c = collections[shelfIndex]; return c && c.slug ? c.slug : "" }
        return focusedGame ? Shelf.tabOf(focusedGame.platform_slug) : ""
    }
    readonly property var consoleInfo: consoles.find(c => c.slug === consoleSlug) || null
    readonly property color consoleTint: consoleSlug ? Cases.tint(consoleSlug) : "#8A8C99"
    onConsoleTintChanged: graphite.accent = consoleTint
    // No frame in a game, nor while the device check shows its marks at the screen's very edges.
    readonly property bool framed: !gameMode && overlay !== "check"
    readonly property real frameMargin: framed ? Math.round(Math.min(width, height) * 0.013) : 0
    // Each game's images' revision: bumped when its own arrive, so only its images reload (never
    // the whole shelf).
    property var artRevs: ({})
    property int platformsSeq: 0
    function loadPlatforms() {
        // Only the latest request's answer is used (a profile switch can cross an older one).
        const seq = ++platformsSeq
        api("GET", "/api/v1/platforms", null, function (list) {
            if (!list || seq !== platformsSeq) return
            const out = [], shapes = {}
            for (const p of list) {
                if (p.case_ar) shapes[p.slug] = p.case_ar   // the cases' shapes from their scans
                const kinds = p.art_kinds || []
                const logo = kinds.indexOf("logo-mono") >= 0 ? "logo-mono" : kinds.indexOf("logo") >= 0 ? "logo" : ""
                out.push({ slug: Shelf.tabOf(p.slug), name: shortNames[p.slug] || p.name,
                           logo: logo ? apiBase + "/api/v1/systems/" + p.slug + "/art/" + logo : "",
                           photo: kinds.indexOf("photo") >= 0 ? apiBase + "/api/v1/systems/" + p.slug + "/art/photo?r=" + (p.photo_rev || "") : "",
                           ready: p.ready_count || 0, total: p.rom_count || 0 })
            }
            Cases.setRatios(shapes)
            consoles = out
            // The console filtered went away (hidden in Settings → Consoles): every console again.
            if (consoleFilter && !out.some(c => c.slug === consoleFilter)) { picking = false; folder = null; relayout() }
        })
    }
    // First import: an empty library being filled by its first sync is shown once its games and
    // their covers are in, not while boxes appear bare and get dressed one by one. A shows it at
    // once; two minutes at most.
    property bool importing: false
    property int importCovers: 0
    function checkImport() {
        const s = status && status.sync ? status.sync : null
        if (!s) return
        // Only a library truly empty (its list loaded, no game), not one still being read at start.
        if (!importing && s.running && status.games === 0 && libModel.count === 0 && view === "library") {
            importing = true; importCovers = 0; importCap.restart()
        }
        if (importing) {
            importCovers = Math.max(importCovers, s.covers_pending || 0)
            if (!s.running && !(s.covers_pending > 0)) { importing = false; maybeAskConsoles() }
        }
    }
    onStatusChanged: checkImport()
    onViewChanged: checkImport()
    Timer { id: importCap; interval: 120000; onTriggered: { win.importing = false; win.maybeAskConsoles() } }
    // On a game's page, the rail has the focus (reached with left from the first button).
    property bool pageRail: false
    onOverlayChanged: {
        if (overlay !== "game") pageRail = false
        // A child profile's settings are unlocked while they are open.
        if (overlay !== "settings") settingsActions.parentCode = ""
    }
    // The parent code typed in a child profile's settings, for "Switch profile" from there.
    property string leaveCode: ""
    property int libSeq: 0
    property double libShownAt: 0
    property int libShownSeq: 0
    // Loads every game (the shelf sorts and filters them); keeps the selection.
    // One request at a time: those asked meanwhile (a sync announces many changes) make one more
    // when it answers, so a large library is not asked for again and again in parallel.
    property bool libInFlight: false
    property bool libPending: false
    function loadLibrary(resetFocus) {
        if (libInFlight && !resetFocus) { libPending = true; return }
        const t0 = Date.now()
        const seq = ++libSeq
        libInFlight = true
        // The list shown has a fingerprint: unchanged, the core says so without sending it again.
        const sentTag = libModel.count > 0 && !resetFocus ? libEtag : ""
        api("GET", "/api/v1/collections", null, function (c) { if (Array.isArray(c) && JSON.stringify(c) !== JSON.stringify(rommCollections)) rommCollections = c })
        api("GET", "/api/v1/library?lang=" + uiLang + "&glang=" + gameLang + "&sort=name", null, function (list, err, xhr) {
            if (seq === libSeq) {
                libInFlight = false
                if (libPending) { libPending = false; libReload.restart() }
            }
            if (xhr && xhr.status === 304) {
                if (seq > libShownSeq) { libShownSeq = seq; loadMs = Date.now() - t0; ready = true }
                return
            }
            // Answers can cross: one is shown unless a newer one already is. (Waiting for the
            // latest request only would show nothing while a sync asks again and again.)
            if (seq <= libShownSeq) return
            // A refresh landing while the player moves would stall the shelf: it waits until they
            // pause (asked again a moment later).
            if (ready && libModel.count > 0 && !resetFocus && Date.now() - lastActivity < 900) { libReload.restart(); return }
            // Unavailable: said, and the (empty) library shown rather than a loading screen forever.
            if (!list) { if (err) toasts.show(qsTr("Library unavailable: %1").arg(err), "error"); ready = true; return }
            const r = list.map(toRow)
            const idx = {}
            r.forEach((x, i) => idx[x.rom_id] = i)
            indexByRom = idx
            const same = r.length === libModel.count && r.every((x, i) => libModel.get(i).rom_id === x.rom_id)
            if (same) {
                for (let i = 0; i < r.length; i++) {
                    const cur = libModel.get(i)
                    if (Object.keys(r[i]).some(k => cur[k] !== r[i][k])) libModel.set(i, r[i])
                }
            } else {
                libModel.clear()
                libModel.append(r)
            }
            // The first shown keeps the place; a later answer doesn't send the player back.
            if (resetFocus && !(libShownAt > t0)) focusRom = -1
            libShownAt = Date.now()
            libShownSeq = seq
            libEtag = xhr ? (xhr.getResponseHeader("ETag") || "") : ""
            rows = r
            if (resumeDue) { resumeDue = false; loadResumeCard() }
            followSide()
            loadMs = Date.now() - t0
            ready = true
            if (r.length) maybeAskConsoles()
            libRevision++
        }, 60000, sentTag ? { "If-None-Match": sentTag } : null)
    }
    property string libEtag: ""
    // Startup time: the core is told of the first frame, then of the first frame with the library
    // (or the server, profile or pairing screen) shown; it logs both and puts them in the diagnostic report.
    property int startupStage: 0
    onFrameSwapped: {
        if (startupStage === 0 && apiBase) { startupStage = 1; api("POST", "/api/v1/ui/ready?stage=frame", null, function () {}) }
        else if (startupStage === 1 && (view === "library" ? ready : view !== "boot")) { startupStage = 2; api("POST", "/api/v1/ui/ready?stage=library", null, function () {}) }
    }
    Timer { id: libReload; interval: 300; onTriggered: { win.loadPlatforms(); win.loadLibrary(false) } }
    // Images arriving while a game's page is open: the page refreshed once they settle.
    Timer { id: pageMediaReload; interval: 2500; onTriggered: if (win.page && win.overlay === "game") win.reloadGame() }

    function onDownloadEvent(m) {
        const i = indexByRom[m.rom_id]
        if (i !== undefined && i < libModel.count) {
            const patch = { dl_state: m.state === "done" || m.state === "cancelled" ? "" : m.state, dl_received: m.received || 0,
                            dl_total: m.total || 0, dl_error: CoreText.tr(m.error || "") }
            for (const k in patch) libModel.setProperty(i, k, patch[k])
            const r = rows.slice()
            if (r[i]) { r[i] = Object.assign({}, r[i], patch); rows = r }
        }
        // Installed: the game moves from the Store to My library.
        if (m.state === "done") libReload.restart()
        const name = i !== undefined && i < libModel.count ? libModel.get(i).name : qsTr("The game")
        if (m.state === "done") toasts.show(qsTr("%1 is installed.").arg(name), "ok")
        if (m.state === "failed") toasts.show(qsTr("%1: %2").arg(name).arg(m.error ? CoreText.tr(m.error) : qsTr("download failed")), "error")
        if (downloadsPanel.shown) downloadsRefresh.restart()
        // The game's page follows the download as it goes: its progress patched in place at each
        // event (every quarter second), the page read again only when the state changes (a reload
        // per event was put off by the next one, so the page stood still until the end).
        if (pageGame && pageGame.rom_id === m.rom_id) {
            const st = m.state === "done" || m.state === "cancelled" ? "" : m.state
            const was = pageDownload ? pageDownload.dl_state : pageGame.dl_state
            pageDownload = { rom_id: m.rom_id, dl_state: st, dl_received: m.received || 0, dl_total: m.total || 0,
                             dl_error: CoreText.tr(m.error || "") }
            if (st !== was) pageReload.restart()
        } else if (page && page.versions.some(v => v.rom_id === m.rom_id)) pageReload.restart()
    }

    // ---------- Game actions ----------
    function download(g) {
        api("POST", "/api/v1/games/" + g.rom_id + "/download", {}, function (r, err) {
            if (err) toasts.show(err, "error")
            else toasts.show(qsTr("Downloading %1 (%2).").arg(g.name).arg(fmtSize(g.fs_size)), "info")
        })
    }
    function cancelDownload(g) {
        api("GET", "/api/v1/downloads", null, function (list) {
            const d = (list || []).find(x => x.rom_id === g.rom_id && ["queued", "downloading", "verifying", "extracting", "failed", "paused"].indexOf(x.state) >= 0)
            if (d) api("DELETE", "/api/v1/downloads/" + d.id, null, function () { libReload.restart() })
        })
    }
    function deleteLocal(g) {
        menu.open(qsTr("Delete “%1” from this device?").arg(g.name), qsTr("The game stays available on RomM and can be downloaded again."),
                  [{ id: "no", label: qsTr("Cancel") }, { id: "yes", label: qsTr("Delete from this device") }], function (c) {
            if (c !== "yes") return
            api("DELETE", "/api/v1/games/" + g.rom_id + "/local", null, function (r, err) {
                if (err) { toasts.show(CoreText.tr(err), "error"); return }
                toasts.show(qsTr("%1 deleted from this device.").arg(g.name), "ok")
                // Back to the library, where the game was chosen.
                if (gameSettingsPage.visible) gameSettingsPage.close()
                if (overlay === "game") closeGame()
            })
        })
    }
    // ---------- Game page ----------
    function openGame(romId) {
        api("GET", "/api/v1/games/" + romId + "?lang=" + uiLang, null, function (d, err) {
            if (!d) { toasts.show(err, "error"); return }
            const first = page === null || overlay !== "game"
            // Another game: its save states, not the last one's, until they are read.
            if (!page || page.game.rom_id !== d.game.rom_id) pageStates = []
            page = d
            pageGame = toRow(d.game)
            pageDownload = null
            if (first) { pageFacts = null; gamePage.reset(); videoRested = false; overlay = "game"; sfx.play("accept") }
            loadFacts(romId)
            loadStates(romId)
            loadTrailer(pageGame)
        })
    }
    // Trailer: the core fetches it once from RomM (with the token) and plays it from disk.
    property string pageTrailer: ""
    property string pageTrailerState: ""   // "", "loading", "ready", "error: …"
    // The game page's video: RomM's trailer, else ScreenScraper's capture of the game being played
    // (both prepared by the core as local files).
    function loadTrailer(g) {
        if (!g) { pageTrailer = ""; pageTrailerState = ""; return }
        if (pageTrailerState === "loading" && pageTrailerFor === g.rom_id) return
        pageTrailerFor = g.rom_id
        pageTrailer = ""
        pageTrailerState = "loading"
        const gameplay = function () {
            api("POST", "/api/v1/games/" + g.rom_id + "/gameplay", { page: true }, function (r, err) {
                if (pageTrailerFor !== g.rom_id) return
                if (r && r.path) { pageTrailer = fileUrl(r.path, 0); pageTrailerState = "ready" }
                else pageTrailerState = "error: " + (err || "")
            })
        }
        if (!g.trailer) { gameplay(); return }
        api("POST", "/api/v1/games/" + g.rom_id + "/trailer", {}, function (r, err) {
            if (pageTrailerFor !== g.rom_id) return
            if (r && r.path) { pageTrailer = fileUrl(r.path, 0); pageTrailerState = "ready" }
            else gameplay()
        })
    }
    property int pageTrailerFor: -1
    // A better video arrived for the page shown (Videos in HD): in place of the coarse one, not
    // under the eyes of someone watching it in full screen.
    function onBetterVideo(m) {
        if (pageTrailerFor !== m.rom_id || overlay !== "game") return
        if (attract) { betterVideo = m; return }
        betterVideo = null
        pageTrailer = fileUrl(m.path, 0); pageTrailerState = "ready"
    }
    property var betterVideo: null
    onAttractChanged: if (!attract && betterVideo) onBetterVideo(betterVideo)
    // Video background: once the selection rests, the core fetches a video of the game being
    // played (ScreenScraper's gameplay capture, else RomM's trailer) and the library plays it.
    property string bgVideo: ""
    property int bgVideoFor: -1
    readonly property bool bgVideoWanted: win.bgVideos
                                          && win.view === "library" && win.overlay === ""
    Timer {
        id: bgVideoDelay
        interval: 900
        onTriggered: {
            const g = win.focusedGame
            if (!g || !win.bgVideoWanted || g.rom_id === win.bgVideoFor) return
            win.bgVideoFor = g.rom_id
            win.bgVideo = ""
            api("POST", "/api/v1/games/" + g.rom_id + "/gameplay", {}, function (r, err) {
                if (win.bgVideoFor === g.rom_id && r && r.path) win.bgVideo = fileUrl(r.path, 0)
                if (!r && err) console.log("No video for " + g.name + ": " + err)
                // The neighbours' videos fetched meanwhile, so the next one starts at once.
                for (const n of win.neighbours()) api("POST", "/api/v1/games/" + n + "/gameplay", {}, function () {})
            })
        }
    }
    // The games beside the one selected (rom ids), whose videos are fetched ahead.
    function neighbours() {
        const out = []
        if (folder) {
            for (const d of ["right", "left"]) {
                const n = Shelf.move(layout.tiles, focusIndex, d)
                if (n !== focusIndex && rows[layout.tiles[n].idx]) out.push(rows[layout.tiles[n].idx].rom_id)
            }
        } else if (homeZone === "row") {
            for (const k of [rowIndex + 1, rowIndex - 1]) if (k >= 0 && k < recents.length) out.push(recents[k])
        }
        return out
    }
    onFocusedGameChanged: {
        videoRested = false
        if (focusedGame && focusedGame.rom_id === bgVideoFor) return
        bgVideo = ""; bgVideoFor = -1
        if (bgVideoWanted) bgVideoDelay.restart()
    }
    onBgVideoWantedChanged: if (bgVideoWanted && bgVideoFor === -1) bgVideoDelay.restart()
    // Attract: after a few seconds without input on the library (5 by default, prefs.attractDelay; 0: never), once the selected game's video plays, the
    // library fades out and leaves the video; any input brings it back (that input only wakes it),
    // and so does a minute of it (see videoRested).
    property double lastActivity: Date.now()
    property bool attract: false
    readonly property bool attractAllowed: prefs.attractDelay > 0 && view === "library" && (overlay === "" || (overlay === "game" && !gameSettingsPage.visible)) && ready && !gameMode
                                           && !menu.visible && !search.visible && !sidePanel
                                           && !nameEntry.visible && !sortMenu.visible
                                           && libModel.count > 0 && ambience.videoShown && !videoRested
    onAttractAllowedChanged: if (!attractAllowed) attract = false
    // X pressed while the video was starting again: full screen once it plays.
    property bool attractNext: false
    Connections {
        target: ambience
        function onVideoShownChanged() {
            if (!ambience.videoShown || !win.attractNext) return
            win.attractNext = false
            if (win.overlay === "game") Qt.callLater(function () { win.attract = true })
        }
    }
    onPageTrailerChanged: attractNext = false
    function touch() {
        attractNext = false
        lastActivity = Date.now()
        if (!attract) return false
        attract = false
        return true
    }
    Timer {
        interval: 250; repeat: true
        running: win.attractAllowed && !win.attract
        onTriggered: if (Date.now() - win.lastActivity >= prefs.attractDelay * 1000) win.attract = true
    }
    // After a minute alone on screen (prefs.attractRest; 0: never), the video goes on dimmed and the games
    // come back; it stays paused until another game is selected.
    property bool videoRested: false
    Timer {
        interval: Math.max(1, prefs.attractRest) * 1000
        running: win.attract && prefs.attractRest > 0
        onTriggered: { win.videoRested = true; win.attract = false }
    }
    // Studios, series and screenshots (RomM).
    property var pageFacts: null
    // The game's save states here (Continue, and the menu of all of them on its page).
    property var pageStates: []
    // The game's manual (RomM's): the core keeps a copy on disk; a PDF opens from it, a text
    // manual comes in the answer.
    // A game's RetroAchievements (AchievementsView).
    function openAchievements(g) {
        sfx.play("accept")
        api("GET", "/api/v1/games/" + g.rom_id + "/achievements", null, function (r, err) {
            if (err || !r) { toasts.show(err || qsTr("RomM lists no achievements for this game"), "error"); return }
            achievementsView.open(g.name, r)
        })
    }
    // The manual of the game being played, from the Guide menu.
    function openManualFor(g) {
        sfx.play("accept")
        api("GET", "/api/v1/games/" + g.rom_id + "/manual", null, function (r, err) {
            if (err || !r) { toasts.show(err || qsTr("no manual in RomM for this game"), "error"); return }
            if (r.kind === "pdf") manualViewer.open(g.name, "pdf", localUrl(r.path))
            else manualViewer.open(g.name, r.kind, r.text || "")
        })
    }
    function openManual(g) {
        sfx.play("accept")
        api("GET", "/api/v1/games/" + g.rom_id + "/manual", null, function (r, err) {
            if (err || !r) { toasts.show(err || qsTr("no manual in RomM for this game"), "error"); return }
            if (!pageGame || pageGame.rom_id !== g.rom_id) return
            if (r.kind === "pdf") manualViewer.open(g.name, "pdf", localUrl(r.path))
            else manualViewer.open(g.name, r.kind, r.text || "")
        })
    }
    // A file of this machine as a file: URL (C:\x on Windows becomes file:///C:/x).
    function localUrl(path) {
        const p = String(path).replace(/\\/g, "/")
        return "file://" + (p.startsWith("/") ? "" : "/") + encodeURI(p).replace(/#/g, "%23").replace(/\?/g, "%3F")
    }
    function loadStates(romId) {
        api("GET", "/api/v1/games/" + romId + "/states", null, function (l) {
            const list = Array.isArray(l) ? l : []
            if (page && page.game.rom_id === romId && JSON.stringify(list) !== JSON.stringify(pageStates)) pageStates = list
        })
    }
    function loadFacts(romId) {
        api("GET", "/api/v1/games/" + romId + "/facts?lang=" + uiLang, null, function (f) {
            if (f && page && page.versions.some(v => v.rom_id === romId)) pageFacts = f
        })
    }
    function reloadGame() { if (page && overlay === "game") openGame(page.game.rom_id) }
    Timer { id: pageReload; interval: 250; onTriggered: win.reloadGame() }
    function closeGame() {
        overlay = ""
        page = null
        pageGame = null
        pageDownload = null
        pageFacts = null
        pageTrailer = ""; pageTrailerState = ""; pageTrailerFor = -1
        libReload.restart()
    }
    function link(g) {
        api("POST", "/api/v1/games/" + g.rom_id + "/link", {}, function (r, err) {
            if (err) toasts.show(err, "error")
            else if (r && r.temporary) toasts.show(qsTr("%1 is downloaded to be played: a temporary copy, removed first when space is needed.").arg(g.name), "info")
            else if (r && r.downloading) toasts.show(qsTr("%1 is compressed on RomM: it is downloaded instead.").arg(g.name), "info")
            else toasts.show(qsTr("%1 is ready to play from the network.").arg(g.name), "ok")
            reloadGame(); libReload.restart()
        })
    }
    function unlink(g) {
        api("DELETE", "/api/v1/games/" + g.rom_id + "/link", null, function (r, err) {
            if (err) toasts.show(err, "error")
            reloadGame(); libReload.restart()
        })
    }
    // Controls, at one of three levels ("all", "console:<slug>", "game:<rom id>"): a setting
    // changed, or a console button given to the pad button pressed next.
    function controlsUrl(scope) {
        if (scope.startsWith("console:")) return "/api/v1/consoles/" + encodeURIComponent(scope.substring(8)) + "/controls"
        if (scope.startsWith("game:")) return "/api/v1/games/" + scope.substring(5) + "/controls"
        return "/api/v1/controls"
    }
    function controlsShow(scope, r) {
        if (scope.startsWith("console:")) { if (settingsPage.consoleSlug === scope.substring(8)) settingsPage.consoleControls = r }
        else if (scope.startsWith("game:")) { if (pageGame && "game:" + pageGame.rom_id === scope) gameSettingsPage.controls = r }
        else settingsPage.controlsAll = r
    }
    function ownLine(id, view, url, done) { gameActions.ownLine(id, view, url, done) }
    function controlsChange(scope, body) {
        api("POST", controlsUrl(scope), body, function (r, err) {
            if (err) { toasts.show(CoreText.tr(err), "error"); return }
            controlsShow(scope, r)
            // The game's page says which controller it gets.
            if (scope.startsWith("game:") && (body.key === "device" || body.key === "*")) reloadGame()
        })
    }
    // "Press the button for…": the core sends the next pad button pressed (a "capture" event)
    // instead of moving in Borne; ten seconds, else nothing changes.
    property var capture: null
    function startCapture(scope, button, name) {
        capture = { scope: scope, button: button, name: name }
        api("POST", "/api/v1/controls/capture", { on: true }, function () {})
        captureTimer.restart()
    }
    // Which button is the PlayStation's cross (a Nintendo pad behind Steam): asked once, before the
    // first of its games, or from the settings; `then` after the answer, or without one.
    function askCross(then) {
        capture = { cross: true, then: then, wrong: false }
        api("POST", "/api/v1/controls/capture", { on: true }, function () {})
        captureTimer.restart()
    }
    // The same press can be heard a second time, on the real pad: not a press in Borne.
    property real captureEnded: 0
    function endCapture(pad) {
        const c = capture
        if (c && c.cross && pad && pad !== "a" && pad !== "b") {
            capture = { cross: true, then: c.then, wrong: true }
            api("POST", "/api/v1/controls/capture", { on: true }, function () {})
            captureTimer.restart()
            return
        }
        capture = null
        captureEnded = Date.now()
        captureTimer.stop()
        if (!c) return
        if (c.cross) {
            if (pad) sfx.play("accept")
            else api("POST", "/api/v1/controls/capture", { on: false }, function () {})
            api("POST", "/api/v1/controls/cross", { button: pad || "later" }, function (r, err) {
                if (err) toasts.show(err, "error")
                else if (pad) toasts.show(qsTr("Done: ✕, ○, □ and △ are in place. To change them: Settings → Controllers."), "ok")
                if (r) settingsPage.controlsAll = r
                if (c.then) c.then()
            })
            return
        }
        if (pad) { sfx.play("accept"); controlsChange(c.scope, { button: c.button, pad: pad }) }
        else api("POST", "/api/v1/controls/capture", { on: false }, function () {})
    }
    Timer {
        id: captureTimer
        interval: win.capture && win.capture.cross ? 30000 : 10000
        onTriggered: { win.endCapture(""); toasts.show(qsTr("No button pressed: nothing changed."), "info") }
    }

    // Playing: the core starts the emulator; Borne steps aside (game mode) until it quits. The
    // launch screen covers the passage both ways (LaunchScreen.qml).
    property var session: null
    property var launchGame: null
    property string launchPhase: ""
    property string launchNote: ""
    // `state`: from one of its save states (its name), else as the game itself starts.
    property string launchState: ""
    // The pads chosen on "Who's playing?" for the game being started (their places, player 1
    // first), null when not asked; forgotten when the game ends.
    property var launchPlayers: null
    // The most players a console's emulators take (core: controls::max_players).
    function consoleMaxPlayers(slug) { return slug === "switch" ? 8 : slug === "snes" || slug === "sfam" ? 5 : 4 }
    // The most players a game is made for: its library row's, else its player count ("1-4").
    function gamePlayersMax(g) {
        const i = indexByRom[g.rom_id]
        const r = i !== undefined ? rows[i] : null
        const counted = String(g.players || (r ? r.players : "") || "").split(/[^0-9]+/).map(Number).filter(n => n > 0 && n <= 100)
        return Math.max(g.players_max || 0, r ? r.players_max || 0 : 0, counted.length ? Math.max.apply(null, counted) : 0)
    }
    // Play: a game made for several, with two pads or more connected, first asks who plays.
    function play(g, anyway, state) {
        if (session && session.running) return
        const chosen = launchPlayers && launchGame && launchGame.rom_id === g.rom_id
        const most = Math.min(gamePlayersMax(g), consoleMaxPlayers(g.platform_slug))
        if (chosen || anyway || most < 2) { startPlay(g, anyway, state); return }
        api("GET", "/api/v1/pads", null, function (p) {
            const names = p && p.pads ? p.pads : []
            if (names.length < 2) { startPlay(g, anyway, state); return }
            sfx.play("accept")
            whoPlays.power = p && p.power ? p.power : []
            whoPlays.open(g.name, most, names, p.last === undefined || p.last === null ? 0 : p.last, function (places) {
                launchPlayers = places
                launchGame = g
                startPlay(g, anyway, state)
            })
        })
    }
    function startPlay(g, anyway, state, saves) {
        if (session && session.running) return
        if (launchGame && launchGame.rom_id !== g.rom_id) launchPlayers = null
        sfx.play("accept")
        launchGame = g; launchNote = ""; launchPhase = "starting"; launchState = state || ""
        const body = {}
        if (anyway) body.anyway = true
        if (state) body.state = state
        if (launchPlayers && launchPlayers.length) body.players = launchPlayers
        if (saves) body.saves = saves
        api("POST", "/api/v1/games/" + g.rom_id + "/play", body, function (r, err) {
            if (err) { launchPhase = ""; toasts.show(err, "error"); return }
            // A save changed here and on another device: which one to keep, then the game starts.
            if (r && r.conflicts) {
                launchPhase = ""
                saveConflict.open(r.conflicts, true, function (choices) {
                    if (choices) win.startPlay(g, anyway, state, choices)
                })
                return
            }
            if (r && r.ask_cross) {
                launchPhase = ""
                askCross(function () { win.startPlay(g, anyway, state, saves) })
                return
            }
            // This console's games need what this computer lacks: said before its first game.
            if (r && r.needs) {
                launchPhase = ""
                needsAsk.gameToPlay = g
                const forGame = r.needs.some(n => n.game)
                needsAsk.title = qsTr("Before playing %1").arg(forGame ? r.game : r.console)
                needsAsk.body = ConsoleNeeds.warnings(r.needs).join("\n\n")
                needsAsk.footer = forGame ? qsTr("Asked once for this game. If Borne is wrong, play anyway: it will not ask again.")
                                          : qsTr("Asked once for this console.")
                needsAsk.shown = true
                return
            }
            if (r && r.downloading) {
                launchPhase = ""
                toasts.show(qsTr("%1 is compressed on RomM: it is downloaded first and starts as soon as it is ready.").arg(r.downloading), "info")
                return
            }
            if (r && r.preparing) {
                launchPhase = ""
                toasts.show(qsTr("Preparing %1: its compressed package (.nsz) is unpacked once for the emulator. The game starts as soon as it is ready.").arg(r.preparing), "info")
                return
            }
            if (r && r.installing) {
                launchPhase = ""
                if (r.after) toasts.show(qsTr("%1 is installed after %2, which is being installed now. The game starts as soon as it is ready.").arg(r.installing).arg(r.after), "info")
                else toasts.show(qsTr("Installing %1… the game starts as soon as it is ready.").arg(r.installing), "info")
                return
            }
            onSession(r)
        })
    }
    // Escape during a game (macOS; Linux catches it in the core): Borne's question, not the
    // emulator's menu. Pressed again while asked, the game goes on.
    // (The launcher's `quitKey`, absent when the page runs elsewhere: connected once loaded.)
    function quitKeyPressed() {
        if (!win.session || !win.session.running) return
        if (win.session.paused) quitAsk.chosen("resume")
        else win.api("POST", "/api/v1/session/ask", {}, function () {})
    }
    // The game to start again once it has ended (Guide menu: the controllers changed).
    property var restartGame: null
    Timer { id: restartLater; interval: 1500; onTriggered: { const g = win.restartGame; win.restartGame = null; if (g) win.play(g) } }
    // An invitation from a friend: asked over whatever is shown — A joins, B declines; the answer
    // and a session that could not start arrive as toasts.
    function onNetplay(m) {
        if (m.event === "invite") {
            menu.open(qsTr("%1 invites you to %2").arg(m.from || qsTr("A friend")).arg(m.name), "",
                [{ id: "join", label: qsTr("Join") }, { id: "decline", label: qsTr("Decline") }],
                function (c) { win.api("POST", "/api/v1/netplay/respond", { invite: m.invite, game: m.game, accept: c === "join" }, function () {}) }, 0, "decline")
        } else if (m.event === "answer" && !m.accepted) toasts.show(CoreText.tr(m.error || "declined"), "error")
        else if (m.event === "start_failed") toasts.show(CoreText.tr(m.error), "error")
    }

    // The game whose time left was said (a child profile's day, `onSession`).
    property int timeTold: -1
    function onSession(s) {
        // The end of another game than the one running is not this one's end.
        if (s && !s.running && session && session.running && s.rom_id !== undefined && s.rom_id !== session.rom_id) return
        session = s
        if (typeof quitKey !== "undefined" && quitKey) quitKey.active = !!(s && s.running)
        if (s && s.running) {
            // The launch screen shows the game that runs, whichever started it.
            if (!launchGame || launchGame.rom_id !== s.rom_id) {
                const i = indexByRom[s.rom_id]
                launchGame = pageGame && pageGame.rom_id === s.rom_id ? pageGame : i !== undefined && rows[i] ? rows[i] : { rom_id: s.rom_id, name: s.name }
            }
            gameMode = true
            // A child profile with little time left today: said once, as the game starts.
            if (s.time_left !== null && s.time_left !== undefined && s.time_left <= 300 && !s.paused && timeTold !== s.rom_id) {
                timeTold = s.rom_id
                toasts.show(qsTr("%n minute(s) of play left today.", "", Math.max(1, Math.ceil(s.time_left / 60))), "info")
            }
            // A new game: the resume offer may come back, for this one or another.
            resumeDismissed = false
            launchPhase = "starting"; launchStarted.restart()
        } else {
            timeTold = -1
            launchPlayers = null
            gameMode = false
            if (restartGame && s && !s.waiting) restartLater.restart()
            // The game moves to the other emulator, which must be installed or prepared first.
            if (s && s.waiting) {
                launchPhase = ""
                const w = s.waiting
                if (w.installing) toasts.show(qsTr("Installing %1… the game starts as soon as it is ready.").arg(w.installing), "info")
                else if (w.preparing) toasts.show(qsTr("Preparing %1: its compressed package (.nsz) is unpacked once for the emulator. The game starts as soon as it is ready.").arg(w.preparing), "info")
                return
            }
            // An emulator opened from the Developer settings: back to them.
            if (s && s.tool) {
                launchPhase = ""
                if (s.kept) toasts.show(qsTr("RetroArch: %n setting(s) of your own kept, added on top of Borne's before each game.", "", s.kept), "info")
                settingsActions.loadSettings()
                return
            }
            if (s && s.error) { launchPhase = ""; toasts.show(CoreText.tr(s.error), "error") }
            else {
                launchNote = s && s.saving ? qsTr("Sending the save to RomM…") : ""
                launchPhase = "ending"; launchEnded.restart()
            }
            resumeDue = true
            reloadGame(); libReload.restart()
        }
    }
    function onSaves(m) {
        const note = m.note
        // Cut off by a crash while the game wrote it: Borne put the last whole one back.
        if (m.mended) toasts.show(qsTr("The game was cut off while saving. Your save from before is back: %1.").arg(When.when(m.mended)), "info")
        // The game's save was last written by another of its versions.
        if (m.edition) toasts.show((m.edition.erased ? qsTr("This version could not read the save of the other one (%1): it now has its own.")
                                                     : qsTr("You went on from your save of the other version (%1).")).arg(m.edition.from), "info")
        // A save changed on another device meanwhile: asked once back in Borne (or, for a game
        // that was waiting for its download, before it starts).
        if (m.conflicts && m.conflicts.length) {
            if (m.before_play) {
                saveConflict.open(m.conflicts, true, function (choices) {
                    if (choices) win.startPlay({ rom_id: m.rom_id, name: m.conflicts[0].game }, false, "", choices)
                })
            } else {
                if (launchPhase === "ending") launchNote = qsTr("A save changed on another device.")
                saveConflict.open(m.conflicts, false, function (choices) {
                    if (!choices) return
                    win.api("POST", "/api/v1/games/" + m.rom_id + "/saves", { choices: choices }, function (r, err) {
                        if (err) toasts.show(qsTr("RomM unreachable: Borne asks again before the next game."), "info")
                        else toasts.show(qsTr("Save kept. The other copy is in the archive."), "info")
                    })
                })
            }
            return
        }
        const text = !note ? "" : note === "save sent to RomM" ? qsTr("Save sent to RomM.") : qsTr("RomM unreachable: the save will be sent later.")
        if (launchPhase === "ending") launchNote = text
        else if (note && note !== "save sent to RomM") toasts.show(text, "info")
    }
    // The emulator's window covers the screen within a few seconds; then "playing".
    Timer { id: launchStarted; interval: 4000; onTriggered: if (win.launchPhase === "starting") win.launchPhase = "playing" }
    Timer { id: launchEnded; interval: 1400; onTriggered: if (win.launchPhase === "ending") win.launchPhase = "" }
    GameActions {
        id: gameActions
        win: win
        ambience: ambience
        gamePage: gamePage
        gameSettingsPage: gameSettingsPage
        menu: menu
        nameEntry: nameEntry
        settingsActions: settingsActions
        sfx: sfx
        toasts: toasts
    }
    // The core restarts on the new version once the UI has quit.
    Timer { id: quitForUpdate; interval: 800; onTriggered: Qt.quit() }
    SettingsActions {
        id: settingsActions
        win: win
        nameEntry: nameEntry
        toasts: toasts
        settingsPage: settingsPage
        sfx: sfx
        prefs: prefs
        menu: menu
        home: home
        designTuner: designTuner
        devConsolePicker: devConsolePicker
        diag: diag
        friends: friendsPanel
        deviceCheck: deviceCheck
        quitForUpdate: quitForUpdate
        search: search
        libReload: libReload
    }
    // ---------- Library: tabs, filter, order ----------
    function setTab(t) {
        folder = null
        if (t === libTab) { homeZone = t === "store" ? "wall" : "row"; relayout(); return }
        sfx.play("move")
        focusRom = -1
        homeZone = t === "store" ? "wall" : "row"
        if (t === "store") wallIndex = 0
        else rowIndex = 0
        libTab = t
    }
    // The rail: the profile, Home, Store, Downloads, Settings, Quit.
    readonly property var railItems: [
        { id: "profile", label: activeProfile ? qsTr("%1 · change profile").arg(activeProfile.name) : qsTr("Profiles"), icon: "" },
        { id: "home", label: qsTr("Home"), icon: "home" },
        { id: "store", label: qsTr("Store"), icon: "store" },
        { id: "search", label: qsTr("Search"), icon: "search" },
        { id: "downloads", label: qsTr("Downloads"), icon: "download" },
        { id: "stats", label: qsTr("Statistics"), icon: "stats" },
        { id: "settings", label: qsTr("Settings"), icon: "settings" },
        { id: "quit", label: qsTr("Quit Borne"), icon: "power" }
    ]
    // What becomes of the downloads under way once Borne is closed.
    function quitNote() {
        if (!rows.some(g => ["queued", "downloading", "verifying", "extracting"].indexOf(g.dl_state) >= 0)) return ""
        const b = settings ? settings.background : null
        return b && b.on && !b.error ? qsTr("Your downloads go on with Borne closed.") : qsTr("Your downloads wait, and go on the next time Borne opens.")
    }
    function railAction(id) {
        if (id === "home") setTab("home")
        else if (id === "store") setTab("store")
        else if (id === "downloads") { sfx.play("accept"); openDownloads() }
        else if (id === "stats") { sfx.play("accept"); openStats("") }
        else if (id === "search") openSearch("", false)
        else if (id === "settings") settingsActions.settingsMenu()
        else if (id === "profile") { sfx.play("back"); showProfiles() }
        else if (id === "quit") askQuit()
    }
    // Your order: the Store's console selected one place left (-1) or right (+1).
    function moveConsole(d) {
        const c = wall[wallIndex]
        if (!c) return
        const list = storeConsoles.map(x => x.slug)
        const p = list.indexOf(c.slug)
        // Its neighbour among the cards (consoles without games to discover are skipped).
        const other = wall[wallIndex + d]
        if (p < 0 || !other || other.all) return
        const q = list.indexOf(other.slug)
        list[p] = other.slug; list[q] = c.slug
        const rest = customOrder.filter(x => list.indexOf(x) < 0)
        prefs.consoleCustom = JSON.stringify(list.concat(rest))
        prefs.consoleOrder = "custom"
        wallIndex += d
        sfx.play("move")
    }
    // Y: in a folder, the order of its games; on the home and the Store, the consoles' order.
    function sortSections() {
        if (!folder) return [{ title: qsTr("Order of the consoles"), kind: "consoles",
                               items: Shelf.consoleOrders().map(o => ({ id: o.id, label: o.label, hint: o.hint, on: o.id === prefs.consoleOrder })) }]
        return [{ title: qsTr("Sort by"), kind: "sort", items: Shelf.sortsFor(libTab).map(x => ({ id: x.id, label: x.label, hint: x.hint, on: x.id === sortId })) }]
    }
    // X in the Store's folders: what to narrow their games by.
    function openFilters() {
        sfx.play("accept")
        filterPanel.open(Shelf.pick(rows, shelfOptions).map(i => rows[i]), filters, !consoleFilter)
    }
    function applyFilters(chips) {
        if (chips.map(c => c.id).join() === filters.map(c => c.id).join()) return
        picking = false
        focusRom = -1
        filters = chips
        relayout()
    }
    function openSort() {
        sortMenu.sections = sortSections()
        sortMenu.index = Math.max(0, sortMenu.flat.findIndex(x => sortMenu.sections[x.section].items.find(i => i.id === x.id).on))
        sortMenu.visible = true
        sfx.play("accept")
    }
    function applySort(pick) {
        const kind = sortMenu.sections[pick.section].kind
        if (kind === "consoles") prefs.consoleOrder = pick.id
        else {
            focusRom = -1
            if (libTab === "store") prefs.sortStore = pick.id
            else prefs.sortHome = pick.id
        }
        sortMenu.visible = false
        sfx.play("accept")
    }
    function handleSort(a) {
        const m = sortMenu
        if (a === "b" || a === "y") { sfx.play("back"); m.visible = false }
        else if (a === "up" && m.index > 0) { m.index--; sfx.play("move") }
        else if (a === "down" && m.index < m.flat.length - 1) { m.index++; sfx.play("move") }
        else if (a === "a" && m.picked) applySort(m.picked)
    }
    // A: a game opens its page; "See all", a collection or a console of the Store opens its folder.
    function primaryAction() {
        if (folder) { if (focusedGame) openGame(focusedGame.rom_id); return }
        if (homeZone === "rail") { const r = railItems[railIndex]; if (r) railAction(r.id); return }
        if (libTab === "store") { if (wall[wallIndex]) enterConsole(wall[wallIndex].slug); return }
        if (homeZone === "shelf") { openCollection(collections[shelfIndex]); return }
        // Every game opens its page, the resume card's too: "Continue" is its first button there.
        if (rowGame) openGame(rowGame.rom_id)
        else if (rowIndex === recents.length) openFolder({ kind: "all", slug: "", name: hackSide ? qsTr("All my hack-ROMs") : qsTr("All my games") })
    }
    // The arrows outside a folder.
    function moveHome(a) {
        const step = (cur, d, n) => { const j = cur + d; if (j < 0 || j >= n) return cur; sfx.play("move"); return j }
        if (homeZone === "rail") {
            if (a === "up") railIndex = step(railIndex, -1, railItems.length)
            else if (a === "down") railIndex = step(railIndex, 1, railItems.length)
            else if (a === "right") { sfx.play("move"); homeZone = libTab === "store" ? "wall" : "row" }
            return
        }
        const toRail = () => { sfx.play("move"); railIndex = libTab === "store" ? 2 : 1; homeZone = "rail" }
        if (libTab === "store") {
            if (a === "left") { if (wallIndex === 0) toRail(); else wallIndex = step(wallIndex, -1, wall.length) }
            else if (a === "right") wallIndex = step(wallIndex, 1, wall.length)
            return
        }
        if (homeZone === "row") {
            if (a === "left") { if (rowIndex === 0) toRail(); else rowIndex = step(rowIndex, -1, recents.length + 1) }
            else if (a === "right") rowIndex = step(rowIndex, 1, recents.length + 1)
            else if (a === "down" && collections.length) { sfx.play("move"); homeZone = "shelf" }
        } else if (homeZone === "shelf") {
            if (a === "left") { if (shelfIndex === 0) toRail(); else shelfIndex = step(shelfIndex, -1, collections.length) }
            else if (a === "right") shelfIndex = step(shelfIndex, 1, collections.length)
            else if (a === "up") { sfx.play("move"); homeZone = "row" }
        }
    }
    // The profile's statistics: a year (empty: the latest played).
    function openStats(year) {
        api("GET", "/api/v1/stats" + (year ? "?year=" + year : ""), null, function (r, err) {
            if (err) { toasts.show(CoreText.tr(err), "error"); return }
            statsPanel.stats = r
            statsPanel.open()
        })
    }
    // Downloads, the statistics or the storage open beside the rail.
    readonly property bool sidePanel: downloadsPanel.shown || statsPanel.shown || storagePanel.shown
    function openStorage() {
        storagePanel.storage = null
        storagePanel.open()
        refreshStorage()
    }
    function refreshStorage() {
        api("GET", "/api/v1/storage", null, function (r, err) {
            if (r) storagePanel.storage = r; else { toasts.show(CoreText.tr(err), "error"); storagePanel.close() }
        }, 60000)
    }
    function openDownloads() {
        downloadsPanel.open()
        refreshDownloads()
    }
    function refreshDownloads() {
        api("GET", "/api/v1/downloads", null, function (l) { if (l) downloadsPanel.downloads = l })
    }
    Timer { id: downloadsRefresh; interval: 400; onTriggered: win.refreshDownloads() }

    // ---------- Screens ----------
    // The parent code (ParentCode.qml): checked, or chosen twice; cb(code), or cb(null) on B.
    function askParentCode(why, cb) { parentCode.ask(why, cb) }
    function chooseParentCode(why, cb) { parentCode.choose(why, cb) }
    function showWelcome() {
        onboarding = true
        startScreens.welcome.open()
        view = "welcome"
        api("GET", "/api/v1/pads", null, function (p) { if (p && p.pads) startScreens.welcome.pads = p.pads })
    }
    function showServer() {
        startScreens.setup.reset(status && status.server_url ? status.server_url : "http://")
        view = "server"
    }
    function askText(title, text, cb, placeholder) { nameEntry.open(title, text, cb, placeholder) }
    function showProfiles() {
        refreshStatus(function (s) {
            if (!s) return
            startScreens.picker.profiles = s.profiles
            startScreens.picker.lastUsed = s.active_profile ? s.active_profile.id : ""
            startScreens.picker.focusLastUsed()
            view = "profiles"
        })
    }
    // The profile chosen on the profiles screen whose library is opening ("" otherwise).
    property string enteringProfile: ""
    onReadyChanged: if (ready) enteringProfile = ""
    // Never held there long: a library slow to answer is shown as it comes.
    onEnteringProfileChanged: if (enteringProfile !== "") enterCap.restart()
    Timer { id: enterCap; interval: 6000; onTriggered: if (win.enteringProfile !== "") { win.ready = true; win.enteringProfile = "" } }
    function enterLibrary(profile, code) {
        if (!code && leaveCode) code = leaveCode
        leaveCode = ""
        api("POST", "/api/v1/profiles/" + profile.id + "/activate", code ? { code: code } : {}, function (r, err, xhr) {
            // Leaving a child profile: the parent code, then again.
            if (err && coreError(xhr) === "parent code needed") {
                enteringProfile = ""
                askParentCode(qsTr("Leaving a child profile asks the parent code."), function (c) { if (c) win.enterLibrary(profile, c) })
                return
            }
            if (err) { enteringProfile = ""; toasts.show(err, "error"); return }
            refreshStatus()
            settingsActions.loadSettings()
            // A library already loaded shows at once; it is refreshed for this profile behind.
            if (ready) enteringProfile = ""
            view = "library"
            libTab = "home"; folder = null; homeZone = "row"; rowIndex = 0; shelfIndex = 0; focusRom = -1; wallIndex = 0; hackWanted = false; sideDue = true; sideMove = null
            loadPlatforms()
            loadLibrary(true)
        })
    }
    function startPairing(profile) {
        pairingProfile = profile
        pairing = null
        view = "pairing"
        api("POST", "/api/v1/profiles/" + profile.id + "/pair", {}, function (p, err) {
            if (err) pairing = { state: "error", error: err, user_code: "", verification_url: "", expires_at: 0 }
            else { pairing = p; qrRevision++ }
        })
    }
    function deleteProfile(p, code) {
        // The parent code goes in the body, never in the URL (where a server log would keep it).
        api("DELETE", "/api/v1/profiles/" + p.id, code ? { code: code } : {}, function (r, err, xhr) {
            if (err && coreError(xhr) === "parent code needed") {
                askParentCode(qsTr("Deleting this profile asks the parent code."), function (c) { if (c) win.deleteProfile(p, c) })
                return
            }
            if (err) toasts.show(err, "error")
            showProfiles()
        })
    }
    function profileOptions(p) {
        menu.open(p.name, p.paired ? qsTr("RomM account: %1").arg(p.romm_user) : qsTr("Profile not paired"),
                  [{ id: "login", label: qsTr("Sign in with the password"), detail: p.romm_user ? p.romm_user : "" },
                   { id: "pair", label: p.paired ? qsTr("Pair with RomM again") : qsTr("Pair with RomM"), detail: qsTr("With a code, from the phone") },
                   { id: "rename", label: qsTr("Rename") },
                   { id: "delete", label: qsTr("Delete profile"), detail: qsTr("Its saves stay on disk") },
                   { id: "close", label: qsTr("Close") }], function (c) {
            if (c === "login") {
                if (p.romm_user) profileLogin(p.romm_user, p.id)
                else nameEntry.open(qsTr("RomM user name"), "", function (u) { profileLogin(u, p.id) }, qsTr("User name"))
            }
            else if (c === "pair") startPairing(p)
            else if (c === "rename") nameEntry.open(qsTr("Rename profile"), p.name, function (name) {
                api("PUT", "/api/v1/profiles/" + p.id, { name: name }, function (r, err) { if (err) toasts.show(err, "error"); showProfiles() })
            })
            else if (c === "delete") menu.open(qsTr("Delete profile “%1”?").arg(p.name), qsTr("Its RomM pairing will be forgotten on this device."),
                                               [{ id: "no", label: qsTr("Cancel") }, { id: "yes", label: qsTr("Delete") }], function (c2) {
                if (c2 === "yes") deleteProfile(p)
            })
        })
    }
    // Adding a profile: pick the RomM account in the server's list (when a profile of an
    // administrator may read it), type its password, done. Otherwise type the account's name; or
    // approve a code from the phone as before.
    function addProfile() {
        api("GET", "/api/v1/romm/accounts", null, function (r) {
            const accounts = r && r.accounts ? r.accounts.filter(a => !a.profile) : null
            const items = []
            if (accounts) for (const a of accounts)
                items.push({ id: "acc:" + a.username, label: a.username, detail: a.role === "admin" ? qsTr("Administrator") : a.role === "viewer" ? qsTr("Viewer") : qsTr("Player") })
            items.push({ id: "other", label: accounts ? qsTr("Another account…") : qsTr("Sign in with name and password"), detail: qsTr("Type the RomM account's name") })
            items.push({ id: "phone", label: qsTr("Approve from the phone"), detail: qsTr("A code to confirm in RomM, no password typed here") })
            items.push({ id: "close", label: qsTr("Cancel") })
            menu.open(qsTr("Add a profile"), accounts && accounts.length ? qsTr("Choose your RomM account") : qsTr("How to connect the RomM account"), items, function (c) {
                if (c.indexOf("acc:") === 0) profileLogin(c.slice(4), "")
                else if (c === "other") nameEntry.open(qsTr("RomM user name"), "", function (u) { profileLogin(u, "") }, qsTr("User name"))
                else if (c === "phone") nameEntry.open(qsTr("New profile"), "", function (name) {
                    api("POST", "/api/v1/profiles", { name: name }, function (p, err) {
                        if (err) { toasts.show(err, "error"); showProfiles(); return }
                        startPairing(p)
                    })
                })
            })
        })
    }
    // Signs a RomM account in with its password (not kept by Borne) and opens its library.
    function profileLogin(username, profileId) {
        nameEntry.open(qsTr("Password for %1").arg(username), "", function (pw) {
            toasts.show(qsTr("Connecting %1…").arg(username), "info")
            api("POST", "/api/v1/profiles/login", { username: username, password: pw, profile_id: profileId }, function (p, err, xhr) {
                if (err) {
                    toasts.show(coreError(xhr) === "wrong user name or password" ? qsTr("Wrong user name or password.") : qsTr("RomM: %1").arg(err), "error")
                    showProfiles()
                    return
                }
                enterLibrary(p)
            })
        }, qsTr("Password"), true)
    }

    // ---------- Input ----------
    function move(a) { if (folder) focusTile(Shelf.move(layout.tiles, focusIndex, a, layout.vertical)); else moveHome(a) }
    function jumpGroup(d) { focusTile(Shelf.jumpGroup(layout.tiles, focusIndex, d)) }
    function openSearch(initial, fromKeyboard) {
        if (!libModel.count) return
        sfx.play("accept")
        search.open(initial, fromKeyboard)
    }
    // A game found by the search: shown in a folder (every game of the library, or its console's
    // in the Store), selected.
    function showGame(romId) {
        const i = indexByRom[romId]
        if (i === undefined || !rows[i]) return
        const tab = Shelf.ready(rows[i]) ? "home" : "store"
        folder = null
        hackWanted = !!rows[i].hack
        if (libTab !== tab) libTab = tab
        focusRom = romId
        homeZone = tab === "store" ? "wall" : "row"
        const slug = Shelf.tabOf(rows[i].platform_slug)
        if (tab === "store") {
            const c = wall.find(x => x.slug === slug)
            wallIndex = Math.max(0, wall.findIndex(x => x.slug === slug))
            folder = { kind: "store", slug: slug, name: c ? c.name : (shortNames[slug] || slug) }
        } else folder = { kind: "all", slug: "", name: hackSide ? qsTr("All my hack-ROMs") : qsTr("All my games") }
        relayout()
        const j = layout.tiles.findIndex(t => t.idx === i)
        if (j >= 0) focusIndex = j
    }

    onFocusIndexChanged: lastActivity = Date.now()

    // Whether the press being handled is a held button repeating (pad or keyboard): a toggle
    // listens to the press itself, not to its repeats.
    property bool inputRepeat: false
    function dispatch(a, source) {
        if (parentCode.shown) return parentCode.handle(a)
        if (whoPlays.shown) return whoPlays.handle(a, -1)
        if (saveConflict.shown) return saveConflict.handle(a)
        inputCounts[source] = (inputCounts[source] || 0) + 1
        if (source === "pad") win.inputSeen = "pad"
        inputCountsChanged()
        lastInput = a + " via " + source
        // X never leaves the full-screen video: on a game's page it turns its sound on or off.
        if (attract && a === "x") { if (overlay === "game") prefs.videoMuted = !prefs.videoMuted; lastActivity = Date.now(); return }
        if (touch() && view === "library" && (overlay === "" || overlay === "game")) return
        // While a game runs the core handles the quit chord (Select and Start, core/src/pad.rs);
        // the question it raises is answered here.
        // Waiting for a pad button: only the keyboard's Escape (B) gives up.
        if (capture) { if (a === "b" && source !== "pad") endCapture(""); return }
        if (source === "pad" && Date.now() - captureEnded < 300) return
        if (offAsk.shown) { sfx.play(a === "b" ? "back" : a === "a" ? "accept" : "move"); return offAsk.handle(a) }
        if (needsAsk.shown) return needsAsk.handle(a)
        if (overlay === "check") return deviceCheck.handle(a)
        if (session && session.running) {
            if (!session.paused) return
            // In the Guide menu (or the manual read from it): the game stays paused.
            api("POST", "/api/v1/session/hold", {}, function () {})
            if (manualViewer.shown) { sfx.play(a === "b" ? "back" : "move"); return manualViewer.handle(a) }
            const r = quitAsk.handle(a)
            if (r) sfx.play(r)
            return
        }
        if (devTools.bench.running && a !== "start") return
        if (consolePicker.visible) { if (a !== "a" && a !== "start") sfx.play("move"); else sfx.play("accept"); return consolePicker.handle(a) }
        if (devConsolePicker.visible) { if (a !== "a" && a !== "start") sfx.play("move"); else sfx.play("accept"); return devConsolePicker.handle(a) }
        if (importing && view === "library" && overlay === "") { if (a === "a") { importing = false; maybeAskConsoles() } return }
        if (manualViewer.shown) { if (a === "b") sfx.play("back"); else sfx.play("move"); return manualViewer.handle(a) }
        if (achievementsView.shown) { sfx.play(a === "b" ? "back" : "move"); return achievementsView.handle(a) }
        if (menu.visible) { if (a === "a") sfx.play("accept"); else if (a === "b") sfx.play("back"); else sfx.play("move"); return menu.handle(a) }
        if (nameEntry.visible) return nameEntry.handle(a)
        if (search.visible) { if (a !== "a" && a !== "b") sfx.play("move"); return search.handle(a) }
        if (designTuner.visible) {
            const r = designTuner.handle(a)
            if (r === "back") sfx.play("back"); else if (r === "move") sfx.play("move")
            return
        }
        if (downloadsPanel.shown) {
            if (a === "r3") { sfx.play("back"); downloadsPanel.close(); return }
            const r = downloadsPanel.handle(a)
            if (r === "back") sfx.play("back"); else if (r === "move") sfx.play("move")
            return
        }
        if (storagePanel.shown) {
            const r = storagePanel.handle(a)
            if (r === "back") sfx.play("back"); else if (r === "move") sfx.play("move")
            return
        }
        if (statsPanel.shown) {
            const r = statsPanel.handle(a)
            if (r === "back") sfx.play("back"); else if (r === "move") sfx.play("move")
            return
        }
        if (sortMenu.visible) return handleSort(a)
        if (filterPanel.shown) { const r = filterPanel.handle(a); if (r) sfx.play(r); return }
        if (overlay === "diag") return diag.handle(a)
        if (overlay === "friends") return friendsPanel.handle(a)
        if (overlay === "launch") { if (a === "b") { overlay = ""; gameMode = false } return }
        if (overlay === "settings") { if (a !== "a" && a !== "b") sfx.play("move"); return settingsPage.handle(a) }
        if (gameSettingsPage.visible) { if (a !== "a" && a !== "b") sfx.play("move"); return gameSettingsPage.handle(a) }
        // On a game's page, the rail reached from its first button: up and down along it, A goes
        // there (the page closes), right or B back to the page.
        if (overlay === "game" && pageRail) {
            if (a === "up" && railIndex > 0) { railIndex--; sfx.play("move") }
            else if (a === "down" && railIndex < railItems.length - 1) { railIndex++; sfx.play("move") }
            else if (a === "right" || a === "b") { pageRail = false; sfx.play("move") }
            else if (a === "a") {
                const r = railItems[railIndex]
                pageRail = false
                if (!r) return
                sfx.play("accept")
                // Home and Store: the page closes onto that tab; the others open over it.
                if (r.id === "home" || r.id === "store") { closeGame(); folder = null; railAction(r.id); homeZone = "rail" }
                else railAction(r.id)
            }
            return
        }
        if (overlay === "game") { if (a !== "a" && a !== "b") sfx.play("move"); return gamePage.handle(a) }
        if (view === "welcome") return startScreens.welcome.handle(a)
        if (view === "server") return startScreens.setup.handle(a)
        if (view === "profiles") return startScreens.picker.handle(a)
        if (view === "pairing") return startScreens.pairingScreen.handle(a)
        if (view !== "library") return
        if (consoleShow.shown) return consoleShow.handle(a)
        if (storeCodeStep(a)) return
        if (picking) return handlePick(a)
        if (a === "l3" && canPick) { sfx.play("accept"); picking = true; return }
        if (a === "l3" && folderRest.length) { askRest(); return }
        if (a === "a") primaryAction()
        else if (a === "y") openSort()
        else if (a === "select") openSearch("", false)
        else if (a === "start") settingsActions.settingsMenu()
        else if (a === "b" && folder) {
            // Back from a folder, on what opened it.
            const f = folder
            closeFolder()
            if (f.kind === "store") wallIndex = Math.max(0, wall.findIndex(c => c.slug === f.slug))
        }
        // Back: to the menu on the left (and from it, to the games). On the resume card, B hides
        // its offer until the next game instead.
        else if (a === "b" && homeZone === "rail") { sfx.play("move"); homeZone = libTab === "store" ? "wall" : "row" }
        else if (a === "b" && resumeActive()) { sfx.play("back"); resumeDismissed = true }
        else if (a === "b") { sfx.play("back"); railIndex = Math.max(0, railItems.findIndex(r => r.id === libTab)); homeZone = "rail" }
        else if (a === "lb") setTab("home")
        else if (a === "rb") setTab("store")
        else if (a === "r3") openDownloads()
        else if (a === "lt") { if (folder) jumpGroup(-1); else if (wallMode && homeZone === "wall") moveConsole(-1) }
        else if (a === "rt") { if (folder) jumpGroup(1); else if (wallMode && homeZone === "wall") moveConsole(1) }
        else if (a === "x" && !folder && hasHacks) { if (!inputRepeat) switchSide() }
        else if (a === "l3" && !folder && libTab === "store" && homeZone === "wall" && wall[wallIndex] && !wall[wallIndex].all) nextConsolePicture(wall[wallIndex])
        else if (a === "x" && canFilter) openFilters()
        else if (a === "x" && folder && layout.tiles.length > 1) surpriseInFolder()
        else move(a)
    }

    // X in a folder: one of its games at random (a console, a collection, the Store's console),
    // selected and opened — never the one already selected.
    function surpriseInFolder() {
        const n = layout.tiles.length
        if (!n) return
        let j = n > 1 ? Math.floor(Math.random() * (n - 1)) : 0
        if (n > 1 && j >= focusIndex) j++
        sfx.play("accept")
        focusTile(j)
        openGame(rows[layout.tiles[j].idx].rom_id)
    }

    // The Store's console: its next picture among ScreenScraper's (L3), kept as its choice.
    property bool picBusy: false
    function nextConsolePicture(c) {
        if (!c || picBusy) return
        const pics = settings && settings.system_pics ? settings.system_pics[c.slug] : null
        const list = pics ? pics.choices : []
        if (list.length < 2) { toasts.show(qsTr("ScreenScraper has no other picture of this console."), "info"); return }
        const firstPhoto = Math.max(0, list.findIndex(p => p.type === "photo"))
        const cur = /^[0-9]+$/.test(pics.chosen) ? Number(pics.chosen) : firstPhoto
        const n = (cur + 1) % list.length
        const kinds = { photo: qsTr("Photo"), illustration: qsTr("Illustration"), BoitierConsole3D: qsTr("Its box"), controller: qsTr("Controller") }
        const p = list[n]
        picBusy = true
        sfx.play("move")
        api("POST", "/api/v1/systems/" + c.slug + "/picture", { n: n }, function (r, err) {
            picBusy = false
            if (err) { toasts.show(CoreText.tr(err), "error"); return }
            toasts.show(qsTr("Picture %1 of %2: %3").arg(n + 1).arg(list.length).arg((kinds[p.type] || p.type) + (p.region ? " (" + String(p.region).toUpperCase() + ")" : "")), "info")
            settingsActions.loadSettings(); loadPlatforms()
        })
    }

    // The Store's secret: the Konami code (up up down down left right left right B A) on the
    // consoles shows the selected one in 3D, large, turned every way (ConsoleShow). Once up up down
    // down is in, the presses that go on with the code do nothing else (no move, no Back, no
    // opening).
    property var storeKeys: []
    readonly property var konami: ["up", "up", "down", "down", "left", "right", "left", "right", "b", "a"]
    function codeAt(seq) {
        for (let n = Math.min(seq.length, konami.length); n > 0; n--)
            if (seq.slice(-n).every((x, i) => x === konami[i])) return n
        return 0
    }
    // The secret codes (the Konami code on the Store and on a game's page) are switched off for now.
    readonly property bool secrets: false
    function storeCodeStep(a) {
        if (!secrets) return false
        if (libTab !== "store" || folder || overlay !== "") { storeKeys = []; return false }
        const seq = storeKeys.concat([a]).slice(-konami.length)
        storeKeys = seq
        const k = codeAt(seq)
        if (k === konami.length) {
            storeKeys = []
            if (wall.length && homeZone === "wall") { sfx.play("accept"); consoleShow.open(wall[wallIndex]) }
            return true
        }
        return k > 4
    }
    // Typed: the arrows, then the letters B and A.
    function storeCodeKey(k) {
        if (!secrets) return false
        if (libTab !== "store" || folder || overlay !== "") return false
        if (k === "b") { storeCodeStep("b"); return true }
        if (k === "a" && codeAt(storeKeys) === konami.length - 1) { storeCodeStep("a"); return true }
        return false
    }

    // ---------- Library helpers ----------
    readonly property string emptyLibraryText: {
        const st = win.status ? win.status.sync : null
        if (st && st.running) return qsTr("Syncing the library…")
        if (st && st.error && rows.length === 0) return qsTr("The library could not be synced: %1").arg(CoreText.tr(st.error))
        if (filters.length) return qsTr("No game has all of this. %1 changes the filters.").arg(graphite.key("x"))
        if (folder && folder.kind === "multi") return qsTr("No game for two players here yet.")
        if (hackSide) return libTab === "home" ? qsTr("No hack-ROM installed yet. Open the Store with %1 to download one.").arg(graphite.key("rb"))
                                               : qsTr("Every hack-ROM of your server is installed here.")
        if (libTab === "home") return qsTr("No game installed yet. Open the Store with %1 to download one.").arg(graphite.key("rb"))
        return qsTr("Every game of your server is installed here.")
    }
    function playTimeText() {
        const d = new Date(clock)
        return d.toLocaleTimeString(Qt.locale(), Locale.ShortFormat)
    }
    Timer { interval: 15000; repeat: true; running: true; onTriggered: win.clock = Date.now() }
    // The pads' batteries are read again now and then, as well as when the core says one moved.
    Timer { interval: 20000; repeat: true; running: win.coreOnline; onTriggered: win.loadPads() }
    // The screen's shape to the core (the console frames need it): once at the start (running from
    // its creation — the window has one Component.onCompleted, below), and after a resize settles.
    Timer { id: screenReport; interval: 800; running: true; onTriggered: win.api("POST", "/api/v1/screen", { width: win.width, height: win.height }, function () {}) }
    onWidthChanged: screenReport.restart()
    onHeightChanged: screenReport.restart()

    // Core events. Reconnects automatically if the core restarts.
    WebSocket {
        id: ws
        url: win.wsUrl
        active: win.wsUrl !== ""
        onTextMessageReceived: (msg) => {
            let m
            try { m = JSON.parse(msg) } catch (e) { return }
            if (m.type === "hello") { win.coreOnline = true; win.loadPads() }
            // A pad's battery moved: read them all again.
            else if (m.type === "pads") win.loadPads()
            else if (m.type === "pad") {
                // "Who's playing?" hears which pad pressed (its place), each press once.
                if (whoPlays.shown) { if (!m.repeat) whoPlays.handle(m.action, m.place === undefined || m.place === null ? -1 : m.place) }
                else { win.inputRepeat = !!m.repeat; win.dispatch(m.action, "pad"); win.inputRepeat = false }
            }
            else if (m.type === "stick") {
                // Only a deliberate push counts as activity: a stick drifting a little neither
                // ends the full-screen video nor keeps it from starting.
                if (win.overlay === "game") { if (Math.hypot(m.x, m.y) > 0.35) win.touch(); gamePage.stick(m.x, m.y) }
                else if (consoleShow.shown) consoleShow.stick(m.x, m.y)
            }
            else if (m.type === "download") win.onDownloadEvent(m)
            else if (m.type === "library") libReload.restart()
            else if (m.type === "media") {
                if (m.group_key) { const r = Object.assign({}, win.artRevs); r[m.group_key] = (r[m.group_key] || 0) + 1; win.artRevs = r }
                libReload.restart(); if (win.page && win.overlay === "game") pageMediaReload.restart() }
            else if (m.type === "platforms") win.loadPlatforms()
            else if (m.type === "power") win.onPower(m)
            // Save states came from another device (elsewhere.rs).
            else if (m.type === "states") {
                if (win.page && win.page.game.rom_id === m.rom_id) win.loadStates(m.rom_id)
                if (win.recents.length && win.recents[0] === m.rom_id) win.loadResumeCard()
            }
            else if (m.type === "session") win.onSession(m.session)
            else if (m.type === "capture") win.endCapture(m.button)
            // Automated tests: a picture of the window, saved where the core says.
            else if (m.type === "shot") {
                if (typeof shooter !== "undefined" && shooter) shooter.save(win, m.path)
                else win.contentItem.grabToImage(r => r.saveToFile(m.path))
            }
            // A game that waited for its file or its emulator could not start: told, nothing else.
            else if (m.type === "play_failed") { if (!win.gameMode) toasts.show(CoreText.tr(m.error), "error") }
            // Playing together: an invitation shown over whatever is on screen, and the word when
            // a session could not start.
            else if (m.type === "netplay") win.onNetplay(m)
            // A friend request arrived or was answered: the friends panel shows it again.
            else if (m.type === "friends") { if (win.overlay === "friends") friendsPanel.refresh() }
            // The save of the game just ended, sent after it (another game can start meanwhile).
            else if (m.type === "saves") win.onSaves(m)
            else if (m.type === "emulators" || m.type === "systemfiles") { if (win.overlay === "settings" || settingsActions.emuAsked !== "") settingsActions.loadSettings() }
            else if (m.type === "video") win.onBetterVideo(m)
            else if (m.type === "facts") { if (win.page && win.overlay === "game") win.loadFacts(win.page.game.rom_id) }
            else if (m.type === "update") settingsActions.onUpdateEvent(m.update)
            else if (m.type === "screenscraper") { if (win.overlay === "settings") settingsActions.loadSettings() }
            else if (m.type === "sync") {
                if (win.status) { const s = win.status; s.sync = m.sync; win.status = s; win.statusChanged() }
                if (!m.sync.running && m.sync.error) toasts.show(qsTr("Sync: %1").arg(CoreText.tr(m.sync.error)), "error")
                if (!m.sync.running) libReload.restart()
            }
            else if (m.type === "status") win.refreshStatus()
            // Back from sleep (a Steam Deck's power button): what is shown is read again; the core
            // catches up with RomM once the network is back.
            else if (m.type === "woke") { win.refreshStatus(); libReload.restart() }
            else if (m.type === "profiles") {
                // Data update only: never change screens on an event.
                win.refreshStatus(function (s) { if (s) startScreens.picker.profiles = s.profiles })
            }
            else if (m.type === "pairing") {
                win.pairing = m.pairing
                win.qrRevision++
                if (m.pairing && m.pairing.state === "approved" && win.view === "pairing" && win.pairingProfile) {
                    toasts.show(qsTr("Profile “%1” paired with RomM.").arg(win.pairingProfile.name), "ok")
                    pairedTimer.restart()
                }
            }
        }
        onStatusChanged: (st) => {
            if (st === WebSocket.Open) win.coreOnline = true
            if (st === WebSocket.Error || st === WebSocket.Closed) { win.coreOnline = false; reconnect.start() }
        }
    }
    Timer { id: reconnect; interval: 2000; onTriggered: { ws.active = false; ws.active = true } }
    Timer { id: pairedTimer; interval: 1200; onTriggered: win.enterLibrary(win.pairingProfile) }

    readonly property int videoFrames: ambience.framesDecoded

    DevTools { id: devTools; win: win; diag: diag; toasts: toasts; libModel: libModel }

    property bool consolesAsked: false
    // Once the library is in (and its first import over): the player chooses their consoles.
    function maybeAskConsoles() {
        if (consolesAsked || importing || view !== "library" || overlay !== "" || gameMode) return
        consolesAsked = true
        api("GET", "/api/v1/consoles", null, function (d) {
            if (d && !d.chosen && d.consoles.length > 0) consolePicker.open(d, true)
            else win.finishOnboarding()
        })
    }
    // Developer mode: the player's own emulators.
    function devOwn(oid) { return settings && settings.dev ? settings.dev.own.find(o => o.id === oid) || null : null }
    function devOwnPut(body, then) {
        api("POST", "/api/v1/dev/own", body, function (r, err) {
            if (err) { toasts.show(err, "error"); return }
            settings = settingsActions.freshUpd(r.settings); loadPlatforms()
            if (then) then(r.own)
        })
    }
    // Its program: the system's file chooser when there is one, else typed. A new one added from a
    // console's page (`slug`) plays that console; otherwise its consoles are asked next.
    function devOwnProgram(oid, slug) {
        const o = oid ? devOwn(oid) : null
        const body = function (path) { return o ? { id: o.id, exe: path } : slug ? { exe: path, consoles: [slug] } : { exe: path } }
        const done = function (own) {
            if (o) return
            if (slug) toasts.show(qsTr("%1 added: it plays these games now").arg(own.name), "ok")
            else settingsActions.settingsAction("dev-own-consoles:" + own.id)
        }
        const typed = function () {
            nameEntry.open(qsTr("Full path of the emulator's program"), o ? o.exe : "", function (p) { devOwnPut(body(p), done) }, qsTr("Path"), false, 600)
        }
        api("POST", "/api/v1/dev/pick", {}, function (r, err) {
            if (err || !r || !r.path) { typed(); return }
            devOwnPut(body(r.path), done)
        })
    }
    function pickConsoles() {
        api("GET", "/api/v1/consoles", null, function (d) { if (d) consolePicker.open(d, false) })
    }

    // ---------- Scene: 1920×1080, scaled to the window ----------
    Item {
        id: scene
        // 1080 logical pixels high; the width follows the screen's shape (16:10, 21:9…) so there
        // are no bars, never narrower than 1360.
        // Inside the border round the screen (ScreenBorder).
        // Interface size (prefs.uiScale, %) enlarges everything, never below 1360 wide.
        readonly property real k: Math.min(Math.min((win.height - 2 * win.frameMargin) / 1080, (win.width - 2 * win.frameMargin) / 1600) * prefs.uiScale / 100,
                                           (win.width - 2 * win.frameMargin) / 1360)
        width: (win.width - 2 * win.frameMargin) / k
        height: (win.height - 2 * win.frameMargin) / k
        anchors.centerIn: parent
        scale: k

        // Living background, shared by the library, the game page and the settings.
        Ambience {
            id: ambience
            anchors.fill: parent
            theme: win.theme
            visible: !win.gameMode && (win.view === "library" || win.overlay !== "")
            game: win.overlay === "game" && win.pageGame ? win.pageGame : win.ambientGame
            artShown: prefs.background === "art"
            lightX: win.overlay === "game" ? width * 0.72 : home.lightX * stage.s
            glowSource: win.overlay === "game" ? "" : home.glowSource
            look: ({ glow: prefs.lookGlow, soft: prefs.lookSoft, vignette: prefs.lookVignette, grain: prefs.lookGrain })
            // The library's video (off by default), and on a game's page its trailer.
            trailers: win.overlay === "game" ? win.trailers : win.bgVideos && win.view === "library" && win.overlay === ""
            videoUrl: win.overlay === "game" ? win.pageTrailer : win.bgVideo
            // A game's video in full screen plays with its sound.
            sound: win.overlay === "game" && win.attract && !prefs.videoMuted
            paused: menu.visible || sidePanel || devTools.bench.running || nameEntry.visible || gameSettingsPage.visible
                    || !!(win.session && win.session.running)
            rest: win.videoRested
            scrims: win.overlay === ""
            attract: win.attract
            dim: win.overlay === "settings" || win.overlay === "diag" || win.overlay === "friends" ? 0.55 : gameSettingsPage.visible ? 0.45 : 0
        }

    Item {
        id: keys
        anchors.fill: parent
        focus: true
        // On a game's page, W A S D turn its case while held.
        readonly property var tiltKeys: ({ [Qt.Key_W]: "w", [Qt.Key_A]: "a", [Qt.Key_S]: "s", [Qt.Key_D]: "d" })
        Keys.onReleased: (e) => {
            const k = tiltKeys[e.key]
            if (k && !e.isAutoRepeat && consoleShow.shown) { e.accepted = true; consoleShow.tiltKey(k, false) }
            else if (k && !e.isAutoRepeat && win.overlay === "game") { e.accepted = true; gamePage.tiltKey(k, false) }
        }
        Keys.onPressed: (e) => {
            win.inputSeen = "keyboard"   // hints now show keyboard keys
            // The Store's console in 3D: W A S D turn it, the letter B closes it.
            if (consoleShow.shown && !menu.visible && (tiltKeys[e.key] || e.key === Qt.Key_B) && !(e.modifiers & Qt.ControlModifier)) {
                e.accepted = true
                if (e.key === Qt.Key_B) consoleShow.close()
                else if (!e.isAutoRepeat) consoleShow.tiltKey(tiltKeys[e.key], true)
                return
            }
            // The Store's secret code, typed (the arrows, then the letters B and A).
            if (view === "library" && !menu.visible && !nameEntry.visible && !search.visible && !e.isAutoRepeat && !(e.modifiers & Qt.ControlModifier)
                && (e.key === Qt.Key_B || e.key === Qt.Key_A) && storeCodeKey(e.key === Qt.Key_B ? "b" : "a")) { e.accepted = true; return }
            // The game page's secret code, typed: the arrows, then the letters B and A.
            if (win.overlay === "game" && !menu.visible && !nameEntry.visible && !e.isAutoRepeat && !(e.modifiers & Qt.ControlModifier)
                && (e.key === Qt.Key_B || e.key === Qt.Key_A) && gamePage.codeKey(e.key === Qt.Key_B ? "b" : "a")) { e.accepted = true; return }
            if (win.overlay === "game" && !menu.visible && !nameEntry.visible && tiltKeys[e.key] && !(e.modifiers & Qt.ControlModifier)) {
                e.accepted = true
                if (!e.isAutoRepeat) { win.touch(); gamePage.tiltKey(tiltKeys[e.key], true) }
                return
            }
            // Text entry: the physical keyboard types directly.
            if (win.textEntry && !menu.visible) {
                const target = nameEntry.visible ? nameEntry : startScreens.setup
                if (e.key === Qt.Key_Return || e.key === Qt.Key_Enter) { e.accepted = true; target.handle("start"); return }
                if (e.key === Qt.Key_Escape) { e.accepted = true; target.handle("select"); return }
                if (e.key === Qt.Key_Backspace) { e.accepted = true; target.backspace(); return }
                if (e.text && e.text.length === 1 && e.text.charCodeAt(0) >= 32) { e.accepted = true; target.typeText(e.text); return }
            }
            // Search: typing goes into the field; Enter lands on the game, Esc closes.
            if (search.visible && !menu.visible) {
                e.accepted = true
                // The criteria: Tab goes to them and back; the arrows, Space or Enter there.
                if (e.key === Qt.Key_Tab || e.key === Qt.Key_Backtab) { search.handle("x"); return }
                if (search.chipFocus) {
                    const k = { [Qt.Key_Left]: "left", [Qt.Key_Right]: "right", [Qt.Key_Space]: "a", [Qt.Key_Return]: "a",
                                [Qt.Key_Enter]: "a", [Qt.Key_Down]: "down", [Qt.Key_Escape]: "b" }[e.key]
                    if (k) { search.handle(k); return }
                }
                if (e.key === Qt.Key_Return || e.key === Qt.Key_Enter) search.confirm()
                else if (e.key === Qt.Key_Escape) search.close()
                else if (e.key === Qt.Key_Backspace) search.backspace()
                else if (e.key === Qt.Key_Up) search.step(-1)
                else if (e.key === Qt.Key_Down) search.step(1)
                else if (e.text && e.text.length === 1 && e.text.charCodeAt(0) >= 32) search.typeText(e.text)
                else if (search.showKeyboard) e.accepted = false
                if (e.accepted) return
            }
            // In the library, Ctrl+F or / open the search (typing elsewhere does nothing).
            if (view === "library" && overlay === "" && !menu.visible && !nameEntry.visible && !sidePanel) {
                const f = e.key === Qt.Key_Slash || (e.key === Qt.Key_F && (e.modifiers & Qt.ControlModifier))
                if (f) { e.accepted = true; openSearch("", true); return }
            }
            const map = {}
            map[Qt.Key_Up] = "up"; map[Qt.Key_Down] = "down"; map[Qt.Key_Left] = "left"; map[Qt.Key_Right] = "right"
            map[Qt.Key_Return] = "a"; map[Qt.Key_Enter] = "a"; map[Qt.Key_Space] = "a"
            map[Qt.Key_Escape] = "b"; map[Qt.Key_Backspace] = "b"
            map[Qt.Key_X] = "x"; map[Qt.Key_T] = "y"; map[Qt.Key_Y] = "y"; map[Qt.Key_F1] = "start"; map[Qt.Key_M] = "start"; map[Qt.Key_F2] = "select"
            map[Qt.Key_PageUp] = "lb"; map[Qt.Key_Q] = "lb"; map[Qt.Key_PageDown] = "rb"; map[Qt.Key_E] = "rb"
            map[Qt.Key_R] = "lt"; map[Qt.Key_C] = "rt"; map[Qt.Key_Tab] = "r3"; map[Qt.Key_I] = "l3"; map[Qt.Key_Home] = "lt"; map[Qt.Key_End] = "rt"
            const a = map[e.key]
            if (a) { e.accepted = true; win.inputRepeat = e.isAutoRepeat; dispatch(a, "keyboard"); win.inputRepeat = false }
        }
    }

    // ---------- The home, its folders and the game's page: drawn for a screen 1080 high ----------
    Item {
        id: stage
        readonly property real s: scene.height / 1080
        width: scene.width / s
        height: 1080
        scale: s
        transformOrigin: Item.TopLeft
        z: 20

        // ---------- Library ----------
        LibraryHome {
            id: home
            anchors.fill: parent
            look: ({ card: prefs.lookCard, key: prefs.lookKey, floor: prefs.lookFloor, shadow: prefs.lookShadow })
            motionLook: ({ speed: prefs.moveSpeed, bounce: prefs.moveBounce, delay: prefs.moveDelay })
            // Faded under the Downloads and the Settings, which stand where a folder does.
            opacity: win.attract ? 0 : (sidePanel || (glassPanel.shown && glassPanel.besideRail)) ? 0.25 : 1
            Behavior on opacity { NumberAnimation { duration: (win.attract ? 1200 : 350) * graphite.motion; easing.type: Easing.InOutQuad } }
            visible: win.view === "library" && win.ready && !win.gameMode && win.overlay !== "game" && win.overlay !== "settings"
            theme: win.theme
            rows: win.rows
            indexByRom: win.indexByRom
            tab: win.libTab
            zone: win.homeZone
            recents: win.recents
            // The resume card on the home's first game: its save state's picture, and the offer.
            resumePicture: win.resumeActive() && win.resumeCard ? win.resumeCard.picture : ""
            resumeFrom: win.resumeActive() && win.resumeCard && win.resumeCard.state && win.resumeCard.device !== null ? Shelf.leftOn(win.resumeCard.device, win.resumeCard.modified, Date.now()) : ""
            resumeBadge: win.resumeActive() ? (win.resumeCard.state ? qsTr("Resume") : qsTr("Continue")) : ""
            rowIndex: win.rowIndex
            collections: win.collections
            shelfIndex: win.shelfIndex
            homeCount: win.sideRows.filter(g => Shelf.ready(g)).length
            hacks: win.hackSide
            wall: win.wall
            wallIndex: win.wallIndex
            storeLine: {
                const order = (Shelf.consoleOrders().find(x => x.id === prefs.consoleOrder) || { label: "" }).label
                return qsTr("%n game(s) of your server to discover", "", win.wall.reduce((a, c) => a + (c.all ? 0 : c.count), 0)) + " · " + qsTr("Consoles: %1").arg(order.toLowerCase())
            }
            folder: win.folder
            layout: win.layout
            current: win.focusIndex
            folderLine: win.libTab === "store" ? qsTr("%n game(s) to discover", "", win.layout.count) : qsTr("%n game(s)", "", win.layout.count)
            picking: win.picking
            picked: win.picked
            folderFoot: win.picking ? (win.pickedGames.length ? qsTr("Download %n game(s)", "", win.pickedGames.length) + " · " + win.sizeOf(win.pickedGames) : qsTr("Mark the games to download"))
                                    : qsTr("Sort: %1").arg(((Shelf.sortsFor(win.libTab).find(x => x.id === win.sortId) || { label: "" }).label).toLowerCase())
            folderFilter: !win.canFilter || win.picking ? ""
                        : win.filters.length ? qsTr("Filter: %1").arg(win.filters.map(c => c.label).join(", ")) : qsTr("Filter")
            emptyText: win.emptyLibraryText
            keyLabel: function (a) { return graphite.key(a) }
            shortName: function (slug) { return win.shortNames[Shelf.tabOf(slug)] || slug }
            agoText: function (secs) { return gamePage.agoText(secs) }
            onFolderHeightChanged: win.relayout()
            onFolderWidthChanged: win.relayout()
        }

        // The rail and the status, round the home, a folder and a game's page.
        HomeChrome {
            id: chrome
            anchors.fill: parent
            z: 21
            // A console's folder, the settings or the downloads open: the rail and the status step
            // back with the rest of the page behind.
            opacity: win.attract ? 0 : ((win.folder && win.overlay === "") || win.overlay === "settings" || win.overlay === "diag" || win.overlay === "friends"
                                       || sidePanel || gameSettingsPage.visible) ? 0.28 : 1
            Behavior on opacity { NumberAnimation { duration: (win.attract ? 1200 : 400) * graphite.motion; easing.type: Easing.InOutQuad } }
            visible: win.view === "library" && win.ready && !win.gameMode
            theme: win.theme
            items: win.railItems
            index: win.railIndex
            focused: (win.homeZone === "rail" && !win.folder && win.overlay === "" && !sidePanel) || (win.overlay === "game" && win.pageRail)
            sides: win.hasHacks && !win.folder && win.overlay === "" && !sidePanel
            hackSide: win.hackSide
            onSwitchSide: win.switchSide()
            here: win.overlay === "settings" ? "settings" : downloadsPanel.shown ? "downloads" : statsPanel.shown ? "stats" : win.libTab
            profileName: win.activeProfile ? win.activeProfile.name : ""
            profileColor: win.activeProfile && win.activeProfile.name ? Qt.hsla(((win.activeProfile.name.charCodeAt(0) * 37) % 360) / 360, 0.35, 0.36, 1) : "#5A5C66"
            downloading: win.rows.some(g => ["queued", "downloading", "verifying", "extracting"].indexOf(g.dl_state) >= 0)
            downloadsText: {
                const s = win.status ? win.status.sync : null
                // Games listed: what is left is covers (or nothing to show).
                if (s && s.running && s.total > 0 && s.done >= s.total) return s.covers_pending > 0 ? qsTr("Covers: %1 left").arg(s.covers_pending) : ""
                if (s && s.running && s.total === 0) return qsTr("Syncing the library…")
                if (s && s.running) return qsTr("Syncing %1/%2").arg(s.done).arg(s.total)
                const busy = win.rows.filter(g => ["queued", "downloading", "verifying", "extracting"].indexOf(g.dl_state) >= 0)
                return busy.length ? qsTr("%n download(s)", "", busy.length) : ""
            }
            downloadsProgress: {
                const busy = win.rows.filter(g => g.dl_state === "downloading" && g.dl_total > 0)
                if (!busy.length) return -1
                return busy.reduce((a, g) => a + g.dl_received, 0) / busy.reduce((a, g) => a + g.dl_total, 0)
            }
            online: !!(win.status && win.status.online)
            serverText: win.status && win.status.online ? "RomM" : qsTr("RomM unreachable")
            clockText: prefs.showClock ? win.playTimeText() : ""
        }

        // Where you are and the buttons, at the foot.
        Footer {
            id: footer
            z: 22
            pads: win.padPower
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            opacity: win.attract ? 0 : 1
            Behavior on opacity { NumberAnimation { duration: (win.attract ? 1200 : 350) * graphite.motion; easing.type: Easing.InOutQuad } }
            visible: win.view === "library" && win.ready && !win.gameMode && !designTuner.visible
                     && (win.overlay === "" || win.overlay === "game" || win.overlay === "settings")
            theme: win.theme
            where: {
                if (win.overlay === "settings") return qsTr("Settings") + "  ›  " + settingsPage.where
                if (downloadsPanel.shown) return qsTr("Downloads")
                if (storagePanel.shown) return qsTr("Storage")
                if (statsPanel.shown) return qsTr("Statistics")
                if (gameSettingsPage.visible) return (win.pageGame ? win.pageGame.name + "  ›  " : "") + qsTr("Game settings")
                const tab = win.libTab === "store" ? qsTr("Store") : qsTr("Home")
                const trail = win.hackSide ? [qsTr("Hack-ROMs"), tab] : [tab]
                if (win.folder) trail.push(win.folder.name)
                if (win.overlay === "game" && win.pageGame) trail.push(win.pageGame.name)
                return trail.join("  ›  ")
            }
            hints: {
                if (consoleShow.shown) return [["RS", qsTr("Turn it"), "", "W A S D"], ["◀ ▶", qsTr("A quarter turn"), "right"], ["A", qsTr("As it came"), "a"], ["B", qsTr("Close"), "b"]]
                if (win.overlay === "settings") return settingsPage.hints
                if (downloadsPanel.shown) return downloadsPanel.hints
                if (storagePanel.shown) return storagePanel.hints
                if (statsPanel.shown) return statsPanel.hints
                if (gameSettingsPage.visible) return gameSettingsPage.hints
                if (win.overlay === "game" && win.pageRail) return [["A", qsTr("Choose"), "a"], ["B", qsTr("Back"), "b"]]
                if (win.overlay === "game") return gamePage.hints
                if (filterPanel.shown) return filterPanel.hints
                if (sortMenu.visible) return [["▲ ▼", qsTr("Choose"), "down"], ["A", qsTr("Apply"), "a"], ["B", qsTr("Close"), "b"]]
                if (win.folder) {
                    const h = []
                    if (win.picking) {
                        const all = win.layout.tiles.filter(t => win.pickable(win.rows[t.idx])).length
                        if (win.pickable(win.focusedGame)) h.push(["A", win.picked[win.focusedGame.rom_id] ? qsTr("Unmark") : qsTr("Mark"), "a"])
                        h.push(["X", win.pickedGames.length < all ? qsTr("All") : qsTr("None"), "x"])
                        if (win.pickedGames.length) h.push(["Y", qsTr("Download"), "y"])
                        h.push(["B", qsTr("Cancel"), "b"])
                        return h
                    }
                    if (win.focusedGame) h.push(["A", qsTr("Open"), "a"])
                    if (win.canPick) h.push(["L3", qsTr("Select several"), "l3"])
                    else if (win.folderRest.length) h.push(["L3", qsTr("Download the rest"), "l3"])
                    h.push(["Y", qsTr("Sort"), "y"])
                    if (win.canFilter) h.push(["X", qsTr("Filter"), "x"])
                    else if (win.layout.tiles.length > 1) h.push(["X", qsTr("Surprise me"), "x"])
                    if (win.layout.groups.length > 1) h.push(["LT RT", qsTr("Groups"), "rt"])
                    h.push(["B", qsTr("Back"), "b"])
                    return h
                }
                const side = win.hasHacks ? [["X", win.hackSide ? qsTr("Games") : qsTr("Hack-ROMs"), "x"]] : []
                if (win.homeZone === "rail") return [["A", qsTr("Choose"), "a"]].concat(side, [["LB RB", qsTr("Home / Store"), "lb"], ["B", win.hackSide ? qsTr("Hack-ROMs") : qsTr("Games"), "b"]])
                if (win.libTab === "store") {
                    if (!win.wall.length) return side.concat([["LB RB", qsTr("Home / Store"), "lb"]])
                    const h = [["A", qsTr("See its games"), "a"], ["Y", qsTr("Order"), "y"]]
                    h.splice(1, 0, ...side)
                    const one = win.wall[win.wallIndex] && !win.wall[win.wallIndex].all
                    if (one) h.push(["L3", qsTr("Picture"), "l3"])
                    if (one && win.wall.length > 1) h.push(["LT RT", qsTr("Move"), "lt"])
                    h.push(["LB RB", qsTr("Home / Store"), "lb"])
                    return h
                }
                if (win.homeZone === "shelf") return [["A", qsTr("Open"), "a"]].concat(side, [["▲", qsTr("Recently played"), "up"], ["Y", qsTr("Order"), "y"], ["B", qsTr("Menu"), "b"]])
                if (win.resumeActive()) return [["A", qsTr("Open"), "a"]].concat(side, [["▼", qsTr("Collections"), "down"], ["LB RB", qsTr("Home / Store"), "lb"], ["B", qsTr("Ignore"), "b"]])
                return [["A", qsTr("Open"), "a"]].concat(side, [["▼", qsTr("Collections"), "down"], ["LB RB", qsTr("Home / Store"), "lb"], ["B", qsTr("Menu"), "b"]])
            }
        }

        SortMenu {
            id: sortMenu
            visible: false
            z: 40
            anchors { right: parent.right; rightMargin: 120; top: parent.top; topMargin: 186 }
            theme: win.theme
        }

        // What is behind the filters steps back, not the buttons at the foot.
        Rectangle {
            anchors { fill: parent; bottomMargin: 84 }
            z: 39
            color: Qt.rgba(0.02, 0.02, 0.035, 0.6)
            opacity: filterPanel.shown ? 1 : 0
            visible: opacity > 0
            Behavior on opacity { NumberAnimation { duration: 250 * graphite.motion } }
        }
        FilterPanel {
            id: filterPanel
            z: 40
            anchors.centerIn: parent
            maxHeight: parent.height - 220
            theme: win.theme
            onApplied: chips => win.applyFilters(chips)
            onSurprise: chips => { win.applyFilters(chips); win.surpriseInFolder() }
        }

        ConsoleShow {
            id: consoleShow
            z: 45
            theme: win.theme
            // The player's own models ({ url, bounds } by slug), shown in place of Borne's.
            models: {
                const m = settings && settings.console_models ? settings.console_models.models : {}
                const out = {}
                for (const k in m) out[k] = { url: win.localUrl(m[k].path), bounds: m[k].bounds }
                return out
            }
        }

        GamePage {
            id: gamePage
            repeating: win.inputRepeat
            secrets: win.secrets
            anchors.fill: parent
            kid: !!(win.status && win.status.active_profile && win.status.active_profile.kid)
            railFocused: win.pageRail
            z: 20
            // Hidden under the game's settings (their glass would show it through).
            visible: win.overlay === "game" && win.pageGame !== null && !gameSettingsPage.visible
            // Its video in full screen: the page steps aside.
            opacity: win.attract ? 0 : 1
            Behavior on opacity { NumberAnimation { duration: (win.attract ? 1200 : 350) * graphite.motion; easing.type: Easing.InOutQuad } }
            videoShown: ambience.videoShown
            theme: win.theme
            row: win.pageGame
            download: win.pageDownload
            saveStates: win.pageStates
            apiBase: win.apiBase
            versions: win.page ? win.page.versions : []
            needs: win.page && win.page.warnings ? win.page.warnings : []
            performance: win.page && win.page.performance ? win.page.performance : null
            compat: win.page && win.page.compat ? win.page.compat : null
            space: win.page && win.page.space ? win.page.space : null
            fileNote: win.page && win.page.file_notes && win.pageGame ? (win.page.file_notes[String(win.pageGame.rom_id)] || null) : null
            emuLanguage: win.page ? win.page.emu_language : "auto"
            gameLanguages: win.page && win.page.languages ? win.page.languages : []
            uiLang: win.gameLang
            emulator: win.page && win.page.emulator ? win.page.emulator : ""
            online: !!(win.page && win.page.online)
            device: win.page && win.page.device ? win.page.device : ""
            deviceWanted: win.page && win.page.device_wanted ? win.page.device_wanted : ""
            installMode: win.page ? win.page.install_mode : "download"
            streamAvailable: win.page ? win.page.stream.available : false
            streamError: win.page && win.page.stream.error ? CoreText.tr(win.page.stream.error) : ""
            trailers: win.trailers
            trailerUrl: win.pageTrailer
            trailerState: win.pageTrailerState
            // Nothing plays while a game runs (its sound would play under the game's).
            paused: menu.visible || sidePanel || !visible || win.gameMode || !!(win.session && win.session.running)
            facts: win.pageFacts
            shotBase: win.pageGame ? win.apiBase + "/api/v1/games/" + win.pageGame.rom_id + "/screenshots/" : ""
            readonly property var pageConsole: win.pageGame ? win.consoles.find(c => c.slug === Shelf.tabOf(win.pageGame.platform_slug)) || null : null
            consoleLogo: pageConsole ? pageConsole.logo || "" : ""
            consoleName: pageConsole ? pageConsole.name : win.pageGame ? win.pageGame.platform_short : ""
            crumb: win.folder ? win.folder.name : win.libTab === "store" ? qsTr("Store") : qsTr("Recently played")
            onAction: (id, payload) => gameActions.pageAction(id, payload)
        }

        // A game's video in full screen: its sound, X to turn it off or on.
        Rectangle {
            z: 30
            visible: opacity > 0
            opacity: win.attract && win.overlay === "game" ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: 600 } }
            anchors { right: parent.right; bottom: parent.bottom; rightMargin: 96; bottomMargin: 72 }
            width: muteRow.implicitWidth + 36; height: 56; radius: 28
            color: Qt.rgba(0.04, 0.04, 0.055, 0.6)
            border { width: 1; color: Qt.rgba(1, 1, 1, 0.16) }
            Row {
                id: muteRow
                anchors.centerIn: parent
                spacing: 12
                KeyCap { anchors.verticalCenter: parent.verticalCenter; theme: win.theme; size: 32; text: graphite.key("x") }
                Icon { anchors.verticalCenter: parent.verticalCenter; name: prefs.videoMuted ? "mute" : "sound"; size: 24; stroke: 2; color: graphite.fg }
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: prefs.videoMuted ? qsTr("Sound off") : qsTr("Sound on")
                    color: graphite.fg
                    font { family: graphite.fontFamily; pixelSize: 18; weight: Font.Bold }
                }
            }
        }

        StatsPanel {
            id: statsPanel
            theme: win.theme
            motion: graphite.motion
            // At a folder's place, beside the rail, like Downloads.
            x: home.panelX; y: 110; width: home.panelW; height: home.panelH
            z: 20.5
            gameOf: function (romId) { return win.rows.find(r => r.rom_id === romId) || null }
            onYearAsked: year => win.openStats(year)
        }

        StoragePanel {
            id: storagePanel
            theme: win.theme
            motion: graphite.motion
            x: home.panelX; y: 110; width: home.panelW; height: home.panelH
            z: 20.5
            gameOf: function (romId) { return win.rows.find(r => r.rom_id === romId) || null }
            onRemove: (roms, size) => menu.open(qsTr("Remove %n game(s) from this device?", "", roms.length),
                qsTr("%1 given back. Your saves stay, and the games can be downloaded again from RomM.").arg(size),
                [{ id: "no", label: qsTr("Cancel") }, { id: "yes", label: qsTr("Delete") }], function (c) {
                if (c !== "yes") return
                win.api("POST", "/api/v1/storage/delete", { roms: roms }, function (r, err) {
                    if (err || r.error) toasts.show(CoreText.tr(err || r.error), "error")
                    if (r && r.deleted.length) toasts.show(qsTr("%n game(s) removed from this device.", "", r.deleted.length), "ok")
                    storagePanel.marked = ({})
                    win.refreshStorage()
                }, 120000)
            })
        }

        DownloadsPanel {
            id: downloadsPanel
            theme: win.theme
            motion: graphite.motion
            // At a folder's place, beside the rail.
            x: home.panelX; y: 110; width: home.panelW; height: home.panelH
            z: 20.5
            gameOf: function (romId) { return win.rows.find(r => r.rom_id === romId) || null }
            onAct: (d, what) => {
                sfx.play("accept")
                const done = function (r, err) { if (err) toasts.show(CoreText.tr(err), "error"); win.refreshDownloads() }
                if (what === "cancel") win.api("DELETE", "/api/v1/downloads/" + d.id, null, done)
                else if (what === "retry") win.api("POST", "/api/v1/games/" + d.rom_id + "/download", {}, done)
                // The diagnostics' actions: the library of installed games, the server asked again,
                // and a shareable report on the clipboard.
                else if (what === "manage") { downloadsPanel.close(); win.openStorage() }
                else if (what === "test") win.api("POST", "/api/v1/romm/test", {}, function (r, err) {
                    if (err) toasts.show(CoreText.tr(err), "error")
                    else if (r && r.ok) toasts.show(qsTr("RomM answers: version %1.").arg(r.version), "ok")
                    else toasts.show(qsTr("The RomM server does not answer yet."), "error")
                })
                else if (what === "report") win.api("GET", "/api/v1/downloads/" + d.id + "/report", null, function (r, err) {
                    if (err || !r) { toasts.show(CoreText.tr(err || ""), "error"); return }
                    clip.copy(r.text)
                    toasts.show(qsTr("Report copied."), "ok")
                })
                else win.api("POST", "/api/v1/downloads/" + d.id + "/" + what, {}, done)
            }
            onClear: {
                sfx.play("accept")
                win.api("DELETE", "/api/v1/downloads", null, function (r, err) { if (r) downloadsPanel.downloads = r.downloads; else win.refreshDownloads() })
            }
        }

        // Developer mode: the light and the cards tuned live over the screen they change.
        DesignTuner {
            id: designTuner
            anchors.fill: parent
            z: 45
            theme: win.theme
            prefs: prefs
            onTab: (t) => win.setTab(t)
            onStep: (d) => { if (win.libTab === "store" && win.wall.length) win.wallIndex = Math.max(0, Math.min(win.wall.length - 1, win.wallIndex + d)) }
        }
        // The settings stand in a glass panel over the game's art.
        Rectangle {
            anchors.fill: parent
            z: 20.49
            color: Qt.rgba(0.024, 0.024, 0.04, 0.6)
            opacity: glassPanel.shown && glassPanel.besideRail ? 1 : 0
            visible: opacity > 0
            Behavior on opacity { NumberAnimation { duration: 380 * graphite.motion } }
        }
        Rectangle {
            id: glassPanel
            readonly property bool shown: win.overlay === "settings" || gameSettingsPage.visible
            // Beside the rail, at a folder's place (in the library); else the whole room.
            readonly property bool besideRail: chrome.visible
            x: besideRail ? home.panelX : 120; y: besideRail ? 110 : 96
            width: besideRail ? home.panelW : stage.width - x - 110
            height: besideRail ? home.panelH : stage.height - y - 96
            z: 23
            radius: 28
            color: Qt.rgba(0.076, 0.074, 0.09, 0.96)
            border { width: 1; color: Qt.rgba(1, 1, 1, 0.13) }
            opacity: shown ? 1 : 0
            visible: opacity > 0
            Behavior on opacity { NumberAnimation { duration: 380 * graphite.motion } }
        }
        GameSettingsPage {
            id: gameSettingsPage
            x: glassPanel.x; y: glassPanel.y; width: glassPanel.width; height: glassPanel.height
            report: {
                const c = win.page && win.page.compat
                const r = c ? c.items.find(i => i.code === "report") : null
                return r ? r.report : null
            }
            clip: true
            z: 24
            theme: win.theme
            game: win.pageGame
            languages: gamePage.gameLanguages
            versions: gamePage.playable
            versionLabel: function (v) { return gamePage.versionLabel(v) }
            versionDetail: function (v) { return gamePage.versionDetail(v) }
            currentLang: gamePage.currentLang
            apiBase: win.apiBase
            emuLanguage: gamePage.emuLanguage
            defaultLang: win.gameLang
            languageName: function (c) { return gamePage.languageName(c) }
            regionName: function (c) { return settingsActions.regionName(c) }
            onAction: (id, payload) => gameActions.gameSettingsAction(id, payload)
        }
        SettingsPage {
            id: settingsPage
            x: glassPanel.x; y: glassPanel.y; width: glassPanel.width; height: glassPanel.height
            apiBase: win.apiBase
            secrets: win.secrets
            clip: true
            z: 25
            visible: win.overlay === "settings"
            theme: win.theme
            settings: win.settings
            status: win.status
            version: win.coreVersion
            reportPaths: win.reportPaths
            prefs: prefs
            onAction: (id, payload) => settingsActions.settingsAction(id, payload)
        }

    }

    // ---------- Screens outside the library (StartScreens.qml) ----------
    StartScreens {
        id: startScreens
        anchors.fill: parent
        win: win
        consolePicker: consolePicker
        graphite: graphite
        menu: menu
        prefs: prefs
        settingsActions: settingsActions
        settingsPage: settingsPage
        sfx: sfx
        toasts: toasts
    }

    BootScreen {
        anchors.fill: parent
        z: 59
        theme: win.theme
        motion: graphite.motion
        shown: win.view === "boot" || (win.view === "library" && !win.ready && win.enteringProfile === "")
        toTop: win.view === "profiles"
        failed: !!win.fatal || !win.apiBase
        message: win.fatal || (win.apiBase ? (win.view === "library" ? qsTr("Opening your library…") : qsTr("Starting…"))
                                           : qsTr("Start through borne (BORNE_API / BORNE_WS variables missing)."))
    }

    // The first start's steps, over its screens.
    StepBar {
        anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 22 }
        z: 70
        theme: win.theme
        step: win.onboardingStep
        visible: win.onboarding && win.overlay === "" && (win.view !== "library" || win.importing || consolePicker.visible)
    }

    ImportScreen { win: win }

    NameEntry { id: nameEntry; win: win }

    // Status banners
    Rectangle {
        visible: !win.coreOnline && win.view !== "boot"
        anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 12 }
        width: rc.implicitWidth + 36; height: 40; radius: 20; color: win.theme.bad
        z: 50
        Text { id: rc; anchors.centerIn: parent; text: qsTr("Borne core unreachable — reconnecting…"); color: "white"; font { family: win.theme.fontFamily; pixelSize: 17; weight: Font.DemiBold } }
    }
    Rectangle {
        visible: win.safeMode
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 60 }
        width: sm.implicitWidth + 36; height: 40; radius: 20; color: win.theme.accent
        z: 50
        Text { id: sm; anchors.centerIn: parent; text: qsTr("Safe mode: trailers and sounds off (the UI crashed %n time(s))", "", win.uiRestarts); color: win.theme.accentFg; font { family: win.theme.fontFamily; pixelSize: 17; weight: Font.DemiBold } }
    }

    // Measurement HUD
    Rectangle {
        visible: win.hud && !win.gameMode
        anchors { right: parent.right; rightMargin: 16; top: parent.top; topMargin: 78 }
        width: hudCol.width + 24; height: hudCol.height + 16; radius: 8
        color: Qt.rgba(0, 0, 0, 0.65)
        z: 40
        Column {
            id: hudCol; x: 12; y: 8
            Text { text: devTools.frames.fps + " fps"; color: devTools.frames.fps < 55 ? "#f87171" : "#e8edf5"; font { family: "DejaVu Sans Mono"; pixelSize: 18; bold: true } }
            Text { text: "p95 " + devTools.frames.p95 + " ms · p99 " + devTools.frames.p99 + " ms"; color: "#e8edf5"; font { family: "DejaVu Sans Mono"; pixelSize: 15 } }
            Text { text: "stutters >25 ms: " + devTools.frames.jank + " / 10 s"; color: devTools.frames.jank > 0 ? "#f87171" : "#e8edf5"; font { family: "DejaVu Sans Mono"; pixelSize: 15 } }
            Text { text: "video: " + win.videoFrames + " frames"; color: "#e8edf5"; font { family: "DejaVu Sans Mono"; pixelSize: 15 } }
            Text { text: win.lastInput; color: "#8b97ab"; font { family: "DejaVu Sans Mono"; pixelSize: 15 } }
        }
    }

    LaunchScreen {
        anchors.fill: parent
        z: 30
        theme: win.theme
        game: win.launchGame
        phase: win.launchPhase
        emulator: win.session && win.session.emulator ? win.session.emulator : ""
        note: win.launchNote
    }

    // The consoles shown (asked once after the first sync; then Settings → Consoles).
    ConsolePicker {
        id: consolePicker
        anchors.fill: parent
        topInset: win.onboarding ? 36 : 0
        z: 65
        theme: win.theme
        onVisibleChanged: if (!visible) win.finishOnboarding()
        onDone: (slugs) => {
            win.api("POST", "/api/v1/consoles/chosen", { shown: slugs }, function () {
                win.loadPlatforms(); libReload.restart()
                if (win.overlay === "settings") settingsActions.loadSettings()
            })
        }
    }
    // The consoles an emulator of one's own plays (developer mode).
    ConsolePicker {
        id: devConsolePicker
        property string ownId: ""
        anchors.fill: parent
        z: 65
        theme: win.theme
        intro: qsTr("The consoles of your library this emulator plays: it is offered beside Borne's for them, and for each of their games. A to choose, Start to confirm.")
        onDone: (slugs) => win.devOwnPut({ id: ownId, consoles: slugs })
    }
    // Waiting for the pad button that is to do one of the console's buttons.
    Rectangle {
        anchors.fill: parent
        z: 70
        visible: !!win.capture
        color: Qt.rgba(0.028, 0.023, 0.026, 0.96)
        Column {
            anchors.centerIn: parent
            width: Math.min(parent.width - 160, 900)
            spacing: 22
            Text {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                text: !win.capture ? "" : win.capture.cross ? qsTr("Press the button you want for ✕") : qsTr("Press the button that should do “%1”").arg(win.capture.name)
                color: win.theme.fg
                font { family: win.theme.displayFont; pixelSize: 44; weight: Font.Bold }
            }
            Text {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                text: !win.capture || !win.capture.cross ? qsTr("On your controller. The button it replaces takes the old place. Nothing pressed in ten seconds: nothing changes.")
                      : win.capture.wrong ? qsTr("The bottom button or the right one, please: the other three follow from it.")
                      : qsTr("For the PlayStation's games. On its own controller, ✕ is the bottom button of the four; ○, □ and △ follow by themselves.")
                color: win.theme.fgMuted
                font { family: win.theme.fontFamily; pixelSize: 22 }
            }
        }
    }
    // Before the first game of a console whose games need what this computer lacks.
    WhoPlays { id: whoPlays; anchors.fill: parent; theme: win.theme; z: 75 }
    SaveConflict { id: saveConflict; anchors.fill: parent; theme: win.theme; z: 76 }
    ParentCode { id: parentCode; anchors.fill: parent; theme: win.theme; win: win; z: 90 }
    QuitConfirm {
        id: needsAsk
        property var gameToPlay: null
        anchors.fill: parent
        z: 33
        theme: win.theme
        stayText: qsTr("Not now")
        goText: qsTr("Play anyway")
        onAnswered: function (go) {
            shown = false
            sfx.play(go ? "accept" : "back")
            if (go && gameToPlay) win.play(gameToPlay, true, win.launchState)
        }
    }
    // Quitting a game: asked when the core paused it on the quit chord or on Escape.
    // The Guide menu: shown when the core paused the game (Escape, or Select + Start).
    GuideMenu {
        id: quitAsk
        anchors.fill: parent
        z: 32
        theme: win.theme
        session: win.session
        shown: !!(win.session && win.session.running && win.session.paused)
        // Back to the emulator: Borne steps behind it (macOS: the core brings it forward).
        onShownChanged: {
            if (shown) { win.raise(); win.requestActivate() }
            else if (win.session && win.session.running && Qt.platform.os !== "osx") win.lower()
        }
        onChosen: function (id) {
            const back = function () { if (Qt.platform.os !== "osx") win.lower() }
            if (id === "quit") win.api("POST", "/api/v1/session/stop", {}, function () {})
            else if (id === "restart") {
                // Started again once it has ended, with the controllers connected now.
                win.restartGame = win.launchGame
                win.api("POST", "/api/v1/session/stop", {}, function () {})
            }
            else if (id === "resume") win.api("POST", "/api/v1/session/resume", {}, back)
            else if (id === "manual") win.openManualFor({ rom_id: win.session.rom_id, name: win.session.name })
            else win.api("POST", "/api/v1/session/command", { command: id }, function (r, err) {
                if (err) toasts.show(err, "error")
                back()
            })
        }
    }

    // Simulated game (game mode): used by the diagnostics VRAM test.
    Rectangle {
        visible: win.overlay === "launch"
        anchors.fill: parent
        color: "black"
        z: 31
        Text {
            anchors.centerIn: parent
            text: graphite.input === "keyboard" ? qsTr("Game mode (test) — Esc to go back") : qsTr("Game mode (test) — B to go back")
            color: "#8b97ab"
            font { family: win.theme.fontFamily; pixelSize: 18 }
        }
    }

    // UI sounds (theme.soundSet), short and quiet; off in the settings.
    QtObject {
        id: sfx
        readonly property string base: win.uiRoot + "/sounds/" + win.theme.soundSet + "/"
        readonly property bool on: prefs.sounds && !win.safeMode && win.theme.soundSet !== "" && !devTools.bench.running && !win.gameMode
                                   && !(win.session && win.session.running && !win.session.paused)
        function play(kind) {
            if (!on) return
            const e = kind === "accept" ? sAccept : kind === "back" ? sBack : sMove
            e.play()
        }
    }
    SoundEffect { id: sMove; source: win.theme.soundSet ? sfx.base + "move.wav" : ""; volume: win.theme.soundVolume * 0.7 }
    SoundEffect { id: sAccept; source: win.theme.soundSet ? sfx.base + "accept.wav" : ""; volume: win.theme.soundVolume }
    SoundEffect { id: sBack; source: win.theme.soundSet ? sfx.base + "back.wav" : ""; volume: win.theme.soundVolume }

    SearchOverlay {
        id: search
        anchors.fill: parent
        theme: win.theme
        model: libModel
        z: 60
        onPicked: (i) => { if (win.rows[i]) win.showGame(win.rows[i].rom_id) }
    }
    ActionMenu { id: menu; theme: win.theme; z: 80 }
    // The downloads are finished: a minute to keep the computer on.
    QuitConfirm {
        id: offAsk
        anchors.fill: parent
        z: 85
        theme: win.theme
        shown: win.offIn > 0
        title: qsTr("Your downloads are finished")
        body: qsTr("The computer turns off in %n second(s).", "", Math.max(1, win.offIn))
        stayText: qsTr("Stay on")
        goText: qsTr("Turn off now")
        footer: ""
        onAnswered: off => { win.offIn = 0; win.askPower(off ? "off" : "cancel") }
    }
    Toasts {
        id: toasts
        theme: win.theme
        z: 90
        anchors { right: parent.right; rightMargin: 64; bottom: parent.bottom; bottomMargin: 88 }
    }

    DiagnosticsPanel { id: diag; win: win; devTools: devTools; libModel: libModel }
    FriendsPanel { id: friendsPanel; win: win; menu: menu; nameEntry: nameEntry; toasts: toasts }
    ManualViewer { id: manualViewer; theme: win.theme }
    AchievementsView { id: achievementsView; theme: win.theme; apiBase: win.apiBase }
    DeviceCheck { id: deviceCheck; win: win; sfx: sfx; toasts: toasts }

    Rectangle {
        visible: devTools.bench.running
        anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 12 }
        width: bb.implicitWidth + 36; height: 40; radius: 20; color: win.theme.accent
        Text { id: bb; anchors.centerIn: parent; text: qsTr("Benchmark running — don't touch anything"); color: win.theme.accentFg; font { family: win.theme.fontFamily; pixelSize: 17; weight: Font.DemiBold } }
    }
    }

    // The border round the screen, in the colour of the console you are on.
    ScreenBorder {
        anchors.fill: parent
        visible: win.framed
        tint: win.consoleTint
        margin: win.frameMargin
        radius: Math.round(34 * scene.k)
        unit: scene.k
        // Not over the settings (theirs or a game's): they fill the screen.
        fadeMs: Math.round(650 * graphite.motion)
    }

    // Light preferences stored by Qt (~/.config/Borne/Borne.conf).
    Settings {
        id: prefs
        category: "ui"
        property bool sounds: true
        property bool trailers: true          // older builds: one switch for every video (copied once to the two below)
        property bool videosSplit: false
        property bool bgVideo: false          // the selected game's video behind the library
        property bool pageVideo: true         // videos on the game page
        property int attractDelay: 5          // s without input before the video fills the screen; 0: never
        property int attractRest: 180         // s of full-screen video before the games come back; 0: never
        property int safeVideoFix: 0
        property int trimVersion: 0
        property int uiScale: 130             // interface size, %: read from a sofa by default
        property bool controlsAdvanced: false // controls: each button shown and set by pressing it
        property int scaleVersion: 0          // 1: the larger default given once to older settings
        property string language: "auto"      // interface language: "auto" (the system's) | "en" | "fr"
        property bool welcomed: false         // the first start's welcome done
        // Switched at once (the launcher reloads the translation); the library comes back in it.
        onLanguageChanged: {
            if (typeof uiLanguage !== "undefined" && uiLanguage) uiLanguage.set(language)
            libReload.restart()
        }
        // The games' language: "auto" (the interface's) or a language code.
        property string gameLanguage: "auto"
        onGameLanguageChanged: libReload.restart()
        property string motion: "normal"      // "normal" | "reduced"
        property string soundVolume: "medium" // "low" | "medium" | "high"
        property string prompts: "auto"       // buttons shown in the hints: "auto" | "pad" | "keyboard"
        property bool showClock: true
        property string consoleOrder: "played" // the consoles' order (Shelf.consoleOrders)
        property string consoleCustom: "[]"   // the player's own order: console slugs, JSON
        property int calmVersion: 0           // 1: the library's video turned off once (a calmer screen)
        property string sortHome: "played"   // My library's order (Shelf.js sorts)
        property string sortStore: "added"   // the Store's
        property string background: "lights"  // behind the home: "lights" (the console's colour) | "art" (the game's)
        property bool videoMuted: false       // a game's video in full screen plays without its sound
        // Light and cards (Settings → Developer → Tune live; DesignTuner): 0–100 but lookCard.
        property int lookGlow: 60
        property int lookSoft: 100
        property int lookVignette: 0
        property int lookGrain: 0
        property string lookCard: "lacquer"    // "studio" | "lacquer" | "glass"
        property int lookKey: 40
        property int lookFloor: 0
        property int lookShadow: 0
        property int moveSpeed: 100            // the move between consoles: speed %, bounce, the console's delay
        property int moveBounce: 30
        property int moveDelay: 40
        property int notifiedBuild: 0
    }

    Component.onCompleted: {
        if (typeof quitKey !== "undefined" && quitKey) quitKey.pressed.connect(win.quitKeyPressed)
        graphite.accent = consoleTint
        if (!apiBase) return
        api("GET", "/api/v1/hello", null, function (h, err) {
            if (err || !h) { fatal = qsTr("Borne core unreachable (%1)").arg(err); return }
            if (h.api !== 1) { fatal = qsTr("Incompatible API version: core %1, UI 1").arg(h.api); return }
            coreVersion = h.core || ""
            // Safe mode: no video and no sound, the likeliest causes of repeated crashes.
            // Older settings kept the small 100 % of earlier builds: the larger default, once.
            if (prefs.scaleVersion < 1) { if (prefs.uiScale <= 100) prefs.uiScale = 130; prefs.scaleVersion = 1 }
            if (!prefs.videosSplit) { prefs.bgVideo = prefs.trailers; prefs.pageVideo = prefs.trailers; prefs.videosSplit = true }
            if (prefs.calmVersion < 1) { prefs.bgVideo = false; prefs.calmVersion = 1 }
            // Earlier safe modes turned the game page's videos off for good: back on, once.
            if (prefs.safeVideoFix < 1) { prefs.pageVideo = true; prefs.safeVideoFix = 1 }
            // Settings no longer shown take Borne's choice: the last device's buttons, 3 min of
            // full-screen video, updates looked for by themselves.
            if (prefs.trimVersion < 1) {
                prefs.prompts = "auto"; prefs.attractRest = 180
                api("POST", "/api/v1/settings", { update_auto: true }, function () {})
                prefs.trimVersion = 1
            }
            // (Safe mode no longer turns the player's video and sound settings off for good.)
            refreshStatus(function (s) {
                if (!s) { fatal = qsTr("Borne core unreachable"); return }
                if (!s.server_url && !prefs.welcomed) showWelcome()
                else if (!s.server_url) showServer()
                // A first start left before its end goes on where it was (no profile paired yet).
                else if (!prefs.welcomed && !(s.profiles || []).some(p => p.paired)) { onboarding = true; showProfiles() }
                else { prefs.welcomed = true; showProfiles() }
            })
        })
    }
}
