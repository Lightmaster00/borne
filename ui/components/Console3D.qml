pragma ComponentBehavior: Bound
// A console in 3D (the Store's console cards): its parts modelled without any logo
// (scripts/brand/consoles.py → ui/consoles/<slug>/, ConsoleModels.js), each in its colour and
// finish: moulded plastic matte or satin, lacquer, rubber, a screen's glass, a light that glows.
// Lit as in a studio (brand/studio.ktx and two lights), turned three-quarters and swaying slowly.
// available: false for a console not modelled (the card keeps its picture).
import QtQuick
import QtQuick3D
import "ConsoleModels.js" as Models

Item {
    id: root
    property string slug
    property bool running: true
    readonly property var model: Models.of(slug)
    readonly property bool available: model !== null
    // Turned three-quarters, looked at a little from above.
    property real yaw: -28
    property real sway
    SequentialAnimation on sway {
        loops: Animation.Infinite
        running: root.running && root.available
        NumberAnimation { from: -6; to: 6; duration: 5200; easing.type: Easing.InOutSine }
        NumberAnimation { from: 6; to: -6; duration: 5200; easing.type: Easing.InOutSine }
    }

    readonly property real fov: 24
    // The camera's distance: the console's largest extent, turned, fits the view with a margin.
    readonly property real camZ: {
        if (!model) return 1000
        const s = model.size
        const wide = Math.hypot(s[0], s[1])
        const fitW = wide / 2 / Math.tan(fov * Math.PI / 360) * height / Math.max(1, width) / 0.92
        const fitH = (s[2] + 0.35 * s[1]) / 2 / Math.tan(fov * Math.PI / 360) / 0.9
        return Math.max(fitW, fitH) + wide / 2
    }

    View3D {
        anchors.fill: parent
        visible: root.available
        environment: SceneEnvironment {
            backgroundMode: SceneEnvironment.Transparent
            antialiasingMode: SceneEnvironment.MSAA
            antialiasingQuality: SceneEnvironment.High
            lightProbe: Texture { source: "../brand/studio.ktx" }
            probeOrientation: Qt.vector3d(0, 190, 0)
            probeExposure: 0.75
            tonemapMode: SceneEnvironment.TonemapModeLinear
            specularAAEnabled: true
        }
        PerspectiveCamera {
            position: Qt.vector3d(0, root.camZ * 0.32, root.camZ)
            eulerRotation.x: -17
            fieldOfView: root.fov
            clipNear: 10
            clipFar: root.camZ * 4
        }
        DirectionalLight { eulerRotation: Qt.vector3d(-40, -30, 0); brightness: 1.05; color: "#fff6ec" }
        DirectionalLight { eulerRotation: Qt.vector3d(-15, 150, 0); brightness: 0.9; color: "#dfe8ff" }

        // Z up to Y up (the model's front towards the camera), centred, turned.
        Node {
            eulerRotation.y: root.yaw + root.sway
            Node {
                eulerRotation.x: -90
                Node {
                    position: root.model ? Qt.vector3d(-root.model.centre[0], -root.model.centre[1], -root.model.centre[2]) : Qt.vector3d(0, 0, 0)
                    Repeater3D {
                        model: root.model ? root.model.parts : []
                        delegate: Model {
                            id: part
                            required property var modelData
                            source: "../consoles/" + Models.dir(root.slug) + "/" + modelData.name + ".mesh"
                            position: Qt.vector3d(modelData.pos[0], modelData.pos[1], modelData.pos[2])
                            rotation: Qt.quaternion(modelData.rot[0], modelData.rot[1], modelData.rot[2], modelData.rot[3])
                            scale: Qt.vector3d(1000, 1000, 1000)
                            readonly property string finish: modelData.finish
                            materials: PrincipledMaterial {
                                baseColor: part.modelData.color
                                metalness: 0
                                roughness: part.finish === "gloss" ? 0.24 : part.finish === "satin" ? 0.38 : part.finish === "glass" ? 0.05
                                         : part.finish === "rubber" ? 0.8 : part.finish === "light" ? 0.3 : 0.55
                                specularAmount: part.finish === "rubber" ? 0.2 : 0.5
                                clearcoatAmount: part.finish === "glass" ? 1 : 0
                                clearcoatRoughnessAmount: 0.05
                                readonly property color c: part.modelData.color
                                emissiveFactor: part.finish === "light" ? Qt.vector3d(c.r, c.g, c.b) : Qt.vector3d(0, 0, 0)
                                lighting: PrincipledMaterial.FragmentLighting
                            }
                        }
                    }
                }
            }
        }
    }
}
