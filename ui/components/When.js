.pragma library
// When a save was made, as it is said: "Today at 14:32", "Yesterday at 9:05", or the date
// (secs: Unix time).
const SHORT = 1    // Locale.ShortFormat, whose name a library cannot read
function when(secs) {
    if (!secs) return qsTr("Date unknown")
    const d = new Date(secs * 1000)
    const time = d.toLocaleTimeString(Qt.locale(), SHORT)
    const days = Math.floor(new Date().setHours(0, 0, 0, 0) / 86400000) - Math.floor(new Date(d).setHours(0, 0, 0, 0) / 86400000)
    if (days <= 0) return qsTr("Today at %1").arg(time)
    if (days === 1) return qsTr("Yesterday at %1").arg(time)
    return qsTr("%1 at %2").arg(d.toLocaleDateString(Qt.locale(), SHORT)).arg(time)
}
