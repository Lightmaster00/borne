pragma ComponentBehavior: Bound
// A game's case as a real 3D object (Qt Quick 3D), made as its console's (Cases.build): a moulded
// case and its printed insert, a CD's clear case, or a folded box. Rounded edges and corners
// (RoundedBox.js) at the real case's size (Cases.js, millimetres; the front's proportions the cover
// scan's), its pictures printed on it and wrapping round the edges: the front the cover scan (else
// RomM's cover), the back its back scan, the spine its spine scan (else the case's colour with the
// game's logo or name), the top, bottom and opening side the moulded plastic (a cardboard box: its
// card).
// Its surfaces are lightly textured (brand/case-*.png, scripts/brand/case-textures.py): a plastic case
// the paper's tooth under its clear, glossy sleeve and the stippled matte skin of its shell; a
// cardboard box the board's fibres under a satin varnish. Lit as in a studio: a soft box, a strip
// light and a warm kicker (brand/studio.ktx, baked ahead: scripts/brand/studio-probe.py) and two
// lights.
// open (the Konami code on the game's page) opens it: a plastic case like a book, its disc or
// cartridge rising from the tray; a cardboard box's top flap, its cartridge sliding out (Cases.media;
// the core's picture of the cartridge or disc, "physical", else the cover as its label).
// Same use as Box3D: yaw / pitch turn it (degrees), boxH its greatest height on screen; lift raises
// it (millimetres), floating. The whole case always fits the view, open or closed.
import QtQuick
import QtQuick3D
import QtQuick3D.Helpers
import "Cases.js" as Cases
import "RoundedBox.js" as RB
import Borne.Theme

Item {
    id: box
    property Theme theme
    property var game: null
    property real yaw: -20
    property real pitch: 5
    property real boxH: 440
    property real lift: 0
    property bool open: false

    function has(k) { return !!(game && game.art_kinds && game.art_kinds.indexOf("," + k + ",") >= 0) }
    readonly property string slug: game ? game.platform_slug : ""
    readonly property var kind: Cases.of(slug)
    readonly property var media: Cases.media(slug)
    readonly property bool cardboard: Cases.cardboard(slug)
    // How it is made: a folded box, a CD's clear jewel case, or a moulded case (Cases.build).
    readonly property string make: Cases.build(slug)
    readonly property bool jewel: make === "jewel"
    readonly property bool isDisc: media.kind === "disc"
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
    readonly property real radius: cardboard ? 0.9 : jewel ? 0.9 : Math.min(2.8, md * 0.22)
    // What shows of the moulded case round its insert: at the opening side, at the top and bottom.
    readonly property real lipX: jewel ? 2.2 : 3
    readonly property real lipY: jewel ? 1.8 : 2.2
    readonly property color plastic: kind.color || "#141416"
    // The moulded plastic; a CD case: the dark tray seen through its clear edges.
    readonly property color shellColor: jewel ? "#2b2d33" : plastic
    readonly property color tintLight: Qt.lighter(Cases.tint(slug), 1.5)
    readonly property color capColor: game && game.spine_color ? game.spine_color : plastic
    readonly property string frontUrl: has("front") ? game.art + "front" : game && game.cover ? game.cover : ""
    readonly property string backUrl: has("back") ? game.art + "back" : ""
    readonly property string sideUrl: has("side") ? game.art + "side" : ""
    readonly property string physicalUrl: has("physical") ? game.art + "physical" : ""
    readonly property bool sideLying: has("side") && game.side_ar > 1
    // Drawn at the screen's own pixels (the scene is laid out for 1080 lines, then enlarged: on a
    // 4K screen the case was drawn at a quarter of them), and finer still, then reduced: its edges
    // and the small print of its spine stay clean. Open, over the whole page: the screen's pixels.
    readonly property real density: theme ? Math.max(1, theme.density) : 1
    readonly property real sharp: density * (openT > 0 || open ? 1 : density < 1.5 ? 2 : 1.4)
    // The closed case's size on screen: its height by its proportions (Cases.fair).
    readonly property real shownH: Math.min(boxH, Math.max(1, height) * 0.92) * Cases.fair(ar)
    readonly property real shownW: shownH * ar
    // Its pictures at the screen's pixels, 1024 to 2048 px tall: one size for a screen, whatever the
    // page's layout is doing (each change of it had every picture read again).
    readonly property int texH: Math.max(1024, Math.min(2048, Math.round(600 * density * (density < 1.5 ? 2 : 1.4))))

    // ---------- the contents: a disc, or a cartridge at its picture's proportions ----------
    readonly property real physAr: physImg.status === Image.Ready && physImg.implicitHeight > 0 ? physImg.implicitWidth / physImg.implicitHeight : 0
    readonly property real cartW: !isDisc && physAr > 0 ? Math.sqrt(media.w * media.h * physAr) : (media.w || 0)
    readonly property real cartH: !isDisc && physAr > 0 ? Math.sqrt(media.w * media.h / physAr) : (media.h || 0)
    // A disc fits its case (a jewel case's or a mini disc's), a cartridge too.
    readonly property real discD: Math.min(media.d || 120, mw - 8, mh - 8)
    // A small card (Switch, DS) is shown larger, to be seen: at least 45 % of the case's height.
    readonly property real contentScale: isDisc ? 1 : Math.min(Math.max(1, 0.45 * mh / Math.max(1, cartH)), (mw - 10) / Math.max(1, cartW), (cardboard ? 1.6 * mh : mh - 10) / Math.max(1, cartH))

    // ---------- the opening ----------
    // 0 closed, 1 open, in steps: the case comes round to face you (tFace), its lid swings open
    // past its stop and settles back on it (tLid), what it holds rises from the tray, a little
    // jump as it leaves its hub (tOut), then comes up close (tShow). Closing plays it backwards.
    property real openT: 0
    property bool animate: true
    Behavior on openT { enabled: box.animate; NumberAnimation { duration: 3200 * (box.theme ? box.theme.motion : 1); easing.type: Easing.Linear } }
    onOpenChanged: { if (open) buildOpen(); openT = open ? 1 : 0 }
    function phase(t, a, b) { const x = Math.max(0, Math.min(1, (t - a) / (b - a))); return x * x * (3 - 2 * x) }
    // Out past 1, then back: a lid that swings open against its stop.
    function settle(t, a, b) {
        const x = Math.max(0, Math.min(1, (t - a) / (b - a))), c = 1.4
        return 1 + (c + 1) * Math.pow(x - 1, 3) + c * Math.pow(x - 1, 2)
    }
    readonly property real tFace: phase(openT, 0, 0.18)
    readonly property real tLid: Math.min(1.08, settle(openT, 0.12, 0.48))
    readonly property real tOut: phase(openT, 0.42, 0.68)
    // Its little jump off the hub (a disc) or out of its slot (a cartridge).
    readonly property real pop: Math.sin(phase(openT, 0.42, 0.52) * Math.PI) * 3
    // Then what it holds comes up close, large, and the player turns it every way (showYaw,
    // showPitch: the stick, W A S D or the arrows on the game's page); the case sinks away.
    readonly property real tShow: phase(openT, 0.66, 1)
    property real showYaw: 0
    property real showPitch: 0
    // The case turns to face you as it opens.
    // Turned over (LB / RB on the game's page): its back, the right way up.
    property bool turned: false
    property real flip: turned ? 180 : 0
    Behavior on flip { NumberAnimation { duration: 900 * (box.theme ? box.theme.motion : 1); easing.type: Easing.InOutCubic } }
    readonly property real shownYaw: yaw * (1 - 0.8 * tFace) + flip * (1 - tFace)
    readonly property real shownPitch: pitch + 6 * tFace
    // Something keeps turning once out: the disc, slowly.
    property real spin
    NumberAnimation on spin { from: 0; to: 360; duration: 9000; loops: Animation.Infinite; running: box.open && box.isDisc && box.visible }

    component Fold: Rectangle { gradient: Gradient { GradientStop { position: 0; color: Qt.rgba(0, 0, 0, 0.34) } GradientStop { position: 1; color: "transparent" } } }
    // A printed box: the board bends away at its folds, the print darker along them.
    component Folds: Item {
        anchors.fill: parent
        visible: box.cardboard
        readonly property real t: height * 0.014
        Fold { width: parent.width; height: parent.t }
        Fold { width: parent.width; height: parent.t; anchors.bottom: parent.bottom; rotation: 180 }
        Fold { width: parent.height; height: parent.t; x: (parent.t - parent.height) / 2; y: (parent.height - parent.t) / 2; rotation: -90 }
        Fold { width: parent.height; height: parent.t; x: parent.width - (parent.t + parent.height) / 2; y: (parent.height - parent.t) / 2; rotation: 90 }
    }

    // ---------- the pictures printed on it: drawn off screen by Qt Quick, used as textures ----------
    property Item frontPrint: Rectangle {
        width: Math.round(box.texH * box.mw / box.mh); height: box.texH
        color: box.game && box.theme ? box.theme.tone(box.game.hue) : "#333"
        // No cover: the one Borne draws.
        BareCover { anchors.fill: parent; visible: box.frontUrl === "" || frontImg.status === Image.Error; theme: box.theme; game: box.game }
        Image { id: frontImg; retainWhileLoading: true; anchors.fill: parent; source: box.frontUrl; fillMode: Image.Stretch; asynchronous: true; sourceSize.height: box.texH }
        Folds {}
    }
    property Item backPrint: Rectangle {
        width: box.frontPrint.width; height: box.texH
        color: box.cardboard ? box.capColor : box.plastic
        Image { anchors.fill: parent; retainWhileLoading: true; source: box.backUrl; fillMode: Image.Stretch; asynchronous: true; sourceSize.height: box.texH }
        Folds {}
    }
    property Item spinePrint: Rectangle {
        id: spineRect
        // Narrower than the front's scale: the spine is seen at a slant, its title would break up.
        readonly property real full: Math.max(48, Math.round(box.texH * box.md / box.mh))
        width: Math.round(full * 0.6); height: box.texH
        color: box.capColor
        clip: true
        readonly property bool plain: box.sideUrl === "" || sImg.status === Image.Error
        Item {
            width: spineRect.full; height: parent.height
            transform: Scale { xScale: spineRect.width / spineRect.full }
            Image {
                id: sImg
                anchors.centerIn: parent
                width: box.sideLying ? parent.height : parent.width
                height: box.sideLying ? parent.width : parent.height
                rotation: box.sideLying ? 90 : 0
                source: box.sideUrl
                retainWhileLoading: true
                mipmap: true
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
    }
    // The disc's label or the cartridge's face: the core's picture of it, else the cover.
    property Item mediaPrint: Rectangle {
        width: 1024
        height: box.isDisc ? 1024 : Math.round(1024 * box.cartH / Math.max(1, box.cartW))
        color: box.isDisc ? "#e9e9ec" : box.media.color || "#555"
        // A disc: its picture, else the cover printed on it (the round disc keeps the circle of
        // it; the mesh leaves its centre clear).
        Item {
            visible: box.isDisc && physImg.status !== Image.Ready
            anchors.fill: parent
            Image {
                id: discArt
                anchors.fill: parent
                source: box.isDisc ? box.frontUrl : ""
                // Its top, where the title is, a little down from the disc's edge.
                fillMode: Image.PreserveAspectCrop
                verticalAlignment: Image.AlignTop
                asynchronous: true
                sourceSize.width: 1024
            }
        }
        Image { id: physImg; anchors.fill: parent; source: box.physicalUrl; fillMode: Image.Stretch; asynchronous: true; sourceSize.width: 1024 }
    }

    // A cartridge without its picture: its label, the cover, framed in white like a printed sticker.
    readonly property bool hasPhysical: physImg.status === Image.Ready
    readonly property var labelBox: media.label || [0.1, 0.08, 0.8, 0.6]
    readonly property real labelW: cartW * labelBox[2]
    readonly property real labelH: cartH * labelBox[3]
    property Item labelPrint: Rectangle {
        width: 1024
        height: Math.round(1024 * box.labelH / Math.max(1, box.labelW))
        color: "#f4f2ee"
        Image {
            anchors { fill: parent; margins: parent.width * 0.035 }
            source: !box.isDisc ? box.frontUrl : ""
            // A cover is taller than a label: keep its top, where the title is.
            fillMode: Image.PreserveAspectCrop
            verticalAlignment: Image.AlignTop
            asynchronous: true
            sourceSize.width: 1024
        }
    }

    // ---------- meshes ----------
    function fill(m, subs, data) {
        m.positions = data.positions; m.normals = data.normals; m.uv0s = data.uv0s; m.uv1s = data.uv1s; m.indexes = data.indexes
        for (let g = 0; g < 4; g++) { subs[g].offset = data.groups[g][0]; subs[g].count = data.groups[g][1] }
    }
    // What the closed case shows, as soon as its size is known; what only an open one shows (its
    // two halves' prints, what it holds), when it opens. Each made once for a size.
    property string closedKey: ""
    property string openKey: ""
    function buildClosed() {
        if (!game) return
        const w = mw, h = mh, d = md, r = radius
        const key = [w, h, d, r, make].join()
        if (key === closedKey) return
        closedKey = key
        openKey = ""
        if (cardboard) { fill(whole, [w0, w1, w2, w3], RB.build(w, h, d, r)); return }
        // The two halves of the case, a hair apart: the groove that runs round it.
        const hd = d / 2 - 0.22, half = RB.build(w, h, hd, Math.min(r, hd / 2 - 0.05))
        fill(half1, [a0, a1, a2, a3], half)
        fill(half2, [b0, b1, b2, b3], half)
        fill(insert, [i0, i1, i2, i3], RB.wrap(w, h, d, r, { mx: lipX, my: lipY, off: 0.16 }))
        fill(seamMesh, [e0, e1, e2, e3], RB.wrap(w, h, d, r, { mx: lipX - 0.45, my: lipY - 0.45, off: 0.07 }))
        fill(sleeveMesh, [v0, v1, v2, v3], RB.wrap(w, h, d, r, { mx: lipX - 0.8, my: lipY - 0.8, off: 0.4 }))
        // A CD case's clear plastic, all round its dark tray.
        if (jewel) fill(clearMesh, [k0, k1, k2, k3], RB.build(w + 4, h + 4, d + 2, 1.4))
    }
    function buildOpen() {
        buildClosed()
        const w = mw, h = mh, d = md, r = radius
        const key = [w, h, d, make, isDisc, discD, cartW, cartH, labelW, labelH].join()
        if (key === openKey) return
        openKey = key
        if (cardboard) {
            fill(half1, [a0, a1, a2, a3], RB.build(w, h, d, r, { noTop: true }))
            fill(half2, [b0, b1, b2, b3], RB.build(w, 1.2, d, 0.5))
        } else {
            fill(insertTray, [t0, t1, t2, t3], RB.wrap(w, h, d, r, { mx: lipX, my: lipY, off: 0.16, part: "tray" }))
            fill(insertLid, [d0, d1, d2, d3], RB.wrap(w, h, d, r, { mx: lipX, my: lipY, off: 0.16, part: "lid" }))
        }
        if (isDisc) {
            fill(content, [c0, c1, c2, c3], RB.disc(discD / 2, 7.5, 1.2, discD * 0.14))
            // The tray's hub: a ring of teeth that holds the disc; round it, the disc's seat.
            fill(hubMesh, [h0, h1, h2, h3], RB.disc(8.6, 6.4, 4, 6.5))
            fill(seatMesh, [s0, s1, s2, s3], RB.disc(discD / 2 + 2.5, discD / 2 + 1.2, 1.6, discD / 2 + 1.25))
        } else {
            fill(content, [c0, c1, c2, c3], RB.build(cartW, cartH, media.d, Math.min(2.5, media.d * 0.3)))
            fill(labelMesh, [l0, l1, l2, l3], RB.build(labelW, labelH, 0.5, Math.min(1.5, labelW * 0.04)))
        }
    }
    Timer { id: rebuild; interval: 0; onTriggered: box.open || box.openT > 0 ? box.buildOpen() : box.buildClosed() }
    // Every size the meshes are made from; their functions do nothing when it did not change.
    readonly property string sizes: [mw, mh, md, radius, make, isDisc, discD, cartW, cartH, labelW, labelH].join()
    onSizesChanged: rebuild.restart()
    onGameChanged: rebuild.restart()
    Component.onCompleted: buildClosed()

    // Another game: hidden until its cover is read, then shown at once, whole (its drawn cover, or
    // the last game's, flashed first).
    readonly property int gameId: game ? game.rom_id : -1
    property bool shown: false
    onGameIdChanged: { shown = false; settled.restart() }
    readonly property bool frontDone: frontUrl === "" || frontImg.status === Image.Ready || frontImg.status === Image.Error
    // A moment first: the cover's address and its status change one after the other.
    Timer { id: settled; interval: 60; running: true; onTriggered: if (box.frontDone) box.shown = true }
    onFrontDoneChanged: if (frontDone && !shown) settled.restart()
    // A cover that never comes: the case all the same.
    Timer { interval: 2500; running: !box.shown; onTriggered: box.shown = true }

    // A plastic case's printed insert: whole, or its two halves (the case open); the thin dark seam
    // round it, where the sleeve presses it on the plastic.
    ProceduralMesh { id: insert; subsets: [ProceduralMeshSubset { id: i0 }, ProceduralMeshSubset { id: i1 }, ProceduralMeshSubset { id: i2 }, ProceduralMeshSubset { id: i3 }] }
    ProceduralMesh { id: insertTray; subsets: [ProceduralMeshSubset { id: t0 }, ProceduralMeshSubset { id: t1 }, ProceduralMeshSubset { id: t2 }, ProceduralMeshSubset { id: t3 }] }
    ProceduralMesh { id: insertLid; subsets: [ProceduralMeshSubset { id: d0 }, ProceduralMeshSubset { id: d1 }, ProceduralMeshSubset { id: d2 }, ProceduralMeshSubset { id: d3 }] }
    ProceduralMesh { id: sleeveMesh; subsets: [ProceduralMeshSubset { id: v0 }, ProceduralMeshSubset { id: v1 }, ProceduralMeshSubset { id: v2 }, ProceduralMeshSubset { id: v3 }] }
    ProceduralMesh { id: clearMesh; subsets: [ProceduralMeshSubset { id: k0 }, ProceduralMeshSubset { id: k1 }, ProceduralMeshSubset { id: k2 }, ProceduralMeshSubset { id: k3 }] }
    ProceduralMesh { id: seamMesh; subsets: [ProceduralMeshSubset { id: e0 }, ProceduralMeshSubset { id: e1 }, ProceduralMeshSubset { id: e2 }, ProceduralMeshSubset { id: e3 }] }

    // The closed case in one piece; open, its two halves (a plastic case's tray and lid, a box's
    // body and top flap); and what it holds.
    ProceduralMesh { id: whole; subsets: [ProceduralMeshSubset { id: w0 }, ProceduralMeshSubset { id: w1 }, ProceduralMeshSubset { id: w2 }, ProceduralMeshSubset { id: w3 }] }
    ProceduralMesh { id: half1; subsets: [ProceduralMeshSubset { id: a0 }, ProceduralMeshSubset { id: a1 }, ProceduralMeshSubset { id: a2 }, ProceduralMeshSubset { id: a3 }] }
    ProceduralMesh { id: half2; subsets: [ProceduralMeshSubset { id: b0 }, ProceduralMeshSubset { id: b1 }, ProceduralMeshSubset { id: b2 }, ProceduralMeshSubset { id: b3 }] }
    ProceduralMesh { id: content; subsets: [ProceduralMeshSubset { id: c0 }, ProceduralMeshSubset { id: c1 }, ProceduralMeshSubset { id: c2 }, ProceduralMeshSubset { id: c3 }] }
    ProceduralMesh { id: labelMesh; subsets: [ProceduralMeshSubset { id: l0 }, ProceduralMeshSubset { id: l1 }, ProceduralMeshSubset { id: l2 }, ProceduralMeshSubset { id: l3 }] }
    ProceduralMesh { id: hubMesh; subsets: [ProceduralMeshSubset { id: h0 }, ProceduralMeshSubset { id: h1 }, ProceduralMeshSubset { id: h2 }, ProceduralMeshSubset { id: h3 }] }
    ProceduralMesh { id: seatMesh; subsets: [ProceduralMeshSubset { id: s0 }, ProceduralMeshSubset { id: s1 }, ProceduralMeshSubset { id: s2 }, ProceduralMeshSubset { id: s3 }] }

    // ---------- textures and materials ----------
    Texture { id: frontTex; tilingModeHorizontal: Texture.ClampToEdge; tilingModeVertical: Texture.ClampToEdge; sourceItem: box.frontPrint; generateMipmaps: true; mipFilter: Texture.Linear }
    Texture { id: backTex; tilingModeHorizontal: Texture.ClampToEdge; tilingModeVertical: Texture.ClampToEdge; sourceItem: box.backPrint; generateMipmaps: true; mipFilter: Texture.Linear }
    Texture { id: spineTex; tilingModeHorizontal: Texture.ClampToEdge; tilingModeVertical: Texture.ClampToEdge; sourceItem: box.spinePrint; generateMipmaps: true; mipFilter: Texture.Linear }
    Texture { id: mediaTex; tilingModeHorizontal: Texture.ClampToEdge; tilingModeVertical: Texture.ClampToEdge; sourceItem: box.mediaPrint; generateMipmaps: true; mipFilter: Texture.Linear }
    Texture { id: labelTex; tilingModeHorizontal: Texture.ClampToEdge; tilingModeVertical: Texture.ClampToEdge; sourceItem: box.labelPrint; generateMipmaps: true; mipFilter: Texture.Linear }
    Texture { id: dataTex; source: "../brand/disc-data.png"; generateMipmaps: true; mipFilter: Texture.Linear }
    component Tile: Texture {
        indexUV: 1
        tilingModeHorizontal: Texture.Repeat
        tilingModeVertical: Texture.Repeat
        generateMipmaps: true
        mipFilter: Texture.Linear
    }
    // The light on the sleeve: it slides across as the case turns, as a window's would.
    Texture {
        id: glareTex
        source: "../brand/case-glare.png"
        scaleU: 0.5
        positionU: Math.max(0, Math.min(0.5, 0.2 + (box.shownYaw + 20) / 110 + (box.shownPitch - 5) / 220 + box.lift * 0.012))
        tilingModeHorizontal: Texture.ClampToEdge
        tilingModeVertical: Texture.ClampToEdge
        generateMipmaps: true
        mipFilter: Texture.Linear
    }
    Texture { id: shadowTex; source: "../brand/case-shadow.png"; generateMipmaps: true; mipFilter: Texture.Linear }
    Tile { id: stipple; source: "../brand/case-stipple.png" }
    Tile { id: paper; source: "../brand/case-paper.png" }
    Tile { id: fibre; source: "../brand/case-fibre.png" }

    component Printed: PrincipledMaterial {
        metalness: 0
        specularAmount: 0.1
        // Plastic: the printed paper (a faint tooth) under the clear sleeve; card: the board's
        // fibres, barely. Hardly any sheen: at the rounded edges a sheen lit up in a pale line.
        normalMap: box.cardboard ? fibre : paper
        // So little that the print stays clean: stronger, it read as a poor picture's noise.
        normalStrength: box.cardboard ? 0.02 : 0.012
        roughness: box.cardboard ? 0.62 : 0.5
        // The clear sleeve (a CD case's lid, glossier): the studio's soft lights slide over it as
        // the case turns. A box: a thin satin varnish.
        clearcoatAmount: box.cardboard ? 0.14 : 0.16
        clearcoatRoughnessAmount: box.cardboard ? 0.45 : 0.3
    }
    // The spine: a step darker than the front, so the case reads as a volume.
    component PrintedSpine: Printed { baseColor: "#c4c4c8"; clearcoatAmount: 0; specularAmount: 0 }
    component Glare: PrincipledMaterial {
        lighting: PrincipledMaterial.NoLighting
        alphaMode: PrincipledMaterial.Blend
        baseColorMap: glareTex
        opacity: box.jewel ? 0.3 : 0.17
    }
    component Unseen: PrincipledMaterial { lighting: PrincipledMaterial.NoLighting; alphaMode: PrincipledMaterial.Blend; opacity: 0 }
    // Clear, moulded: seen by the light it catches, more at a slant.
    component Clear: PrincipledMaterial {
        baseColor: "#e6edf6"
        opacity: 0.34
        alphaMode: PrincipledMaterial.Blend
        roughness: 0.12
        specularAmount: 1
    }
    component Seam: PrincipledMaterial { baseColor: Qt.darker(box.shellColor, 2.2); roughness: 0.9; specularAmount: 0 }
    // The shell: moulded plastic and its stippled matte skin; or the box's card.
    // Matte, without a sheen: its rounded edges never light up in a pale line round the print.
    component Shell: PrincipledMaterial {
        // Card: a shade under its print, or its top edge shows as a pale line.
        baseColor: box.cardboard ? Qt.darker(box.capColor, 1.7) : box.shellColor
        normalMap: box.cardboard ? fibre : stipple
        normalStrength: box.cardboard ? 0.1 : 0.08
        roughness: box.cardboard ? 0.85 : 0.42
        specularAmount: box.cardboard ? 0 : 0.5
    }
    // Inside: the case's moulded tray (a shade darker), or the box's raw grey board.
    component Inside: PrincipledMaterial {
        baseColor: box.cardboard ? "#8a8073" : Qt.darker(box.plastic, 1.25)
        normalMap: box.cardboard ? fibre : stipple
        normalStrength: 0.1
        roughness: box.cardboard ? 0.95 : 0.5
        cullMode: Material.NoCulling
    }

    // ---------- the scene ----------
    readonly property real fov: 26
    readonly property real tanHalf: Math.tan(fov * Math.PI / 360)
    // What is shown, in millimetres, and where its middle is: the closed case turned; open, a
    // plastic case as wide as two (its lid to the left), a box with its cartridge above it.
    // The camera stays put while the case turns, floats or is turned over (no zoom): it fits the
    // case at its widest turn (the stick's 30° more than at rest). Only opening it (the code)
    // draws the camera back, to fit the open case.
    readonly property real maxYaw: Math.min(80, Math.abs(yaw) + 30) * Math.PI / 180
    readonly property real closedW: Math.max(mw * Math.cos(maxYaw) + md * Math.sin(maxYaw), mw + md * 0.2)
    readonly property real rise: cardboard && !isDisc ? (cartH * contentScale + 14) * tOut : 0
    readonly property real closedH: mh * 1.04 + 10
    readonly property real openW: cardboard ? closedW : mw * 2.1 + md
    readonly property real openH: cardboard ? closedH + cartH * contentScale + 14 : closedH
    readonly property real centreX: cardboard ? 0 : mw * 0.52 * Math.min(1, tLid)
    readonly property real centreY: rise / 2
    function fit(w, h) {
        const H = Math.max(1, height), W = Math.max(1, width)
        const tH = shownH, tW = W * 0.94
        return Math.max(h / 2 * H / tH, w / 2 * H / tW) / tanHalf + md
    }
    readonly property real camZ: {
        const closed = fit(closedW, closedH)
        return closed + (Math.max(closed, fit(openW, openH)) - closed) * Math.max(Math.min(1, tLid), tOut)
    }

    View3D {
        anchors.fill: parent
        opacity: box.shown ? 1 : 0
        Behavior on opacity { enabled: box.shown; NumberAnimation { duration: 220 } }
        explicitTextureWidth: Math.min(4096, Math.ceil(width * box.sharp))
        explicitTextureHeight: Math.min(4096, Math.ceil(height * box.sharp))
        environment: SceneEnvironment {
            backgroundMode: SceneEnvironment.Transparent
            antialiasingMode: SceneEnvironment.MSAA
            // Two samples, not four: a case's edges are straight lines, and four cost twice the
            // fill rate for little to see (the 4096 cap above bounds the rest).
            antialiasingQuality: SceneEnvironment.Medium
            lightProbe: Texture { source: "../brand/studio.ktx" }
            probeExposure: 0.55
            probeOrientation: Qt.vector3d(0, 190, 0)
            tonemapMode: SceneEnvironment.TonemapModeLinear
            specularAAEnabled: true
        }
        PerspectiveCamera {
            position: Qt.vector3d(box.centreX, box.centreY, box.camZ)
            fieldOfView: box.fov
            clipNear: 10
            clipFar: box.camZ * 4
        }
        // Key: a large soft light, upper front. Rim: behind, on the right, drawing the edges.
        DirectionalLight { eulerRotation: Qt.vector3d(-30, 30, 0); brightness: 1.0; color: "#fff9f4" }
        DirectionalLight { eulerRotation: Qt.vector3d(-10, 150, 0); brightness: 0.3; color: "#eef2ff" }
        // The console's colour, that of the screen's frame, from the right: it colours the spine and the shell's edges, never
        // the front.
        DirectionalLight { eulerRotation: Qt.vector3d(-14, 76, 0); brightness: 0.55; color: box.tintLight }

        // Its shadow, under it, softer as it floats up.
        Model {
            visible: box.openT === 0
            source: "#Rectangle"
            y: -box.mh / 2 - 7
            eulerRotation: Qt.vector3d(-90, box.shownYaw, 0)
            scale: Qt.vector3d(box.mw * 1.35 / 100, (box.md * 2 + 50) / 100, 1)
            opacity: 0.75 - Math.min(0.35, Math.abs(box.lift) * 0.04)
            materials: PrincipledMaterial { lighting: PrincipledMaterial.NoLighting; alphaMode: PrincipledMaterial.Blend; baseColorMap: shadowTex }
        }

        Node {
            id: rig
            y: box.lift - box.mh * 2.6 * box.tShow
            visible: box.tShow < 0.999
            z: -box.mh * 1.5 * box.tShow
            eulerRotation: Qt.vector3d(box.shownPitch, box.shownYaw, 0)

            // Closed: one piece.
            Model {
                visible: box.openT === 0 && box.cardboard
                geometry: whole
                materials: [Printed { baseColorMap: frontTex }, Printed { baseColorMap: backTex }, PrintedSpine { baseColorMap: spineTex }, Shell {}]
            }
            // A box: its flaps' slits, along the top, the bottom and the side it opens by.
            Node {
                visible: box.openT === 0 && box.cardboard
                Repeater3D {
                    model: [{ x: 0, y: 1 }, { x: 0, y: -1 }, { x: -1, y: 0 }]
                    Model {
                        required property var modelData
                        source: "#Cube"
                        position: Qt.vector3d(modelData.x * box.mw / 2, modelData.y * box.mh / 2, box.md / 2 - 1.5)
                        scale: modelData.y !== 0 ? Qt.vector3d((box.mw - 3) / 100, 0.0008, 0.004) : Qt.vector3d(0.0008, (box.mh - 3) / 100, 0.004)
                        materials: PrincipledMaterial { baseColor: Qt.darker(box.capColor, 2.6); roughness: 1; specularAmount: 0 }
                    }
                }
            }
            // A plastic case: its insert whole while it is closed, and the seam round it.
            Model {
                visible: box.openT === 0 && !box.cardboard
                geometry: insert
                materials: [Printed { baseColorMap: frontTex }, Printed { baseColorMap: backTex }, PrintedSpine { baseColorMap: spineTex }, Shell {}]
            }
            Model { visible: box.openT === 0 && box.jewel; geometry: clearMesh; materials: [Clear { opacity: 0.09 }, Clear { opacity: 0.09 }, Clear { opacity: 0.09 }, Clear {}] }
            Model { visible: box.openT === 0 && !box.cardboard; geometry: sleeveMesh; materials: [Glare {}, Glare {}, Unseen {}, Unseen {}] }
            Model { visible: box.openT === 0 && !box.cardboard; geometry: seamMesh; materials: [Seam {}, Seam {}, Seam {}, Seam {}] }

            // ----- a plastic case: the tray behind, the lid hinged at the spine -----
            Node {
                visible: !box.cardboard
                Model {
                    z: -box.md / 4
                    geometry: half1
                    materials: [Inside {}, Shell {}, Shell {}, Shell {}]
                }
                Model {
                    visible: box.openT > 0
                    geometry: insertTray
                    materials: [Printed { baseColorMap: frontTex }, Printed { baseColorMap: backTex }, PrintedSpine { baseColorMap: spineTex }, Shell {}]
                }
                // The hinge: the spine's edge, halfway through the case.
                Node {
                    x: box.mw / 2; z: 0
                    eulerRotation.y: 165 * box.tLid
                    Model {
                        x: -box.mw / 2; z: box.md / 4
                        geometry: half2
                        materials: [Shell {}, Inside {}, Shell {}, Shell {}]
                    }
                    Model {
                        visible: box.openT > 0
                        x: -box.mw / 2
                        geometry: insertLid
                        materials: [Printed { baseColorMap: frontTex }, Printed { baseColorMap: backTex }, PrintedSpine { baseColorMap: spineTex }, Shell {}]
                    }
                    // Inside the lid: the cover's insert seen from behind (its paper), held by two
                    // clips by the hinge.
                    Model {
                        x: -box.mw / 2; z: -0.3
                        source: "#Rectangle"
                        eulerRotation.y: 180
                        scale: Qt.vector3d((box.mw - 9) / 100, (box.mh - 9) / 100, 1)
                        materials: PrincipledMaterial { baseColor: "#d8d4cc"; roughness: 0.9; specularAmount: 0.05; normalMap: paper; normalStrength: 0.06 }
                    }
                    Repeater3D {
                        model: 2
                        delegate: Model {
                            required property int index
                            source: "#Cube"
                            x: -9; y: (index ? 1 : -1) * box.mh * 0.3; z: -1
                            scale: Qt.vector3d(0.05, 0.14, 0.02)
                            materials: trayDetail
                        }
                    }
                }
                // Moulded in the tray: the hub's ring of teeth and the disc's seat round it; or a
                // cartridge's slot, a raised frame.
                Model { visible: box.isDisc && box.openT > 0; z: 2; geometry: hubMesh; materials: [trayDetail, trayDetail, trayDetail, trayDetail] }
                Model { visible: box.isDisc && box.openT > 0; z: 0.8; geometry: seatMesh; materials: [trayDetail, trayDetail, trayDetail, trayDetail] }
                Repeater3D {
                    model: box.isDisc && box.openT > 0 ? 12 : 0
                    delegate: Node {
                        required property int index
                        eulerRotation.z: index * 30
                        Model { source: "#Cube"; y: 6.9; z: 2.6; scale: Qt.vector3d(0.016, 0.025, 0.05); materials: trayDetail }
                    }
                }
                Model {
                    visible: !box.isDisc
                    source: "#Cube"; z: 0.4
                    scale: Qt.vector3d((box.cartW * box.contentScale + 5) / 100, (box.cartH * box.contentScale + 5) / 100, 0.012)
                    materials: trayDetail
                }
            }

            // ----- a cardboard box: open at the top, its flap hinged at the back -----
            Node {
                visible: box.openT > 0 && box.cardboard
                Model {
                    geometry: half1
                    materials: [Printed { baseColorMap: frontTex }, Printed { baseColorMap: backTex }, PrintedSpine { baseColorMap: spineTex }, Shell {}]
                }
                // The inside, seen through the opening.
                Model {
                    source: "#Cube"
                    y: -0.6
                    scale: Qt.vector3d((box.mw - 1.6) / 100, (box.mh - 1.4) / 100, (box.md - 1.6) / 100)
                    materials: PrincipledMaterial { baseColor: "#8a8073"; roughness: 0.95; cullMode: Material.FrontFaceCulling }
                }
                Node {
                    y: box.mh / 2; z: -box.md / 2
                    eulerRotation.x: -115 * box.tLid
                    Model {
                        y: 0.6; z: box.md / 2
                        geometry: half2
                        materials: [Shell {}, Shell {}, Shell {}, Shell {}]
                    }
                }
            }

            // ----- what it holds -----
            Contents {
                visible: box.openT > 0 && box.tShow < 0.5
                // A plastic case: off its hub (a little jump) and towards you; a box: out of its top.
                y: box.cardboard ? (-box.mh / 2 + box.cartH * box.contentScale / 2 + 2) * (1 - box.tOut) + (box.mh / 2 + box.cartH * box.contentScale / 2 + 10) * box.tOut
                                 : box.mh * 0.14 * box.tOut
                z: box.cardboard ? 0 : 3 + (box.isDisc ? 0.6 : box.media.d / 2) + box.pop + 45 * box.tOut
                eulerRotation: Qt.vector3d(box.cardboard ? 0 : -18 * box.tOut, box.cardboard ? 22 * box.tOut : 0, box.isDisc ? box.spin * box.tOut : 0)
            }
        }
        // What it holds, close and large, turned by the player: in front of the camera.
        Node {
            visible: box.tShow >= 0.5 && box.openT > 0
            readonly property real big: box.isDisc ? box.discD : Math.max(box.cartW, box.cartH) * box.contentScale
            // Its largest side 70 % of the view's height.
            readonly property real dist: big / 2 / box.tanHalf / 0.7
            position: Qt.vector3d(box.centreX, box.centreY, box.camZ - dist * (0.6 + 0.4 * box.tShow) - 200 * (1 - box.tShow))
            Contents { eulerRotation: Qt.vector3d(box.showPitch, box.showYaw, 0) }
        }
    }
    // ---------- what it holds ----------
    component Contents: Node {
        scale: Qt.vector3d(box.contentScale, box.contentScale, box.contentScale)
        // A disc: its label, its data side, its clear hub.
        Model {
            visible: box.isDisc
            geometry: content
            materials: [discTop, discData, discClear, discData]
        }
        // A cartridge: its moulded body (the core's picture of it over its front), else its
        // sticker, its grip ridges and its contacts.
        Model {
            visible: !box.isDisc
            geometry: content
            materials: box.hasPhysical ? [cartFace, cartShell, cartShell, cartShell] : [cartShell, cartShell, cartShell, cartShell]
        }
        Model {
            visible: !box.isDisc && !box.hasPhysical
            geometry: labelMesh
            x: (box.labelBox[0] + box.labelBox[2] / 2 - 0.5) * box.cartW
            y: (0.5 - box.labelBox[1] - box.labelBox[3] / 2) * box.cartH
            z: box.media.d / 2 + 0.15
            materials: [cartLabel, cartShell, cartShell, cartShell]
        }
        Repeater3D {
            model: !box.isDisc && !box.hasPhysical && box.media.ridges === "bottom" ? 6 : 0
            delegate: Model {
                required property int index
                source: "#Cube"
                y: -box.cartH / 2 + box.cartH * (0.07 + index * 0.04)
                z: box.media.d / 2 + 0.2
                scale: Qt.vector3d(box.cartW * 0.7 / 100, box.cartH * 0.012 / 100, 0.006)
                materials: cartRidge
            }
        }
        Repeater3D {
            model: !box.isDisc && !box.hasPhysical && box.media.ridges === "sides" ? 10 : 0
            delegate: Model {
                required property int index
                source: "#Cube"
                x: (index < 5 ? -1 : 1) * box.cartW * 0.46
                y: box.cartH * (0.2 - (index % 5) * 0.08)
                z: box.media.d / 2 + 0.2
                scale: Qt.vector3d(box.cartW * 0.035 / 100, box.cartH * 0.02 / 100, 0.006)
                materials: cartRidge
            }
        }
    }
    // A disc: its printed label; its data side, silver with a soft rainbow; its clear hub.
    PrincipledMaterial { id: discTop; baseColorMap: mediaTex; roughness: 0.45; metalness: 0; specularAmount: 0.25 }
    PrincipledMaterial { id: discData; baseColorMap: dataTex; metalness: 0.8; roughness: 0.2 }
    PrincipledMaterial { id: discClear; baseColor: "#e8ecf2"; opacity: 0.16; alphaMode: PrincipledMaterial.Blend; roughness: 0.1; specularAmount: 0.6; cullMode: Material.NoCulling }
    // A cartridge: its face (the picture of it), its moulded plastic, its sticker, its ridges.
    PrincipledMaterial { id: cartFace; baseColorMap: mediaTex; roughness: 0.5; normalMap: stipple; normalStrength: 0.08 }
    PrincipledMaterial { id: cartShell; baseColor: box.media.color || "#555"; normalMap: stipple; normalStrength: 0.1; roughness: 0.6; specularAmount: 0.2 }
    PrincipledMaterial { id: cartLabel; baseColorMap: labelTex; roughness: 0.55; specularAmount: 0.2; normalMap: paper; normalStrength: 0.15 }
    PrincipledMaterial { id: cartRidge; baseColor: Qt.darker(box.media.color || "#555", 1.15); roughness: 0.6; specularAmount: 0.15 }
    // The tray's moulded details, a shade lighter than its plastic.
    PrincipledMaterial { id: trayDetail; baseColor: Qt.lighter(box.plastic, 1.35); roughness: 0.55; specularAmount: 0.15 }
}
