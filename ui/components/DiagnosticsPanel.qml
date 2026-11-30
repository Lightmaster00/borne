pragma ComponentBehavior: Bound
import QtQuick

// The diagnostics panel (developer mode): the last benchmark, the game mode test, the machine and
// the core's state, and its menu (benchmark, game mode test, export, full screen, quit).
Rectangle {
    id: diag
    required property var win
    required property var devTools
    required property var libModel
    readonly property var theme: diag.win.theme

    z: 68
    visible: diag.win.overlay === "diag"
    anchors.fill: parent
    color: Qt.rgba(0.02, 0.02, 0.03, 0.9)
    property int index: 0
    property var diagData: null
    property var report: null
    property string reportPath: ""
    property var vramTest: null
    function refresh() { diag.win.api("GET", "/api/v1/diagnostics", null, function (d) { if (d) diag.diagData = d }) }
    // Closed, it goes back to where it was opened from (the settings, mostly).
    property string from: ""
    function open() { index = 0; refresh(); from = diag.win.overlay === "diag" ? "" : diag.win.overlay; diag.win.overlay = "diag" }
    readonly property var items: [
        { id: "bench", label: diag.devTools.bench.running ? qsTr("Benchmark running…") : qsTr("Run the automatic benchmark (≈ 40 s)") },
        { id: "vram", label: vramTest && vramTest.running ? qsTr("Game mode test running…") : qsTr("Test game mode (VRAM freed)") },
        { id: "export", label: qsTr("Export the last report"), disabled: !report },
        { id: "fullscreen", label: qsTr("Toggle full screen") },
        { id: "quit", label: qsTr("Quit Borne") },
        { id: "close", label: qsTr("Close") }
    ]
    function handle(a) {
        const n = items.length
        const id = items[index].id
        if (a === "up") index = (index - 1 + n) % n
        else if (a === "down") index = (index + 1) % n
        else if (a === "a") {
            if (id === "bench" && !diag.devTools.bench.running) diag.devTools.bench.start()
            else if (id === "vram" && !(vramTest && vramTest.running)) diag.devTools.gameModeTest.begin()
            else if (id === "export" && report) diag.win.api("POST", "/api/v1/report", JSON.stringify(report, null, 2), function (r) { if (r) diag.reportPath = r.path })
            else if (id === "fullscreen") diag.win.visibility = diag.win.visibility === Window.FullScreen ? Window.Windowed : Window.FullScreen
            else if (id === "quit") Qt.quit()
            else if (id === "close") diag.win.overlay = diag.from
        } else if (a === "b" || a === "start") diag.win.overlay = diag.from
    }
    Timer { interval: 3000; repeat: true; running: diag.visible; onTriggered: diag.refresh() }

    Rectangle {
        anchors.centerIn: parent
        // As large as the window allows (up to 1.4×), never past its edges.
        scale: Math.min(1.4, (diag.width - 80) / width, (diag.height - 80) / height)
        width: 1180; height: 680
        radius: 24; color: Qt.rgba(0.07, 0.075, 0.095, 1); border.color: diag.theme.panelBorder
        clip: true
        Text { x: 32; y: 24; text: qsTr("Diagnostics"); color: diag.theme.fg; font { family: diag.theme.displayFont; pixelSize: 24; weight: Font.ExtraBold } }
        Column {
            x: 32; y: 72; width: parent.width * 0.4 - 32; spacing: 14
            Menu { width: parent.width; theme: diag.win.theme; currentIndex: diag.index; items: diag.items }
            Text { visible: diag.report !== null; text: qsTr("LAST BENCHMARK"); color: diag.theme.fgMuted; font { family: diag.theme.fontFamily; pixelSize: 15; letterSpacing: 1 } }
            KeyValues {
                visible: diag.report !== null; width: parent.width; theme: diag.win.theme; keyWidth: 200
                rows: diag.report ? [
                    [qsTr("frames measured"), diag.report.frames.frames], [qsTr("average fps"), diag.report.frames.fps_avg],
                    ["p95 / p99 / max (ms)", diag.report.frames.ms_p95 + " / " + diag.report.frames.ms_p99 + " / " + diag.report.frames.ms_max],
                    [qsTr("stutters > 25 ms"), diag.report.frames.janks], [qsTr("video frames"), diag.report.video_frames],
                    [qsTr("memory (core + UI)"), qsTr("%1 MB").arg(diag.report.rss_mb)],
                    [qsTr("verdict"), diag.report.verdict, diag.report.verdict.indexOf("OK") === 0 ? "ok" : "bad"]
                ] : []
            }
            Text { visible: diag.reportPath !== ""; width: parent.width; wrapMode: Text.WrapAnywhere; text: qsTr("Saved: %1").arg(diag.reportPath); color: diag.theme.fgMuted; font { family: diag.theme.fontFamily; pixelSize: 15 } }
            KeyValues {
                visible: diag.vramTest !== null; width: parent.width; theme: diag.win.theme; keyWidth: 200
                rows: diag.vramTest ? [[qsTr("VRAM before"), qsTr("%1 MB").arg(diag.vramTest.before)], [qsTr("VRAM in game mode"), qsTr("%1 MB").arg(diag.vramTest.during)], [qsTr("VRAM after"), qsTr("%1 MB").arg(diag.vramTest.after)], [qsTr("freed"), qsTr("%1 MB").arg(diag.vramTest.freed), typeof diag.vramTest.freed === "number" ? "ok" : ""]] : []
            }
        }
        Column {
            x: parent.width * 0.4 + 16; y: 72; width: parent.width * 0.6 - 48; spacing: 6
            Text { text: qsTr("SESSION"); color: diag.theme.fgMuted; font { family: diag.theme.fontFamily; pixelSize: 15; letterSpacing: 1 } }
            KeyValues {
                width: parent.width; theme: diag.win.theme
                rows: diag.diagData ? [
                    ["gamescope", diag.diagData.in_gamescope ? qsTr("yes") : qsTr("no"), diag.diagData.in_gamescope ? "ok" : ""],
                    [qsTr("launched by Steam"), diag.diagData.in_steam ? qsTr("yes") : qsTr("no")],
                    ["Qt", qsTr("%1 (platform %2)").arg(diag.win.qtVersion).arg(Qt.platform.pluginName)],
                    ["CPU", diag.diagData.cpu],
                    ["GPU", diag.diagData.gpus.join(" · ") || qsTr("unknown")],
                    ["VRAM", diag.diagData.vram_used_mb !== null ? qsTr("%1 / %2 MB").arg(diag.diagData.vram_used_mb).arg(diag.diagData.vram_total_mb) : qsTr("unreadable (no amdgpu)")],
                    [qsTr("VA-API drivers"), diag.diagData.va_drivers.join(", ") || qsTr("none"), diag.diagData.va_drivers.length ? "ok" : "bad"],
                    [qsTr("render node"), diag.diagData.render_node ? "/dev/dri/renderD128" : qsTr("missing"), diag.diagData.render_node ? "ok" : "bad"],
                    [qsTr("memory"), qsTr("%1 MB (%2 processes)").arg(Math.round(diag.diagData.rss_mb)).arg(diag.diagData.processes)],
                    [qsTr("catalog"), qsTr("%1 games shown (loaded in %2 ms)").arg(diag.libModel.count).arg(diag.win.loadMs)],
                    [qsTr("data"), diag.win.status ? diag.win.status.data_dir : "—"],
                    [qsTr("RomM server"), diag.win.status && diag.win.status.server_url ? diag.win.status.server_url + " (" + (diag.win.status.online ? qsTr("online") : qsTr("offline")) + ")" : qsTr("not configured"), diag.win.status && diag.win.status.online ? "ok" : "bad"],
                    [qsTr("core"), diag.win.coreOnline ? qsTr("connected (WebSocket)") : qsTr("unreachable"), diag.win.coreOnline ? "ok" : "bad"],
                    [qsTr("input"), qsTr("keyboard %1 · gamepad (core) %2").arg(diag.win.inputCounts.keyboard || 0).arg(diag.win.inputCounts.pad || 0)]
                ] : [["", qsTr("loading…")]]
            }
            Text { topPadding: 8; text: qsTr("ENVIRONMENT"); color: diag.theme.fgMuted; font { family: diag.theme.fontFamily; pixelSize: 15; letterSpacing: 1 } }
            KeyValues { width: parent.width; theme: diag.win.theme; size: 11; keyWidth: 260; rows: diag.diagData ? diag.diagData.env : [] }
        }
    }
}
