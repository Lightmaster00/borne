pragma ComponentBehavior: Bound
import QtQuick
import "CoreText.js" as CoreText

// Playing together (friends.rs, netplay.rs): your code and QR — a friend adds you by scanning it
// or typing your link — your friends (accept their request, remove, block), and the way to play
// side by side over the network. Opened from Settings › RomM & images; an invitation to play
// arrives over whatever is on screen (Main.onNetplay).
Rectangle {
    id: panel
    required property var win
    required property var menu
    required property var nameEntry
    required property var toasts
    readonly property var theme: panel.win.theme

    z: 68
    visible: panel.win.overlay === "friends"
    anchors.fill: parent
    color: Qt.rgba(0.02, 0.02, 0.03, 0.9)

    property int index: 0
    // GET /api/v1/friends: {me, code, link, friends: [{peer, state, code}]}.
    property var friendsData: null
    // Closed, it goes back to where it was opened from (the settings, mostly).
    property string from: ""

    function refresh() { panel.win.api("GET", "/api/v1/friends", null, function (d) { if (d) panel.friendsData = d }) }
    function open() { index = 0; refresh(); from = panel.win.overlay === "friends" ? "" : panel.win.overlay; panel.win.overlay = "friends" }
    function close() { panel.win.overlay = panel.from }

    readonly property var friends: friendsData && friendsData.friends ? friendsData.friends : []
    readonly property var items: {
        const out = [{ id: "add", label: qsTr("Add a friend"), primary: !friends.length }]
        friends.forEach(f => out.push({ id: "friend:" + f.peer, label: f.code, detail: panel.stateText(f.state) }))
        out.push({ id: "close", label: qsTr("Close") })
        return out
    }
    function stateText(s) {
        if (s === "friend") return qsTr("Friend")
        if (s === "in") return qsTr("Wants to be friends")
        if (s === "out") return qsTr("Waiting for them")
        return qsTr("Blocked")
    }

    function handle(a) {
        const n = items.length
        if (a === "up") index = (index - 1 + n) % n
        else if (a === "down") index = (index + 1) % n
        else if (a === "a") {
            const it = items[index]
            if (it.id === "add") panel.addFriend()
            else if (it.id.startsWith("friend:")) panel.actOn(it.id.substring(7))
            else panel.close()
        } else if (a === "b" || a === "start") panel.close()
    }

    // A friend is added by their code or link — the 52 characters, or what their QR carries.
    function addFriend() {
        panel.nameEntry.open(qsTr("Friend code or link"), "", function (t) {
            if (!t) return
            panel.win.api("POST", "/api/v1/friends/add", { code: t }, function (r, err) {
                if (err) { panel.toasts.show(CoreText.tr(err), "error"); return }
                panel.toasts.show(qsTr("Friend request sent."), "ok")
                panel.refresh()
            })
        }, qsTr("borne://ami/…"))
    }

    // What can be done with one friend: accept their request, or remove / block theirs.
    function actOn(peer) {
        const f = friends.find(x => x.peer === peer)
        if (!f) return
        const acts = []
        if (f.state === "in") acts.push({ id: "accept", label: qsTr("Accept"), primary: true }, { id: "remove", label: qsTr("Decline") }, { id: "block", label: qsTr("Block") })
        if (f.state === "out") acts.push({ id: "remove", label: qsTr("Cancel the request") })
        if (f.state === "friend") { acts.push({ id: "remove", label: qsTr("Remove") }); acts.push({ id: "block", label: qsTr("Block") }) }
        if (f.state === "blocked") acts.push({ id: "remove", label: qsTr("Remove") })
        panel.menu.open(f.code, panel.stateText(f.state), acts, function (c) {
            panel.win.api("POST", "/api/v1/friends/" + c, { code: peer }, function (r, err) {
                if (err) { panel.toasts.show(CoreText.tr(err), "error"); return }
                panel.refresh()
            })
        })
    }

    Rectangle {
        anchors.centerIn: parent
        // As large as the window allows (up to 1.4×), never past its edges.
        scale: Math.min(1.4, (panel.width - 80) / width, (panel.height - 80) / height)
        width: 1080; height: 620
        radius: 24; color: Qt.rgba(0.094, 0.092, 0.11, 1); border.color: panel.theme.panelBorder
        clip: true
        Text { x: 32; y: 24; text: qsTr("Playing together"); color: panel.theme.fg; font { family: panel.theme.displayFont; pixelSize: 24; weight: Font.ExtraBold } }

        // Your side of adding: the code to compare, the QR to scan, the link to type.
        Column {
            x: 32; y: 80; width: parent.width * 0.42 - 32; spacing: 12
            Text { text: qsTr("YOUR CODE"); color: panel.theme.fgMuted; font { family: panel.theme.fontFamily; pixelSize: 15; letterSpacing: 1 } }
            Text {
                width: parent.width
                text: panel.friendsData ? panel.friendsData.code : "…"
                color: panel.theme.fg
                font { family: panel.theme.displayFont; pixelSize: 40; weight: Font.ExtraBold; letterSpacing: 2 }
            }
            Text {
                width: parent.width; wrapMode: Text.WordWrap
                text: qsTr("A friend adds you by scanning this or typing your link. Compare the short code out of band — it identifies nobody on its own.")
                color: panel.theme.fgMuted; font { family: panel.theme.fontFamily; pixelSize: 15 }
            }
            Image {
                anchors.horizontalCenter: parent.horizontalCenter
                width: 240; height: 240
                source: panel.friendsData && panel.friendsData.link ? panel.win.apiBase + "/api/v1/friends/qr.svg?link=" + encodeURIComponent(panel.friendsData.link) : ""
                fillMode: Image.PreserveAspectFit
            }
            Text {
                width: parent.width; wrapMode: Text.WrapAnywhere
                text: panel.friendsData ? panel.friendsData.link : ""
                color: panel.theme.fgMuted; font { family: panel.theme.fontFamily; pixelSize: 13 }
            }
        }

        // Your friends, and the way to add one.
        Column {
            x: parent.width * 0.42 + 16; y: 80; width: parent.width * 0.58 - 48; spacing: 14
            Text { text: qsTr("FRIENDS"); color: panel.theme.fgMuted; font { family: panel.theme.fontFamily; pixelSize: 15; letterSpacing: 1 } }
            Menu { width: parent.width; theme: panel.win.theme; currentIndex: panel.index; items: panel.items }
            Text {
                width: parent.width; wrapMode: Text.WordWrap
                text: qsTr("Friends play together from any game's page. An invitation arrives over whatever is on screen.")
                color: panel.theme.fgMuted; font { family: panel.theme.fontFamily; pixelSize: 15 }
            }
        }
        HintBar {
            anchors { right: parent.right; bottom: parent.bottom; rightMargin: 20; bottomMargin: 16 }
            theme: panel.win.theme
            hints: [["A", qsTr("Choose"), "a"], ["B", qsTr("Back"), "b"]]
        }
    }
}