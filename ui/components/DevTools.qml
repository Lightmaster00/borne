pragma ComponentBehavior: Bound
import QtQuick

// Developer tools: the frame timing shown in developer mode, the game mode test (the graphics
// memory before, during and after) and the automatic benchmark. Their results go to the
// diagnostics panel. Main.qml gives them what they read and drive.
Item {
    id: tools
    visible: false

    required property var win
    required property var diag
    required property var toasts
    required property var libModel

    readonly property alias frames: frames
    readonly property alias bench: bench
    readonly property alias gameModeTest: gameModeTest

    // ---------- Frame timing ----------
    QtObject {
        id: frames
        property var ring: []
        property real fps: 0
        property real p95: 0
        property real p99: 0
        property int jank: 0
        property var recording: null
        function summarize(a) {
            const s = a.filter(t => t > 0).sort((x, y) => x - y)
            if (!s.length) return { frames: 0, fps_avg: 0, ms_avg: 0, ms_p95: 0, ms_p99: 0, ms_max: 0, janks: 0 }
            const sum = s.reduce((x, y) => x + y, 0)
            const q = p => s[Math.min(s.length - 1, Math.floor(p * s.length))]
            const r = v => Math.round(v * 10) / 10
            return { frames: s.length, fps_avg: r(1000 / (sum / s.length)), ms_avg: r(sum / s.length), ms_p95: r(q(0.95)), ms_p99: r(q(0.99)), ms_max: r(s[s.length - 1]), janks: s.filter(t => t > 25).length }
        }
    }
    FrameAnimation {
        running: true
        property real acc: 0
        onTriggered: {
            const ms = frameTime * 1000
            frames.ring.push(ms)
            if (frames.ring.length > 600) frames.ring.shift()
            if (frames.recording) frames.recording.push(ms)
            acc += frameTime
            if (acc > 0.5) {
                acc = 0
                const s = frames.summarize(frames.ring)
                frames.fps = Math.round(s.fps_avg); frames.p95 = s.ms_p95; frames.p99 = s.ms_p99; frames.jank = s.janks
            }
        }
    }

    // ---------- Game mode test: VRAM before / during / after ----------
    QtObject {
        id: gameModeTest
        function vram(cb) { tools.win.api("GET", "/api/v1/diagnostics", null, function (d) { cb(d && d.vram_used_mb !== null ? d.vram_used_mb : "n/a") }) }
        function begin() {
            tools.diag.vramTest = { running: true, before: "…", during: "…", after: "…", freed: "…" }
            vram(function (before) {
                tools.win.gameMode = true
                Qt.callLater(function () { if (typeof gc === "function") gc() })
                gmTimer.step = 1; gmTimer.before = before; gmTimer.restart()
            })
        }
    }
    Timer {
        id: gmTimer
        interval: 3500
        property int step: 0
        property var before: 0
        property var during: 0
        onTriggered: {
            if (step === 1) {
                gameModeTest.vram(function (v) { gmTimer.during = v; tools.win.gameMode = false; gmTimer.step = 2; gmTimer.restart() })
            } else if (step === 2) {
                gameModeTest.vram(function (v) {
                    tools.diag.vramTest = { running: false, before: gmTimer.before, during: gmTimer.during, after: v, freed: typeof gmTimer.before === "number" && typeof gmTimer.during === "number" ? gmTimer.before - gmTimer.during : "n/a" }
                })
            }
        }
    }

    // ---------- Automatic benchmark ----------
    QtObject {
        id: bench
        property bool running: false
        property var queue: []
        property int videoStart: 0
        function start() {
            running = true
            tools.win.overlay = ""
            tools.win.libTab = "home"; tools.win.loadLibrary(true)
            const q = [{ wait: 800 }, { record: true }]
            const add = (a, times, every) => { if (!times) q.push({ wait: every }); for (let i = 0; i < times; i++) q.push({ action: a, wait: every }) }
            add("right", 30, 90); add("down", 60, 85); add("right", 5, 300)
            add(null, 0, 4500)
            add("down", 25, 120); add("up", 25, 120)
            add(null, 0, 3500)
            add("rb", 4, 700); add("lb", 4, 700)
            q.push({ finish: true, wait: 0 })
            queue = q
            benchTimer.interval = 10
            benchTimer.start()
        }
        function step() {
            const s = queue.shift()
            if (!s) return
            if (s.record) { frames.recording = []; videoStart = tools.win.videoFrames }
            if (s.action === "rb" || s.action === "lb") tools.win.jumpGroup(s.action === "rb" ? 1 : -1)
            else if (s.action) tools.win.move(s.action)
            if (s.finish) { finish(); return }
            benchTimer.interval = Math.max(1, s.wait || 1)
            benchTimer.start()
        }
        function finish() {
            const f = frames.summarize(frames.recording || [])
            frames.recording = null
            const videoFrames = tools.win.videoFrames - videoStart
            tools.win.api("GET", "/api/v1/diagnostics", null, function (d) {
                const verdict = f.fps_avg >= 58 && f.ms_p99 <= 25 ? "OK — smooth (NFR-16)" : f.fps_avg >= 50 ? "Watch — a few stutters" : "Insufficient"
                tools.diag.report = {
                    when: new Date().toISOString(), frontend: "qml", qt: tools.win.qtVersion, platform: Qt.platform.pluginName,
                    games: tools.libModel.count, theme: "graphite", trailers: tools.win.anyVideo,
                    frames: f, video_frames: videoFrames,
                    rss_mb: d ? Math.round(d.rss_mb) : null, vram_used_mb: d ? d.vram_used_mb : null,
                    verdict: verdict, diagnostics: d, game_mode_test: tools.diag.vramTest
                }
                tools.diag.reportPath = ""
                bench.running = false
                tools.diag.open()
            })
        }
    }
    Timer { id: benchTimer; onTriggered: bench.step() }
}
