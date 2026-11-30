pragma ComponentBehavior: Bound
// Search across the current library. Matches update as you type and the
// shelf behind follows the highlighted result, so confirming simply lands
// on that game. Works with the on-screen keyboard (pad) or a real keyboard.
//
// Beyond titles: criteria picked above the keyboard (players, co-op, split screen, LAN,
// online, horror, feel-good, genres, consoles; up from its first row, or X), and words typed
// that match a game's console, genres or themes ("horror", "racing", "ps2"; a number asks for
// at least that many players: "4 players").
import QtQuick
import "Criteria.js" as Criteria
import Borne.Theme

Item {
    id: root
    property Theme theme
    property var model: null          // the library ListModel
    // One search page: the on-screen keyboard stays, a physical keyboard types into the same field.
    property bool showKeyboard: true
    property int selected: 0
    property var results: []          // [{ index, name, sub, cover }]
    readonly property string query: kb.text
    visible: false

    signal picked(int index)          // library index to focus
    signal closed()

    function fold(s) {
        return (s || "").normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase()
    }
    // The criteria offered ([{id, group, label, count, test}]), those picked (id → true), and
    // the pad on them.
    property var chips: []
    property var active: ({})
    property bool chipFocus: false
    property int chipIndex: 0
    // Each game's words beyond its titles (Criteria.words), folded, by library index.
    property var hay: []
    readonly property bool filtering: Object.keys(active).length > 0

    function open(initial, fromKeyboard) {
        kb.text = initial || ""
        kb.row = 1; kb.col = 0; kb.shift = false
        showKeyboard = true
        selected = 0
        active = ({})
        chipFocus = false
        chipIndex = 0
        buildChips()
        refresh()
        visible = true
    }
    // The fixed criteria, then the library's most common genres, then its consoles; each with how
    // many games it holds.
    function buildChips() {
        const rows = []
        const h = []
        for (let i = 0; model && i < model.count; i++) {
            const g = model.get(i)
            rows.push(g)
            // Words separated by single spaces, a space first: a word is matched from its start.
            h.push(" " + fold(Criteria.words(g)).replace(/[^a-z0-9\u3040-\u9fff]+/g, " "))
        }
        hay = h
        const out = Criteria.fixed().map(c => Object.assign({}, c, { count: rows.filter(c.test).length }))
        const genres = {}
        const consoles = {}
        for (const g of rows) {
            for (const w of (g.genres || "").split(", ")) if (w) genres[w] = (genres[w] || 0) + 1
            if (g.platform_slug) consoles[g.platform_slug] = consoles[g.platform_slug] || { n: 0, label: g.platform_short || g.platform_name }
            if (g.platform_slug) consoles[g.platform_slug].n++
        }
        Object.keys(genres).sort((a, b) => genres[b] - genres[a]).slice(0, 8).forEach(w =>
            out.push({ id: "g:" + w, group: "genre", label: Criteria.word(w), count: genres[w], test: g => (", " + g.genres + ", ").indexOf(", " + w + ", ") >= 0 }))
        Object.keys(consoles).sort((a, b) => consoles[a].label.localeCompare(consoles[b].label)).forEach(slug =>
            out.push({ id: "c:" + slug, group: "console", label: consoles[slug].label, count: consoles[slug].n, test: g => g.platform_slug === slug }))
        chips = out
    }
    // Picked: one player count at a time; several genres or consoles are any of them; the rest
    // all together.
    function toggle(c) {
        const a = Object.assign({}, active)
        if (a[c.id]) delete a[c.id]
        else {
            if (c.group === "players") for (const o of chips) if (o.group === "players") delete a[o.id]
            a[c.id] = true
        }
        active = a
        refresh()
    }
    function passes(g) {
        const picked = chips.filter(c => active[c.id])
        for (const grp of ["genre", "console"]) {
            const any = picked.filter(c => c.group === grp)
            if (any.length && !any.some(c => c.test(g))) return false
        }
        return picked.filter(c => c.group !== "genre" && c.group !== "console").every(c => c.test(g))
    }
    function close() { visible = false; closed() }
    function refresh() {
        const q = fold(kb.text).trim()
        // A number asks for that many players; the word "players" around it is not searched.
        const playerWords = [fold(qsTr("players")), fold(qsTr("player")), "players", "player"]
        const tokens = q.split(/\s+/).filter(t => t && playerWords.indexOf(t) < 0)
        const want = tokens.filter(t => /^\d{1,2}$/.test(t)).map(Number).reduce((a, b) => Math.max(a, b), 0)
        const words = tokens.filter(t => !/^\d{1,2}$/.test(t))
        const out = []
        if ((q.length || filtering) && model) {
            for (let i = 0; i < model.count; i++) {
                const g = model.get(i)
                if (filtering && !passes(g)) continue
                const n = fold(g.name)
                const at = q.length ? n.indexOf(q) : -1
                let score
                if (!q.length) score = 0
                else if (at >= 0) score = at === 0 ? 0 : (n.charAt(at - 1) === " " || n.charAt(at - 1) === ":" || n.charAt(at - 1) === "-") ? 1 : 2
                // Also the game's other titles (other regions, Japanese names, subtitles), ranked after.
                else if (g.alt_names && fold(g.alt_names).indexOf(q) >= 0) score = 3
                // Then every word found in its console, genres, themes or criteria, and enough players.
                else if ((words.length || want) && g.players_max >= want
                         && words.every(w => n.indexOf(w) >= 0 || (hay[i] || "").indexOf(" " + w) >= 0)) score = 4
                else continue
                out.push({ index: i, score: score, name: g.name, cover: g.cover,
                           sub: [g.platform_name, g.year > 0 ? g.year : "",
                                 g.players_max > 1 ? qsTr("%n player(s)", "", g.players_max) : ""].filter(x => x).join(" · ") })
            }
            out.sort((a, b) => a.score - b.score || (q.length ? a.index - b.index : a.name.localeCompare(b.name)))
        }
        // Every match (up to 200), six shown at a time around the one selected.
        results = out.slice(0, 200)
        total = out.length
        selected = 0
        first = 0
        if (results.length) picked(results[0].index)
    }
    property int total: 0
    // The first of the six results shown.
    property int first: 0
    readonly property int shown: 6
    readonly property var visibleResults: results.slice(first, first + shown)
    // How many consoles the matches come from.
    readonly property int consoles: {
        const seen = {}
        for (const r of results) seen[r.sub.split(" · ")[0]] = true
        return Object.keys(seen).length
    }
    function step(d) {
        if (!results.length) return
        selected = (selected + d + results.length) % results.length
        if (selected < first) first = selected
        else if (selected >= first + shown) first = selected - shown + 1
        picked(results[selected].index)
    }
    function confirm() {
        if (results.length) picked(results[selected].index)
        close()
    }
    function typeText(t) { kb.typeText(t) }
    function backspace() { if (kb.text.length) kb.backspace(); else close() }
    function handle(a) {
        if (a === "lb" || a === "lt") return step(-1)
        if (a === "rb" || a === "rt") return step(1)
        if (a === "start") return confirm()
        if (a === "select") return close()
        if (a === "x") { chipFocus = !chipFocus; return }
        if (chipFocus) {
            if (a === "left") chipIndex = Math.max(0, chipIndex - 1)
            else if (a === "right") chipIndex = Math.min(chips.length - 1, chipIndex + 1)
            else if (a === "a" && chips[chipIndex]) toggle(chips[chipIndex])
            else if (a === "down" || a === "b") chipFocus = false
            return
        }
        if (a === "up" && showKeyboard && kb.row === 0) { chipFocus = true; return }
        if (!showKeyboard) {
            if (a === "up") return step(-1)
            if (a === "down") return step(1)
            if (a === "a") return confirm()
            if (a === "b") return backspace()
            return
        }
        if (a === "b" && !kb.text.length) return close()
        kb.handle(a)
    }

    Connections { target: kb; function onTextChanged() { root.refresh() } }

    Rectangle { anchors.fill: parent; color: Qt.rgba(0.03, 0.035, 0.045, 0.82) }

    Rectangle {
        id: panel
        anchors.horizontalCenter: parent.horizontalCenter
        y: 120
        width: 1240
        height: content.height + 64
        radius: 22
        color: Qt.rgba(0.09, 0.1, 0.12, 0.92)
        border { color: Qt.rgba(1, 1, 1, 0.08); width: 1 }

        Column {
            id: content
            x: 32; y: 32
            width: parent.width - 64
            spacing: 22

            Row {
                spacing: 14
                Icon { name: "search"; size: 26; color: root.theme.fgMuted; anchors.verticalCenter: parent.verticalCenter }
                Text {
                    text: qsTr("Search")
                    color: root.theme.fg
                    font { family: root.theme.displayFont; pixelSize: 30; weight: Font.Bold }
                }
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    visible: root.query.length > 0 || root.filtering
                    text: root.total === 0 ? qsTr("No game found")
                        : root.consoles > 1 ? qsTr("%n game(s)", "", root.total) + " · " + qsTr("%n console(s)", "", root.consoles)
                        : qsTr("%n game(s)", "", root.total)
                    color: root.theme.fgMuted
                    font { family: root.theme.fontFamily; pixelSize: 18; weight: Font.Medium }
                }
            }

            // The criteria: up from the keyboard's first row (or X), left and right, A to pick.
            Flickable {
                id: chipRow
                width: parent.width
                height: 60
                clip: true
                contentWidth: chipFlow.width
                interactive: false
                Behavior on contentX { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }
                Row {
                    id: chipFlow
                    y: 4
                    spacing: 10
                    Repeater {
                        model: root.chips
                        Chip {
                            id: chip
                            required property var modelData
                            required property int index
                            theme: root.theme
                            text: modelData.label
                            detail: String(modelData.count)
                            selected: !!root.active[modelData.id]
                            focused: root.chipFocus && root.chipIndex === index
                            opacity: modelData.count > 0 || selected ? 1 : 0.4
                            onFocusedChanged: if (focused) {
                                const right = x + width - chipRow.width + 40
                                if (x - 40 < chipRow.contentX) chipRow.contentX = Math.max(0, x - 40)
                                else if (right > chipRow.contentX) chipRow.contentX = Math.min(chipRow.contentWidth - chipRow.width, right)
                            }
                        }
                    }
                }
            }

            Row {
                spacing: 32
                width: parent.width

                OnScreenKeyboard {
                    id: kb
                    visible: root.showKeyboard
                    width: implicitWidth; height: implicitHeight
                    theme: root.theme
                    maxLength: 40
                    placeholder: qsTr("Title, genre, console…")
                    active: !root.chipFocus
                    onAccepted: root.confirm()
                    onCancelled: root.close()
                }

                Column {
                    width: root.showKeyboard ? parent.width - kb.width - 32 : parent.width
                    spacing: 8

                    // With a physical keyboard there is no on-screen field: show the query here.
                    Rectangle {
                        visible: !root.showKeyboard
                        width: parent.width; height: 60; radius: 12
                        color: Qt.rgba(1, 1, 1, 0.05)
                        border { color: Qt.rgba(1, 1, 1, 0.14); width: 1 }
                        Text {
                            id: typed
                            anchors { left: parent.left; leftMargin: 20; verticalCenter: parent.verticalCenter }
                            text: root.query.length ? root.query : qsTr("Type a game title")
                            color: root.query.length ? root.theme.fg : root.theme.fgMuted
                            font { family: root.theme.fontFamily; pixelSize: 24; weight: Font.Medium }
                        }
                        Rectangle {
                            x: typed.x + typed.contentWidth + 3
                            visible: root.query.length > 0
                            anchors.verticalCenter: parent.verticalCenter
                            width: 2; height: 30; color: root.theme.fg
                            SequentialAnimation on opacity { loops: Animation.Infinite; NumberAnimation { to: 0; duration: 500 } NumberAnimation { to: 1; duration: 500 } }
                        }
                    }

                    Text {
                        visible: !root.query.length && !root.filtering
                        width: parent.width
                        topPadding: 12
                        wrapMode: Text.WordWrap
                        text: qsTr("Type a title, or what you want to play: a genre, a console, “horror”, “4 players”. Or pick criteria above the keyboard (up, or X). The library follows the highlighted game.")
                        color: root.theme.fgMuted
                        font { family: root.theme.fontFamily; pixelSize: 18 }
                    }

                    Repeater {
                        model: root.visibleResults
                        delegate: Rectangle {
                            id: row
                            required property var modelData
                            required property int index
                            readonly property bool cur: index + root.first === root.selected
                            width: parent.width; height: 72; radius: 12
                            color: cur ? Qt.rgba(1, 1, 1, 0.1) : "transparent"
                            border { color: cur ? Qt.rgba(1, 1, 1, 0.35) : "transparent"; width: 1 }
                            Behavior on color { ColorAnimation { duration: 120 } }
                            Rectangle {
                                id: thumb
                                x: 10; anchors.verticalCenter: parent.verticalCenter
                                width: 40; height: 56; radius: 4
                                color: Qt.rgba(1, 1, 1, 0.06)
                                clip: true
                                Image {
                                    anchors.fill: parent
                                    source: row.modelData.cover || ""
                                    fillMode: Image.PreserveAspectCrop
                                    sourceSize { width: 160; height: 224 }
                                    asynchronous: true
                                }
                            }
                            Column {
                                anchors { left: thumb.right; leftMargin: 16; right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
                                spacing: 3
                                Text {
                                    width: parent.width
                                    text: row.modelData.name
                                    elide: Text.ElideRight
                                    color: root.theme.fg
                                    font { family: root.theme.fontFamily; pixelSize: 21; weight: row.cur ? Font.Bold : Font.DemiBold }
                                }
                                Text {
                                    width: parent.width
                                    text: row.modelData.sub
                                    elide: Text.ElideRight
                                    color: root.theme.fgMuted
                                    font { family: root.theme.fontFamily; pixelSize: 17; weight: Font.Medium }
                                }
                            }
                        }
                    }
                }
            }

            Text {
                visible: root.total > root.shown
                text: qsTr("%1 of %2").arg(root.selected + 1).arg(Math.min(root.total, root.results.length))
                color: root.theme.fgMuted
                font { family: root.theme.fontFamily; pixelSize: 16; weight: Font.Medium }
            }
            HintBar {
                theme: root.theme
                hints: root.chipFocus
                    ? [["A", qsTr("Pick"), "a"], ["B", qsTr("Back to the keyboard"), "b"], ["LB/RB", qsTr("Result"), "rb"], ["Start", qsTr("Go to game"), "start"]]
                    : root.showKeyboard
                    ? [["A", qsTr("Key"), "a"], ["B", qsTr("Erase"), "b"], ["X", qsTr("Criteria"), "x"], ["LB/RB", qsTr("Result"), "rb"], ["Start", qsTr("Go to game"), "start"]]
                    : [["↑↓", qsTr("Result"), "down"], ["Enter", qsTr("Go to game"), "start", qsTr("Enter")], ["Esc", qsTr("Close"), "select", qsTr("Esc")]]
            }
        }
    }
}
