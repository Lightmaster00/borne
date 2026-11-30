pragma ComponentBehavior: Bound
// A save changed here and on another device since they were last in step (RomM's Device Sync):
// the player keeps one, the other is archived (core: savesync). Asked before a game starts, or
// after it when RomM refused this device's copy. Left / right choose, A keeps, B cancels the start
// (before) or asks again later (after). Several saves are asked one after the other.
import QtQuick
import Borne.Theme

Item {
    id: ask
    property Theme theme
    property bool shown: false
    property bool beforePlay: false
    property var conflicts: []          // [{name, game, here, there, device}]
    property int at: 0                  // the save being asked about
    property int choice: 0              // 0: this device's copy, 1: the other one
    property var choices: ({})
    property var done: null             // function (choices), or null when cancelled

    readonly property var current: at < conflicts.length ? conflicts[at] : null

    function open(list, before, cb) {
        conflicts = list; beforePlay = before; done = cb
        at = 0; choices = {}
        // The newest copy is offered first.
        choice = list.length && list[0].there > list[0].here ? 1 : 0
        shown = true
    }
    function finish(answered) {
        const cb = done
        shown = false; done = null
        if (cb) cb(answered ? choices : null)
    }
    function handle(a) {
        if (a === "left" || a === "right") { choice = a === "left" ? 0 : 1; return true }
        if (a === "a") {
            const c = Object.assign({}, choices)
            c[current.name] = choice === 0 ? "here" : "there"
            choices = c
            if (at + 1 < conflicts.length) {
                at++
                choice = conflicts[at].there > conflicts[at].here ? 1 : 0
            } else finish(true)
            return true
        }
        if (a === "b") { finish(false); return true }
        return true
    }
    // "Today at 14:32", "Yesterday at 9:05", or the date.
    function when(secs) {
        if (!secs) return qsTr("Date unknown")
        const d = new Date(secs * 1000)
        const time = d.toLocaleTimeString(Qt.locale(), Locale.ShortFormat)
        const days = Math.floor(new Date().setHours(0, 0, 0, 0) / 86400000) - Math.floor(new Date(d).setHours(0, 0, 0, 0) / 86400000)
        if (days <= 0) return qsTr("Today at %1").arg(time)
        if (days === 1) return qsTr("Yesterday at %1").arg(time)
        return qsTr("%1 at %2").arg(d.toLocaleDateString(Qt.locale(), Locale.ShortFormat)).arg(time)
    }

    visible: opacity > 0
    opacity: shown ? 1 : 0
    Behavior on opacity { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }

    Rectangle { anchors.fill: parent; color: Qt.rgba(0.02, 0.024, 0.04, 0.95) }

    Column {
        anchors.centerIn: parent
        width: Math.min(parent.width - 160, 1200)
        spacing: 28

        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            text: qsTr("Which save do you keep?")
            color: ask.theme.fg
            font { family: ask.theme.displayFont; pixelSize: 48; weight: Font.ExtraBold }
        }
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            text: ask.current
                  ? qsTr("%1 was saved here and on another device since they were last in step. The other copy is not lost: Borne keeps it in the profile's archive.").arg(ask.current.game || ask.current.name)
                  : ""
            color: ask.theme.fgSoft
            font { family: ask.theme.fontFamily; pixelSize: 22 }
        }
        Row {
            spacing: 24
            Repeater {
                model: 2
                Rectangle {
                    id: card
                    required property int index
                    readonly property bool picked: ask.choice === index
                    width: 420
                    height: 190
                    radius: 22
                    color: card.picked ? Qt.rgba(1, 1, 1, 0.14) : Qt.rgba(1, 1, 1, 0.04)
                    border { width: card.picked ? 3 : 1; color: card.picked ? ask.theme.fg : Qt.rgba(1, 1, 1, 0.14) }
                    scale: card.picked ? 1.03 : 1
                    Behavior on scale { NumberAnimation { duration: 140; easing.type: Easing.OutCubic } }
                    Column {
                        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 26 }
                        spacing: 10
                        Text {
                            width: parent.width
                            elide: Text.ElideRight
                            text: card.index === 0 ? qsTr("This device")
                                  : ask.current && ask.current.device ? ask.current.device : qsTr("Another device")
                            color: ask.theme.fg
                            font { family: ask.theme.displayFont; pixelSize: 28; weight: Font.ExtraBold }
                        }
                        Text {
                            text: ask.current ? ask.when(card.index === 0 ? ask.current.here : ask.current.there) : ""
                            color: ask.theme.fgSoft
                            font { family: ask.theme.fontFamily; pixelSize: 20; weight: Font.DemiBold }
                        }
                        Text {
                            visible: !!ask.current && (card.index === 0 ? ask.current.here >= ask.current.there : ask.current.there > ask.current.here)
                            text: qsTr("Most recent")
                            color: ask.theme.fgMuted
                            font { family: ask.theme.fontFamily; pixelSize: 17 }
                        }
                    }
                }
            }
        }
        Text {
            visible: ask.conflicts.length > 1
            text: qsTr("Save %1 of %2").arg(ask.at + 1).arg(ask.conflicts.length)
            color: ask.theme.fgMuted
            font { family: ask.theme.fontFamily; pixelSize: 18 }
        }
    }

    HintBar {
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 48 }
        theme: ask.theme
        hints: [["A", qsTr("Keep this one"), "a"], ["B", ask.beforePlay ? qsTr("Don't play now") : qsTr("Decide later"), "b"]]
    }
}
