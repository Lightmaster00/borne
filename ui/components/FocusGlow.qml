pragma ComponentBehavior: Bound
// The light a selected cover casts round itself, breathing slowly: its own colours (the picture,
// shrunk to a few pixels and blurred: an ambient light, not a picture) when `source` is given,
// else its console's colour; and the selection's ring over it (a light line, breathing with it).
import QtQuick
import QtQuick.Effects

Item {
    id: fg
    property bool on: false
    property color tint: "#ffffff"
    property color ringColor: "#F3F1EE"
    property real radius: 14
    property real gap: 11          // between the cover and the ring
    property real line: 5
    property real motion: 1
    property bool ring: true
    property string source: ""     // the cover: its colours light round it
    anchors.fill: parent
    property real breath: 1
    readonly property real br: fg.on && fg.motion > 0.5 ? fg.breath : 1
    SequentialAnimation {
        loops: Animation.Infinite
        // Only while Borne is the active application (no GPU spent behind another window).
        running: fg.on && fg.motion > 0.5 && Qt.application.state === Qt.ApplicationActive
        NumberAnimation { target: fg; property: "breath"; from: 1; to: 0.7; duration: 1400; easing.type: Easing.InOutSine }
        NumberAnimation { target: fg; property: "breath"; from: 0.7; to: 1; duration: 1400; easing.type: Easing.InOutSine }
    }
    // The picture's light, blurred wide inside a transparent margin wider than the blur, from a
    // picture no larger than the cover: it fades out softly on every side, never in a lit rectangle.
    Item {
        id: ambWrap
        anchors { fill: parent; margins: -170 }
        opacity: fg.on && amb.status === Image.Ready ? 0.82 * fg.br : 0
        visible: opacity > 0.01
        Behavior on opacity { NumberAnimation { duration: 400 } }
        layer.enabled: visible
        layer.effect: MultiEffect { blurEnabled: true; blur: 1.0; blurMax: 64; blurMultiplier: 1.5; saturation: 0.45; brightness: 0.12; autoPaddingEnabled: false }
        Image {
            id: amb
            anchors { fill: parent; margins: 158 }
            source: fg.on ? fg.source : ""
            sourceSize: Qt.size(24, 24)
            fillMode: Image.Stretch
            smooth: true
            asynchronous: true
        }
    }
    Rectangle {
        visible: amb.status !== Image.Ready && opacity > 0.01
        anchors { fill: parent; margins: -130 }
        color: "transparent"
        opacity: fg.on ? 0.6 * fg.br : 0
        Behavior on opacity { NumberAnimation { duration: 300 } }
        layer.enabled: visible
        layer.effect: MultiEffect { blurEnabled: true; blur: 1.0; blurMax: 64; blurMultiplier: 1; autoPaddingEnabled: false }
        // The console's colour, inside a margin wider than the blur.
        Rectangle { anchors { fill: parent; margins: 122 } radius: fg.radius + 8; color: fg.tint }
    }
    Rectangle {
        visible: fg.on && fg.ring
        anchors { fill: parent; margins: -fg.gap }
        radius: fg.radius + fg.gap
        color: "transparent"
        border { width: fg.line; color: fg.ringColor }
        opacity: 0.75 + 0.25 * fg.br
    }
}
