pragma ComponentBehavior: Bound
// A game's cover in a line of text (search, statistics): rounded, and its initial on its own
// colour while there is none.
import QtQuick
import QtQuick.Effects
import Borne.Theme

Item {
    id: mini
    property Theme theme
    property string cover: ""
    property string name: ""
    property int hue: 0
    property real radius: 6
    Item {
        anchors.fill: parent
        layer.enabled: true
        layer.textureSize: mini.theme ? mini.theme.tex(width, height) : Qt.size(0, 0)
        layer.effect: MultiEffect { maskEnabled: true; maskSource: mask; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
        Rectangle {
            anchors.fill: parent
            color: mini.theme ? mini.theme.tone(mini.hue) : "#333"
            Text {
                anchors.centerIn: parent
                visible: pic.status !== Image.Ready
                text: mini.name.charAt(0).toUpperCase()
                color: Qt.rgba(1, 1, 1, 0.85)
                font { family: mini.theme ? mini.theme.displayFont : ""; pixelSize: Math.round(mini.width * 0.5); weight: Font.ExtraBold }
            }
        }
        Image {
            id: pic
            anchors.fill: parent
            source: mini.cover
            fillMode: Image.PreserveAspectCrop
            sourceSize.height: 224
            asynchronous: true
        }
    }
    Rectangle { id: mask; anchors.fill: parent; radius: mini.radius; visible: false; layer.enabled: true }
}
