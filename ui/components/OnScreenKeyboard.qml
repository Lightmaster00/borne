pragma ComponentBehavior: Bound
// Gamepad-driven on-screen keyboard (RomM server address, profile names).
// D-pad: move · A: key · B: erase · X: shift (one letter) · a stick pressed: capitals, until pressed
// again · Y: space · Start: confirm.
// A physical keyboard works too (see typeText / Main.qml).
// Letter layout: AZERTY for French, QWERTY otherwise, unless switched with the "AZERTY / QWERTY"
// key (remembered).
import QtQuick
import QtCore
import Borne.Theme

Item {
    id: kb
    property Theme theme
    property string text: ""
    property string placeholder: ""
    property bool secret: false         // passwords: dots instead of the letters
    property int maxLength: 200
    property bool shift: false          // the next letter only
    property bool caps: false           // every letter, until a stick is pressed again
    readonly property bool upper: caps !== shift
    property int row: 1
    property int col: 0
    // False while the pad is elsewhere (the search's criteria): no key shown as the current one.
    property bool active: true
    signal accepted(string text)
    signal cancelled()

    Settings { id: kbPrefs; category: "keyboard"; property string layout: "" }
    readonly property bool azerty: kbPrefs.layout === "" ? Qt.locale().name.startsWith("fr") : kbPrefs.layout === "azerty"
    readonly property var letters: [
        ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
        ...(azerty ? [["a", "z", "e", "r", "t", "y", "u", "i", "o", "p"],
                      ["q", "s", "d", "f", "g", "h", "j", "k", "l", "m"],
                      ["w", "x", "c", "v", "b", "n", ".", ":", "/", "-"]]
                   : [["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
                      ["a", "s", "d", "f", "g", "h", "j", "k", "l", "-"],
                      ["z", "x", "c", "v", "b", "n", "m", ".", ":", "/"]]),
        ["_", "@", "?", "=", "&", "%", "#", "~", "é", "è"],
        [qsTr("⇧ Shift"), azerty ? "QWERTY" : "AZERTY", qsTr("Space"), qsTr("⌫ Erase"), qsTr("Confirm ✓")]
    ]
    readonly property int keyW: 64
    readonly property int keyH: 54
    readonly property int gap: 8

    implicitWidth: 10 * keyW + 9 * gap
    implicitHeight: field.height + 24 + 6 * keyH + 5 * gap

    // With shift, the figures and signs give the other signs (a password may hold any): shown small
    // on their keys.
    readonly property var alt: ({ "1": "!", "2": "\"", "3": "'", "4": "$", "5": "€", "6": "^", "7": "*", "8": "(", "9": ")", "0": "+",
                                  "_": ",", "@": ";", "?": "<", "=": ">", "&": "[", "%": "]", "#": "|", "~": "\\", ".": "{", ":": "}", "/": "`" })
    function label(r, c) {
        const k = letters[r][c]
        return (r < 5 && upper) ? (alt[k] || k.toUpperCase()) : k
    }
    function typeText(t) {
        if (text.length + t.length <= maxLength) text += t
    }
    function backspace() { text = text.slice(0, -1) }
    function press() {
        if (row === 5) {
            if (col === 0) { if (caps) caps = false; else shift = !shift }
            else if (col === 1) kbPrefs.layout = azerty ? "qwerty" : "azerty"
            else if (col === 2) typeText(" ")
            else if (col === 3) backspace()
            else accepted(text)
            return
        }
        typeText(label(row, col))
        if (shift) shift = false
    }
    function handle(a) {
        const n = letters[row].length
        if (a === "left") col = (col - 1 + n) % n
        else if (a === "right") col = (col + 1) % n
        else if (a === "up" || a === "down") {
            const next = a === "up" ? Math.max(0, row - 1) : Math.min(5, row + 1)
            // Keep the horizontal position between the action row (5 keys) and the others (10).
            const ratio = (col + 0.5) / letters[row].length
            row = next
            col = Math.min(letters[row].length - 1, Math.floor(ratio * letters[row].length))
        }
        else if (a === "a") press()
        else if (a === "b") { if (text.length) backspace(); else cancelled() }
        else if (a === "x") shift = !shift
        else if (a === "l3" || a === "r3") { caps = !caps; shift = false }
        else if (a === "y") typeText(" ")
        else if (a === "start") accepted(text)
        else if (a === "select") cancelled()
    }

    Rectangle {
        id: field
        width: parent.width; height: 56; radius: 10
        color: kb.theme.bg2
        border { color: kb.theme.accent; width: 2 }
        Text {
            id: fieldText
            anchors { left: parent.left; leftMargin: 16; right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
            text: kb.text.length ? (kb.secret ? "•".repeat(kb.text.length) : kb.text) : kb.placeholder
            color: kb.text.length ? kb.theme.fg : kb.theme.fgMuted
            elide: Text.ElideLeft
            font { family: kb.theme.fontFamily; pixelSize: 22 }
        }
        Rectangle {
            visible: kb.text.length > 0
            x: Math.min(fieldText.x + fieldText.contentWidth + 2, parent.width - 14)
            anchors.verticalCenter: parent.verticalCenter
            width: 2; height: 28; color: kb.theme.accent
            SequentialAnimation on opacity { loops: Animation.Infinite; NumberAnimation { to: 0; duration: 500 } NumberAnimation { to: 1; duration: 500 } }
        }
    }

    Column {
        y: field.height + 24
        spacing: kb.gap
        Repeater {
            model: kb.letters.length
            Row {
                id: keyRow
                required property int index
                readonly property int r: index
                spacing: kb.gap
                Repeater {
                    model: kb.letters[keyRow.r].length
                    Rectangle {
                        id: entry
                        required property int index
                        readonly property bool cur: kb.active && keyRow.r === kb.row && index === kb.col
                        readonly property bool wide: keyRow.r === 5
                        width: wide ? (kb.width - 4 * kb.gap) / 5 : kb.keyW
                        height: kb.keyH
                        radius: 8
                        color: cur ? kb.theme.accent : (wide ? kb.theme.bg2 : Qt.rgba(1, 1, 1, 0.06))
                        border { width: keyRow.r === 5 && index === 0 && kb.upper ? 2 : 0; color: kb.theme.accent }
                        scale: cur ? 1.06 : 1
                        Behavior on scale { NumberAnimation { duration: 90 } }
                        Text {
                            anchors { right: parent.right; top: parent.top; rightMargin: 9; topMargin: 5 }
                            visible: !parent.wide && !kb.upper && text !== ""
                            text: parent.wide ? "" : kb.alt[kb.letters[keyRow.r][entry.index]] || ""
                            color: parent.cur ? kb.theme.accentFg : kb.theme.fgFaint
                            font { family: kb.theme.fontFamily; pixelSize: 14; weight: Font.DemiBold }
                        }
                        Text {
                            anchors.centerIn: parent
                            text: kb.label(keyRow.r, entry.index)
                            color: parent.cur ? kb.theme.accentFg : kb.theme.fg
                            font { family: kb.theme.fontFamily; pixelSize: parent.wide ? 16 : 22; bold: parent.cur }
                        }
                    }
                }
            }
        }
    }
}
