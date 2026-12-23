pragma ComponentBehavior: Bound
// The room of the screens that stand alone (the first start, who plays, a text to type, the
// consoles to choose): Ambience's dark room with one soft pool of light in it, warm, or the colour
// of what is selected. It drifts very slowly and glides to where the selection goes.
import QtQuick
import QtQuick.Shapes
import Borne.Theme

Item {
    id: room
    property Theme theme
    property color tint: "#C9864F"
    property real lightX: width * 0.5
    property real lightY: height * 0.44
    property real strength: 0.26
    Behavior on tint { ColorAnimation { duration: 700; easing.type: Easing.InOutSine } }
    Behavior on lightX { NumberAnimation { duration: 700; easing.type: Easing.OutCubic } }

    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop { position: 0.0; color: Qt.rgba(0.046, 0.042, 0.044, 1) }
            GradientStop { position: 1.0; color: Qt.rgba(0.020, 0.018, 0.020, 1) }
        }
    }
    Item {
        id: pool
        property real drift
        SequentialAnimation on drift {
            loops: Animation.Infinite
            running: room.visible && !!room.theme && room.theme.live && room.theme.motion > 0.5 && Qt.application.state === Qt.ApplicationActive
            NumberAnimation { from: -1; to: 1; duration: 9000; easing.type: Easing.InOutSine }
            NumberAnimation { from: 1; to: -1; duration: 9000; easing.type: Easing.InOutSine }
        }
        width: room.width * 1.1; height: room.height * 1.15
        x: room.lightX - width / 2 + room.width * 0.02 * drift
        y: room.lightY - height / 2
        opacity: room.strength * (1 + 0.12 * drift)
        Shape {
            id: disc
            width: 1000; height: 1000
            transform: Scale { xScale: pool.width / 1000; yScale: pool.height / 1000 }
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                strokeWidth: -1
                fillGradient: RadialGradient {
                    centerX: 500; centerY: 500; focalX: 500; focalY: 500; centerRadius: 500; focalRadius: 0
                    GradientStop { position: 0; color: room.tint }
                    GradientStop { position: 0.3; color: Qt.rgba(room.tint.r, room.tint.g, room.tint.b, 0.72) }
                    GradientStop { position: 0.65; color: Qt.rgba(room.tint.r, room.tint.g, room.tint.b, 0.24) }
                    GradientStop { position: 1; color: Qt.rgba(room.tint.r, room.tint.g, room.tint.b, 0) }
                }
                PathRectangle { x: 0; y: 0; width: 1000; height: 1000 }
            }
        }
    }
}
