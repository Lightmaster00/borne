pragma ComponentBehavior: Bound
// The first start's steps, at the top of each of its screens: the one under way stands out, those
// done are ticked.
import QtQuick
import Borne.Theme

Row {
    id: bar
    property Theme theme
    property int step: 0                 // 0-based
    readonly property var names: [qsTr("Language"), qsTr("RomM server"), qsTr("Profile"), qsTr("Library"), qsTr("Consoles")]
    spacing: 14

    Repeater {
        model: bar.names
        Row {
            id: one
            required property string modelData
            required property int index
            readonly property bool done: one.index < bar.step
            readonly property bool now: one.index === bar.step
            spacing: 14
            Rectangle {
                width: label.implicitWidth + 44
                height: 38
                radius: 19
                color: one.now ? bar.theme.fg : one.done ? Qt.rgba(1, 1, 1, 0.12) : "transparent"
                border { width: one.now ? 0 : 1; color: Qt.rgba(1, 1, 1, one.done ? 0 : 0.18) }
                Text {
                    id: label
                    anchors.centerIn: parent
                    text: (one.done ? "✓ " : (one.index + 1) + "  ") + one.modelData
                    color: one.now ? bar.theme.bg : one.done ? bar.theme.fg : bar.theme.fgMuted
                    font { family: bar.theme.fontFamily; pixelSize: 17; weight: one.now ? Font.Bold : Font.DemiBold }
                }
            }
            Rectangle {
                visible: one.index < bar.names.length - 1
                width: 26; height: 2; radius: 1
                anchors.verticalCenter: parent.verticalCenter
                color: Qt.rgba(1, 1, 1, one.done ? 0.4 : 0.14)
            }
        }
    }
}
