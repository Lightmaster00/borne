pragma ComponentBehavior: Bound
import QtQuick
import "CoreText.js" as CoreText
// The settings actions of the window, out of Main.qml: the settings menu and its rows, the
// ScreenScraper account, corrections and report, the update notices and the favourites. Main
// hands over itself (win) and the screens these actions open or speak through.
QtObject {
    id: actions
    required property var win
    required property var nameEntry
    required property var toasts
    required property var settingsPage
    required property var sfx
    required property var prefs
    required property var menu
    required property var home
    required property var designTuner
    required property var devConsolePicker
    required property var diag
    required property var friends
    required property var deviceCheck
    required property var quitForUpdate
    required property var search
    required property var libReload
    // ScreenScraper account: user name then password; the core checks them with ScreenScraper.
    // RetroAchievements: the account RetroArch signs in with (its password kept by the core).
    function raSignIn() {
        const acc = actions.settingsPage.raAccount
        actions.nameEntry.open(qsTr("RetroAchievements user name"), acc ? acc.user : "", function (u) {
            actions.nameEntry.open(qsTr("RetroAchievements password"), "", function (p) {
                actions.win.api("POST", "/api/v1/retroachievements", { user: u, password: p, hardcore: acc ? acc.hardcore : false }, function (r, err) {
                    if (err) { actions.toasts.show(qsTr("RetroAchievements: %1").arg(err), "error"); return }
                    actions.settingsPage.raAccount = r.account
                    actions.toasts.show(qsTr("RetroAchievements: RetroArch signs in as %1 at the next game.").arg(u), "ok")
                })
            }, qsTr("Password"), true)
        }, qsTr("User name"))
    }
    function loadRa() {
        actions.win.api("GET", "/api/v1/retroachievements", null, function (r) { if (r) actions.settingsPage.raAccount = r.account })
    }
    function ssSignIn() {
        actions.nameEntry.open(qsTr("ScreenScraper user name"), "", function (u) {
            actions.nameEntry.open(qsTr("ScreenScraper password"), "", function (p) {
                actions.win.api("POST", "/api/v1/screenscraper", { user: u, password: p }, function (r, err) {
                    if (err) actions.toasts.show(qsTr("ScreenScraper: %1").arg(err), "error")
                    else actions.toasts.show(qsTr("ScreenScraper connected. Fetching the games' media…"), "info")
                    actions.loadSettings()
                })
            }, qsTr("Password"), true)
        }, qsTr("User name"))
    }
    // The newest update state seen: a settings answer computed before an "update" event can
    // arrive after it, and must not bring "Checking…" back (it then stayed forever).
    property var lastUpd: null
    function freshUpd(r) {
        if (r && r.update && r.update.update && actions.lastUpd && (r.update.update.seq || 0) < (actions.lastUpd.seq || 0))
            r.update = Object.assign({}, r.update, { update: actions.lastUpd })
        return r
    }
    function loadSettings() { actions.win.api("GET", "/api/v1/settings", null, function (r) { if (r) { actions.win.settings = actions.freshUpd(r); actions.emuInstallSeen(r.emulators) } }) }
    // "Update now" / "Install" on an emulator: said when pressed, and its outcome said when done.
    property string emuAsked: ""
    function emuInstallSeen(e) {
        const t = e ? e.task : null
        if (actions.emuAsked === "" || !t || t.id !== actions.emuAsked || t.running) return
        const p = (e.programs || []).find(x => x.id === actions.emuAsked)
        const name = p ? p.name : actions.emuAsked
        actions.emuAsked = ""
        const d = t.done
        if (t.error) actions.toasts.show(qsTr("%1: %2").arg(name).arg(CoreText.tr(t.error)), "error")
        else if (d && d.what === "uptodate") actions.toasts.show(qsTr("%1 is already up to date (version %2).").arg(name).arg(d.version), "ok")
        else if (d && d.what === "updated") actions.toasts.show(d.version === "flatpak" ? qsTr("%1 updated with Flathub.").arg(name) : qsTr("%1 updated to version %2.").arg(name).arg(d.version), "ok")
        else if (d && d.what === "installed") actions.toasts.show(qsTr("%1 installed.").arg(name), "ok")
    }
    // The parent code typed to open a child profile's settings, kept while they are open.
    property string parentCode: ""
    // A child profile's limits (PUT /api/v1/profiles/{id}/kid), the parent code asked or chosen first.
    function setKid(id, payload) {
        const p = actions.win.status ? actions.win.status.active_profile : null
        if (!p) return
        const kid = p.kid
        // The limits as they are, with the one chosen changed.
        const body = { max_age: kid ? kid.max_age : null, unrated: kid ? kid.unrated : true, minutes: kid && kid.minutes ? kid.minutes : null }
        if (id === "kid") { if (payload === "off") body.max_age = null; else body.max_age = Number(payload) }
        else if (id === "kid-unrated") body.unrated = payload === "on"
        else if (id === "kid-time") body.minutes = payload === "off" ? null : Number(payload)
        if (body.max_age === null && !kid) {
            if (id === "kid-time") actions.toasts.show(qsTr("Set the profile for a child first."), "info")
            return
        }
        const send = function (code) {
            if (code) body.code = code
            actions.win.api("PUT", "/api/v1/profiles/" + p.id + "/kid", body, function (r, err) {
                if (err) { actions.toasts.show(err, "error"); return }
                actions.parentCode = code || ""
                actions.win.refreshStatus()
                actions.win.loadLibrary(true)
                const m = body.minutes
                const span = m ? (m < 60 ? qsTr("%1 min").arg(m) : m % 60 ? qsTr("%1 h %2").arg(Math.floor(m / 60)).arg(m % 60) : qsTr("%1 h").arg(m / 60)) : ""
                actions.toasts.show(id === "kid-time" ? (m ? qsTr("%1 can play %2 a day.").arg(p.name).arg(span) : qsTr("%1 has no play time limit.").arg(p.name))
                                    : body.max_age === null ? qsTr("%1 is no longer a child profile.").arg(p.name)
                                    : qsTr("%1 now shows the games for ages up to %2.").arg(p.name).arg(body.max_age), "ok")
            })
        }
        if (actions.settingsPage.parentCodeSet) {
            if (actions.parentCode) send(actions.parentCode)
            else actions.win.askParentCode(qsTr("Changing a child profile asks the parent code."), function (c) { if (c) send(c) })
        } else actions.chooseParentCode(send)
    }
    // Remote play for a child profile: turning it ON asks the parent code (turning it off never
    // does — nothing is gained by forcing it).
    function setNetplay(on) {
        const send = function (code) {
            actions.win.api("POST", "/api/v1/netplay/allow", { on: on, code: code || null }, function (r, err) {
                if (err) { actions.toasts.show(CoreText.tr(err), "error"); return }
                const s = actions.win.settings
                if (s) actions.win.settings = Object.assign({}, s, { remote_play: r.remote_play })
                actions.parentCode = code || ""
                actions.toasts.show(on ? qsTr("Playing together is allowed now.") : qsTr("Playing together is off."), "ok")
            })
        }
        if (!on) { send(""); return }
        if (actions.settingsPage.parentCodeSet) {
            if (actions.parentCode) send(actions.parentCode)
            else actions.win.askParentCode(qsTr("Allowing remote play asks the parent code."), function (c) { if (c) send(c) })
        } else actions.chooseParentCode(send)
    }
    // Chooses (or changes, after the current one) the parent code; then `then(code)`.
    function chooseParentCode(then) {
        const choose = function (old) {
            actions.win.chooseParentCode(qsTr("Choose a parent code"), function (c) {
                if (!c) return
                actions.win.api("POST", "/api/v1/parent-code", { code: c, old: old }, function (r, err) {
                    if (err) { actions.toasts.show(err, "error"); return }
                    actions.settingsPage.parentCodeSet = true
                    actions.parentCode = c
                    actions.toasts.show(qsTr("Parent code saved."), "ok")
                    if (then) then(c)
                })
            })
        }
        if (actions.settingsPage.parentCodeSet && !actions.parentCode)
            actions.win.askParentCode(qsTr("Changing the parent code asks the current one."), function (c) { if (c) choose(c) })
        else choose(actions.parentCode)
    }
    function settingsMenu() {
        // A child profile's settings: the parent code first.
        const kid = actions.win.status && actions.win.status.active_profile ? actions.win.status.active_profile.kid : null
        if (kid && !actions.parentCode) {
            actions.win.askParentCode(qsTr("A child profile's settings ask the parent code."), function (c) {
                if (c) { actions.parentCode = c; actions.settingsMenu() }
            })
            return
        }
        actions.win.api("GET", "/api/v1/parent-code", null, function (r) { if (r) actions.settingsPage.parentCodeSet = r.set })
        actions.loadRa()
        actions.loadSettings()
        actions.win.refreshStatus()
        actions.win.api("GET", "/api/v1/controls", null, function (r) { if (r) actions.settingsPage.controlsAll = r })
        actions.win.api("GET", "/api/v1/steam", null, function (r) { if (r) actions.settingsPage.steam = r })
        actions.settingsPage.reset()
        actions.win.overlay = "settings"
    }
    function loadEmuOptions(program) {
        actions.settingsPage.consoleOpts = null
        if (!program) return
        actions.win.api("GET", "/api/v1/emulators/" + program + "/options", null, function (r) { if (r) actions.settingsPage.consoleOpts = r })
    }
    function settingsAction(id, payload) {
        const post = function (body) {
            actions.win.api("POST", "/api/v1/settings", body, function (r, err) { if (err) actions.toasts.show(err, "error"); else actions.win.settings = actions.freshUpd(r) })
        }
        if (id === "back") { actions.sfx.play("back"); actions.win.overlay = ""; return }
        actions.sfx.play("accept")
        if (id === "install") {
            if (payload === "stream" && !actions.win.settings.stream.available) {
                actions.toasts.show(qsTr("Playing from the network is unavailable here: %1").arg(CoreText.tr(actions.win.settings.stream.error || "")), "error")
                return
            }
            post({ install_mode: payload })
        }
        else if (id === "cache") post({ stream_cache_mb: payload })
        else if (id === "channel") post({ update_channel: payload })
        else if (id === "auto") post({ update_auto: payload })
        else if (id === "dlplaying") post({ downloads_playing: payload })
        else if (id === "background") post({ background: payload })
        else if (id === "hdvideos") post({ hd_videos: payload })
        else if (id === "savesync") post({ save_sync: payload })
        else if (id === "shareplay") post({ share_play: payload })
        else if (id === "kid" || id === "kid-unrated" || id === "kid-time") actions.setKid(id, payload)
        else if (id === "kid-netplay") actions.setNetplay(payload === "on")
        else if (id === "parent-code") actions.chooseParentCode(null)
        else if (id === "needs-forget") actions.win.api("POST", "/api/v1/needs/forget", {}, function (r, err) {
            if (err) actions.toasts.show(err, "error"); else actions.toasts.show(qsTr("Borne asks again before those games."), "info")
        })
        else if (id === "pref") actions.prefs[payload.key] = payload.value
        else if (id === "sf-all") actions.win.api("POST", "/api/v1/system-files/from-romm", {}, function (r, err) {
            if (err) actions.toasts.show(err, "error")
            else actions.toasts.show(r.added > 0 ? qsTr("%n file(s) taken from RomM.", "", r.added) : qsTr("Nothing new to take from RomM."), "info")
            actions.loadSettings()
        })
        else if (id.startsWith("sf-romm:")) {
            const k = id.substring(8).split("/")
            actions.win.api("GET", "/api/v1/system-files/" + k[0] + "/romm", null, function (c, err) {
                if (err) { actions.toasts.show(err, "error"); return }
                const list = c[k[1]] || []
                if (!list.length) { actions.toasts.show(qsTr("RomM has no file that fits for this console: add it to RomM's BIOS for the platform, or give it here."), "info"); return }
                const items = list.map(f => ({ id: String(f.id), label: f.file_name, detail: actions.win.fmtSize(f.size) }))
                items.push({ id: "close", label: qsTr("Close") })
                actions.menu.open(qsTr("From RomM"), qsTr("Files RomM keeps for this console"), items, function (fid) {
                    if (fid === "close") return
                    actions.win.api("POST", "/api/v1/system-files/" + k[0] + "/" + k[1], { romm: Number(fid) }, function (r, err2) { if (err2) actions.toasts.show(err2, "error"); actions.loadSettings() })
                })
            })
        }
        else if (id.startsWith("sf-pick:")) {
            const k = id.substring(8).split("/")
            actions.win.api("POST", "/api/v1/system-files/" + k[0] + "/" + k[1], { pick: true, title: "Borne" }, function (r, err, xhr) {
                if (!err) { actions.loadSettings(); return }
                if (actions.win.coreError(xhr) === "no file chosen") return
                // No file chooser here (game mode…): the path is typed.
                actions.nameEntry.open(qsTr("Full path of the file"), "", function (p) {
                    actions.win.api("POST", "/api/v1/system-files/" + k[0] + "/" + k[1], { path: p }, function (r2, err2) { if (err2) actions.toasts.show(err2, "error"); actions.loadSettings() })
                }, qsTr("Path"), false, 600)
            })
        }
        else if (id.startsWith("sf-url:")) {
            const k = id.substring(7).split("/")
            actions.nameEntry.open(qsTr("Link to the file (http or https)"), "https://", function (u) {
                actions.win.api("POST", "/api/v1/system-files/" + k[0] + "/" + k[1], { url: u }, function (r, err) { if (err) actions.toasts.show(err, "error"); actions.loadSettings() })
            }, qsTr("Link"), false, 1000)
        }
        else if (id.startsWith("sf-remove:")) {
            const k = id.substring(10).split("/")
            actions.menu.open(qsTr("Remove this file?"), qsTr("The games that need it will not start until it is added again."),
                      [{ id: "no", label: qsTr("Cancel") }, { id: "yes", label: qsTr("Remove") }], function (c) {
                if (c === "yes") actions.win.api("DELETE", "/api/v1/system-files/" + k[0] + "/" + k[1], null, function (r, err) { if (err) actions.toasts.show(err, "error"); actions.loadSettings() })
            })
        }
        else if (id === "display") actions.win.api("POST", "/api/v1/display", payload, function (r, err) {
            if (err) actions.toasts.show(CoreText.tr(err), "error")
            if (payload.console) { if (r && actions.settingsPage.consoleSlug === payload.console) actions.settingsPage.consoleDisplay = r }
            else actions.loadSettings()
        })
        // A console's page: its picture, and its emulator's options for all games.
        else if (id === "console-open") {
            actions.win.api("GET", "/api/v1/display?console=" + encodeURIComponent(payload.slug), null, function (r) { if (r && actions.settingsPage.consoleSlug === payload.slug) actions.settingsPage.consoleDisplay = r })
            actions.win.api("GET", "/api/v1/consoles/" + encodeURIComponent(payload.slug) + "/controls", null, function (r) { if (r && actions.settingsPage.consoleSlug === payload.slug) actions.settingsPage.consoleControls = r })
            actions.loadEmuOptions(payload.program)
        }
        else if (id === "emu-option") actions.win.api("POST", "/api/v1/emulators/" + payload.program + "/options", { key: payload.key, value: payload.value }, function (r, err) {
            if (err) actions.toasts.show(CoreText.tr(err), "error"); else actions.settingsPage.consoleOpts = r
        })
        else if (id.startsWith("line-")) {
            const opts = actions.settingsPage.consoleOpts
            if (opts) actions.win.ownLine(id, opts, "/api/v1/emulators/" + opts.program + "/lines", function (r) { if (actions.settingsPage.consoleOpts && actions.settingsPage.consoleOpts.program === r.program) actions.settingsPage.consoleOpts = r })
        }
        else if (id === "emu-options-reset") {
            const own = actions.settingsPage.consoleOpts ? actions.settingsPage.consoleOpts.options.filter(o => o.own) : []
            for (const o of own) actions.win.api("POST", "/api/v1/emulators/" + payload.program + "/options", { key: o.key, value: "default" }, function (r) { if (r) actions.settingsPage.consoleOpts = r })
        }
        else if (id === "pick-consoles") actions.win.pickConsoles()
        else if (id === "steam-add") actions.win.api("POST", "/api/v1/steam", {}, function (r, err) {
            if (err) { actions.toasts.show(CoreText.tr(err), "error"); return }
            actions.settingsPage.steam = r
            actions.toasts.show(r.chimera ? qsTr("Borne shows in Steam after the next Steam session start.") : qsTr("Borne shows in Steam the next time it starts."), "ok")
        })
        else if (id === "steam-remove") actions.win.api("DELETE", "/api/v1/steam", null, function (r) { if (r) actions.settingsPage.steam = r })
        else if (id === "controls") actions.win.controlsChange(payload.scope, { key: payload.key, value: payload.value })
        else if (id === "controls-cross") actions.win.askCross(null)
        else if (id === "controls-capture") actions.win.startCapture(payload.scope, payload.button, payload.name)
        else if (id === "console-emu") actions.win.api("POST", "/api/v1/consoles/" + payload.slug + "/emulator", { engine: payload.engine }, function (r, err) {
            if (err) actions.toasts.show(CoreText.tr(err), "error")
            actions.win.api("GET", "/api/v1/settings", null, function (r2) {
                if (!r2) return
                actions.win.settings = actions.freshUpd(r2)
                // The console's page shows the options of the emulator now chosen.
                const c = (r2.emulators.consoles || []).find(x => x.slug === payload.slug)
                const ch = c ? c.choices.find(x => x.id === c.chosen) : null
                if (actions.settingsPage.consoleSlug === payload.slug) actions.loadEmuOptions(ch ? ch.program : "")
            })
        })
        else if (id === "emu-dismiss") actions.win.api("POST", "/api/v1/emulators/task/dismiss", {}, function () { actions.loadSettings() })
        else if (id === "emu-auto") actions.win.api("POST", "/api/v1/emulators/auto-update", { on: payload }, function (r, err) { if (err) actions.toasts.show(err, "error"); actions.loadSettings() })
        else if (id.startsWith("emu-install:")) {
            const pid = id.substring(12)
            const p = actions.win.settings && actions.win.settings.emulators ? (actions.win.settings.emulators.programs || []).find(x => x.id === pid) : null
            actions.win.api("POST", "/api/v1/emulators/" + pid + "/install", {}, function (r, err) {
                if (err) { actions.toasts.show(CoreText.tr(err), "error"); return }
                actions.emuAsked = pid
                actions.toasts.show(p && p.managed ? qsTr("Looking for a newer %1…").arg(p.name) : qsTr("Installing %1…").arg(p ? p.name : pid), "info")
                actions.loadSettings()
            })
        }
        else if (id.startsWith("emu-forget:")) actions.win.api("POST", "/api/v1/emulators/" + id.substring(11) + "/path", { path: "" }, function (r, err) { if (err) actions.toasts.show(err, "error"); actions.loadSettings() })
        // Developer mode (Settings → Help, then Developer).
        else if (id === "dev-mode") actions.win.api("POST", "/api/v1/dev", { on: payload === "on" }, function (r, err) {
            if (err) actions.toasts.show(err, "error"); else { actions.win.settings = actions.freshUpd(r); if (payload === "on") actions.toasts.show(qsTr("Developer mode is on: see Settings → Developer."), "info") }
        })
        else if (id === "system-pic") {
            const body = payload.choice === "auto" ? { auto: true } : { n: Number(payload.choice) }
            actions.win.api("POST", "/api/v1/systems/" + payload.slug + "/picture", body, function (r, err) {
                if (err) actions.toasts.show(CoreText.tr(err), "error"); else { actions.loadSettings(); actions.win.loadPlatforms() }
            })
        }
        else if (id.startsWith("spic-own:")) {
            const slug = id.substring(9)
            const send = function (p) {
                actions.win.api("POST", "/api/v1/systems/" + slug + "/picture", { path: p }, function (r, err) {
                    if (err) actions.toasts.show(CoreText.tr(err), "error"); else { actions.loadSettings(); actions.win.loadPlatforms() }
                })
            }
            actions.win.api("POST", "/api/v1/systems/pick-picture", {}, function (r, err) {
                if (!err && r && r.path) send(r.path)
                else actions.nameEntry.open(qsTr("Full path of the picture"), "", send, "/home/…/console.png", false, 600)
            })
        }
        else if (id.startsWith("cmodel-own:")) {
            const slug = id.substring(11)
            const send = function (p) {
                actions.win.api("POST", "/api/v1/systems/" + slug + "/model", { path: p }, function (r, err) {
                    if (err) actions.toasts.show(CoreText.tr(err), "error")
                    else { actions.loadSettings(); actions.win.loadPlatforms(); actions.toasts.show(qsTr("Its model is on its card in the Store."), "info") }
                })
            }
            actions.win.api("POST", "/api/v1/systems/pick-model", {}, function (r, err) {
                if (!err && r && r.path) send(r.path)
                else actions.nameEntry.open(qsTr("Full path of the 3D model"), "", send, "/home/…/console.glb", false, 600)
            })
        }
        else if (id.startsWith("cmodel-remove:")) {
            actions.win.api("POST", "/api/v1/systems/" + id.substring(14) + "/model", { remove: true }, function (r, err) {
                if (err) actions.toasts.show(CoreText.tr(err), "error"); else { actions.loadSettings(); actions.win.loadPlatforms() }
            })
        }
        else if (id === "dev-tune") { actions.win.overlay = ""; actions.win.setTab("store"); actions.win.homeZone = "wall"; actions.designTuner.open() }
        else if (id.startsWith("dev-open:")) actions.win.api("POST", "/api/v1/dev/open/" + id.substring(9), {}, function (r, err) { if (err) actions.toasts.show(CoreText.tr(err), "error") })
        else if (id.startsWith("dev-args:")) {
            const prog = id.substring(9)
            const cur = actions.win.settings && actions.win.settings.dev ? (actions.win.settings.dev.programs.find(p => p.id === prog) || {}).args || "" : ""
            actions.nameEntry.open(qsTr("Extra arguments, given before the game"), cur, function (t) {
                actions.win.api("POST", "/api/v1/dev/args/" + prog, { args: t }, function (r, err) { if (err) actions.toasts.show(err, "error"); else actions.win.settings = actions.freshUpd(r) })
            }, "--option value", false, 400)
        }
        else if (id.startsWith("dev-undo:")) actions.win.api("POST", "/api/v1/dev/undo/" + id.substring(9), {}, function (r, err) {
            if (err) actions.toasts.show(err, "error"); else { actions.win.settings = actions.freshUpd(r.settings); actions.toasts.show(qsTr("Settings put back as they were before it was opened (%n file(s)).", "", r.restored), "info") }
        })
        else if (id === "dev-own-add") actions.win.devOwnProgram("")
        else if (id.startsWith("own-add:")) actions.win.devOwnProgram("", id.substring(8))
        else if (id.startsWith("dev-own-exe:")) actions.win.devOwnProgram(id.substring(12))
        else if (id.startsWith("dev-own-name:")) {
            const o = actions.win.devOwn(id.substring(13))
            actions.nameEntry.open(qsTr("Name of the emulator"), o ? o.name : "", function (t) { actions.win.devOwnPut({ id: o.id, name: t }) }, qsTr("Name"))
        }
        else if (id.startsWith("dev-own-args:")) {
            const o = actions.win.devOwn(id.substring(13))
            actions.nameEntry.open(qsTr("Arguments ({rom}: the game's file)"), o ? o.args : "{rom}", function (t) { actions.win.devOwnPut({ id: o.id, args: t }) }, "-f {rom}", false, 400)
        }
        else if (id.startsWith("dev-own-consoles:")) {
            const o = actions.win.devOwn(id.substring(17))
            actions.win.api("GET", "/api/v1/consoles", null, function (d) {
                if (!d) return
                actions.devConsolePicker.ownId = o.id
                actions.devConsolePicker.title = qsTr("Consoles %1 plays").arg(o.name)
                actions.devConsolePicker.open(d, false, o.consoles)
            })
        }
        else if (id.startsWith("dev-own-remove:")) actions.win.api("DELETE", "/api/v1/dev/own/" + id.substring(15), null, function (r, err) {
            if (err) actions.toasts.show(err, "error"); else actions.win.settings = actions.freshUpd(r)
        })
        else if (id.startsWith("emu-path:")) {
            const emu = id.substring(9)
            actions.nameEntry.open(qsTr("Full path of the emulator's program"), "", function (p) {
                actions.win.api("POST", "/api/v1/emulators/" + emu + "/path", { path: p }, function (r, err) { if (err) actions.toasts.show(err, "error"); actions.loadSettings() })
            }, qsTr("Path"), false, 600)
        }
        else if (id === "ss-pause" || id === "ss-resume") actions.win.api("POST", "/api/v1/screenscraper/pause", { paused: id === "ss-pause" }, function () { actions.loadSettings() })
        else if (id === "ss-stop") actions.win.api("POST", "/api/v1/screenscraper/stop", {}, function () { actions.loadSettings() })
        else if (id === "ss-signin") actions.ssSignIn()
        else if (id === "ra-signin") actions.raSignIn()
        else if (id === "ra-signout") actions.win.api("POST", "/api/v1/retroachievements", { user: "" }, function () { actions.loadRa() })
        else if (id === "ra-hardcore") {
            const acc = actions.settingsPage.raAccount
            if (acc) actions.win.api("POST", "/api/v1/retroachievements", { user: acc.user, hardcore: payload === "on" }, function (r, err) {
                if (err) actions.toasts.show(err, "error"); else actions.settingsPage.raAccount = r.account
            })
        }
        else if (id === "ss-signout") actions.win.api("DELETE", "/api/v1/screenscraper", null, function () { actions.loadSettings() })
        else if (id === "ss-report") actions.ssReport()
        else if (id === "ss-fetch" || id === "ss-again") actions.win.api("POST", "/api/v1/screenscraper/fetch", { again: id === "ss-again" }, function (r, err) { if (err) actions.toasts.show(err, "error"); actions.loadSettings() })
        else if (id === "media-refresh") actions.win.api("POST", "/api/v1/media/refresh", {}, function (r, err) { if (err) actions.toasts.show(err, "error"); else { actions.toasts.show(qsTr("Fetching the game media again."), "info"); actions.win.refreshStatus() } })
        else if (id === "sync") actions.win.api("POST", "/api/v1/sync", {}, function (r, err) { if (err) actions.toasts.show(err, "error"); else { actions.toasts.show(qsTr("Sync started."), "info"); actions.win.refreshStatus() } })
        else if (id === "server") { actions.win.overlay = ""; actions.win.showServer() }
        else if (id === "profile") { actions.win.leaveCode = actions.parentCode; actions.win.overlay = ""; actions.win.showProfiles() }
        else if (id === "diag") actions.diag.open()
        else if (id === "friends-open") actions.friends.open()
        else if (id === "storage") { actions.win.overlay = ""; actions.win.openStorage() }
        else if (id === "repair") { actions.win.overlay = ""; actions.win.startPairing(actions.win.activeProfile) }
        else if (id === "device-check") actions.deviceCheck.open()
        else if (id === "quit") Qt.quit()
        else if (id === "report") {
            actions.toasts.show(qsTr("Writing the diagnostic report…"), "info")
            actions.win.api("POST", "/api/v1/diagnostic-report", {}, function (r, err) {
                if (err) { actions.toasts.show(err, "error"); return }
                actions.win.reportPaths = r.paths
                actions.toasts.show(qsTr("Report saved: %1").arg(r.paths[r.paths.length - 1]), "ok")
            })
        }
        // The configuration backup: exported where asked (a USB stick's path, typed), else in
        // Borne's data folder; imported from a path. No token ever leaves the machine.
        else if (id === "backup-export") {
            const dir = actions.win.status && actions.win.status.data_dir ? actions.win.status.data_dir : "."
            const day = new Date().toISOString().slice(0, 10)
            actions.nameEntry.open(qsTr("Where to save the backup"), dir + "/borne-config-" + day + ".zip", function (p) {
                actions.win.api("POST", "/api/v1/backup/export", { path: p }, function (r, err) {
                    if (err) { actions.toasts.show(err, "error"); return }
                    actions.toasts.show(qsTr("Backup saved: %1").arg(r.path), "ok")
                })
            }, qsTr("Path"), false, 600)
        }
        else if (id === "backup-import") {
            actions.nameEntry.open(qsTr("Path of the configuration backup"), "", function (p) {
                actions.win.api("POST", "/api/v1/backup/import", { path: p }, function (r, err) {
                    if (err) { actions.toasts.show(err, "error"); return }
                    actions.toasts.show(qsTr("Settings restored."), "ok")
                    // The settings and the profiles changed under Borne's feet.
                    actions.loadSettings()
                    actions.win.refreshStatus()
                })
            }, qsTr("Path"), false, 600)
        }
        else if (id === "update-check") actions.win.api("POST", "/api/v1/update/check", {}, function () { actions.loadSettings() })
        else if (id === "update-to-dev") actions.win.api("POST", "/api/v1/settings", { update_channel: "dev" }, function (r, err) {
            if (err) { actions.toasts.show(err, "error"); return }
            actions.win.api("POST", "/api/v1/update/check", {}, function () { actions.loadSettings() })
        })
        else if (id === "update-force") actions.win.api("POST", "/api/v1/update/check", { force: true }, function () { actions.loadSettings() })
        else if (id === "update-github") {
            const u = actions.settingsPage.upd
            const a = u && actions.settingsPage.updState && actions.settingsPage.updState.available ? actions.settingsPage.updState.available.assets[u.current.platform] : null
            const link = a && a.url ? a.url : (u ? u.release_page : "")
            // Only a web page is ever opened (never a file or another program's scheme).
            Qt.openUrlExternally(/^https:\/\//.test(link) ? link : "https://github.com/Lightmaster00/borne/releases")
        }
        else if (id === "update-download") actions.win.api("POST", "/api/v1/update/download", {}, function (r, err) { if (err) actions.toasts.show(err, "error"); actions.loadSettings() })
        else if (id === "update-apply") {
            actions.win.api("POST", "/api/v1/update/apply", {}, function (r, err) {
                if (err) { actions.toasts.show(err, "error"); return }
                actions.toasts.show(qsTr("Installing the update: Borne restarts…"), "info")
                actions.quitForUpdate.start()
            })
        }
    }
    function onUpdateEvent(u) {
        if (!actions.lastUpd || (u.seq || 0) >= (actions.lastUpd.seq || 0)) actions.lastUpd = u
        else return
        if (actions.win.settings && actions.win.settings.update) {
            const s = Object.assign({}, actions.win.settings)
            s.update = Object.assign({}, s.update, { update: u })
            actions.win.settings = s
        }
        if (u.state === "available" && u.available && actions.prefs.notifiedBuild !== u.available.build) {
            actions.prefs.notifiedBuild = u.available.build
            actions.toasts.show(qsTr("Version %1 is available: Settings → Updates.").arg(u.available.version), "info")
        }
    }
    // ScreenScraper corrections from the game settings: the box region, or the right game.
    function regionName(code) {
        const names = { eu: qsTr("Europe"), us: qsTr("USA"), jp: qsTr("Japan"), wor: qsTr("World"), fr: qsTr("France"), de: qsTr("Germany"),
                        uk: qsTr("United Kingdom"), es: qsTr("Spain"), it: qsTr("Italy"), au: qsTr("Australia"), kr: qsTr("Korea"), br: qsTr("Brazil"), ss: qsTr("ScreenScraper") }
        return names[code] || code.toUpperCase()
    }
    function searchScreenScraper(g, name) {
        actions.toasts.show(qsTr("Searching ScreenScraper…"), "info")
        actions.win.api("GET", "/api/v1/screenscraper/search?q=" + encodeURIComponent(name) + "&platform=" + encodeURIComponent(g.platform_slug || ""), null, function (list, err) {
            if (err) { actions.toasts.show(qsTr("ScreenScraper: %1").arg(err), "error"); return }
            if (!list || !list.length) { actions.toasts.show(qsTr("Nothing found for “%1”.").arg(name), "error"); return }
            actions.menu.open(qsTr("Which game is it?"), qsTr("%n result(s) for “%1”", "", list.length).arg(name),
                      list.map(x => ({ id: "ss:" + x.id, label: x.name, detail: [x.year, x.system, x.publisher].filter(v => v).join(" · ") }))
                          .concat([{ id: "close", label: qsTr("Cancel") }]), function (c) {
                if (c.indexOf("ss:") === 0) actions.correctImages(g, { ss_id: parseInt(c.slice(3)) })
            })
        })
    }
    function correctImages(g, body) {
        actions.win.api("POST", "/api/v1/games/" + g.rom_id + "/screenscraper", body, function (r, err) {
            if (err) actions.toasts.show(qsTr("ScreenScraper: %1").arg(err), "error")
            else actions.toasts.show(qsTr("Fetching the images again…"), "info")
        })
    }
    // ScreenScraper's report: per console, then the games it did not recognise.
    function ssReport() {
        actions.win.api("GET", "/api/v1/screenscraper/report", null, function (list, err) {
            if (err || !list) { actions.toasts.show(err || qsTr("No report"), "error"); return }
            actions.menu.open(qsTr("Games found, per console"), qsTr("Choose a console to see the games not found"),
                      list.map(c => ({ id: c.slug, label: c.name, detail: qsTr("%1 found · %2 not found · %3 not looked up").arg(c.found).arg(c.not_found).arg(c.pending), disabled: c.not_found === 0 }))
                          .concat([{ id: "close", label: qsTr("Close") }]), function (slug) {
                const c = list.find(x => x.slug === slug)
                if (!c) return
                actions.menu.open(qsTr("Not found · %1").arg(c.name), qsTr("Open a game to search ScreenScraper for it"),
                          c.missing.map(m => ({ id: "g:" + m.rom_id, label: m.name })).concat([{ id: "close", label: qsTr("Close") }]), function (k) {
                    if (k.indexOf("g:") === 0) { actions.win.overlay = ""; actions.win.openGame(parseInt(k.slice(2))) }
                })
            })
        })
    }
    // Favourites (per profile): from the game page or the menu.
    function setFavourite(g, on) {
        actions.win.api("POST", "/api/v1/games/" + g.rom_id + "/favourite", { on: on }, function (r, err) {
            if (err) { actions.toasts.show(err, "error"); return }
            actions.toasts.show(on ? qsTr("%1 added to your favourites.").arg(g.name) : qsTr("%1 removed from your favourites.").arg(g.name), "info")
            if (actions.win.page && actions.win.pageGame && actions.win.pageGame.rom_id === g.rom_id) actions.win.reloadGame()
            actions.libReload.restart()
        })
    }
}
