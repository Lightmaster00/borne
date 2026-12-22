pragma ComponentBehavior: Bound
// The cover of a game that has none: its own colour lit from above, a disc of light behind, its
// title large. Never an empty tile.
import QtQuick
import Borne.Theme

Rectangle {
    id: bare
    property Theme theme
    property var game: null
    property real pad: Math.max(12, height * 0.055)
    readonly property color tone: game && theme ? theme.tone(game.hue) : "#2a2c33"
    clip: true
    gradient: Gradient {
        GradientStop { position: 0; color: Qt.lighter(bare.tone, 1.5) }
        GradientStop { position: 0.55; color: bare.tone }
        GradientStop { position: 1; color: Qt.darker(bare.tone, 2.4) }
    }
    Repeater {
        model: 3
        Rectangle {
            required property int index
            width: bare.width * (1.15 - 0.3 * index); height: width; radius: width / 2
            x: bare.width * 0.72 - width / 2; y: bare.height * 0.3 - height / 2
            color: Qt.rgba(1, 1, 1, 0.07)
        }
    }
    Text {
        anchors { fill: parent; margins: bare.pad }
        text: bare.game ? bare.game.name : ""
        wrapMode: Text.WordWrap
        elide: Text.ElideRight
        verticalAlignment: Text.AlignBottom
        lineHeight: 0.95
        color: "#ffffff"
        font { family: bare.theme ? bare.theme.displayFont : "sans"; pixelSize: Math.max(17, Math.round(Math.min(bare.height / 11, bare.width / 6.5))); weight: Font.ExtraBold; letterSpacing: -0.5 }
    }
}
