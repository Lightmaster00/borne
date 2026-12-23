pragma ComponentBehavior: Bound
// The Store's secret (the Konami code on the consoles): the selected console in 3D, large, over
// a darkened screen, turned every way by the player: the right stick, the left one or W A S D held
// turn it freely; the arrows a quarter at a time; A puts it back as it came; B closes.
import QtQuick
import Borne.Theme

Item {
    id: show
    property Theme theme
    property var machine: null       // the console: { slug, name }
    property var models: ({})        // the player's own models ({ url, bounds } by slug)
    readonly property bool shown: machine !== null
    anchors.fill: parent
    visible: opacity > 0.01
    opacity: shown ? 1 : 0
    Behavior on opacity { NumberAnimation { duration: 350 * (show.theme ? show.theme.motion : 1) } }

    function open(c) { yaw = -30; pitch = 12; tiltX = 0; tiltY = 0; keys = ({}); machine = c }
    function close() { machine = null }

    // ---------- turning ----------
    property real yaw: -30
    property real pitch: 12
    property real tiltX: 0
    property real tiltY: 0
    property var keys: ({})
    function stick(x, y) { tiltX = Math.abs(x) > 0.15 ? x : 0; tiltY = Math.abs(y) > 0.15 ? y : 0 }
    function tiltKey(k, down) {
        const t = Object.assign({}, keys)
        t[k] = down
        keys = t
        tiltX = (t.d ? 1 : 0) - (t.a ? 1 : 0)
        tiltY = (t.s ? 1 : 0) - (t.w ? 1 : 0)
    }
    // Held: 150° a second at full tilt.
    FrameAnimation {
        running: show.shown && (show.tiltX !== 0 || show.tiltY !== 0)
        onTriggered: {
            show.yaw += show.tiltX * 150 * frameTime
            show.pitch = Math.max(-89, Math.min(89, show.pitch + show.tiltY * 150 * frameTime))
        }
    }
    Behavior on yaw { enabled: show.tiltX === 0; NumberAnimation { duration: 350; easing.type: Easing.OutCubic } }
    Behavior on pitch { enabled: show.tiltY === 0; NumberAnimation { duration: 350; easing.type: Easing.OutCubic } }
    function handle(a) {
        if (a === "b") close()
        else if (a === "left") yaw -= 45
        else if (a === "right") yaw += 45
        else if (a === "up") pitch = Math.max(-89, pitch - 45)
        else if (a === "down") pitch = Math.min(89, pitch + 45)
        else if (a === "a") { yaw = -30; pitch = 12 }
    }

    // ---------- the scene ----------
    Rectangle { anchors.fill: parent; color: "#000000"; opacity: 0.82 }
    Loader {
        id: model3d
        anchors { fill: parent; topMargin: 90; bottomMargin: 120 }
        active: show.shown
        source: "Console3D.qml"
        onLoaded: {
            const own = show.models[show.machine.slug]
            if (own && own.bounds) { item.userBounds = own.bounds; item.userSource = own.url }
            item.free = true
            item.density = Qt.binding(() => show.theme ? show.theme.density : 1)
            item.slug = show.machine.slug
        }
        Binding { target: model3d.item; property: "yaw"; value: show.yaw; when: model3d.item !== null }
        Binding { target: model3d.item; property: "pitch"; value: show.pitch; when: model3d.item !== null }
    }
    Text {
        anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 40 }
        text: show.machine ? show.machine.name : ""
        color: "#ffffff"
        font { family: show.theme ? show.theme.displayFont : "sans"; pixelSize: 40; weight: Font.ExtraBold }
    }
    Text {
        visible: model3d.status === Loader.Ready && !!model3d.item && !model3d.item.available
        anchors.centerIn: parent
        text: qsTr("No 3D model of this console yet")
        color: Qt.rgba(1, 1, 1, 0.75)
        font { family: show.theme ? show.theme.fontFamily : "sans"; pixelSize: 22; weight: Font.Bold }
    }
}
