// The battery of a pad as the interface shows it: a percent when the pad tells one, nothing for
// an unknown state (some pads — 8BitDo adapters in X-input, Joy-Con through some drivers — do not
// report their level), and the alert levels. Pure, so tests/pad_battery_test.js checks it without
// Qt; the core's conversion (pad.rs power_view) has its own Rust test.
.pragma library

/// Whether a glyph is drawn at all: only when the pad reports its state with a percent.
function shows(power) {
    return !!power && power.percent !== null && power.percent !== undefined
}

/// The text next to the glyph ("82 %"), or "" when there is nothing to show.
function label(power) {
    if (!shows(power)) return ""
    return Math.round(power.percent) + " %"
}

/// The alert level of a percent: "critical" under 5, "low" under 15, null above (or unknown).
function alertLevel(percent) {
    if (percent === null || percent === undefined) return null
    if (percent < 5) return "critical"
    if (percent < 15) return "low"
    return null
}

/// The next decision for a pad, from its level now and the alert already made for it:
/// { toast: "low" | "critical" | null, alerted }. One toast per pad per passage under a level;
/// the flag clears once the battery is back above 20 %, so charging does not re-alert at once.
function nextAlert(percent, alerted) {
    if (percent !== null && percent !== undefined && percent >= 20) return { toast: null, alerted: null }
    const level = alertLevel(percent)
    if (!level || alerted === level) return { toast: null, alerted: alerted || null }
    return { toast: level, alerted: level }
}