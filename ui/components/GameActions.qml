pragma ComponentBehavior: Bound
import QtQuick
import "CoreText.js" as CoreText
import "Shelf.js" as Shelf
// A game's own actions, out of Main.qml: its settings page (emulator and options, picture,
// cheats, language, cover, storage) and the actions of its page. Main hands over itself (win)
// and the screens these actions open or speak through.
QtObject {
    id: actions
    required property var win
    required property var ambience
    required property var gamePage
    required property var gameSettingsPage
    required property var menu
    required property var nameEntry
    required property var settingsActions
    required property var sfx
    required property var toasts
    // A game's own settings (GameSettingsPage): emulator and its options, picture, cheats,
    // language, cover, storage. Each part is fetched from the core and refreshed after a change.
    function gameSettings(g) {
        actions.gameSettingsPage.emulator = null; actions.gameSettingsPage.emuOptions = null; actions.gameSettingsPage.display = null
        actions.gameSettingsPage.cheats = null; actions.gameSettingsPage.images = null; actions.gameSettingsPage.controls = null
        actions.gameSettingsPage.saveCopies = null
        actions.gameSettingsPage.open()
        actions.loadGameSettings(g, ["emulator", "emuoptions", "display", "controls", "cheats", "screenscraper", "savecopies"])
    }
    function loadGameSettings(g, parts) {
        const target = { emulator: "emulator", emuoptions: "emuOptions", display: "display", controls: "controls", cheats: "cheats", screenscraper: "images", savecopies: "saveCopies" }
        for (const p of parts) {
            if (p === "cheats" && !(g.local_state === "local" || g.linked)) continue
            actions.win.api("GET", "/api/v1/games/" + g.rom_id + "/" + p, null, function (r, err) {
                if (!actions.win.pageGame || actions.win.pageGame.rom_id !== g.rom_id) return
                if (err && p !== "screenscraper") { actions.toasts.show(CoreText.tr(err), "error"); return }
                actions.gameSettingsPage[target[p]] = r || {}
            })
        }
    }
    // A line of one's own in an emulator's settings: added, changed or removed (EmuOptions.lineRows),
    // for a game or for all of the emulator's (url), then what the core has now given to `done`.
    // Refused, the line is typed again from where it was.
    function ownLine(id, view, url, done) {
        const own = view && view.own
        if (!own) return
        const was = id === "line-add" ? "" : own.lines[Number(id.split(":")[1])] || ""
        if (id.startsWith("line-remove:")) sendLine(own, url, was, "", done)
        // A new one starts as the example does, up to the setting's name: less to type on a pad.
        else typeLine(own, url, was, was || own.example.replace(/[^\]\s]+ = .*$/, ""), done)
    }
    function typeLine(own, url, was, text, done) {
        actions.nameEntry.open(qsTr("A line of the emulator's settings"), text, function (line) { actions.sendLine(own, url, was, line, done) }, own.example, false, 300)
    }
    function sendLine(own, url, was, line, done) {
        actions.win.api("POST", url, { was: was, line: line }, function (r, err) {
            if (!err) { done(r); return }
            actions.toasts.show(CoreText.tr(err), "error")
            if (line !== "") actions.typeLine(own, url, was, line, done)
        })
    }
    function gameSettingsAction(id, payload) {
        const g = actions.win.pageGame
        if (id === "close") { actions.sfx.play("back"); actions.gameSettingsPage.close(); return }
        if (!g) return
        actions.sfx.play("accept")
        const base = "/api/v1/games/" + g.rom_id + "/"
        const failed = function (err) { if (err) actions.toasts.show(CoreText.tr(err), "error"); return !!err }
        if (id === "engine") actions.win.api("POST", base + "emulator", { engine: payload === "" ? null : payload }, function (r, err) {
            if (!failed(err)) actions.toasts.show(payload === "" ? qsTr("This game uses its console's emulator.") : qsTr("This game now uses %1.").arg(actions.gameSettingsPage.emulator.choices.find(c => c.id === payload).name), "info")
            actions.loadGameSettings(g, ["emulator", "emuoptions", "controls"])
        })
        // How it runs here, said by the player (the page's compatibility follows).
        else if (id === "report") actions.win.api("POST", base + "report", { outcome: payload || null }, function (r, err) {
            if (failed(err)) return
            if (actions.win.page) actions.win.page = Object.assign({}, actions.win.page, { compat: r.compat })
            actions.toasts.show(payload === "works" ? qsTr("Noted: it works well here.") : payload === "problem" ? qsTr("Noted: it has problems here.") : qsTr("Forgotten."), "info")
        })
        else if (id === "speed") actions.win.api("POST", base + "speed", { on: payload }, function (r, err) {
            if (!failed(err)) actions.toasts.show(payload ? qsTr("Speed first, from the next time the game starts.") : qsTr("Your own settings are back."), "info")
            actions.loadGameSettings(g, ["emuoptions", "display"])
        })
        else if (id === "opt") actions.win.api("POST", base + "emuoptions", payload, function (r, err) { if (!failed(err)) actions.gameSettingsPage.emuOptions = r })
        else if (id.startsWith("line-")) actions.ownLine(id, actions.gameSettingsPage.emuOptions, base + "emulines", function (r) { actions.gameSettingsPage.emuOptions = r })
        else if (id === "opt-reset") {
            const own = actions.gameSettingsPage.emuOptions.options.filter(o => o.own)
            let left = own.length
            for (const o of own) actions.win.api("POST", base + "emuoptions", { key: o.key, value: "default" }, function (r, err) {
                failed(err)
                if (--left === 0) actions.loadGameSettings(g, ["emuoptions"])
            })
        }
        else if (id === "display") actions.win.api("POST", base + "display", payload, function (r, err) { if (!failed(err)) actions.gameSettingsPage.display = r })
        else if (id === "controls") actions.win.controlsChange("game:" + g.rom_id, payload)
        else if (id === "controls-capture") actions.win.startCapture("game:" + g.rom_id, payload.button, payload.name)
        else if (id === "cheat" || id === "cheats-off") {
            const list = actions.gameSettingsPage.cheats.cheats
            const on = id === "cheats-off" ? [] : list.filter((x, i) => i === payload.index ? payload.on : x.on).map(x => x.name)
            actions.win.api("POST", base + "cheats", { on: on }, function (r, err) { failed(err); actions.loadGameSettings(g, ["cheats"]) })
        }
        else if (id.indexOf("pnach-") === 0) {
            const send = function (body) {
                actions.win.api("POST", base + "cheats/file", body, function (r, err) {
                    if (!failed(err)) actions.toasts.show(qsTr("%n cheat(s) found in the file.", "", r.cheats), "info")
                    actions.loadGameSettings(g, ["cheats"])
                })
            }
            if (id === "pnach-pick") send({ pick: true })
            else if (id === "pnach-path") actions.nameEntry.open(qsTr("Path of the .pnach file"), "", function (t) { send({ path: t }) }, "/home/…/game.pnach")
            else if (id === "pnach-url") actions.nameEntry.open(qsTr("Link to the .pnach file"), "", function (t) { send({ url: t }) }, "https://…")
        }
        else if (id === "lang") actions.pageAction("lang", payload)
        else if (id === "version") actions.pageAction("version", payload)
        // To the other side of the library, which the home follows.
        else if (id === "hack") actions.win.api("POST", base + "hack", { on: payload }, function (r, err) {
            if (failed(err)) return
            actions.win.moveSide(g.rom_id, payload)
            actions.win.reloadGame()
            actions.toasts.show(payload ? qsTr("Now with your hack-ROMs.") : qsTr("Now with your games."), "info")
        })
        else if (id === "region") {
            actions.settingsActions.correctImages(g, { region: payload })
            const im = Object.assign({}, actions.gameSettingsPage.images); im.chosen = payload; actions.gameSettingsPage.images = im
        }
        else if (id === "ss-search") actions.nameEntry.open(qsTr("Search ScreenScraper"), g.name, function (name) { actions.settingsActions.searchScreenScraper(g, name) }, qsTr("Game name"))
        else if (id === "sound") actions.gamePage.sound = payload
        else if (id === "save-back") actions.win.api("POST", base + "savecopies", payload, function (r, err) {
            if (failed(err)) return
            actions.gameSettingsPage.saveCopies = r
            actions.toasts.show(qsTr("Save put back. The one it replaces is kept in the list."), "info")
        })
        else if (id === "save-apart") actions.win.api("POST", base + "savecopies", { apart: payload === "own" }, function (r, err) {
            if (failed(err)) return
            actions.gameSettingsPage.saveCopies = r
        })
        else if (id === "delete") actions.win.deleteLocal(g)
        else if (id === "unlink") actions.win.unlink(g)
    }
    // The settings follow the version shown (a language can open another one).
    property Connections followVersion: Connections {
        target: actions.win
        function onPageGameChanged() {
            if (!actions.gameSettingsPage.visible) return
            if (actions.win.pageGame) actions.loadGameSettings(actions.win.pageGame, ["emulator", "emuoptions", "display", "controls", "cheats", "screenscraper", "savecopies"])
            else actions.gameSettingsPage.close()
        }
    }
    function pageAction(id, payload) {
        const g = actions.win.pageGame
        if (id === "back") { actions.sfx.play("back"); actions.win.closeGame(); return }
        if (id === "rail") { actions.sfx.play("move"); actions.win.railIndex = Math.max(0, actions.win.railItems.findIndex(r => r.id === actions.win.libTab)); actions.win.pageRail = true; return }
        if (!g) return
        if (id === "settings") actions.gameSettings(g)
        else if (id === "watch") {
            if (actions.ambience.videoShown) { actions.win.videoRested = false; actions.win.attract = true }
            // Its video is there but stopped: started again, full screen as soon as it plays.
            else if (actions.win.pageTrailer !== "") { actions.win.videoRested = false; actions.win.attractNext = true; actions.ambience.reopenVideo() }
            else if (actions.win.pageTrailerState.indexOf("error") === 0) actions.toasts.show(qsTr("No video for this game: %1").arg(actions.win.pageTrailerState.slice(7) || qsTr("none found")), "info")
            else actions.toasts.show(qsTr("The video is still loading."), "info")
        }
        else if (id === "resync") actions.win.api("POST", "/api/v1/sync", {}, function (r, err) {
            if (err) actions.toasts.show(err, "error"); else actions.toasts.show(qsTr("Sync started."), "info")
        })
        else if (id === "download") actions.win.download(g)
        else if (id === "link") actions.win.link(g)
        else if (id === "unlink") actions.win.unlink(g)
        else if (id === "delete") actions.win.deleteLocal(g)
        else if (id === "cancel") actions.win.cancelDownload(g)
        else if (id === "play") actions.win.play(g)
        // Playing together: choose among the accepted friends and send the invitation — once it
        // is accepted, both sides start the game behind the tunnel (netplay.rs).
        else if (id === "friend") {
            actions.win.api("GET", "/api/v1/friends", null, function (r, err) {
                if (err) { actions.toasts.show(CoreText.tr(err), "error"); return }
                const friends = (r.friends || []).filter(f => f.state === "friend")
                if (!friends.length) { actions.toasts.show(qsTr("No friend yet"), "info"); return }
                // Friends are known by their verification code — the one compared when added.
                actions.menu.open(qsTr("Play with a friend"), g.name, friends.map(f => ({ id: f.peer, label: f.code })), function (peer) {
                    actions.win.api("POST", "/api/v1/netplay/invite", { friend: peer, game: g.rom_id }, function (r2, err2) {
                        if (err2) actions.toasts.show(CoreText.tr(err2), "error")
                        else actions.toasts.show(qsTr("Invitation sent."), "info")
                    })
                })
            })
        }
        else if (id === "continue" && actions.gamePage.resumeState) actions.win.play(g, false, actions.gamePage.resumeState.name)
        else if (id === "states") {
            const when = t => new Date(t * 1000).toLocaleString(Qt.locale(), Locale.ShortFormat)
            actions.menu.open(qsTr("Save states"), g.name, actions.win.pageStates.map(st => ({ id: st.name, detail: when(st.modified),
                          label: st.slot === "auto" ? qsTr("Where you left off") : qsTr("Slot %1").arg(st.slot) })), function (name) { actions.win.play(g, false, name) })
        }
        else if (id === "manual") actions.win.openManual(g)
        else if (id === "achievements") actions.win.openAchievements(g)
        else if (id === "status") {
            const names = ["todo", "playing", "finished", "dropped"].map(s => ({ id: s, label: Shelf.statusName(s), detail: s === g.status ? qsTr("Now") : "" }))
            actions.menu.open(qsTr("Where are you with it?"), g.name, names.concat(g.status ? [{ id: "none", label: qsTr("None of these") }] : []).concat([{ id: "close", label: qsTr("Cancel") }]), function (s) {
                if (!s || s === "close" || s === g.status) return
                actions.win.api("POST", "/api/v1/games/" + g.rom_id + "/status", { status: s === "none" ? "" : s }, function (r, err) {
                    if (err) { actions.toasts.show(CoreText.tr(err), "error"); return }
                    actions.win.reloadGame()
                    actions.win.loadLibrary(false)
                })
            })
        }
        else if (id === "fav") actions.settingsActions.setFavourite(g, !g.favourite)
        else if (id === "lang") {
            // A language picks the version launched for it.
            actions.win.api("POST", "/api/v1/games/" + g.rom_id + "/prefs", { version: payload.version, emu_language: payload.code }, function (r, err) {
                if (err) { actions.toasts.show(err, "error"); return }
                if (payload.version !== g.rom_id) actions.win.openGame(payload.version); else actions.win.reloadGame()
            })
        }
        else if (id === "version" || id === "language") {
            const body = id === "version" ? { version: payload } : { emu_language: payload }
            actions.win.api("POST", "/api/v1/games/" + g.rom_id + "/prefs", body, function (r, err) {
                if (err) { actions.toasts.show(err, "error"); return }
                if (id === "version") actions.win.openGame(payload); else actions.win.reloadGame()
            })
        }
    }
}
