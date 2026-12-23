pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Effects
import QtQuick.Pdf

// A game's manual, from RomM, read on screen with the controller (Main.openManual).
// A PDF shows one page at a time: left and right (or LB and RB) turn the pages, the triggers zoom,
// up and down move over a zoomed page. A text or Markdown manual scrolls: up and down, LB and RB
// by a screen. B closes.
Rectangle {
    id: viewer
    required property var theme
    property bool shown: false
    property string title: ""
    property string kind: ""      // "pdf", "markdown", "text"
    property url pdf: ""
    property string text: ""

    property int page: 0
    property real zoom: 1          // 1: the whole page fits the screen

    z: 72
    visible: shown
    anchors.fill: parent
    color: viewer.theme.bg
    WarmRoom { anchors.fill: parent; theme: viewer.theme; strength: 0.14 }

    function open(t, k, value) {
        title = t; kind = k; page = 0; zoom = 1
        pdf = k === "pdf" ? value : ""
        text = k === "pdf" ? "" : value
        flick.contentY = 0; flick.contentX = 0
        shown = true
    }
    function close() { shown = false; pdf = ""; text = "" }

    readonly property int pages: doc.pageCount
    // How far one press moves: a fifth of the screen; LB and RB in text: a screen.
    function scrollBy(dy) {
        flick.contentY = Math.max(0, Math.min(flick.contentHeight - flick.height, flick.contentY + dy))
    }
    function panBy(dx) {
        flick.contentX = Math.max(0, Math.min(flick.contentWidth - flick.width, flick.contentX + dx))
    }
    function turn(d) {
        const p = Math.max(0, Math.min(pages - 1, page + d))
        if (p === page) return false
        page = p; flick.contentY = 0; flick.contentX = 0
        return true
    }
    function setZoom(z) {
        zoom = Math.max(1, Math.min(4, z))
        flick.contentX = Math.max(0, (flick.contentWidth - flick.width) / 2)
    }

    // Returns true when the press was taken (Main plays the sound).
    function handle(a) {
        if (a === "b") { close(); return true }
        const step = flick.height / 5
        if (kind === "pdf") {
            if (a === "left" && zoom > 1 && flick.contentX > 0) panBy(-step)
            else if (a === "right" && zoom > 1 && flick.contentX < flick.contentWidth - flick.width) panBy(step)
            else if (a === "left" || a === "lb") turn(-1)
            else if (a === "right" || a === "rb") turn(1)
            else if (a === "rt") setZoom(zoom * 1.5)
            else if (a === "lt") setZoom(zoom / 1.5)
            else if (a === "up") { if (flick.contentY > 0) scrollBy(-step); else if (turn(-1)) flick.contentY = Math.max(0, flick.contentHeight - flick.height) }
            else if (a === "down") { if (flick.contentY < flick.contentHeight - flick.height - 1) scrollBy(step); else turn(1) }
            return true
        }
        if (a === "up") scrollBy(-step)
        else if (a === "down") scrollBy(step)
        else if (a === "lb") scrollBy(-flick.height * 0.9)
        else if (a === "rb") scrollBy(flick.height * 0.9)
        return true
    }

    PdfDocument {
        id: doc
        source: viewer.pdf
    }

    Text {
        id: heading
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 56 }
        elide: Text.ElideRight
        text: viewer.title
        color: viewer.theme.fg
        font { family: viewer.theme.displayFont; pixelSize: 30; weight: Font.ExtraBold }
    }
    Text {
        anchors { right: parent.right; rightMargin: 56; baseline: heading.baseline }
        visible: viewer.kind === "pdf" && viewer.pages > 0
        text: qsTr("Page %1 of %2").arg(viewer.page + 1).arg(viewer.pages)
        color: viewer.theme.fgMuted
        font { family: viewer.theme.fontFamily; pixelSize: 20 }
    }

    ScrollFade { id: textFade; theme: viewer.theme; view: flick }
    Flickable {
        id: flick
        layer.enabled: viewer.kind !== "pdf" && textFade.on
        layer.textureSize: viewer.theme ? viewer.theme.tex(width, height) : Qt.size(0, 0)
        layer.effect: MultiEffect { maskEnabled: true; maskSource: textFade; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
        anchors { left: parent.left; right: parent.right; top: heading.bottom; bottom: hints.top; topMargin: 24; bottomMargin: 24 }
        clip: true
        interactive: false
        contentWidth: viewer.kind === "pdf" ? Math.max(width, pageImage.width) : width
        contentHeight: viewer.kind === "pdf" ? Math.max(height, pageImage.height) : body.height
        Behavior on contentY { NumberAnimation { duration: 160; easing.type: Easing.OutCubic } }
        Behavior on contentX { NumberAnimation { duration: 160; easing.type: Easing.OutCubic } }

        // The page fits the screen at zoom 1; drawn at the size shown, so it stays sharp zoomed.
        // The paper: a PDF drawn without a ground of its own would be black on the dark room.
        Rectangle { visible: pageImage.visible && pageImage.status === Image.Ready; x: pageImage.x; y: pageImage.y; width: pageImage.width; height: pageImage.height; color: "white" }
        PdfPageImage {
            id: pageImage
            visible: viewer.kind === "pdf"
            document: viewer.kind === "pdf" && doc.status === PdfDocument.Ready ? doc : null
            currentFrame: viewer.page
            readonly property size natural: doc.status === PdfDocument.Ready ? doc.pagePointSize(viewer.page) : Qt.size(1, 1)
            readonly property real fit: Math.min(flick.width / Math.max(1, natural.width), flick.height / Math.max(1, natural.height))
            width: natural.width * fit * viewer.zoom
            height: natural.height * fit * viewer.zoom
            x: Math.max(0, (flick.width - width) / 2)
            sourceSize: Qt.size(width, height)
            fillMode: Image.PreserveAspectFit
            asynchronous: true
        }

        Text {
            id: body
            visible: viewer.kind !== "pdf"
            x: Math.max(56, (flick.width - width) / 2)
            width: Math.min(flick.width - 112, 1100)
            wrapMode: Text.Wrap
            textFormat: viewer.kind === "markdown" ? Text.MarkdownText : Text.PlainText
            text: viewer.text
            color: viewer.theme.fgSoft
            linkColor: viewer.theme.accentInk
            lineHeight: 1.25
            font { family: viewer.theme.fontFamily; pixelSize: 24 }
        }
    }

    Spinner {
        anchors.centerIn: flick
        size: 48
        visible: viewer.kind === "pdf" && (doc.status === PdfDocument.Loading || pageImage.status === Image.Loading)
    }
    Text {
        anchors.centerIn: flick
        visible: viewer.kind === "pdf" && doc.status === PdfDocument.Error
        text: qsTr("This manual cannot be opened.")
        color: viewer.theme.fgSoft
        font { family: viewer.theme.fontFamily; pixelSize: 24 }
    }

    HintBar {
        id: hints
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 40 }
        theme: viewer.theme
        hints: viewer.kind === "pdf"
               ? [["LB", qsTr("Previous page"), "lb"], ["RB", qsTr("Next page"), "rb"], ["RT", qsTr("Zoom in"), "rt"], ["LT", qsTr("Zoom out"), "lt"], ["B", qsTr("Close"), "b"]]
               : [["↕", qsTr("Scroll"), "down"], ["RB", qsTr("Next screen"), "rb"], ["B", qsTr("Close"), "b"]]
    }
}
