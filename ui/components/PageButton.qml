pragma ComponentBehavior: Bound
// Action button. Primary: white with dark text and the game's halo when focused.
// Others: glass. Focus: a ring 5 px outside (accent around the white button, white otherwise).
import QtQuick
import QtQuick.Effects
import Borne.Theme

Item {
    id: btn
    property Theme theme
    property string text: ""
    property string key: ""            // controller button shown at the start
    property string detail: ""         // a second, smaller line
    property bool primary: false
    property bool disabled: false
    property bool focused: false

    implicitWidth: row.implicitWidth + (key !== "" ? 40 : 56)
    implicitHeight: 60
    width: implicitWidth
    height: implicitHeight
    opacity: disabled ? 0.45 : 1
    Behavior on scale { NumberAnimation { duration: 120; easing.type: Easing.OutQuart } }
    Accessible.role: Accessible.Button
    Accessible.name: text

    Rectangle { id: haloSource; anchors.fill: face; radius: face.radius; color: btn.theme.halo; visible: false }
    MultiEffect {
        anchors.fill: haloSource
        source: haloSource
        visible: btn.focused && btn.primary
        autoPaddingEnabled: true
        blurEnabled: true; blur: 1.0; blurMax: 48
    }
    Ink { theme: btn.theme; radius: height / 2 }
    Rectangle {
        id: face
        anchors.fill: parent
        radius: height / 2
        color: btn.primary ? btn.theme.accent : btn.theme.glass
        border { width: btn.primary ? 0 : 1; color: btn.theme.glassEdge }
        Behavior on color { ColorAnimation { duration: 150 } }
    }
    Row {
        id: row
        anchors { left: parent.left; leftMargin: btn.key !== "" ? 10 : 28; verticalCenter: parent.verticalCenter }
        spacing: 12
        KeyCap {
            visible: btn.key !== ""
            anchors.verticalCenter: parent.verticalCenter
            theme: btn.theme
            size: 40
            text: btn.key
            inverted: btn.primary
        }
        Column {
            anchors.verticalCenter: parent.verticalCenter
            spacing: 2
            Text {
                text: btn.text
                color: btn.primary ? btn.theme.accentFg : btn.theme.fg
                font { family: btn.theme.fontFamily; pixelSize: btn.primary ? 20 : 18; weight: btn.primary ? Font.Bold : Font.DemiBold }
            }
            Text {
                visible: btn.detail !== ""
                width: Math.min(implicitWidth, btn.width - 90)
                elide: Text.ElideRight
                text: btn.detail
                color: btn.primary ? btn.theme.accentFg : btn.theme.fgMuted
                font { family: btn.theme.fontFamily; pixelSize: 14; weight: Font.DemiBold }
            }
        }
    }
    Rectangle {
        anchors { fill: parent; margins: -(btn.theme.ringGap + btn.theme.ringWidth) }
        radius: height / 2
        color: "transparent"
        border { width: btn.theme.ringWidth; color: btn.theme.focusRing }
        opacity: btn.focused ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: btn.theme.focusMs } }
    }
}
