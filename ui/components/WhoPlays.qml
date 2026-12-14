pragma ComponentBehavior: Bound
// "Who's playing?": before a game made for several, with two pads or more connected. The pad that
// started it is player 1; each other pad presses A to take the next place, B to leave it; Start
// plays. Only the pads that joined are players, in that order (core: controls::choose_players).
import QtQuick
import Borne.Theme
import "PadBattery.js" as PadBattery

Item {
    id: who
    property Theme theme
    property bool shown: false
    property string game: ""
    property int max: 4
    // The players: [{place, name}], player 1 first.
    property var slots: []
    property var names: []            // every pad's name, by place (GET /api/v1/pads)
    property var power: []            // each pad's battery, by place (same answer); nothing shown for an unknown state
    property var done: null           // function (places)

    function open(gameName, most, padNames, first, cb) {
        game = gameName; max = most; names = padNames; done = cb
        slots = first !== null && first >= 0 && first < padNames.length ? [{ place: first, name: padNames[first] }] : []
        shown = true
    }
    function close() { shown = false; done = null }
    function play() {
        const cb = done
        const places = slots.map(s => s.place)
        close()
        if (cb && places.length) cb(places)
    }
    // A press, and the place of the pad it came from (-1: the keyboard).
    function handle(a, place) {
        const at = slots.findIndex(s => s.place === place)
        if (a === "start") { if (slots.length) play(); return true }
        if (a === "a") {
            // The keyboard, or player 1 again: play.
            if (place < 0 || at === 0) { if (slots.length) play(); return true }
            if (at < 0 && slots.length < max && place < names.length) slots = slots.concat([{ place: place, name: names[place] }])
            return true
        }
        if (a === "b") {
            if (place < 0 || at === 0) close()
            else if (at > 0) slots = slots.filter((s, i) => i !== at)
            return true
        }
        return true
    }

    visible: opacity > 0
    opacity: shown ? 1 : 0
    Behavior on opacity { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }

    Rectangle { anchors.fill: parent; color: Qt.rgba(0.02, 0.024, 0.04, 0.95) }

    Column {
        anchors.centerIn: parent
        width: Math.min(parent.width - 160, 1300)
        spacing: 28

        Text {
            text: qsTr("Who's playing?")
            color: who.theme.fg
            font { family: who.theme.displayFont; pixelSize: 48; weight: Font.ExtraBold }
        }
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            text: qsTr("%1 · each player presses A on their controller to join, B to leave. Start, or A again on player 1's, starts the game.").arg(who.game)
            color: who.theme.fgSoft
            font { family: who.theme.fontFamily; pixelSize: 22 }
        }
        Flow {
            width: parent.width
            spacing: 18
            Repeater {
                model: who.max
                Rectangle {
                    id: seat
                    required property int index
                    readonly property var taken: index < who.slots.length ? who.slots[index] : null
                    width: who.max > 4 ? 290 : 300
                    height: 150
                    radius: 22
                    color: seat.taken ? Qt.rgba(1, 1, 1, 0.12) : Qt.rgba(1, 1, 1, 0.04)
                    border { width: seat.taken ? 2 : 1; color: seat.taken ? who.theme.fg : Qt.rgba(1, 1, 1, 0.14) }
                    Behavior on color { ColorAnimation { duration: 150 } }
                    Column {
                        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 22 }
                        spacing: 8
                        Text {
                            text: qsTr("Player %1").arg(seat.index + 1)
                            color: seat.taken ? who.theme.fg : who.theme.fgMuted
                            font { family: who.theme.displayFont; pixelSize: 26; weight: Font.ExtraBold }
                        }
                        Text {
                            width: parent.width
                            elide: Text.ElideRight
                            text: seat.taken ? seat.taken.name : qsTr("Press A to join")
                            color: seat.taken ? who.theme.fgSoft : who.theme.fgFaint
                            font { family: who.theme.fontFamily; pixelSize: 18; weight: Font.DemiBold }
                        }
                        // The pad's battery, when it tells one.
                        Row {
                            id: seatBattery
                            readonly property var pw: seat.taken ? (who.power[seat.taken.place] || null) : null
                            visible: PadBattery.shows(seatBattery.pw)
                            spacing: 7
                            height: 14
                            Item {
                                width: 30; height: 14
                                anchors.verticalCenter: parent.verticalCenter
                                Rectangle {
                                    x: 0; y: 1; width: 26; height: 12; radius: 3
                                    color: "transparent"
                                    border { width: 1.5; color: Qt.rgba(1, 1, 1, 0.45) }
                                    Rectangle {
                                        x: 2; y: 3; height: 6; radius: 1.5
                                        width: Math.max(2, 22 * (seatBattery.pw ? seatBattery.pw.percent : 0) / 100)
                                        color: seatBattery.pw && seatBattery.pw.percent < 15 ? who.theme.bad : Qt.rgba(1, 1, 1, 0.85)
                                    }
                                }
                                Rectangle { x: 27; y: 4.5; width: 3; height: 5; radius: 1; color: Qt.rgba(1, 1, 1, 0.45) }
                            }
                            Text {
                                anchors.verticalCenter: parent.verticalCenter
                                text: PadBattery.label(seatBattery.pw)
                                color: seatBattery.pw && seatBattery.pw.percent < 15 ? who.theme.bad : who.theme.fgSoft
                                font { family: who.theme.fontFamily; pixelSize: 16; weight: Font.Bold }
                            }
                        }
                    }
                }
            }
        }
    }

    HintBar {
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 48 }
        theme: who.theme
        hints: [["A", qsTr("Join"), "a"], ["B", qsTr("Leave"), "b"], ["Start", qsTr("Play"), "start"]]
    }
}
