pragma ComponentBehavior: Bound
// The profile's play, told back (GET /api/v1/stats): a glass panel beside the rail, like
// Downloads. A year's time, sessions, games and days played; its most played games, each with a
// bar of its time; the consoles played. Left and right change the year; B closes. Counted from the
// dated sessions Borne keeps since 0.3 (the time since the first game, at the foot, counts all).
import QtQuick
import Borne.Theme

Item {
    id: panel
    property Theme theme
    property real motion: 1
    property var stats: null                                  // GET /api/v1/stats
    property var gameOf: function (romId) { return null }     // the library's row of a game, for its cover
    property bool shown: false
    signal yearAsked(string year)

    visible: opacity > 0
    opacity: shown ? 1 : 0
    Behavior on opacity { NumberAnimation { duration: 320 * panel.motion } }

    readonly property var years: stats && stats.years ? stats.years.map(y => y.year) : []
    readonly property int yearIndex: stats && stats.year ? years.indexOf(stats.year) : -1
    readonly property var games: stats && stats.games ? stats.games : []
    readonly property var consoles: stats && stats.consoles ? stats.consoles : []
    readonly property var total: stats ? stats.total : null

    // A time, the way people say it: "45 min", "3 h", "12 h 05".
    function span(secs) {
        const m = Math.round((secs || 0) / 60)
        if (m < 60) return qsTr("%1 min").arg(m)
        return m % 60 ? qsTr("%1 h %2").arg(Math.floor(m / 60)).arg(String(m % 60).padStart(2, "0")) : qsTr("%1 h").arg(m / 60)
    }

    readonly property var hints: {
        const h = []
        if (years.length > 1) h.push(["◀ ▶", qsTr("Year"), "right"])
        h.push(["B", qsTr("Back"), "b"])
        return h
    }
    function open() { shown = true }
    function close() { shown = false }
    function handle(a) {
        if (a === "b" || a === "start") { close(); return "back" }
        // The years come newest first: left goes back in time.
        if (a === "left" && yearIndex >= 0 && yearIndex < years.length - 1) { yearAsked(years[yearIndex + 1]); return "move" }
        if (a === "right" && yearIndex > 0) { yearAsked(years[yearIndex - 1]); return "move" }
        return ""
    }

    // The room behind the panel, darkened like a folder's.
    Rectangle {
        parent: panel.parent
        anchors.fill: parent
        z: panel.z - 0.01
        color: Qt.rgba(0.024, 0.024, 0.04, 0.55)
        opacity: panel.opacity
        visible: opacity > 0
    }

    Rectangle {
        id: box
        anchors.fill: parent
        radius: 28
        color: Qt.rgba(0.12, 0.12, 0.15, 0.86)
        border { width: 1; color: Qt.rgba(1, 1, 1, 0.14) }
        scale: panel.shown ? 1 : 0.94
        Behavior on scale { NumberAnimation { duration: 500 * panel.motion; easing.type: Easing.OutCubic } }
        clip: true

        Rectangle {
            anchors { left: parent.left; right: parent.right; top: parent.top }
            height: 260; radius: 28
            opacity: 0.35
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.rgba(panel.theme.accent.r, panel.theme.accent.g, panel.theme.accent.b, 0.30) }
                GradientStop { position: 1; color: "transparent" }
            }
        }

        // The title and the year, with the years around it.
        Item {
            id: head
            x: 48; y: 34
            width: parent.width - 96; height: 62
            Row {
                spacing: 18
                Text {
                    id: title
                    text: panel.stats && panel.stats.year ? qsTr("Your games in %1").arg(panel.stats.year) : qsTr("Your games")
                    color: panel.theme.fg
                    font { family: panel.theme.displayFont; pixelSize: 36; weight: Font.ExtraBold; letterSpacing: -0.7 }
                }
            }
            Row {
                anchors { right: parent.right; top: parent.top; topMargin: 14 }
                spacing: 14
                visible: panel.years.length > 1
                Text {
                    text: "◀"
                    opacity: panel.yearIndex < panel.years.length - 1 ? 0.8 : 0.2
                    color: panel.theme.fg; font { family: panel.theme.fontFamily; pixelSize: 16; weight: Font.Bold }
                }
                Repeater {
                    model: panel.years.slice().reverse()
                    Text {
                        required property var modelData
                        text: modelData
                        color: panel.stats && modelData === panel.stats.year ? panel.theme.fg : Qt.rgba(1, 1, 1, 0.45)
                        font { family: panel.theme.fontFamily; pixelSize: 16; weight: panel.stats && modelData === panel.stats.year ? Font.ExtraBold : Font.Bold }
                    }
                }
                Text {
                    text: "▶"
                    opacity: panel.yearIndex > 0 ? 0.8 : 0.2
                    color: panel.theme.fg; font { family: panel.theme.fontFamily; pixelSize: 16; weight: Font.Bold }
                }
            }
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1.5; color: Qt.rgba(1, 1, 1, 0.18) }
        }

        // Nothing played yet (with dates: from this version on).
        Column {
            visible: !!panel.stats && !panel.total
            anchors.centerIn: parent
            width: parent.width - 160
            spacing: 18
            Rectangle {
                anchors.horizontalCenter: parent.horizontalCenter
                width: 96; height: 96; radius: 48
                color: Qt.rgba(1, 1, 1, 0.06); border { width: 1; color: Qt.rgba(1, 1, 1, 0.12) }
                Icon { anchors.centerIn: parent; name: "stats"; size: 42; color: Qt.rgba(1, 1, 1, 0.7) }
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: qsTr("Nothing played yet")
                color: panel.theme.fg; font { family: panel.theme.displayFont; pixelSize: 28; weight: Font.Bold }
            }
            Text {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                text: qsTr("Each game you play from now on is counted here: your time, your most played games and consoles, year after year.")
                color: panel.theme.fgMuted; font { family: panel.theme.fontFamily; pixelSize: 19 }
            }
        }

        // The year's figures.
        Row {
            id: figures
            visible: !!panel.total
            x: 48; anchors.top: head.bottom; anchors.topMargin: 26
            spacing: 16
            readonly property real cell: (box.width - 96 - 3 * 16) / 4
            Repeater {
                model: panel.total ? [
                    { value: panel.span(panel.total.seconds), label: qsTr("of play") },
                    { value: qsTr("%n game(s)", "", panel.total.games), label: qsTr("played at least once") },
                    { value: qsTr("%n session(s)", "", panel.total.sessions), label: qsTr("started and played") },
                    { value: qsTr("%n day(s)", "", panel.total.days), label: qsTr("with a game") }
                ] : []
                Rectangle {
                    id: fig
                    required property var modelData
                    width: figures.cell; height: 104; radius: 20
                    color: Qt.rgba(1, 1, 1, 0.06); border { width: 1; color: Qt.rgba(1, 1, 1, 0.1) }
                    Column {
                        anchors { left: parent.left; leftMargin: 22; verticalCenter: parent.verticalCenter }
                        spacing: 2
                        Text {
                            width: fig.width - 44
                            text: fig.modelData.value
                            fontSizeMode: Text.HorizontalFit; minimumPixelSize: 18
                            color: panel.theme.fg; font { family: panel.theme.displayFont; pixelSize: 34; weight: Font.ExtraBold }
                        }
                        Text {
                            width: fig.width - 44; elide: Text.ElideRight
                            text: fig.modelData.label
                            color: panel.theme.fgMuted; font { family: panel.theme.fontFamily; pixelSize: 17; weight: Font.DemiBold }
                        }
                    }
                }
            }
        }

        // The most played games (left) and the consoles (right).
        Item {
            visible: !!panel.total
            anchors { left: parent.left; right: parent.right; top: figures.bottom; bottom: foot.top; leftMargin: 48; rightMargin: 48; topMargin: 30; bottomMargin: 18 }

            Column {
                id: gamesCol
                width: parent.width * 0.6 - 16
                spacing: 10
                Text { text: qsTr("Most played"); color: panel.theme.fgMuted; font { family: panel.theme.fontFamily; pixelSize: 17; weight: Font.Bold; capitalization: Font.AllUppercase; letterSpacing: 1.2 } }
                Repeater {
                    model: panel.games
                    Item {
                        id: line
                        required property var modelData
                        required property int index
                        readonly property var game: panel.gameOf(line.modelData.rom_id)
                        readonly property real share: panel.games.length ? line.modelData.seconds / panel.games[0].seconds : 0
                        width: gamesCol.width; height: 52
                        visible: y + height <= gamesCol.parent.height
                        Text {
                            id: rank
                            width: 34
                            anchors.verticalCenter: parent.verticalCenter
                            text: String(line.index + 1)
                            color: Qt.rgba(1, 1, 1, 0.45)
                            font { family: panel.theme.displayFont; pixelSize: 22; weight: Font.Bold }
                        }
                        Rectangle {
                            id: thumb
                            anchors { left: rank.right; verticalCenter: parent.verticalCenter }
                            width: 40; height: 48; radius: 6; clip: true
                            color: Qt.rgba(1, 1, 1, 0.08)
                            Image {
                                anchors.fill: parent
                                fillMode: Image.PreserveAspectCrop
                                asynchronous: true
                                sourceSize { width: 80; height: 96 }
                                source: line.game && line.game.cover ? line.game.cover : ""
                            }
                        }
                        Column {
                            anchors { left: thumb.right; leftMargin: 14; right: time.left; rightMargin: 14; verticalCenter: parent.verticalCenter }
                            spacing: 5
                            Text {
                                width: parent.width; elide: Text.ElideRight
                                text: line.modelData.name
                                color: panel.theme.fg; font { family: panel.theme.fontFamily; pixelSize: 19; weight: Font.Bold }
                            }
                            Rectangle {
                                width: Math.max(6, parent.width * line.share); height: 6; radius: 3
                                color: panel.theme.accent
                                opacity: 0.85
                            }
                        }
                        Text {
                            id: time
                            anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                            text: panel.span(line.modelData.seconds)
                            color: panel.theme.fgSoft; font { family: panel.theme.fontFamily; pixelSize: 18; weight: Font.Bold }
                        }
                    }
                }
            }

            Column {
                id: consolesCol
                anchors.right: parent.right
                width: parent.width * 0.4 - 16
                spacing: 14
                Text { text: qsTr("Consoles"); color: panel.theme.fgMuted; font { family: panel.theme.fontFamily; pixelSize: 17; weight: Font.Bold; capitalization: Font.AllUppercase; letterSpacing: 1.2 } }
                Repeater {
                    model: panel.consoles
                    Column {
                        id: cons
                        required property var modelData
                        readonly property real share: panel.total && panel.total.seconds ? cons.modelData.seconds / panel.total.seconds : 0
                        width: consolesCol.width
                        spacing: 6
                        visible: y + height <= consolesCol.parent.height
                        Item {
                            width: parent.width; height: 24
                            Text {
                                anchors { left: parent.left; right: pct.left; rightMargin: 10 }
                                elide: Text.ElideRight
                                text: cons.modelData.name
                                color: panel.theme.fg; font { family: panel.theme.fontFamily; pixelSize: 18; weight: Font.Bold }
                            }
                            Text {
                                id: pct
                                anchors.right: parent.right
                                text: panel.span(cons.modelData.seconds)
                                color: panel.theme.fgSoft; font { family: panel.theme.fontFamily; pixelSize: 17; weight: Font.DemiBold }
                            }
                        }
                        Rectangle {
                            width: parent.width; height: 8; radius: 4
                            color: Qt.rgba(1, 1, 1, 0.08)
                            Rectangle { width: Math.max(8, parent.width * cons.share); height: parent.height; radius: 4; color: panel.theme.accent; opacity: 0.7 }
                        }
                    }
                }
            }
        }

        // Since the first game: every session Borne counted, the dated ones and those before.
        Text {
            id: foot
            visible: !!panel.stats && panel.stats.all_time > 0
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom; leftMargin: 48; rightMargin: 48; bottomMargin: 28 }
            wrapMode: Text.WordWrap
            text: qsTr("Since your first game in Borne: %1. The years count from version 0.3 on.").arg(panel.span(panel.stats ? panel.stats.all_time : 0))
            color: panel.theme.fgFaint
            font { family: panel.theme.fontFamily; pixelSize: 16 }
        }
    }
}
