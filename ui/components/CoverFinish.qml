pragma ComponentBehavior: Bound
// What makes a cover an object rather than a flat picture: light falling on it from above, its foot
// in the shade, a thin bright lip along its top. Selected (`lit`), a window's light lies across it
// and slides as it sways (`sway`, -1 to 1); beside a selected one (`dimmed`), it steps back.
// Put it inside the cover's rounded mask, over the picture.
import QtQuick

Item {
    id: fin
    property bool lit: false
    property bool dimmed: false
    property real sway: 0
    property real motion: 1
    anchors.fill: parent
    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop { position: 0; color: Qt.rgba(1, 1, 1, 0.13) }
            GradientStop { position: 0.34; color: Qt.rgba(1, 1, 1, 0) }
            GradientStop { position: 0.62; color: Qt.rgba(0, 0, 0, 0) }
            GradientStop { position: 1; color: Qt.rgba(0, 0, 0, 0.3) }
        }
    }
    Image {
        visible: opacity > 0.01
        source: "../brand/case-glare.png"
        width: fin.width * 2; height: fin.height
        x: -fin.width * (0.42 + 0.2 * fin.sway)
        opacity: fin.lit ? 0.2 : 0
        smooth: true
        Behavior on opacity { NumberAnimation { duration: 500 * fin.motion } }
    }
    Rectangle {
        width: parent.width; height: 2
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0; color: Qt.rgba(1, 1, 1, 0.05) }
            GradientStop { position: 0.35; color: Qt.rgba(1, 1, 1, 0.42) }
            GradientStop { position: 1; color: Qt.rgba(1, 1, 1, 0.05) }
        }
    }
    Rectangle {
        anchors.fill: parent
        color: "#05060a"
        opacity: fin.dimmed ? 0.3 : 0
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 400 * fin.motion } }
    }
}
