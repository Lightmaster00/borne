pragma ComponentBehavior: Bound
// First launch: RomM server address, typed with the on-screen keyboard.
import QtQuick
import Borne.Theme
import "CoreText.js" as CoreText

Item {
    id: setup
    property Theme theme
    property bool busy: false
    property string error: ""
    property string initial: "http://"
    // RomM servers found on the network ([{url, version}]); the first is filled in.
    property var found: []
    property bool searching: false
    property bool canCancel: true       // a server is set already: B leaves this screen
    function offer(list) {
        found = list || []
        if (found.length && (kb.text === initial || kb.text === "" || kb.text === "http://")) kb.text = found[0].url
    }
    signal submit(string url)
    signal cancelled()

    function reset(url) { kb.text = url || initial; error = ""; busy = false }
    function handle(a) { if (!busy) kb.handle(a) }
    function typeText(t) { if (!busy) kb.typeText(t) }
    function backspace() { if (!busy) kb.backspace() }

    // First start: Borne's logo above the server's address.
    // (Hidden during the first start: its steps are shown there, and the welcome had the logo.)
    property bool brandShown: true
    Brand { id: brand; visible: setup.brandShown; anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: Math.min(72, setup.height * 0.06) } size: 48 }
    // The form below the logo, as large as the room left allows (up to 1.4×): on a small or
    // 16:10 screen with a large interface size, it shrinks rather than going past the edges.
    Item {
        id: room
        anchors { left: parent.left; right: parent.right; top: brand.bottom; bottom: parent.bottom; topMargin: 16; bottomMargin: 16 }
    }
    Column {
        id: form
        x: (setup.width - width) / 2
        y: room.y + (room.height - height) / 2
        scale: Math.min(1.4, (room.height - 8) / Math.max(1, height), (setup.width - 80) / Math.max(1, width))
        spacing: 22
        width: kb.implicitWidth
        Text { text: qsTr("RomM server"); color: setup.theme.fg; font { family: setup.theme.displayFont; pixelSize: 34; weight: Font.ExtraBold } }
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            text: qsTr("Enter the address of your RomM server, for example http://192.168.1.20:8080 or https://romm.home.lan.")
            color: setup.theme.fgMuted
            font { family: setup.theme.fontFamily; pixelSize: 18 }
        }
        OnScreenKeyboard {
            id: kb
            width: implicitWidth; height: implicitHeight
            theme: setup.theme
            text: setup.initial
            placeholder: "http://…"
            onAccepted: (t) => { setup.error = ""; setup.submit(t) }
            onCancelled: setup.cancelled()
        }
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            visible: text !== ""
            text: setup.searching ? qsTr("Looking for RomM on your network…")
                  : setup.found.length === 1 ? qsTr("RomM found on your network: %1. Press Start to connect.").arg(setup.found[0].url)
                  : setup.found.length > 1 ? qsTr("RomM servers found: %1. The first is filled in; press Start to connect.").arg(setup.found.map(f => f.url).join(", "))
                  : ""
            color: setup.theme.accentInk
            font { family: setup.theme.fontFamily; pixelSize: 18; weight: Font.DemiBold }
        }
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            text: setup.busy ? qsTr("Connecting to the server…") : CoreText.tr(setup.error)
            visible: text !== ""
            color: setup.busy ? setup.theme.fgMuted : setup.theme.bad
            font { family: setup.theme.fontFamily; pixelSize: 17 }
        }
        HintBar {
            anchors.horizontalCenter: parent.horizontalCenter
            theme: setup.theme
            hints: [["A", qsTr("Key"), "a", ""]].concat(kb.text.length || setup.canCancel ? [["B", kb.text.length ? qsTr("Erase") : qsTr("Cancel"), "b", kb.text.length ? "⌫" : ""]] : []).concat([["L3", qsTr("Capitals"), "l3", ""], ["Y", qsTr("Space"), "y", ""], ["Start", qsTr("Confirm"), "start", qsTr("Enter")]])
        }
    }
}
