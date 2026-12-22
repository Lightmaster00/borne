pragma ComponentBehavior: Bound
// The bar at the foot of the home, a folder and a game's page: where you are (Store › Switch),
// then the buttons and what they do.
import QtQuick
import Borne.Theme
import "PadBattery.js" as PadBattery

Rectangle {
    id: foot
    property Theme theme
    property string where: ""
    property var hints: []
    // The pads' batteries (GET /api/v1/pads), by place: a glyph and the percent for each pad that
    // reports one; nothing for an unknown state.
    property var pads: []
    height: 84
    radius: 34
    color: Qt.rgba(0.04, 0.04, 0.055, 0.5)
    border { width: 1; color: Qt.rgba(1, 1, 1, 0.08) }
    // Square on top: only the bottom corners follow the screen's.
    Rectangle {
        width: parent.width; height: parent.radius
        color: parent.color
        Rectangle { width: parent.width; height: 1; color: Qt.rgba(1, 1, 1, 0.08) }
    }
    Text {
        id: whereText
        x: 182
        anchors.verticalCenter: parent.verticalCenter
        // Never under the buttons, however long the game's name.
        width: Math.max(0, Math.min(implicitWidth, bar.x - x - 40 - (batteries.visible ? batteries.implicitWidth + 26 : 0)))
        elide: Text.ElideRight
        text: foot.where
        color: Qt.rgba(1, 1, 1, 0.8)
        font { family: foot.theme.fontFamily; pixelSize: 17; weight: Font.ExtraBold }
    }
    // The connected pads' batteries, between where you are and the buttons.
    Row {
        id: batteries
        anchors { left: whereText.right; leftMargin: 26; right: bar.left; rightMargin: 26; verticalCenter: parent.verticalCenter }
        spacing: 18
        visible: batteriesRepeater.count > 0
        Repeater {
            id: batteriesRepeater
            model: (foot.pads || []).filter(p => PadBattery.shows(p))
            Row {
                id: batRow
                required property var modelData
                readonly property color col: modelData.percent < 5 ? foot.theme.bad : modelData.percent < 15 ? "#E8A33D" : Qt.rgba(1, 1, 1, 0.85)
                spacing: 7
                // The glyph: a cell and its nub, filled to the percent.
                Item {
                    width: 30; height: 14
                    anchors.verticalCenter: parent.verticalCenter
                    Rectangle {
                        x: 0; y: 1; width: 26; height: 12; radius: 3
                        color: "transparent"
                        border { width: 1.5; color: Qt.rgba(1, 1, 1, 0.45) }
                        Rectangle {
                            x: 2; y: 3; height: 6; radius: 1.5
                            width: Math.max(2, 22 * batRow.modelData.percent / 100)
                            color: batRow.col
                        }
                    }
                    Rectangle { x: 27; y: 4.5; width: 3; height: 5; radius: 1; color: Qt.rgba(1, 1, 1, 0.45) }
                }
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: PadBattery.label(batRow.modelData)
                    color: batRow.col
                    font { family: foot.theme.fontFamily; pixelSize: 15; weight: Font.Bold }
                }
            }
        }
    }

    HintBar {
        id: bar
        anchors { right: parent.right; rightMargin: 56; verticalCenter: parent.verticalCenter }
        theme: foot.theme
        hints: foot.hints
    }
}
