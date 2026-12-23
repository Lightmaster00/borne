pragma ComponentBehavior: Bound
import QtQuick

// A text typed with the on-screen keyboard (a profile's name, a path…): `open(title, text,
// callback, …)`.
Rectangle {
    id: nameEntry
    required property var win
    readonly property var theme: nameEntry.win.theme

    visible: false
    anchors.fill: parent
    color: nameEntry.theme.bg
    WarmRoom { anchors.fill: parent; theme: nameEntry.win.theme }
    z: 70
    property string title: ""
    property var callback: null
    property string placeholder: qsTr("Profile name")
    property bool secret: false
    property int limit: 80
    function open(t, initial, cb, hint, hidden, limit) {
        title = t; nameKb.text = initial; nameKb.caps = false; nameKb.shift = false; callback = cb; nameEntry.limit = limit || 80
        placeholder = hint || qsTr("Profile name"); secret = !!hidden
        visible = true
    }
    function handle(a) { nameKb.handle(a) }
    function typeText(t) { nameKb.typeText(t) }
    function backspace() { nameKb.backspace() }
    Column {
        anchors.centerIn: parent
        // Up to 1.4×, never past the window's edges.
        scale: Math.min(1.4, (nameEntry.height - 60) / Math.max(1, height), (nameEntry.width - 80) / Math.max(1, width))
        spacing: 20
        Text { x: nameKb.x; text: nameEntry.title; color: nameEntry.theme.fg; font { family: nameEntry.theme.displayFont; pixelSize: 28; weight: Font.ExtraBold } }
        OnScreenKeyboard {
            id: nameKb
            anchors.horizontalCenter: parent.horizontalCenter
            width: implicitWidth; height: implicitHeight
            theme: nameEntry.win.theme
            maxLength: nameEntry.limit
            placeholder: nameEntry.placeholder
            secret: nameEntry.secret
            onAccepted: (t) => {
                const name = t.trim()
                if (!name) return
                const cb = nameEntry.callback
                nameEntry.visible = false
                if (cb) cb(name)
            }
            onCancelled: nameEntry.visible = false
        }
        HintBar {
            anchors.horizontalCenter: parent.horizontalCenter
            theme: nameEntry.win.theme
            hints: [["A", qsTr("Key"), "a", ""], ["B", nameKb.text.length ? qsTr("Erase") : qsTr("Cancel"), "b", nameKb.text.length ? "⌫" : ""], ["L3", qsTr("Capitals"), "l3", ""], ["Start", qsTr("Confirm"), "start", qsTr("Enter")]]
                .concat(nameKb.text.length || nameEntry.win.theme.input === "keyboard" ? [["Select", qsTr("Cancel"), "select", qsTr("Esc")]] : [])
        }
    }
}
