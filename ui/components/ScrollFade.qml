// The mask of a list that scrolls: what goes on above or below fades out softly rather than being
// cut. Beside the list (never inside it), and given to its layer:
//   ScrollFade { id: fade; view: list; theme: page.theme }
//   layer.enabled: fade.on
//   layer.effect: MultiEffect { maskEnabled: true; maskSource: fade; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
import QtQuick
import Borne.Theme

Item {
    id: fade
    property Theme theme
    property Item view: null
    property real pos: view && view.contentY !== undefined ? view.contentY : 0
    property real total: view && view.contentHeight !== undefined ? view.contentHeight : 0
    property real size: 44
    readonly property bool on: !!view && view.visible && total > height + 2
    readonly property real above: Math.max(0, Math.min(1, pos / size))
    readonly property real below: Math.max(0, Math.min(1, (total - height - pos) / size))
    width: view ? view.width : 0
    height: view ? view.height : 0
    visible: false
    layer.enabled: on
    layer.textureSize: Qt.size(8, Math.max(8, Math.ceil(height)))
    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop { position: 0; color: Qt.rgba(1, 1, 1, 1 - fade.above) }
            GradientStop { position: Math.min(0.5, fade.size / Math.max(1, fade.height)); color: "white" }
            GradientStop { position: Math.max(0.5, 1 - fade.size / Math.max(1, fade.height)); color: "white" }
            GradientStop { position: 1; color: Qt.rgba(1, 1, 1, 1 - fade.below) }
        }
    }
}
