pragma ComponentBehavior: Bound
import QtQuick

// The library's first import (`importScreen.win.importing`): the games counted, then their pictures, before
// the home shows.
Rectangle {
    id: importScreen
    required property var win
    readonly property var theme: importScreen.win.theme

    visible: importScreen.win.importing && importScreen.win.screen === "library" && importScreen.win.overlay === ""
    anchors.fill: parent
    color: importScreen.theme.bg
    z: 60
    readonly property var s: importScreen.win.status && importScreen.win.status.sync ? importScreen.win.status.sync : null
    readonly property bool games: !!(s && s.running)
    readonly property real progress: !s ? 0
        : games ? (s.total > 0 ? s.done / s.total : 0)
        : (importScreen.win.importCovers > 0 ? 1 - (s.covers_pending || 0) / importScreen.win.importCovers : 1)
    Column {
        anchors.centerIn: parent
        width: Math.min(parent.width * 0.6, 760)
        spacing: 22
        Text {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: qsTr("Preparing your library")
            color: importScreen.theme.fg
            font { family: importScreen.theme.displayFont; pixelSize: 44; weight: Font.Bold }
        }
        Text {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            text: !parent.parent.s ? "" : parent.parent.games
                  ? qsTr("Games from RomM: %1 of %2").arg(parent.parent.s.done).arg(parent.parent.s.total)
                  : qsTr("Covers: %1 left").arg(parent.parent.s.covers_pending || 0)
            color: importScreen.theme.fgMuted
            font { family: importScreen.theme.fontFamily; pixelSize: 22 }
        }
        Rectangle {
            width: parent.width; height: 8; radius: 4
            color: Qt.rgba(1, 1, 1, 0.1)
            Rectangle {
                height: parent.height; radius: 4; color: importScreen.theme.accent
                width: parent.width * Math.max(0.02, Math.min(1, parent.parent.parent.progress))
                Behavior on width { NumberAnimation { duration: 400; easing.type: Easing.OutCubic } }
            }
        }
        Text {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: qsTr("A: see it now")
            color: importScreen.theme.fgFaint
            font { family: importScreen.theme.fontFamily; pixelSize: 17 }
        }
    }
}
