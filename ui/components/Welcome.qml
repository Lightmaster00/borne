pragma ComponentBehavior: Bound
// First start: Borne greets, the language is chosen (applied at once), and the controller that
// presses A shows it works. Then the RomM server (StepBar follows the first start to the end).
import QtQuick
import Borne.Theme

Item {
    id: welcome
    property Theme theme
    property var languages: []          // [[code, own name]]
    property string current: "auto"     // prefs.language
    property var pads: []               // the controllers connected, by name
    property int index: 0
    signal pick(string code)
    signal next()

    function open() {
        const i = languages.findIndex(l => l[0] === current)
        index = i >= 0 ? i : 0
    }
    function handle(a) {
        if (a === "up" || a === "down") {
            index = Math.max(0, Math.min(languages.length - 1, index + (a === "down" ? 1 : -1)))
            welcome.pick(languages[index][0])
            return true
        }
        if (a === "a" || a === "start") { welcome.next(); return true }
        return true
    }

    Row {
        // Between the steps and the buttons, smaller when a large interface size leaves less room.
        anchors { horizontalCenter: parent.horizontalCenter; verticalCenter: parent.verticalCenter; verticalCenterOffset: -14 }
        scale: Math.min(1, (welcome.height - 230) / Math.max(1, height))
        spacing: 110

        Column {
            width: 620
            anchors.verticalCenter: parent.verticalCenter
            spacing: 26
            Brand { size: 56 }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                text: qsTr("Welcome")
                color: welcome.theme.fg
                font { family: welcome.theme.displayFont; pixelSize: 64; weight: Font.ExtraBold }
            }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                text: qsTr("Borne plays the games of your RomM server, with a controller, on this screen. A few steps and your library is here: the language, your server, who plays, then the consoles to set up.")
                color: welcome.theme.fgSoft
                font { family: welcome.theme.fontFamily; pixelSize: 24 }
                lineHeight: 1.15
            }
            Rectangle {
                width: parent.width
                height: padText.implicitHeight + 36
                radius: 18
                color: Qt.rgba(1, 1, 1, 0.05)
                border { width: 1; color: Qt.rgba(1, 1, 1, 0.12) }
                Text {
                    id: padText
                    anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 22 }
                    wrapMode: Text.WordWrap
                    text: welcome.pads.length === 1 ? qsTr("Controller ready: %1").arg(welcome.pads[0])
                          : welcome.pads.length > 1 ? qsTr("%n controller(s) ready: %1", "", welcome.pads.length).arg(welcome.pads.join(", "))
                          : qsTr("No controller yet: plug one in, or use the keyboard (arrows, Enter).")
                    color: welcome.pads.length ? welcome.theme.fg : welcome.theme.fgMuted
                    font { family: welcome.theme.fontFamily; pixelSize: 20; weight: Font.DemiBold }
                }
            }
        }

        // The languages, each in its own name: the interface follows as the focus moves.
        Column {
            anchors.verticalCenter: parent.verticalCenter
            spacing: 10
            Text {
                text: qsTr("Language")
                color: welcome.theme.fgMuted
                font { family: welcome.theme.fontFamily; pixelSize: 18; weight: Font.DemiBold }
                bottomPadding: 6
            }
            Repeater {
                model: welcome.languages
                Rectangle {
                    id: lang
                    required property var modelData
                    required property int index
                    readonly property bool focused: welcome.index === lang.index
                    width: 380
                    height: 58
                    radius: 16
                    color: lang.focused ? welcome.theme.fg : Qt.rgba(1, 1, 1, 0.04)
                    Behavior on color { ColorAnimation { duration: 120 } }
                    Text {
                        anchors { left: parent.left; leftMargin: 24; verticalCenter: parent.verticalCenter }
                        text: lang.modelData[1]
                        color: lang.focused ? welcome.theme.bg : welcome.theme.fg
                        font { family: welcome.theme.fontFamily; pixelSize: 22; weight: lang.focused ? Font.Bold : Font.Normal }
                    }
                }
            }
        }
    }

    HintBar {
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 48 }
        theme: welcome.theme
        hints: [["▲▼", qsTr("Language"), ""], ["A", qsTr("Continue"), "a"]]
    }
}
