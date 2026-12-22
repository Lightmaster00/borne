pragma ComponentBehavior: Bound
// Console-style profile picker at startup.
import QtQuick
import Borne.Theme

Item {
    id: picker
    property Theme theme
    property var profiles: []
    property string lastUsed: ""
    property int index: 0
    property string serverUrl: ""
    property bool online: false
    // The profile whose library is opening: its avatar stays, ringed by a loading ring; the rest
    // steps back.
    property string loading: ""
    signal choose(var profile)
    signal add()
    signal options(var profile)
    signal settings()

    readonly property int count: profiles.length + 1
    function colorOf(p) { return Qt.hsla(((p.name.charCodeAt(0) * 37) % 360) / 360, 0.35, 0.36, 1) }
    // The room's light (StartScreens): the selected profile's colour, from where it stands.
    readonly property color light: index < profiles.length ? Qt.lighter(colorOf(profiles[index]), 1.5) : "#C9864F"
    readonly property real lightX: width / 2 + (index - (count - 1) / 2) * 288 * 0.6
    function focusLastUsed() {
        const i = profiles.findIndex(p => p.id === lastUsed)
        index = i >= 0 ? i : 0
    }
    function handle(a) {
        if (loading !== "") return
        if (a === "left") index = Math.max(0, index - 1)
        else if (a === "right") index = Math.min(count - 1, index + 1)
        else if (a === "a") { if (index < profiles.length) choose(profiles[index]); else add() }
        else if (a === "y" && index < profiles.length) options(profiles[index])
        else if (a === "start") settings()
    }

    // The logo on top of the screen Borne opens on.
    property bool brandShown: true      // hidden under the first start's steps
    Brand { id: brand; visible: picker.brandShown; anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: picker.height < 900 ? 48 : 80 } size: 52 }
    // Centred, below the logo on a short screen (a large interface size).
    Column {
        anchors.horizontalCenter: parent.horizontalCenter
        y: Math.max((parent.height - height) / 2, brand.y + brand.height + 40)
        spacing: 40
        Text { opacity: picker.loading === "" ? 1 : 0; Behavior on opacity { NumberAnimation { duration: 300 } } anchors.horizontalCenter: parent.horizontalCenter; text: qsTr("Who's playing?"); color: picker.theme.fg; font { family: picker.theme.displayFont; pixelSize: 64; weight: Font.ExtraBold; letterSpacing: -1.5 } }
        Row {
            anchors.horizontalCenter: parent.horizontalCenter
            spacing: 48
            Repeater {
                model: picker.count
                Item {
                    required property int index
                    readonly property bool isAdd: index >= picker.profiles.length
                    readonly property var p: isAdd ? null : picker.profiles[index]
                    readonly property bool cur: index === picker.index
                    readonly property bool opening: !isAdd && picker.loading !== "" && p.id === picker.loading
                    width: 240; height: 320
                    opacity: picker.loading === "" || opening ? 1 : 0
                    Behavior on opacity { NumberAnimation { duration: 300 } }
                    Spinner {
                        anchors.centerIn: avatar
                        visible: parent.opening
                        size: 214; thickness: 4
                        color: picker.theme.focusRing
                    }
                    // The light it casts, breathing slowly.
                    Item {
                        anchors.fill: avatar
                        scale: avatar.scale
                        FocusGlow { on: parent.parent.cur; ring: false; radius: 100; motion: picker.theme.motion; tint: parent.parent.isAdd ? "#C9864F" : Qt.lighter(picker.colorOf(parent.parent.p), 1.3) }
                    }
                    Rectangle {
                        id: avatar
                        width: 200; height: 200; radius: 100
                        anchors.horizontalCenter: parent.horizontalCenter
                        color: parent.isAdd ? "#25221F" : picker.colorOf(parent.p)
                        border { width: parent.cur && !parent.opening ? 4 : 1; color: parent.cur && !parent.opening ? picker.theme.focusRing : picker.theme.glassEdge }
                        scale: parent.cur && !parent.opening ? 1.08 : 1
                        Behavior on scale { NumberAnimation { duration: picker.theme.focusMs; easing.type: Easing.OutCubic } }
                        Text {
                            anchors.centerIn: parent
                            text: parent.parent.isAdd ? "+" : parent.parent.p.name.charAt(0).toUpperCase()
                            color: parent.parent.isAdd ? picker.theme.fgMuted : "white"
                            font { family: picker.theme.displayFont; pixelSize: 84; weight: Font.ExtraBold }
                        }
                    }
                    Column {
                        anchors { top: avatar.bottom; topMargin: parent.opening ? 26 : 18; horizontalCenter: parent.horizontalCenter }
                        Behavior on anchors.topMargin { NumberAnimation { duration: 300; easing.type: Easing.OutCubic } }
                        spacing: 4
                        Text {
                            anchors.horizontalCenter: parent.horizontalCenter
                            text: parent.parent.isAdd ? qsTr("Add") : parent.parent.p.name
                            color: parent.parent.cur ? picker.theme.fg : picker.theme.fgMuted
                            font { family: picker.theme.fontFamily; pixelSize: 24; weight: parent.parent.cur ? Font.DemiBold : Font.Normal }
                        }
                        Text {
                            anchors.horizontalCenter: parent.horizontalCenter
                            visible: !parent.parent.isAdd
                            text: parent.parent.opening ? qsTr("Opening your library…")
                                  : parent.parent.p && parent.parent.p.kid ? qsTr("Child profile · up to age %1").arg(parent.parent.p.kid.max_age)
                                  : parent.parent.p ? (parent.parent.p.paired ? qsTr("RomM: %1").arg(parent.parent.p.romm_user) : qsTr("Not paired")) : ""
                            color: parent.parent.p && !parent.parent.p.paired ? picker.theme.bad : picker.theme.fgMuted
                            font { family: picker.theme.fontFamily; pixelSize: 18 }
                        }
                    }
                }
            }
        }
        Text {
            opacity: picker.loading === "" ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: 300 } }
            anchors.horizontalCenter: parent.horizontalCenter
            text: (picker.serverUrl ? picker.serverUrl + "  ·  " + (picker.online ? qsTr("online") : qsTr("offline")) : "")
            color: picker.online ? picker.theme.fgFaint : picker.theme.bad
            font { family: picker.theme.fontFamily; pixelSize: 18 }
        }
        HintBar {
            opacity: picker.loading === "" ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: 300 } }
            anchors.horizontalCenter: parent.horizontalCenter
            theme: picker.theme
            hints: [["A", qsTr("Choose"), "a"]].concat(picker.index < picker.profiles.length ? [["Y", qsTr("Profile options"), "y"]] : []).concat([["Start", qsTr("Settings"), "start"]])
        }
    }
}
