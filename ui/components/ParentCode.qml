pragma ComponentBehavior: Bound
// The parent code: four presses among the directions, A, X and Y (B cancels). Asked to leave a
// child profile, to open the settings from it, and to change what a child profile allows; chosen
// twice the first time (core: kids.rs).
import QtQuick
import Borne.Theme

Item {
    id: code
    property Theme theme
    required property var win
    property bool shown: false
    property string mode: "check"       // "check", "set" (first entry), "confirm" (the same again)
    property var presses: []
    property string first: ""
    property bool wrong: false
    property string reason: ""
    property var done: null             // function (code), or null when cancelled
    readonly property int length: 4
    readonly property var buttons: ["up", "down", "left", "right", "a", "x", "y"]

    function ask(why, cb) { reason = why; mode = "check"; open(cb) }
    function choose(why, cb) { reason = why; mode = "set"; first = ""; open(cb) }
    function open(cb) { done = cb; presses = []; wrong = false; shown = true }
    function finish(value) {
        const cb = done
        shown = false; done = null; presses = []
        if (cb) cb(value)
    }
    // Wrong code: shaken, emptied, asked again.
    function refuse() { wrong = true; presses = []; shake.restart() }
    function handle(a) {
        if (a === "b") { finish(null); return true }
        if (buttons.indexOf(a) < 0) return true
        wrong = false
        presses = presses.concat([a])
        if (presses.length < length) return true
        const value = presses.join(",")
        if (mode === "set") { first = value; mode = "confirm"; presses = []; return true }
        if (mode === "confirm") {
            if (value !== first) { mode = "set"; first = ""; refuse(); return true }
            finish(value)
            return true
        }
        // Checked by the core: the code itself never stays in the interface.
        const typed = value
        code.win.api("POST", "/api/v1/parent-code/check", { code: typed }, function (r) {
            if (r && r.ok) code.finish(typed)
            else code.refuse()
        })
        return true
    }
    visible: opacity > 0
    opacity: shown ? 1 : 0
    Behavior on opacity { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }

    Rectangle { anchors.fill: parent; color: Qt.rgba(0.02, 0.024, 0.04, 0.96) }

    Column {
        id: body
        anchors.centerIn: parent
        width: Math.min(parent.width - 160, 1000)
        spacing: 26

        Text {
            text: code.mode === "check" ? qsTr("Parent code") : code.mode === "set" ? qsTr("Choose a parent code") : qsTr("The same code again")
            color: code.theme.fg
            font { family: code.theme.displayFont; pixelSize: 48; weight: Font.ExtraBold }
        }
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            text: code.wrong ? (code.mode === "check" ? qsTr("That is not the code. Try again.") : qsTr("The two codes differ. Choose it again."))
                  : code.mode === "check" ? code.reason
                  : code.mode === "set" ? qsTr("Four presses among the directions, A, X and Y. It keeps a child profile's limits: only you can change them or leave the profile.")
                  : qsTr("Press the same four buttons to confirm.")
            color: code.wrong ? code.theme.bad : code.theme.fgSoft
            font { family: code.theme.fontFamily; pixelSize: 22 }
        }
        Row {
            id: dots
            spacing: 22
            Repeater {
                model: code.length
                Rectangle {
                    id: dot
                    required property int index
                    readonly property bool filled: index < code.presses.length
                    width: 96; height: 96; radius: 24
                    color: dot.filled ? Qt.rgba(1, 1, 1, 0.16) : Qt.rgba(1, 1, 1, 0.04)
                    border { width: dot.filled ? 2 : 1; color: dot.filled ? code.theme.fg : Qt.rgba(1, 1, 1, 0.16) }
                    // The buttons are hidden once pressed: only how many shows.
                    Rectangle {
                        anchors.centerIn: parent
                        width: 22; height: 22; radius: 11
                        color: code.theme.fg
                        visible: dot.filled
                    }
                }
            }
            SequentialAnimation {
                id: shake
                NumberAnimation { target: dots; property: "x"; to: -18; duration: 50 }
                NumberAnimation { target: dots; property: "x"; to: 18; duration: 70 }
                NumberAnimation { target: dots; property: "x"; to: -10; duration: 60 }
                NumberAnimation { target: dots; property: "x"; to: 0; duration: 50 }
            }
        }
    }

    HintBar {
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 48 }
        theme: code.theme
        hints: [["↑↓←→ A X Y", qsTr("Code"), ""], ["B", qsTr("Cancel"), "b"]]
    }
}
