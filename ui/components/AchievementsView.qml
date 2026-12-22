pragma ComponentBehavior: Bound
// A game's RetroAchievements, as RomM lists them, with what the account earned (RomM refreshes it
// from RetroAchievements). Up / down move through them, B closes.
import QtQuick
import QtQuick.Effects
import Borne.Theme

Item {
    id: view
    property Theme theme
    property bool shown: false
    property string game: ""
    property var info: null             // GET /api/v1/games/{id}/achievements
    property string apiBase: ""
    property int index: 0
    readonly property var list: info ? info.achievements : []

    function open(name, d) { game = name; info = d; index = 0; shown = true }
    function handle(a) {
        if (a === "b") { shown = false; return true }
        if (a === "up" || a === "down") index = Math.max(0, Math.min(list.length - 1, index + (a === "down" ? 1 : -1)))
        else if (a === "lb" || a === "rb") index = Math.max(0, Math.min(list.length - 1, index + (a === "rb" ? 6 : -6)))
        return true
    }

    z: 72
    anchors.fill: parent
    visible: opacity > 0
    opacity: shown ? 1 : 0
    Behavior on opacity { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }

    Rectangle { anchors.fill: parent; color: Qt.rgba(0.02, 0.024, 0.04, 0.96) }

    Column {
        id: head
        x: 120; y: 70
        width: parent.width - 240
        spacing: 10
        Text {
            width: parent.width
            elide: Text.ElideRight
            text: qsTr("Achievements · %1").arg(view.game)
            color: view.theme.fg
            font { family: view.theme.displayFont; pixelSize: 42; weight: Font.ExtraBold }
        }
        Text {
            text: !view.info ? ""
                  : qsTr("%1 of %2 earned · %3 of %4 points").arg(view.info.earned).arg(view.info.total).arg(view.info.points).arg(view.info.points_total)
                    + (view.info.account ? "  ·  " + view.info.account : "  ·  " + qsTr("Connect your account in Settings › RomM & images"))
            color: view.theme.fgSoft
            font { family: view.theme.fontFamily; pixelSize: 20 }
        }
        // The share earned.
        Rectangle {
            width: parent.width; height: 6; radius: 3
            color: Qt.rgba(1, 1, 1, 0.1)
            Rectangle {
                width: view.info && view.info.total ? parent.width * view.info.earned / view.info.total : 0
                height: parent.height; radius: 3
                color: view.theme.accentInk
            }
        }
    }

    ScrollFade { id: listFade; theme: view.theme; view: rows }
    ListView {
        id: rows
        highlightRangeMode: ListView.ApplyRange
        preferredHighlightBegin: 64; preferredHighlightEnd: height - 64
        highlightMoveDuration: 220; highlightResizeDuration: 0
        layer.enabled: listFade.on
        layer.textureSize: view.theme ? view.theme.tex(width, height) : Qt.size(0, 0)
        layer.effect: MultiEffect { maskEnabled: true; maskSource: listFade; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
        anchors { top: head.bottom; topMargin: 28; bottom: parent.bottom; bottomMargin: 110; left: head.left; right: head.right }
        clip: true
        spacing: 10
        model: view.list
        currentIndex: view.index
        delegate: Rectangle {
            id: ach
            required property var modelData
            required property int index
            readonly property bool focused: view.index === ach.index
            width: rows.width
            height: 96
            radius: 18
            color: ach.focused ? Qt.rgba(1, 1, 1, 0.14) : Qt.rgba(1, 1, 1, 0.04)
            border { width: ach.focused ? 2 : 0; color: view.theme.fg }
            // The badge's place, seen while it comes (or when RomM has none).
            Rectangle {
                x: 16; anchors.verticalCenter: parent.verticalCenter
                width: 64; height: 64; radius: 14
                color: Qt.rgba(1, 1, 1, 0.06)
                visible: badge.status !== Image.Ready
                Icon { anchors.centerIn: parent; name: "trophy"; size: 30; color: ach.modelData.earned ? view.theme.accentInk : view.theme.fgFaint }
            }
            Image {
                id: badge
                x: 16; anchors.verticalCenter: parent.verticalCenter
                width: 64; height: 64
                source: view.apiBase + ach.modelData.badge_url + (ach.modelData.earned ? "" : "?locked=1")
                asynchronous: true
                fillMode: Image.PreserveAspectFit
                opacity: ach.modelData.earned ? 1 : 0.55
            }
            Column {
                anchors { left: badge.right; leftMargin: 20; right: pts.left; rightMargin: 20; verticalCenter: parent.verticalCenter }
                spacing: 4
                Text {
                    width: parent.width
                    elide: Text.ElideRight
                    text: ach.modelData.title || ""
                    color: ach.modelData.earned ? view.theme.fg : view.theme.fgSoft
                    font { family: view.theme.fontFamily; pixelSize: 22; weight: Font.Bold }
                }
                Text {
                    width: parent.width
                    elide: Text.ElideRight
                    text: ach.modelData.description || ""
                    color: view.theme.fgMuted
                    font { family: view.theme.fontFamily; pixelSize: 17 }
                }
            }
            Column {
                id: pts
                anchors { right: parent.right; rightMargin: 24; verticalCenter: parent.verticalCenter }
                spacing: 2
                Text {
                    anchors.right: parent.right
                    text: qsTr("%n point(s)", "", ach.modelData.points || 0)
                    color: view.theme.fg
                    font { family: view.theme.fontFamily; pixelSize: 18; weight: Font.DemiBold }
                }
                Text {
                    anchors.right: parent.right
                    text: !ach.modelData.earned ? qsTr("To earn") : ach.modelData.hardcore ? qsTr("Earned · hardcore") : qsTr("Earned")
                    color: ach.modelData.earned ? view.theme.accentInk : view.theme.fgFaint
                    font { family: view.theme.fontFamily; pixelSize: 15; weight: Font.DemiBold }
                }
            }
        }
    }

    HintBar {
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 40 }
        theme: view.theme
        hints: [["▲▼", qsTr("Move"), ""], ["B", qsTr("Close"), "b"]]
    }
}
