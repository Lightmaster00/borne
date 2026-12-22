pragma ComponentBehavior: Bound
// Which consoles of the RomM library Borne shows (asked once after the first sync, then from
// Settings → Consoles). Each with its games, whether Borne plays it, and what its games need
// that this machine lacks (touch screen, Wii Remote, motion, power), so nothing is a surprise.
// Gamepad: up/down to move, A to show or leave out, Start to confirm, B to go back.
import QtQuick
import QtQuick.Effects
import "ConsoleNeeds.js" as Needs
import Borne.Theme

Item {
    id: picker
    property Theme theme
    property var info: null          // GET /api/v1/consoles
    property var shown: ({})         // slug → shown, as being chosen
    property int row: 0
    property bool firstTime: false
    // Another use (an emulator of one's own: the consoles it plays): its title and words.
    property string title: qsTr("Your consoles")
    property string intro: qsTr("Choose the consoles Borne shows. The others stay on RomM and can be added later, in Settings → Consoles. What a console's games need that this computer lacks is said beside it.")
    signal done(var shownSlugs)
    signal cancelled()

    readonly property var consoles: info ? info.consoles : []
    readonly property var current: consoles[row] || null

    function open(d, first, chosen) {
        info = d
        firstTime = first
        const s = {}
        // First time: every console Borne plays; then: as they are (or as given).
        for (const c of consoles) s[c.slug] = chosen ? chosen.indexOf(c.slug) >= 0 : first ? c.supported : c.shown
        shown = s
        row = 0
        visible = true
    }
    function toggle() {
        if (!current) return
        const s = Object.assign({}, shown)
        s[current.slug] = !s[current.slug]
        shown = s
    }
    function confirm() {
        visible = false
        done(consoles.filter(c => shown[c.slug]).map(c => c.slug))
    }
    function handle(a) {
        if (a === "up") row = Math.max(0, row - 1)
        else if (a === "down") row = Math.min(consoles.length - 1, row + 1)
        else if (a === "a") toggle()
        else if (a === "start" || a === "x") confirm()
        else if (a === "b") { if (firstTime) confirm(); else { visible = false; cancelled() } }
    }

    visible: false
    property int topInset: 0            // room for the first start's steps above
    WarmRoom { anchors.fill: parent; theme: picker.theme; lightX: width * 0.3; strength: 0.2 }

    Column {
        id: head
        x: 84; y: 64 + picker.topInset
        width: parent.width - 168
        spacing: 10
        Text {
            text: picker.title
            color: picker.theme.fg
            font { family: picker.theme.displayFont; pixelSize: 40; weight: Font.Bold }
        }
        Text {
            width: parent.width
            wrapMode: Text.WordWrap
            text: picker.intro
            color: picker.theme.fgMuted
            font { family: picker.theme.fontFamily; pixelSize: 19 }
        }
    }

    ScrollFade { id: listFade; theme: picker.theme; view: list }
    ListView {
        id: list
        // The selected line kept clear of the fades, the list gliding under it.
        currentIndex: picker.row
        highlightRangeMode: ListView.ApplyRange
        preferredHighlightBegin: 64; preferredHighlightEnd: height - 64
        highlightMoveDuration: 220; highlightResizeDuration: 0
        layer.enabled: listFade.on
        layer.textureSize: picker.theme ? picker.theme.tex(width, height) : Qt.size(0, 0)
        layer.effect: MultiEffect { maskEnabled: true; maskSource: listFade; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
        x: 84
        anchors { top: head.bottom; topMargin: 28; bottom: hintBar.top; bottomMargin: 20 }
        width: parent.width * 0.48
        clip: true
        spacing: 8
        model: picker.consoles
        delegate: Rectangle {
            id: card
            required property var modelData
            required property int index
            readonly property bool cur: index === picker.row
            readonly property bool on: !!picker.shown[modelData.slug]
            readonly property int missing: (modelData.warnings || []).filter(w => w.missing).length
            width: list.width
            height: 72
            radius: 20
            color: cur ? Qt.rgba(1, 1, 1, 0.12) : Qt.rgba(1, 1, 1, 0.04)
            border { width: cur ? 3 : 0; color: picker.theme.focusRing }
            Rectangle {
                id: box
                x: 20; anchors.verticalCenter: parent.verticalCenter
                width: 30; height: 30; radius: 8
                color: parent.on ? picker.theme.accent : "transparent"
                border { width: 2; color: parent.on ? picker.theme.accent : picker.theme.fgFaint }
                Text { anchors.centerIn: parent; visible: parent.parent.on; text: "✓"; color: picker.theme.accentFg; font { pixelSize: 20; weight: Font.Bold } }
            }
            Column {
                anchors { left: box.right; leftMargin: 18; verticalCenter: parent.verticalCenter; right: badge.left; rightMargin: 12 }
                spacing: 2
                Text {
                    width: parent.width; elide: Text.ElideRight
                    text: card.modelData.name
                    color: picker.theme.fg
                    font { family: picker.theme.fontFamily; pixelSize: 21; weight: Font.DemiBold }
                }
                Text {
                    text: qsTr("%n game(s)", "", card.modelData.games) + (card.modelData.supported ? ""
                          : " · " + (card.modelData.own_only ? qsTr("with an emulator of your own") : qsTr("not playable in Borne yet")))
                    color: picker.theme.fgMuted
                    font { family: picker.theme.fontFamily; pixelSize: 16 }
                }
            }
            Rectangle {
                id: badge
                visible: parent.missing > 0 && card.modelData.supported
                anchors { right: parent.right; rightMargin: 18; verticalCenter: parent.verticalCenter }
                height: 30; radius: 15
                width: warnText.implicitWidth + 24
                color: picker.theme.badTint
                Text { id: warnText; anchors.centerIn: parent; text: qsTr("Good to know"); color: picker.theme.badSoft; font { family: picker.theme.fontFamily; pixelSize: 15; weight: Font.Bold } }
            }
        }
    }

    // The selected console: what its games need, said in full.
    Column {
        anchors { left: list.right; leftMargin: 48; right: parent.right; rightMargin: 84; top: list.top }
        spacing: 14
        Text {
            width: parent.width
            text: picker.current ? picker.current.name : ""
            color: picker.theme.fg
            font { family: picker.theme.displayFont; pixelSize: 30; weight: Font.Bold }
        }
        Text {
            visible: !!picker.current && !picker.current.supported
            width: parent.width
            wrapMode: Text.WordWrap
            text: picker.current && picker.current.own_only
                  ? qsTr("Borne has no emulator for this console. Show it, then add one installed on this computer from its page in Settings › Consoles.")
                  : qsTr("Borne cannot start these games yet: no emulator for this console.")
            color: picker.theme.fgMuted
            font { family: picker.theme.fontFamily; pixelSize: 18 }
        }
        Text {
            visible: !!picker.current && picker.current.supported && !(picker.current.warnings || []).length
            width: parent.width
            wrapMode: Text.WordWrap
            text: qsTr("Nothing particular: a pad is enough.")
            color: picker.theme.fgMuted
            font { family: picker.theme.fontFamily; pixelSize: 18 }
        }
        Repeater {
            model: picker.current && picker.current.supported ? picker.current.warnings : []
            Row {
                id: entry
                required property var modelData
                width: parent.width
                spacing: 12
                Text {
                    text: entry.modelData.missing ? "⚠" : "✓"
                    color: entry.modelData.missing ? picker.theme.bad : picker.theme.accentInk
                    font { pixelSize: 20; weight: Font.Bold }
                }
                Text {
                    width: parent.width - 36
                    wrapMode: Text.WordWrap
                    text: Needs.text(entry.modelData)
                    color: entry.modelData.missing ? picker.theme.fg : picker.theme.fgMuted
                    font { family: picker.theme.fontFamily; pixelSize: 18 }
                    lineHeight: 1.2
                }
            }
        }
    }

    HintBar {
        id: hintBar
        x: 84; anchors { bottom: parent.bottom; bottomMargin: 48 }
        theme: picker.theme
        hints: [["A", qsTr("Show or leave out"), "a"], ["Start", qsTr("Confirm"), "start"]].concat(picker.firstTime ? [] : [["B", qsTr("Back"), "b"]])
    }
}
