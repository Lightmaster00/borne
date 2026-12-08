pragma ComponentBehavior: Bound
// A game's case as a real 3D object (Qt Quick 3D): a box with rounded edges and corners, modelled
// here as a mesh at the real case's size (Cases.js, millimetres; the front's proportions the
// cover scan's), its pictures printed on it and wrapping round the edges: the front the cover scan
// (else RomM's cover), the back its back scan, the spine its spine scan (else the case's colour
// with the game's logo or name), the top, bottom and opening side the moulded plastic (a
// cardboard box: its card).
// Its surfaces are textured (brand/case-*.png, scripts/brand/case-textures.py): a plastic case
// the paper's tooth under its clear, glossy sleeve and the stippled matte skin of its shell; a
// cardboard box the board's fibres under a satin varnish. Lit as in a studio: a soft box, a strip
// light and a warm kicker (brand/studio.ktx, baked ahead: scripts/brand/studio-probe.py) and two
// lights. Its reflection on a dark floor below.
// Same use as Box3D: yaw / pitch turn it (degrees), boxH its height on screen; lift raises it
// (millimetres) above its reflection, floating.
import QtQuick
import QtQuick3D
import QtQuick3D.Helpers
import "Cases.js" as Cases
import Borne.Theme

Item {
    id: box
    property Theme theme
    property var game: null
    property real yaw: -20
    property real pitch: 5
    property real boxH: 440
    property real lift: 0

    function has(k) { return !!(game && game.art_kinds && game.art_kinds.indexOf("," + k + ",") >= 0) }
    readonly property string slug: game ? game.platform_slug : ""
    readonly property var kind: Cases.of(slug)
    readonly property bool cardboard: Cases.cardboard(slug)
    readonly property real ar: {
        const g = game
        const a = g && has("front") && g.front_ar > 0 ? g.front_ar : g && g.cover_ar > 0 ? g.cover_ar : Cases.ratio(slug)
        return Math.max(0.5, Math.min(1.8, a))
    }
    // Millimetres: the longest side the real case's, the other from the front's proportions.
    readonly property real longest: Math.max(kind.w || 135, kind.h || 190)
    readonly property real mh: ar <= 1 ? longest : longest / ar
    readonly property real mw: ar <= 1 ? longest * ar : longest
    readonly property real md: Math.max(6, kind.d || 14)
    // The rounding: a plastic case's moulding; a box's folded card, finer.
    readonly property real radius: cardboard ? 1.2 : Math.min(2.6, md * 0.2)
    readonly property color plastic: kind.color || "#141416"
    readonly property color capColor: game && game.spine_color ? game.spine_color : plastic
    readonly property string frontUrl: has("front") ? game.art + "front" : game && game.cover ? game.cover : ""
    readonly property string backUrl: has("back") ? game.art + "back" : ""
    readonly property string sideUrl: has("side") ? game.art + "side" : ""
    readonly property bool sideLying: has("side") && game.side_ar > 1
    // Pictures drawn for the case's size on screen (Retina), 1024 to 2048 px tall.
    readonly property int texH: Math.max(1024, Math.min(2048, Math.round(boxH * 2.5)))

    // ---------- the pictures printed on it: drawn off screen by Qt Quick, used as textures ----------
    property Item frontPrint: Rectangle {
        width: Math.round(box.texH * box.mw / box.mh); height: box.texH
        color: box.game && box.theme ? box.theme.tone(box.game.hue) : "#333"
        Text {
            visible: frontImg.status !== Image.Ready
            anchors { fill: parent; margins: parent.height * 0.05 }
            text: box.game ? box.game.name : ""
            wrapMode: Text.WordWrap
            verticalAlignment: Text.AlignBottom
            color: "#ffffff"
            font { family: box.theme ? box.theme.displayFont : "sans"; pixelSize: parent.height * 0.07; weight: Font.ExtraBold }
        }
        Image { id: frontImg; anchors.fill: parent; source: box.frontUrl; fillMode: Image.Stretch; asynchronous: true; sourceSize.height: box.texH }
    }
    property Item backPrint: Rectangle {
        width: box.frontPrint.width; height: box.texH
        color: box.cardboard ? box.capColor : box.plastic
        Image { anchors.fill: parent; source: box.backUrl; fillMode: Image.Stretch; asynchronous: true; sourceSize.height: box.texH }
    }
    property Item spinePrint: Rectangle {
        id: spineRect
        width: Math.max(32, Math.round(box.texH * box.md / box.mh)); height: box.texH
        color: box.capColor
        clip: true
        readonly property bool plain: box.sideUrl === "" || sImg.status === Image.Error
        Image {
            id: sImg
            anchors.centerIn: parent
            width: box.sideLying ? parent.height : parent.width
            height: box.sideLying ? parent.width : parent.height
            rotation: box.sideLying ? 90 : 0
            source: box.sideUrl
            fillMode: Image.Stretch
            asynchronous: true
            sourceSize.height: box.texH
        }
        Image {
            id: sLogo
            visible: spineRect.plain && status === Image.Ready
            anchors.centerIn: parent
            width: parent.height * 0.7; height: parent.width * 0.72
            rotation: -90
            source: box.has("logo") ? box.game.art + "logo" : ""
            sourceSize.width: 512
            fillMode: Image.PreserveAspectFit
            asynchronous: true
        }
        Text {
            visible: spineRect.plain && !sLogo.visible
            anchors.centerIn: parent
            width: parent.height * 0.86; height: parent.width
            rotation: -90
            text: box.game ? box.game.name : ""
            elide: Text.ElideRight
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            color: box.capColor.hslLightness > 0.6 ? "#26282d" : "#eceef2"
            font { family: box.theme ? box.theme.fontFamily : "sans"; pixelSize: Math.max(10, parent.width * 0.4); weight: Font.Bold }
        }
    }

    // ---------- the mesh: a box whose every edge and corner is rounded ----------
    function rows(half, inner, n) {
        // Evenly over the flat part, then fine rows round the edge.
        const pts = []
        for (let i = 0; i <= n; i++) pts.push(-inner + 2 * inner * i / n)
        for (let k = 1; k <= 8; k++) {
            const t = inner + (half - inner) * (1 - Math.cos(k / 8 * Math.PI / 2))
            pts.push(t); pts.push(-t)
        }
        pts.sort((a, b) => a - b)
        return pts.filter((p, i) => i === 0 || Math.abs(p - pts[i - 1]) > 1e-6)
    }
    function build() {
        const w = mw, h = mh, d = md, r = Math.min(radius, d * 0.45)
        const hx = w / 2, hy = h / 2, hz = d / 2
        const ix = hx - r, iy = hy - r, iz = hz - r
        const P = [], N = [], T = [], S = [], I = [[], [], [], []]   // front, back, spine, shell
        function place(x, y, z) {
            // Onto the rounded box: the nearest point of the inner box, then out by r.
            const cx = Math.max(-ix, Math.min(ix, x)), cy = Math.max(-iy, Math.min(iy, y)), cz = Math.max(-iz, Math.min(iz, z))
            let dx = x - cx, dy = y - cy, dz = z - cz
            const l = Math.hypot(dx, dy, dz) || 1
            dx /= l; dy /= l; dz /= l
            return [[cx + dx * r, cy + dy * r, cz + dz * r], [dx, dy, dz]]
        }
        // uv0: the picture over the whole face; uv1: in millimetres, the surface's texture.
        function face(g, us, vs, at, uv) {
            const base = P.length
            for (const v of vs) for (const u of us) {
                const q = place.apply(null, at(u, v))
                P.push(q[0]); N.push(q[1]); T.push(uv(u, v)); S.push([u, v])
            }
            const cols = us.length
            for (let j = 0; j < vs.length - 1; j++) for (let i = 0; i < cols - 1; i++) {
                const a = base + j * cols + i, b = a + 1, c = a + cols, e = c + 1
                // Wound to face outwards.
                const pa = P[a], pb = P[b], pc = P[c], n = N[a]
                const ux = pb[0] - pa[0], uy = pb[1] - pa[1], uz = pb[2] - pa[2]
                const vx = pc[0] - pa[0], vy = pc[1] - pa[1], vz = pc[2] - pa[2]
                const dot = (uy * vz - uz * vy) * n[0] + (uz * vx - ux * vz) * n[1] + (ux * vy - uy * vx) * n[2]
                if (dot >= 0) I[g].push(a, b, c, b, e, c)
                else I[g].push(a, c, b, b, c, e)
            }
        }
        const xs = rows(hx, ix, 20), ys = rows(hy, iy, 28), zs = rows(hz, iz, 3)
        face(0, xs, ys, (u, v) => [u, v, hz], (u, v) => [(u + hx) / w, (v + hy) / h])
        face(1, xs, ys, (u, v) => [-u, v, -hz], (u, v) => [(u + hx) / w, (v + hy) / h])
        face(2, zs, ys, (u, v) => [-hx, v, u], (u, v) => [(u + hz) / d, (v + hy) / h])
        face(3, zs, ys, (u, v) => [hx, v, -u], (u, v) => [1 - (u + hz) / d, (v + hy) / h])
        face(3, xs, zs, (u, v) => [u, hy, -v], (u, v) => [(u + hx) / w, (v + hz) / d])
        face(3, xs, zs, (u, v) => [u, -hy, v], (u, v) => [(u + hx) / w, (v + hz) / d])
        const pos = [], nor = [], uvs = [], mm = [], idx = []
        for (let i = 0; i < P.length; i++) {
            pos.push(Qt.vector3d(P[i][0], P[i][1], P[i][2]))
            nor.push(Qt.vector3d(N[i][0], N[i][1], N[i][2]))
            uvs.push(Qt.vector2d(T[i][0], T[i][1]))
            mm.push(Qt.vector2d(S[i][0] / 40, S[i][1] / 40))   // a texture tile every 40 mm
        }
        const subs = [s0, s1, s2, s3]
        let at = 0
        for (let g = 0; g < 4; g++) {
            for (const k of I[g]) idx.push(k)
            subs[g].offset = at; subs[g].count = I[g].length
            at += I[g].length
        }
        mesh.positions = pos; mesh.normals = nor; mesh.uv0s = uvs; mesh.uv1s = mm; mesh.indexes = idx
    }
    Timer { id: rebuild; interval: 0; onTriggered: box.build() }
    onMwChanged: rebuild.restart()
    onMhChanged: rebuild.restart()
    onMdChanged: rebuild.restart()
    onRadiusChanged: rebuild.restart()
    Component.onCompleted: build()

    ProceduralMesh {
        id: mesh
        subsets: [
            ProceduralMeshSubset { id: s0 },
            ProceduralMeshSubset { id: s1 },
            ProceduralMeshSubset { id: s2 },
            ProceduralMeshSubset { id: s3 }
        ]
    }

    // ---------- textures and materials ----------
    Texture { id: frontTex; sourceItem: box.frontPrint; generateMipmaps: true; mipFilter: Texture.Linear }
    Texture { id: backTex; sourceItem: box.backPrint; generateMipmaps: true; mipFilter: Texture.Linear }
    Texture { id: spineTex; sourceItem: box.spinePrint; generateMipmaps: true; mipFilter: Texture.Linear }
    component Tile: Texture {
        indexUV: 1
        tilingModeHorizontal: Texture.Repeat
        tilingModeVertical: Texture.Repeat
        generateMipmaps: true
        mipFilter: Texture.Linear
    }
    Tile { id: stipple; source: "../brand/case-stipple.png" }
    Tile { id: paper; source: "../brand/case-paper.png" }
    Tile { id: fibre; source: "../brand/case-fibre.png" }
    Tile { id: fibreRough; source: "../brand/case-fibre-rough.png" }

    component Printed: PrincipledMaterial {
        metalness: 0
        specularAmount: 0.5
        // Plastic: the printed paper (its tooth) under the clear sleeve, smooth and glossy, the
        // sleeve's own faint orange peel. Card: the board's fibres through a satin varnish.
        normalMap: box.cardboard ? fibre : paper
        normalStrength: box.cardboard ? 0.45 : 0.22
        roughness: box.cardboard ? 1 : 0.5
        roughnessMap: box.cardboard ? fibreRough : null
        clearcoatAmount: box.cardboard ? 0.12 : 1.0
        clearcoatRoughnessAmount: box.cardboard ? 0.45 : 0.05
        clearcoatNormalMap: box.cardboard ? null : stipple
        clearcoatNormalStrength: 0.06
    }
    component Mirror: CustomMaterial {
        property TextureInput map: TextureInput { texture: frontTex }
        property real useMap: 1
        property color tint: box.cardboard ? box.capColor : box.plastic
        property real floorY: box.floorY
        property real reach: box.mh * 0.55
        property real strength: 0.3
        shadingMode: CustomMaterial.Unshaded
        // Mirrored: its winding turned over.
        cullMode: Material.FrontFaceCulling
        sourceBlend: CustomMaterial.One
        destinationBlend: CustomMaterial.OneMinusSrcAlpha
        vertexShader: "case-mirror.vert"
        fragmentShader: "case-mirror.frag"
    }
    // The case (or, mirrored, its reflection), turned and lifted.
    component Body: Node {
        id: body
        property bool mirrored: false
        y: box.lift
        eulerRotation: Qt.vector3d(box.pitch, -box.yaw, 0)
        Model {
            visible: !body.mirrored
            geometry: mesh
            materials: [
                Printed { baseColorMap: frontTex },
                Printed { baseColorMap: backTex },
                Printed { baseColorMap: spineTex },
                // The shell: moulded plastic and its stippled matte skin; or the box's card.
                PrincipledMaterial {
                    baseColor: box.cardboard ? box.capColor : box.plastic
                    normalMap: box.cardboard ? fibre : stipple
                    normalStrength: box.cardboard ? 0.45 : 0.6
                    roughness: box.cardboard ? 1 : 0.55
                    roughnessMap: box.cardboard ? fibreRough : null
                    specularAmount: 0.6
                }
            ]
        }
        Model {
            visible: body.mirrored
            geometry: mesh
            materials: [
                Mirror {},
                Mirror { map: TextureInput { texture: backTex } },
                Mirror { map: TextureInput { texture: spineTex } },
                Mirror { useMap: 0 }
            ]
        }
    }

    // ---------- the scene ----------
    readonly property real fov: 26
    // The camera's distance putting the case boxH tall on screen.
    readonly property real camZ: (mh / 2) / Math.tan(fov * Math.PI / 360) * Math.max(1, height) / Math.max(1, boxH)
    // The floor: just under the case's lowest point when it stands upright.
    readonly property real floorY: -Math.max(mh, mw) * 0.5 - 3
    // The case raised in the view so its reflection has room below: its base at 74 % of the height.
    readonly property real raise: (0.26 * height - boxH / 2) * mh / Math.max(1, boxH)

    View3D {
        anchors.fill: parent
        environment: SceneEnvironment {
            backgroundMode: SceneEnvironment.Transparent
            antialiasingMode: SceneEnvironment.MSAA
            antialiasingQuality: SceneEnvironment.VeryHigh
            lightProbe: Texture { source: "../brand/studio.ktx" }
            probeExposure: 1.0
            probeOrientation: Qt.vector3d(0, 190, 0)
            tonemapMode: SceneEnvironment.TonemapModeLinear
            specularAAEnabled: true
        }
        PerspectiveCamera {
            // A little above, looking down at the case.
            position: Qt.vector3d(0, box.camZ * 0.07 + box.raise, box.camZ)
            eulerRotation.x: -4
            fieldOfView: box.fov
            clipNear: 10
            clipFar: box.camZ * 4
        }
        // Key: a large soft light, upper front. Rim: behind, on the right, drawing the edges.
        DirectionalLight { eulerRotation: Qt.vector3d(-30, 30, 0); brightness: 1.5; color: "#fff6ec" }
        DirectionalLight { eulerRotation: Qt.vector3d(-10, 150, 0); brightness: 1.4; color: "#dfe8ff" }
        Body {}
        // Its reflection: the whole case mirrored about the floor.
        Node {
            y: box.floorY
            scale.y: -1
            Node { y: -box.floorY; Body { mirrored: true } }
        }
    }
}
