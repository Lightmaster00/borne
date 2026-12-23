pragma ComponentBehavior: Bound
// The Guide menu, during a game: Escape, or Select + Start, pauses it (its processes stopped by the
// core) and opens this. Back to the game first; then save or load where you are (RetroArch, its
// first slot) or take a screenshot, another disc, the manual, and quitting. Select + Start again quits at once.
import QtQuick
import QtQuick.Effects
import Borne.Theme

Item {
    id: guide
    property Theme theme
    property var session: null           // GET /api/v1/session
    property bool shown: false
    property int index: 0
    signal chosen(string id)

    readonly property var items: {
        const s = session
        // A child profile's time used up: only quitting (the game was saved where it was if it
        // could be; Borne closes it a minute later anyway).
        if (s && s.time_notice === "up")
            return [{ id: "quit", label: qsTr("Quit the game"),
                      hint: s.states ? qsTr("Saved where you were: you will start again from there") : qsTr("Borne closes it in a minute") }]
        const out = [{ id: "resume", label: qsTr("Back to the game"), hint: "" }]
        if (s && s.states) {
            out.push({ id: "save_state", label: qsTr("Save here"), hint: qsTr("Where you are now, to come back to it later") })
            out.push({ id: "load_state", label: qsTr("Go back to the last save here"), hint: qsTr("What was played since is lost") })
            out.push({ id: "screenshot", label: qsTr("Take a screenshot"), hint: qsTr("Added to the game's gallery on RomM after you play") })
        }
        // A game on several discs (RetroArch): the other discs, for when the game asks for one.
        if (s && s.discs > 1)
            for (let d = 1; d <= s.discs; d++)
                if (d !== s.disc) out.push({ id: "disc:" + d, label: qsTr("Put in disc %1").arg(d),
                                             hint: qsTr("Disc %1 of %2 is in. When the game asks for another one").arg(s.disc).arg(s.discs) })
        // A controller came or went since the start: this emulator sees it only when it starts.
        if (s && s.pads_changed) out.push({ id: "restart", label: qsTr("Start again with the controllers here now"),
                                            hint: qsTr("Save in the game first: it starts again from the beginning") })
        if (s && s.manual) out.push({ id: "manual", label: qsTr("Manual"), hint: qsTr("The game stays paused while you read") })
        out.push({ id: "quit", label: qsTr("Quit the game"), hint: qsTr("What was not saved is lost") })
        return out
    }
    function played(secs) {
        const m = Math.floor((secs || 0) / 60)
        return m < 1 ? qsTr("Just started") : m < 60 ? qsTr("Playing for %n minute(s)", "", m)
               : qsTr("Playing for %1 h %2").arg(Math.floor(m / 60)).arg(String(m % 60).padStart(2, "0"))
    }
    function handle(a) {
        if (a === "up" || a === "down") {
            index = (index + (a === "down" ? 1 : items.length - 1)) % items.length
            return "move"
        }
        if (a === "a") { guide.chosen(items[index].id); return "accept" }
        if (a === "b") { guide.chosen("resume"); return "back" }
        return ""
    }
    onShownChanged: if (shown) index = 0

    visible: opacity > 0
    opacity: shown ? 1 : 0
    Behavior on opacity { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }

    Rectangle { anchors.fill: parent; color: Qt.rgba(0.02, 0.024, 0.04, 0.82) }

    Rectangle {
        anchors.centerIn: parent
        width: Math.min(parent.width - 80, 720)
        height: col.implicitHeight + 72
        radius: 28
        color: guide.theme.panel
        border { width: 1; color: guide.theme.panelBorder }

        Column {
            id: col
            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 36 }
            spacing: 8

            Text {
                width: parent.width
                elide: Text.ElideRight
                text: guide.session && guide.session.name ? guide.session.name : ""
                color: guide.theme.fg
                font { family: guide.theme.displayFont; pixelSize: 34; weight: Font.ExtraBold }
            }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                readonly property string notice: guide.session && guide.session.time_notice ? guide.session.time_notice : ""
                text: notice === "up" ? qsTr("Play time is over for today")
                      : notice === "warning" ? qsTr("Five minutes of play left today: save your game now")
                      : qsTr("Paused") + (guide.session ? " · " + guide.played(guide.session.seconds) : "")
                color: notice ? guide.theme.fg : guide.theme.fgMuted
                font { family: guide.theme.fontFamily; pixelSize: 18 }
                bottomPadding: 16
            }
            // A game on several discs makes a long list: it scrolls, the title and the way out stay.
            Item {
                width: parent.width
                height: list.height
                ScrollFade { id: listFade; theme: guide.theme; view: list }
                Flickable {
                    id: list
                    width: parent.width
                    height: Math.min(entries.height, guide.height - 330)
                    contentHeight: entries.height
                    clip: true
                    interactive: false
                    layer.enabled: listFade.on
                    layer.textureSize: guide.theme ? guide.theme.tex(width, height) : Qt.size(0, 0)
                    layer.effect: MultiEffect { maskEnabled: true; maskSource: listFade; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
                    Behavior on contentY { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }
                    function follow() {
                        const it = lines.itemAt(guide.index)
                        if (it) contentY = Math.max(0, Math.min(contentHeight - height, Math.max(it.y + it.height + 48 - height, Math.min(contentY, it.y - 48))))
                    }
                    Connections { target: guide; function onIndexChanged() { list.follow() } function onShownChanged() { Qt.callLater(list.follow) } }
                    Column {
                        id: entries
                        width: list.width
                        spacing: 8
                    Repeater {
                        id: lines
                        model: guide.items
                        Rectangle {
                            id: entry
                            required property var modelData
                            required property int index
                            readonly property bool focused: guide.index === entry.index
                            width: entries.width
                            height: entry.modelData.hint ? 78 : 62
                            radius: 18
                            color: entry.focused ? guide.theme.fg : "transparent"
                            Behavior on color { ColorAnimation { duration: 110 } }
                            Column {
                                anchors { left: parent.left; leftMargin: 24; right: parent.right; rightMargin: 24; verticalCenter: parent.verticalCenter }
                                spacing: 2
                                Text {
                                    text: entry.modelData.label
                                    color: entry.focused ? guide.theme.bg : entry.modelData.id === "quit" ? guide.theme.badSoft : guide.theme.fg
                                    font { family: guide.theme.fontFamily; pixelSize: 23; weight: entry.focused ? Font.Bold : Font.DemiBold }
                                }
                                Text {
                                    visible: !!entry.modelData.hint
                                    text: entry.modelData.hint
                                    color: entry.focused ? Qt.rgba(0, 0, 0, 0.62) : guide.theme.fgMuted
                                    font { family: guide.theme.fontFamily; pixelSize: 16 }
                                }
                            }
                        }
                    }
                    }
                }
            }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                topPadding: 10; bottomPadding: 10
                text: qsTr("Select + Start again: quit at once")
                color: guide.theme.fgFaint
                font { family: guide.theme.fontFamily; pixelSize: 16 }
            }
            HintBar {
                theme: guide.theme
                hints: [["A", qsTr("Choose"), "a"]].concat(guide.items.length > 1 ? [["B", qsTr("Back to the game"), "b"]] : [])
            }
        }
    }
}
