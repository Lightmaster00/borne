pragma ComponentBehavior: Bound
// What the installed games take on the disk (GET /api/v1/storage): a glass panel beside the rail,
// like Downloads. The free space, then every installed game with its real size and when it was last
// played, the heaviest first or the longest unplayed (X). A marks the games to remove, Y removes
// the marked ones after a question, B closes.
import QtQuick
import QtQuick.Effects
import Borne.Theme
import "Shelf.js" as Shelf

Item {
    id: panel
    property Theme theme
    property real motion: 1
    property var storage: null                                // { free, used, games: [{ rom_id, bytes }] }
    property var gameOf: function (romId) { return null }     // the library's row of a game
    property var marked: ({})                                 // rom ids to remove
    property bool byAge: false
    property int index: 0
    property bool shown: false
    signal remove(var roms, string size)

    visible: opacity > 0
    opacity: shown ? 1 : 0
    Behavior on opacity { NumberAnimation { duration: 320 * panel.motion } }

    // Kept in their order while one marks them; [{ id, name, bytes, last, game }].
    readonly property var list: {
        const l = (storage ? storage.games : []).map(g => {
            const row = gameOf(g.rom_id)
            return { id: g.rom_id, bytes: g.bytes, name: row ? row.name : g.name || "", last: row ? row.last_played || 0 : 0, game: row }
        })
        return l.sort((a, b) => byAge ? a.last - b.last || b.bytes - a.bytes : b.bytes - a.bytes)
    }
    readonly property real biggest: list.reduce((m, g) => Math.max(m, g.bytes), 1)
    readonly property var markedIds: list.filter(g => marked[g.id]).map(g => g.id)
    readonly property real markedBytes: list.reduce((s, g) => s + (marked[g.id] ? g.bytes : 0), 0)
    onListChanged: if (index >= list.length) index = Math.max(0, list.length - 1)

    function fmt(b) {
        return b >= 1073741824 ? qsTr("%1 GB").arg(Number(b / 1073741824).toLocaleString(Qt.locale(), "f", 1))
                               : qsTr("%1 MB").arg(Math.max(1, Math.round(b / 1048576)))
    }
    readonly property var hints: {
        const h = []
        if (list.length) h.push(["A", marked[(list[index] || {}).id] ? qsTr("Unmark") : qsTr("Mark"), "a"])
        if (list.length > 1) h.push(["X", byAge ? qsTr("Heaviest first") : qsTr("Longest unplayed first"), "x"])
        if (markedIds.length) h.push(["Y", qsTr("Remove %n game(s)", "", markedIds.length), "y"])
        h.push(["B", qsTr("Back"), "b"])
        return h
    }
    function open() { index = 0; marked = ({}); shown = true; view.contentY = 0 }
    function close() { shown = false }
    function handle(a) {
        if (a === "b" || a === "start") { close(); return "back" }
        if (a === "up" && index > 0) { index--; return "move" }
        if (a === "down" && index < list.length - 1) { index++; return "move" }
        if (a === "a" && list[index]) {
            const m = Object.assign({}, marked), id = list[index].id
            if (m[id]) delete m[id]; else m[id] = true
            marked = m
            return "move"
        }
        if (a === "x" && list.length > 1) { byAge = !byAge; index = 0; return "move" }
        if (a === "y" && markedIds.length) remove(markedIds, fmt(markedBytes))
        return ""
    }

    // The room behind the panel, darkened like a folder's.
    Rectangle {
        parent: panel.parent
        anchors.fill: parent
        z: panel.z - 0.01
        color: Qt.rgba(0.024, 0.024, 0.04, 0.55)
        opacity: panel.opacity
        visible: opacity > 0
    }

    Rectangle {
        id: box
        anchors.fill: parent
        radius: 28
        color: panel.theme.sheet
        border { width: 1; color: Qt.rgba(1, 1, 1, 0.14) }
        scale: panel.shown ? 1 : 0.94
        Behavior on scale { NumberAnimation { duration: 500 * panel.motion; easing.type: Easing.OutCubic } }
        clip: true

        Item {
            id: head
            x: 48; y: 34
            width: parent.width - 96; height: 62
            Text {
                id: title
                text: qsTr("Storage")
                color: panel.theme.fg
                font { family: panel.theme.displayFont; pixelSize: 36; weight: Font.ExtraBold; letterSpacing: -0.7 }
            }
            Text {
                anchors { right: parent.right; baseline: title.baseline }
                text: panel.markedIds.length ? qsTr("%n game(s) marked", "", panel.markedIds.length) + "  ·  " + panel.fmt(panel.markedBytes)
                      : panel.list.length ? qsTr("%n game(s) installed", "", panel.list.length) : ""
                color: panel.markedIds.length ? panel.theme.fg : Qt.rgba(1, 1, 1, 0.6)
                font { family: panel.theme.fontFamily; pixelSize: 18; weight: Font.Bold }
            }
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1.5; color: Qt.rgba(1, 1, 1, 0.18) }
        }

        // The games against what is left: a bar, with what the marked ones would give back.
        Item {
            id: disk
            visible: !!panel.storage && !!panel.storage.free
            x: 48; anchors.top: head.bottom; anchors.topMargin: 24
            width: parent.width - 96; height: 62
            readonly property real whole: panel.storage ? panel.storage.used + (panel.storage.free || 0) : 1
            Rectangle {
                id: bar
                width: parent.width; height: 14; radius: 7
                color: Qt.rgba(1, 1, 1, 0.12)
                Rectangle {
                    height: parent.height; radius: 7
                    width: Math.max(height, bar.width * (panel.storage ? panel.storage.used : 0) / disk.whole)
                    color: Qt.rgba(1, 1, 1, 0.45)
                }
                Rectangle {
                    height: parent.height; radius: 7
                    width: panel.storage ? Math.max(height, bar.width * (panel.storage.used - panel.markedBytes) / disk.whole) : 0
                    color: panel.theme.fg
                    Behavior on width { NumberAnimation { duration: 300 * panel.motion; easing.type: Easing.OutCubic } }
                }
            }
            Text {
                y: 26
                text: panel.storage ? qsTr("Your games: %1").arg(panel.fmt(panel.storage.used)) : ""
                color: panel.theme.fgMuted; font { family: panel.theme.fontFamily; pixelSize: 17; weight: Font.Bold }
            }
            Text {
                y: 26; anchors.right: parent.right
                text: panel.storage ? qsTr("Free: %1").arg(panel.fmt(panel.storage.free || 0)) : ""
                color: panel.theme.fgMuted; font { family: panel.theme.fontFamily; pixelSize: 17; weight: Font.Bold }
            }
        }

        Text {
            visible: !!panel.storage && !panel.list.length
            anchors.centerIn: parent
            text: qsTr("No game installed yet")
            color: panel.theme.fg; font { family: panel.theme.displayFont; pixelSize: 28; weight: Font.Bold }
        }
        Spinner { visible: panel.shown && !panel.storage; anchors.centerIn: parent; size: 44 }

        ScrollFade { id: fade; theme: panel.theme; view: view }
        ListView {
            id: view
            layer.enabled: fade.on
            layer.textureSize: panel.theme ? panel.theme.tex(width, height) : Qt.size(0, 0)
            layer.effect: MultiEffect { maskEnabled: true; maskSource: fade; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
            x: 30; anchors.top: disk.bottom; anchors.topMargin: 6
            width: parent.width - 60
            height: parent.height - y - 24
            clip: true
            interactive: false
            spacing: 8
            model: panel.list
            currentIndex: panel.index
            preferredHighlightBegin: 96; preferredHighlightEnd: height - 200
            highlightRangeMode: ListView.ApplyRange
            highlightMoveDuration: 220
            header: Item { height: 10; width: 1 }
            footer: Item { height: 30; width: 1 }
            delegate: Rectangle {
                id: row
                required property var modelData
                required property int index
                readonly property bool cur: index === panel.index && panel.shown
                readonly property bool on: !!panel.marked[modelData.id]
                width: view.width; height: 92
                radius: 20
                color: cur ? Qt.rgba(1, 1, 1, 0.1) : Qt.rgba(1, 1, 1, 0.035)
                border { width: cur ? 2 : 0; color: Qt.rgba(1, 1, 1, 0.55) }
                Accessible.role: Accessible.CheckBox
                Accessible.name: modelData.name

                Rectangle {
                    id: tick
                    x: 22; anchors.verticalCenter: parent.verticalCenter
                    width: 32; height: 32; radius: 10
                    color: row.on ? panel.theme.fg : "transparent"
                    border { width: 2; color: row.on ? panel.theme.fg : Qt.rgba(1, 1, 1, 0.4) }
                    Icon { visible: row.on; anchors.centerIn: parent; name: "check"; size: 22; color: "#14141A" }
                }
                Rectangle {
                    id: thumb
                    anchors { left: tick.right; leftMargin: 22; verticalCenter: parent.verticalCenter }
                    width: 48; height: 66; radius: 7
                    color: Qt.hsla(((row.modelData.id * 47) % 360) / 360, 0.3, 0.25, 1)
                    clip: true
                    Image {
                        anchors.fill: parent
                        source: row.modelData.game && row.modelData.game.cover ? row.modelData.game.cover : ""
                        sourceSize.height: 264
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                    }
                }
                Column {
                    anchors { left: thumb.right; leftMargin: 20; right: size.left; rightMargin: 24; verticalCenter: parent.verticalCenter }
                    spacing: 5
                    Text {
                        width: parent.width; elide: Text.ElideRight
                        text: row.modelData.name
                        color: panel.theme.fg; font { family: panel.theme.fontFamily; pixelSize: 21; weight: Font.Bold }
                    }
                    Text {
                        width: parent.width; elide: Text.ElideRight
                        text: {
                            const g = row.modelData.game, bits = []
                            if (g && g.platform_short) bits.push(g.platform_short)
                            bits.push(row.modelData.last ? qsTr("Played %1").arg(Shelf.ago(row.modelData.last, Date.now()).toLowerCase()) : qsTr("Never played"))
                            return bits.join("  ·  ")
                        }
                        color: panel.theme.fgMuted; font { family: panel.theme.fontFamily; pixelSize: 17; weight: Font.Medium }
                    }
                }
                Column {
                    id: size
                    anchors { right: parent.right; rightMargin: 26; verticalCenter: parent.verticalCenter }
                    width: 220
                    spacing: 9
                    Text {
                        anchors.right: parent.right
                        text: panel.fmt(row.modelData.bytes)
                        color: panel.theme.fg; font { family: panel.theme.fontFamily; pixelSize: 20; weight: Font.ExtraBold }
                    }
                    Rectangle {
                        width: parent.width; height: 6; radius: 3; color: Qt.rgba(1, 1, 1, 0.1)
                        Rectangle {
                            anchors.right: parent.right
                            width: Math.max(6, parent.width * row.modelData.bytes / panel.biggest); height: 6; radius: 3
                            color: Qt.rgba(1, 1, 1, row.on ? 0.9 : 0.5)
                        }
                    }
                }
            }
        }
    }
}
