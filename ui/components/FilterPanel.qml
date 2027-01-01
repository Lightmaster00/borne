pragma ComponentBehavior: Bound
// The Store's filters (X in its folders): what the games shown must have — players, ways to play,
// genres and moods, consoles — as chips, each with the games it would show beside what is already
// picked. The arrows go from chip to chip, A picks; B (or X: one of them at random) closes the
// panel and the folder behind shows what is left.
import QtQuick
import "Criteria.js" as Criteria
import Borne.Theme

Rectangle {
    id: root
    property Theme theme
    property real maxHeight: 860
    readonly property bool shown: visible
    visible: false

    signal applied(var chips)
    signal surprise(var chips)

    property var chips: []             // Criteria.offered's, in the sections' order
    property var sections: []          // [{ title, from, chips }], `from`: its first one in `chips`
    property var active: ({})
    property var hits: ({})
    property var remaining: ({ "": 0 })     // Criteria.counts
    property int games: 0
    property int index: 0
    property var items: ({})           // the chips drawn, by their place in `chips`
    readonly property int count: remaining[""]
    readonly property var picked: chips.filter(c => active[c.id])

    // rows: the folder's games; current: the chips picked; consoles: whether to offer them.
    function open(rows, current, consoles) {
        const all = Criteria.offered(rows, 24).filter(c => c.count > 0 && c.id !== "hack")
        const moods = ["horror", "feelgood"]
        const groups = [
            { title: qsTr("Players"), test: c => c.group === "players" },
            { title: qsTr("Ways to play"), test: c => !c.group && moods.indexOf(c.id) < 0 },
            { title: qsTr("Genres and moods"), test: c => c.group === "genre" || moods.indexOf(c.id) >= 0 },
            { title: qsTr("Consoles"), test: c => c.group === "console" && consoles }
        ]
        const list = [], secs = []
        for (const g of groups) {
            // The genres by their number of games, the moods among them.
            const of = all.filter(g.test)
            if (of.some(c => c.group === "genre")) of.sort((a, b) => b.count - a.count)
            if (of.length) secs.push({ title: g.title, from: list.length, chips: of })
            list.push(...of)
        }
        const a = {}
        for (const c of current) if (list.some(x => x.id === c.id)) a[c.id] = true
        items = {}
        index = 0
        games = rows.length
        hits = Criteria.tests(list, rows)
        active = a
        chips = list
        remaining = Criteria.counts(list, a, hits, games)
        sections = secs
        flick.contentY = 0
        visible = true
    }
    function pick(a) {
        active = a
        remaining = Criteria.counts(chips, a, hits, games)
    }
    // The chip nearest in a direction: along the line, or the closest of the next line.
    function near(dir) {
        const at = i => { const p = items[i].mapToItem(body, 0, 0); return { x: p.x + items[i].width / 2, y: p.y } }
        if (!items[index]) return index
        if (dir === "left" || dir === "right") {
            const j = index + (dir === "right" ? 1 : -1)
            return items[j] && at(j).y === at(index).y ? j : index
        }
        const c = at(index), down = dir === "down"
        let line = null, best = index, bd = Infinity
        for (let i = 0; i < chips.length; i++) {
            const y = at(i).y
            if (down ? y > c.y : y < c.y) line = line === null ? y : down ? Math.min(line, y) : Math.max(line, y)
        }
        for (let i = 0; line !== null && i < chips.length; i++) {
            const p = at(i), d = Math.abs(p.x - c.x)
            if (p.y === line && d < bd) { bd = d; best = i }
        }
        return best
    }
    function follow() {
        const it = items[index]
        if (!it) return
        const y = it.mapToItem(body, 0, 0).y, room = Math.max(0, flick.contentHeight - flick.height)
        // The section's title with its first line.
        if (y - 70 < flick.contentY) flick.contentY = Math.max(0, y - 70)
        else if (y + it.height + 20 > flick.contentY + flick.height) flick.contentY = Math.min(room, y + it.height + 20 - flick.height)
    }
    // The press handled; the sound it makes.
    function handle(a) {
        if (a === "b" || a === "start") { visible = false; applied(picked); return "back" }
        if (a === "x") { if (!count) return ""; visible = false; surprise(picked); return "" }
        if (a === "y") { if (!picked.length) return ""; pick({}); return "move" }
        if (a === "a") {
            const c = chips[index]
            // A chip without any game beside the others picked would only empty the list.
            if (!c || (!remaining[c.id] && !active[c.id])) return ""
            pick(Criteria.toggled(chips, active, c))
            return "accept"
        }
        if (["left", "right", "up", "down"].indexOf(a) < 0) return ""
        const j = near(a)
        if (j === index) return ""
        index = j
        follow()
        return "move"
    }
    readonly property var hints: [["A", chips[index] && active[chips[index].id] ? qsTr("Remove") : qsTr("Pick"), "a"]]
        .concat(picked.length ? [["Y", qsTr("Clear"), "y"]] : [], count ? [["X", qsTr("Surprise me"), "x"]] : [], [["B", qsTr("See the games"), "b"]])

    width: 1180
    height: Math.min(maxHeight, 32 + head.height + 20 + body.height + 32)
    radius: 28
    color: Qt.rgba(0.094, 0.094, 0.118, 0.97)
    border { width: 1; color: Qt.rgba(1, 1, 1, 0.12) }
    scale: visible ? 1 : 0.96
    opacity: visible ? 1 : 0
    Behavior on scale { NumberAnimation { duration: 320 * root.theme.motion; easing.type: Easing.OutCubic } }
    Behavior on opacity { NumberAnimation { duration: 200 } }

    Item {
        id: head
        x: 40; y: 32
        width: parent.width - 80; height: 48
        Text {
            text: qsTr("Filter")
            color: root.theme.fg
            font { family: root.theme.displayFont; pixelSize: 34; weight: Font.ExtraBold; letterSpacing: -0.7 }
        }
        Text {
            anchors { right: parent.right; verticalCenter: parent.verticalCenter }
            text: qsTr("%n game(s)", "", root.count)
            color: root.theme.fgSoft
            font { family: root.theme.fontFamily; pixelSize: 20; weight: Font.Bold }
        }
    }
    Flickable {
        id: flick
        anchors { left: parent.left; right: parent.right; top: head.bottom; topMargin: 20; bottom: parent.bottom; bottomMargin: 32 }
        contentHeight: body.height
        interactive: false
        clip: true
        Behavior on contentY { NumberAnimation { duration: 220 * root.theme.motion; easing.type: Easing.OutCubic } }
        Column {
            id: body
            x: 40
            width: flick.width - 80
            spacing: 24
            bottomPadding: 8
            Repeater {
                model: root.sections
                Column {
                    id: sec
                    required property var modelData
                    width: body.width
                    spacing: 14
                    Text {
                        text: sec.modelData.title
                        color: root.theme.fgFaint
                        font { family: root.theme.fontFamily; pixelSize: 17; weight: Font.ExtraBold }
                    }
                    Flow {
                        width: parent.width
                        spacing: 14
                        Repeater {
                            model: sec.modelData.chips
                            Chip {
                                required property var modelData
                                required property int index
                                readonly property int place: sec.modelData.from + index
                                readonly property int games: root.remaining[modelData.id] || 0
                                theme: root.theme
                                text: modelData.label
                                detail: String(games)
                                selected: !!root.active[modelData.id]
                                focused: root.index === place
                                opacity: games > 0 || selected ? 1 : 0.4
                                Component.onCompleted: root.items[place] = this
                            }
                        }
                    }
                }
            }
        }
    }
}
