pragma ComponentBehavior: Bound
// A console in 3D (the Store's console cards): its parts modelled without any logo
// (scripts/brand/consoles.py → ui/consoles/<slug>/, ConsoleModels.js), each in its colour and
// finish: moulded plastic matte or satin, lacquer, rubber, a screen's glass, a light that glows.
// Lit as in a studio (brand/studio.ktx and two lights), turned three-quarters and swaying slowly.
// userSource: the player's own model of it (a glTF or OBJ file in the data folder's consoles/,
// the core's console_models, with its extent, userBounds), shown in its place with its own
// materials, scaled to a console's size and centred.
// available: false for a console not modelled (the card keeps its picture).
import QtQuick
import QtQuick3D
import QtQuick3D.AssetUtils
import "ConsoleModels.js" as Models

Item {
    id: root
    property string slug
    property bool running: true
    // The screen's pixels per design unit (theme.density).
    property real density: 1
    property url userSource: ""
    // Its extent ({ min, max }, the core's models3d: read from the file, whatever its units).
    property var userBounds: null
    readonly property bool own: userSource.toString() !== "" && userBounds !== null
    readonly property var builtIn: own ? null : Models.of(slug)
    // The player's model: its size once loaded (glTF is Y up), scaled to a console's (260 mm).
    readonly property var ownBox: {
        if (!own) return null
        const mn = { x: userBounds.min[0], y: userBounds.min[1], z: userBounds.min[2] }
        const mx = { x: userBounds.max[0], y: userBounds.max[1], z: userBounds.max[2] }
        const ext = [mx.x - mn.x, mx.y - mn.y, mx.z - mn.z]
        const big = Math.max(ext[0], ext[1], ext[2])
        if (!(big > 0)) return null
        const k = 260 / big
        return { k: k, size: [ext[0] * k, ext[2] * k, ext[1] * k], centre: [(mn.x + mx.x) / 2, (mn.y + mx.y) / 2, (mn.z + mx.z) / 2] }
    }
    readonly property var model: own ? ownBox : builtIn
    readonly property bool available: own ? ownLoader.status !== RuntimeLoader.Error : builtIn !== null
    // Turned three-quarters, looked at a little from above.
    property real yaw: -28
    // Free (the Store's secret): turned every way by the player (yaw, pitch), seen straight on,
    // large, no sway; the camera fits the console whatever its turn (its bounding sphere).
    property bool free: false
    property real pitch: 0
    property real sway
    SequentialAnimation on sway {
        loops: Animation.Infinite
        running: root.running && root.available && !root.free
        NumberAnimation { from: -6; to: 6; duration: 5200; easing.type: Easing.InOutSine }
        NumberAnimation { from: 6; to: -6; duration: 5200; easing.type: Easing.InOutSine }
    }

    readonly property real fov: 24
    // The camera's distance: the console's largest extent, turned, fits the view with a margin.
    readonly property real camZ: {
        if (!model) return 1000
        if (free) {
            const s0 = model.size, r = Math.hypot(s0[0], s0[1], s0[2]) / 2
            return r / Math.tan(fov * Math.PI / 360) / 0.92 * Math.max(1, height / Math.max(1, width), 1)
        }
        const s = model.size
        const wide = Math.hypot(s[0], s[1])
        const fitW = wide / 2 / Math.tan(fov * Math.PI / 360) * height / Math.max(1, width) / 0.92
        const fitH = (s[2] + 0.35 * s[1]) / 2 / Math.tan(fov * Math.PI / 360) / 0.9
        return Math.max(fitW, fitH) + wide / 2
    }

    View3D {
        anchors.fill: parent
        // At the screen's own pixels (Case3D).
        explicitTextureWidth: Math.min(4096, Math.ceil(width * Math.max(1, root.density)))
        explicitTextureHeight: Math.min(4096, Math.ceil(height * Math.max(1, root.density)))
        visible: root.available
        environment: SceneEnvironment {
            backgroundMode: SceneEnvironment.Transparent
            antialiasingMode: SceneEnvironment.MSAA
            // Two samples, not four: a console's edges are straight lines (the 4096 cap bounds
            // the rest).
            antialiasingQuality: SceneEnvironment.Medium
            lightProbe: Texture { source: "../brand/studio.ktx" }
            probeOrientation: Qt.vector3d(0, 190, 0)
            probeExposure: 0.75
            tonemapMode: SceneEnvironment.TonemapModeLinear
            specularAAEnabled: true
        }
        PerspectiveCamera {
            position: Qt.vector3d(0, root.free ? 0 : root.camZ * 0.32, root.camZ)
            eulerRotation.x: root.free ? 0 : -17
            fieldOfView: root.fov
            clipNear: 10
            clipFar: root.camZ * 4
        }
        DirectionalLight { eulerRotation: Qt.vector3d(-40, -30, 0); brightness: 1.05; color: "#fff6ec" }
        DirectionalLight { eulerRotation: Qt.vector3d(-15, 150, 0); brightness: 0.9; color: "#dfe8ff" }

        // Z up to Y up (the model's front towards the camera), centred, turned.
        Node {
            eulerRotation.y: root.yaw + (root.free ? 0 : root.sway)
            eulerRotation.x: root.free ? root.pitch : 0
            // The player's model: Y up already, scaled and centred.
            Node {
                visible: root.own && root.ownBox !== null
                scale: root.ownBox ? Qt.vector3d(root.ownBox.k, root.ownBox.k, root.ownBox.k) : Qt.vector3d(1, 1, 1)
                RuntimeLoader {
                    id: ownLoader
                    source: root.userSource
                    position: root.ownBox ? Qt.vector3d(-root.ownBox.centre[0], -root.ownBox.centre[1], -root.ownBox.centre[2]) : Qt.vector3d(0, 0, 0)
                }
            }
            Node {
                visible: !root.own
                eulerRotation.x: -90
                Node {
                    position: root.builtIn ? Qt.vector3d(-root.builtIn.centre[0], -root.builtIn.centre[1], -root.builtIn.centre[2]) : Qt.vector3d(0, 0, 0)
                    Repeater3D {
                        model: root.builtIn ? root.builtIn.parts : []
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
