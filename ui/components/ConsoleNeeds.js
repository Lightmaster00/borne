// What a console's games need of the machine (core/src/consoles.rs gives the codes and whether
// each is missing here), in the player's words. `missing`: said as a warning; else as what is
// fine here.
.pragma library

// The accessory a game is made for (core/src/equipment.rs), by its code.
function accessory(code) {
    return ({ guitar: qsTr("a guitar controller"), turntable: qsTr("a DJ Hero turntable"), bongos: qsTr("DK Bongos"),
              buzzers: qsTr("Buzz! buzzers"), microphone: qsTr("a microphone"), balance_board: qsTr("a Wii Balance Board"),
              wii_motion: qsTr("a Wii Remote (or a pad with motion sensors)"), motionplus: qsTr("a Wii MotionPlus (or a pad with motion sensors)"),
              joycon_motion: qsTr("Joy-Con (or a pad with motion sensors)"), ps_move: qsTr("PlayStation Move controllers"),
              psvr: qsTr("PlayStation VR"), kinect: qsTr("Kinect"), ring_con: qsTr("the Ring-Con"), labo: qsTr("Nintendo Labo cardboard"),
              camera: qsTr("a PlayStation camera"), rocksmith: qsTr("a real guitar and its Rocksmith cable") })[code] || code
}

// What falls short of a console's needs (core/src/perf.rs), in a few words each.
function parts(list) {
    return (list || []).map(p => {
        switch (p.part) {
        case "cpu": return qsTr("the processor, %1").arg(p.name)
        case "gpu": return qsTr("the graphics, %1").arg(p.name)
        case "threads": return qsTr("%1 threads, %2 wanted").arg(p.have).arg(p.need)
        case "ram": return qsTr("%1 GB of memory, %2 wanted").arg(p.have).arg(p.need)
        case "avx": return qsTr("a processor without AVX, which the emulator needs")
        case "avx2": return qsTr("a processor without AVX2")
        }
        return p.part
    }).join("; ")
}

// On a game's page: how this machine fares with its console's games (perf.rs's verdict), "" when well.
function performance(p, console) {
    if (!p || p.level === "ok") return ""
    if (p.level === "below")
        return qsTr("This computer is below what %1 games need: %2. This game may run too slowly, or not start.").arg(console).arg(parts(p.parts))
    return qsTr("This game may slow down here, as the heaviest %1 games do: %2.").arg(console).arg(parts(p.parts))
}

// w: {code, missing} (+ level, parts for "power"; kind for a game's accessory).
function text(w) {
    const missing = w.missing
    if (w.code === "rule") return compatText(w)
    if (w.game) {
        const a = accessory(w.code)
        if (w.kind === "unsupported")
            return qsTr("This game is made for %1, which its emulator cannot stand in for: it most likely cannot be played here.").arg(a)
        if (!missing) return qsTr("Made for %1: found.").arg(a)
        if (w.kind === "made_for")
            return qsTr("This game is made for %1: none was found. It plays with a pad, less comfortably.").arg(a)
        if (w.code === "balance_board" || w.code === "ps_move")
            return qsTr("This game needs %1. Borne cannot see one (it connects to the emulator directly): without it, the game cannot be played.").arg(a)
        return qsTr("This game needs %1: none was found, and without it the game cannot be played.").arg(a)
    }
    switch (w.code) {
    case "touch":
        return missing ? qsTr("Many games are played on the lower touch screen: there is none here, the pointer moves with the right stick (slower, some games are hard).")
                       : qsTr("Touch screen: the lower screen is touched directly.")
    case "two_screens":
        return qsTr("Two screens, shown side by side or one above the other.")
    case "motion_some":
        return missing ? qsTr("Some games are played by tilting the console: they need a pad with motion sensors (Switch Pro, DualShock 4, DualSense, Steam Deck).")
                       : qsTr("Motion: your pad has motion sensors.")
    case "wiimote":
        return missing ? qsTr("Most Wii games are played with a Wii Remote pointed at the screen: without one, the pointer moves with the right stick and many games are awkward. Best: a Wii Remote with a sensor bar or a DolphinBar.")
                       : qsTr("Wii Remote: found.")
    case "motion":
        return missing ? qsTr("Wii games ask you to shake the Remote: a pad with motion sensors or a Wii Remote is needed for those moves.")
                       : qsTr("Shaking: your pad has motion sensors.")
    case "touch_gamepad":
        return missing ? qsTr("Many Wii U games use the GamePad's touch screen: there is none here, the pointer moves with the right stick.")
                       : qsTr("Touch screen: the GamePad's screen is touched directly.")
    case "joycon_some":
        return missing ? qsTr("Some Switch games need Joy-Con (motion, two halves held apart): they cannot be played on a pad without motion sensors.")
                       : qsTr("Motion: your pad has motion sensors.")
    case "touch_some":
        return missing ? qsTr("A few Switch games are played only on the touch screen: not playable here.")
                       : qsTr("Touch screen: found.")
    case "touch_vita":
        return missing ? qsTr("Some PS Vita games use the front touch screen or the rear touch pad: there is none here, the right stick stands in for them.")
                       : qsTr("Touch screen: found.")
    case "power":
        if (w.level === "below")
            return qsTr("Heavy to emulate: this computer is below what these games need (%1). They may run too slowly, or not start.").arg(parts(w.parts))
        if (w.level === "short")
            return qsTr("Power: most games run here; the heaviest may slow down (%1).").arg(parts(w.parts))
        return qsTr("Power: this computer runs these games well.")
    }
    return w.code
}

// The missing needs of a console, as sentences.
// A compatibility status, as said on a game's page (compat.rs: met → impossible).
function compatLevel(level) {
    switch (level) {
    case "documented": return qsTr("Works here")
    case "known_issue": return qsTr("Known issue")
    case "missing": return qsTr("Something is missing here")
    case "impossible": return qsTr("Cannot be played here")
    default: return qsTr("Requirements met (not a promise)")
    }
}

// One of its reasons: a rule of Borne's (its text in the interface's language, else English), or
// what the player reported.
function compatText(i) {
    if (i.code === "rule") {
        const lang = Qt.locale().name.slice(0, 2)
        return (i.text && (i.text[lang] || i.text.en)) || ""
    }
    if (i.code === "report") {
        const r = i.report || {}
        const day = r.date ? new Date(r.date).toLocaleDateString(Qt.locale(), 1 /* Locale.ShortFormat */) : ""
        return r.outcome === "works" ? qsTr("You said it works well here (%1, %2).").arg(r.emulator).arg(day)
                                     : qsTr("You said it has problems here (%1, %2).").arg(r.emulator).arg(day)
    }
    return ""
}

function warnings(list) {
    return (list || []).filter(w => w.missing).map(w => text(w))
}
