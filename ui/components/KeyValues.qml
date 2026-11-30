pragma ComponentBehavior: Bound
// Compact key / value table for diagnostics. rows: [[key, value, state?]]; state = "ok" | "bad".
import QtQuick
import Borne.Theme

Column {
    id: kv
    property var rows: []
    property Theme theme
    property int keyWidth: 220
    property int size: 13
    spacing: 3
    Repeater {
        model: kv.rows
        Row {
            id: entry
            required property var modelData
            spacing: 10
            Text {
                width: kv.keyWidth
                text: entry.modelData[0]
                elide: Text.ElideRight
                color: kv.theme.fgMuted
                font { family: kv.theme.fontFamily; pixelSize: kv.size }
            }
            Text {
                width: kv.width - kv.keyWidth - 10
                text: String(entry.modelData[1])
                wrapMode: Text.WrapAnywhere
                maximumLineCount: 2
                elide: Text.ElideRight
                color: entry.modelData[2] === "ok" ? kv.theme.ok : entry.modelData[2] === "bad" ? kv.theme.bad : kv.theme.fg
                font { family: kv.theme.fontFamily; pixelSize: kv.size }
            }
        }
    }
}
