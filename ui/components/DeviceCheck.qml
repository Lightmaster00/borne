pragma ComponentBehavior: Bound
import QtQuick

// The guided device check (Settings → Help → Check this device): what a test cannot see on this
// machine, asked of the player one step at a time: a sound heard, the picture whole and sharp,
// each button and direction reaching Borne. Its answers go to the core (POST /api/v1/device-check)
// and into the diagnostic report.
//
// The buttons and directions steps take every press: they end once each is seen, or, when one
// does nothing, on any press repeated three times (the missing ones are then the problem).
Rectangle {
    id: check
    required property var win
    required property var sfx
    required property var toasts
    readonly property var theme: check.win.theme

    z: 69
    visible: check.win.overlay === "check"
    anchors.fill: parent
    color: Qt.rgba(0.02, 0.02, 0.03, 0.94)

    readonly property var buttons: ["a", "b", "x", "y", "lb", "rb", "lt", "rt", "select", "start", "l3", "r3"]
    readonly property var directions: ["up", "down", "left", "right"]
    readonly property var steps: [
        { id: "sound", kind: "ask", title: qsTr("Sound"),
          body: check.sfx.on ? qsTr("Borne plays a short sound. Did you hear it?") : qsTr("Borne's sounds are off (Settings → Screen and sound): this step is skipped."),
          again: qsTr("Play it again") },
        { id: "screen", kind: "ask", title: qsTr("The whole picture"),
          body: qsTr("Can you see the four corner marks, none cut by the edges of the screen?") },
        { id: "text", kind: "ask", title: qsTr("Sharp text"),
          body: qsTr("Are these lines sharp, down to the smallest, not blurred?") },
        { id: "buttons", kind: "press", title: qsTr("Every button"), keys: buttons,
          body: qsTr("Press each button once. One does nothing? Press any button three times in a row.") },
        { id: "directions", kind: "press", title: qsTr("Every direction"), keys: directions,
          body: qsTr("Push the stick, then the D-pad, in each direction. One does nothing? Press any button three times in a row.") }
    ]
    property int index: 0
    property var results: []
    property var seen: ({})
    property string last: ""
    property int repeats: 0
    property bool saved: false
    readonly property var step: index < steps.length ? steps[index] : null

    function open() {
        index = 0; results = []; saved = false
        check.win.overlay = "check"
        begin()
    }
    function begin() {
        seen = ({}); last = ""; repeats = 0
        if (!step) return
        if (step.id === "sound") {
            if (check.sfx.on) soundDelay.restart()
            else answer("skipped", qsTr("sounds off"))
        }
    }
    function answer(result, note) {
        results = results.concat([{ id: step.id, result: result, note: note || "" }])
        index++
        begin()
    }
    function missing() { return step.keys.filter(k => !seen[k]) }

    function handle(a) {
        if (!step) {
            if (a === "a" && !saved) {
                saved = true
                check.win.api("POST", "/api/v1/device-check", { steps: results }, function (r, err) {
                    if (err) { check.toasts.show(err, "error"); saved = false; return }
                    check.toasts.show(qsTr("Saved in the diagnostic report."), "ok")
                    check.win.overlay = "settings"
                })
            } else if (a === "b") check.win.overlay = "settings"
            return true
        }
        if (step.kind === "press") {
            repeats = a === last ? repeats + 1 : 1
            last = a
            if (step.keys.indexOf(a) >= 0 && !seen[a]) {
                const s = Object.assign({}, seen); s[a] = true; seen = s
                check.sfx.play("move")
            }
            if (missing().length === 0) answer("ok")
            else if (repeats >= 3) answer("problem", missing().map(k => k.toUpperCase()).join(", "))
            return true
        }
        if (a === "a") answer("ok")
        else if (a === "b") answer("problem")
        else if (a === "x") answer("skipped")
        else if (a === "y" && step.again) soundDelay.restart()
        return true
    }
    Timer { id: soundDelay; interval: 450; onTriggered: check.sfx.play("accept") }

    WarmRoom { anchors.fill: parent; theme: check.theme; strength: 0.18 }

    // The screen step: a mark in each corner, at its very edge (Main.qml drops its frame meanwhile).
    Repeater {
        model: check.step && check.step.id === "screen" ? 4 : 0
        Item {
            id: corner
            required property int index
            width: 90; height: 90
            x: corner.index % 2 ? check.width - corner.width : 0
            y: corner.index < 2 ? 0 : check.height - corner.height
            Rectangle { width: 90; height: 10; color: check.theme.fg; y: corner.index < 2 ? 0 : 80 }
            Rectangle { width: 10; height: 90; color: check.theme.fg; x: corner.index % 2 ? 80 : 0 }
        }
    }

    Column {
        anchors.centerIn: parent
        width: Math.min(parent.width - 160, 900)
        spacing: 22
        Text {
            text: check.step ? qsTr("Step %1 of %2").arg(check.index + 1).arg(check.steps.length) : qsTr("Done")
            color: check.theme.fgMuted
            font { family: check.theme.fontFamily; pixelSize: 18 }
        }
        Text {
            width: parent.width; wrapMode: Text.WordWrap
            text: check.step ? check.step.title : qsTr("Your device, checked")
            color: check.theme.fg
            font { family: check.theme.displayFont; pixelSize: 40; weight: Font.ExtraBold }
        }
        Text {
            width: parent.width; wrapMode: Text.WordWrap
            text: check.step ? check.step.body : qsTr("Here is what you saw. Saved, it goes into the diagnostic report, to share when something goes wrong.")
            color: check.theme.fgSoft
            font { family: check.theme.fontFamily; pixelSize: 22 }
        }
        // Sharp text: the same line, smaller and smaller.
        Column {
            visible: !!check.step && check.step.id === "text"
            spacing: 6
            Repeater {
                model: [28, 20, 15, 12, 10]
                Text {
                    id: sample
                    required property int modelData
                    text: qsTr("The quick brown fox jumps over the lazy dog — %1 px").arg(sample.modelData)
                    color: check.theme.fg
                    font { family: check.theme.fontFamily; pixelSize: sample.modelData }
                }
            }
        }
        // The buttons or directions: each lights once pressed.
        Flow {
            visible: !!check.step && check.step.kind === "press"
            width: parent.width; spacing: 9
            Repeater {
                model: check.step && check.step.kind === "press" ? check.step.keys : []
                KeyCap {
                    id: cap
                    required property string modelData
                    theme: check.theme
                    size: 54
                    text: ({ a: "A", b: "B", x: "X", y: "Y", lb: "LB", rb: "RB", lt: "LT", rt: "RT", select: "Select", start: "Start",
                             l3: "L3", r3: "R3", up: "↑", down: "↓", left: "←", right: "→" })[cap.modelData]
                    opacity: check.seen[cap.modelData] ? 1 : 0.28
                    Behavior on opacity { NumberAnimation { duration: 140 } }
                }
            }
        }
        // The summary.
        Column {
            visible: !check.step
            spacing: 8
            Repeater {
                model: check.step ? [] : check.results
                Text {
                    id: line
                    required property var modelData
                    readonly property var names: ({ sound: qsTr("Sound"), screen: qsTr("The whole picture"), text: qsTr("Sharp text"),
                                                    buttons: qsTr("Every button"), directions: qsTr("Every direction") })
                    text: qsTr("%1: %2").arg(line.names[line.modelData.id]).arg(line.modelData.result === "ok" ? qsTr("works")
                          : line.modelData.result === "skipped" ? qsTr("skipped") : qsTr("a problem"))
                          + (line.modelData.note ? " (" + line.modelData.note + ")" : "")
                    color: line.modelData.result === "problem" ? check.theme.bad : check.theme.fg
                    font { family: check.theme.fontFamily; pixelSize: 22 }
                }
            }
        }
    }

    HintBar {
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 48 }
        theme: check.theme
        visible: !check.step || check.step.kind === "ask"
        hints: !check.step ? [["A", qsTr("Save"), "a"], ["B", qsTr("Close"), "b"]]
             : [["A", qsTr("Yes"), "a"], ["B", qsTr("No"), "b"], ["X", qsTr("Skip"), "x"]]
               .concat(check.step.again ? [["Y", check.step.again, "y"]] : [])
    }
}
