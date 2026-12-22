pragma ComponentBehavior: Bound
// A choice explained: radio mark, title, a sentence, and what it brings or costs.
// Selected = the current setting (filled radio); focused = ember ring outside the card.
import QtQuick
import Borne.Theme

Rectangle {
    id: card
    property Theme theme
    property string title: ""
    property string badge: ""
    property string summary: ""
    property var points: []
    property string note: ""
    property bool selected: false
    property bool focused: false
    property bool disabled: false

    height: col.height + 64
    radius: 20
    Ink { z: -1; theme: card.theme; radius: card.radius }
    color: selected ? Qt.rgba(1, 1, 1, 0.1) : Qt.rgba(1, 1, 1, 0.03)
    border { width: 1; color: selected ? Qt.rgba(1, 1, 1, 0.22) : theme.glassEdge }
    opacity: disabled ? 0.6 : 1
    Behavior on color { ColorAnimation { duration: 150 } }
    Accessible.role: Accessible.RadioButton
    Accessible.name: title + ". " + summary
    Accessible.checked: selected

    Column {
        id: col
        x: 32; y: 32
        width: parent.width - 64
        spacing: 18
        Item {
            width: parent.width; height: 32
            Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                width: 28; height: 28; radius: 14
                color: "transparent"
                border { width: card.selected ? 8 : 2.5; color: card.selected ? card.theme.accentInk : card.theme.fgFaint }
            }
            Text {
                x: 42; anchors.verticalCenter: parent.verticalCenter
                text: card.title
                color: card.theme.fg
                font { family: card.theme.fontFamily; pixelSize: 26; weight: Font.Bold }
            }
            Rectangle {
                visible: card.badge !== ""
                anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                width: bl.implicitWidth + 24; height: 30; radius: 15
                color: card.selected ? card.theme.accentSoft : card.theme.glass
                Text {
                    id: bl
                    anchors.centerIn: parent
                    text: card.badge
                    color: card.selected ? card.theme.accentInk : card.theme.fgMuted
                    font { family: card.theme.fontFamily; pixelSize: 16; weight: Font.DemiBold }
                }
            }
        }
        Text {
            width: parent.width
            text: card.summary
            wrapMode: Text.WordWrap
            lineHeight: 1.4
            color: card.theme.fgSoft
            font { family: card.theme.fontFamily; pixelSize: 18 }
        }
        Column {
            width: parent.width
            spacing: 6
            Repeater {
                model: card.points
                Row {
                    id: entry
                    required property string modelData
                    spacing: 12
                    Rectangle { y: 10; width: 6; height: 6; radius: 3; color: card.theme.fgFaint }
                    Text {
                        width: col.width - 18
                        text: entry.modelData
                        wrapMode: Text.WordWrap
                        color: card.theme.fgMuted
                        font { family: card.theme.fontFamily; pixelSize: 17 }
                    }
                }
            }
        }
        Text {
            visible: card.note !== ""
            width: parent.width
            text: card.note
            wrapMode: Text.WordWrap
            color: card.theme.fgFaint
            font { family: card.theme.fontFamily; pixelSize: 17 }
        }
    }
    Rectangle {
        anchors { fill: parent; margins: -(card.theme.ringGap + card.theme.ringWidth) }
        radius: card.radius + card.theme.ringGap + card.theme.ringWidth
        color: "transparent"
        border { width: card.theme.ringWidth; color: card.theme.focusRing }
        opacity: card.focused ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: card.theme.focusMs } }
    }
}
