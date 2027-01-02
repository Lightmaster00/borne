pragma ComponentBehavior: Bound
import QtQuick
import Borne.Theme

// The screens before the library, out of Main.qml: the first start's welcome and its steps, the
// RomM server, the profiles, the pairing and the boot screen. Main hands over itself (win) and
// what these screens use; it reaches them through the aliases below.
Item {
    id: start
    required property var win
    required property var consolePicker
    required property var graphite
    required property var menu
    required property var prefs
    required property var settingsActions
    required property var settingsPage
    required property var sfx
    required property var toasts
    property alias welcome: welcomeScreen
    property alias setup: setup
    property alias picker: picker
    property alias pairingScreen: pairingScreen

    // Their room, lit: warm, and on the profiles the colour of the one selected.
    WarmRoom {
        anchors.fill: parent
        readonly property bool shown: ["welcome", "server", "profiles", "pairing"].indexOf(start.win.view) >= 0 || picker.visible
        opacity: picker.visible ? picker.opacity : 1
        visible: shown && start.win.overlay !== "settings"
        theme: start.win.theme
        tint: picker.visible ? picker.light : "#C9864F"
        lightX: picker.visible ? picker.lightX : width / 2
    }
    Welcome {
        id: welcomeScreen
        anchors.fill: parent
        visible: start.win.view === "welcome"
        theme: start.win.theme
        languages: [["auto", qsTr("As the system")]].concat(start.settingsPage.uiLanguages)
        current: start.prefs.language
        onPick: (code) => { start.prefs.language = code; start.sfx.play("move") }
        onNext: { start.sfx.play("accept"); start.win.showServer() }
    }
    ServerSetup {
        id: setup
        anchors.fill: parent
        visible: start.win.view === "server" && start.win.overlay !== "settings"
        theme: start.win.theme
        brandShown: !start.win.onboarding
        canCancel: !!(start.win.status && start.win.status.server_url)
        function connect(url, certificate) {
            busy = true
            start.win.api("POST", "/api/v1/server", certificate ? { url: url, certificate: certificate } : { url: url }, function (r, err, xhr) {
                start.setup.busy = false
                if (err) {
                    start.setup.error = err
                    if (start.win.coreError(xhr).indexOf("certificate") >= 0) start.setup.askCertificate(url, certificate ? err : "")
                    return
                }
                if (r && r.insecure)
                    start.toasts.show(qsTr("Connected over plain HTTP: this server is not on your local network, and anything sent to it (including your token) could be read. Use an https address."), "error")
                else
                    start.toasts.show(qsTr("Connected to RomM (%1).").arg(r.url), "ok")
                start.win.showProfiles()
            })
        }
        // A server with a certificate made at home (Caddy, one's own authority): the file of that
        // authority chosen among those found on this computer, or typed.
        function askCertificate(url, why) {
            busy = true
            start.win.api("GET", "/api/v1/server/certificates", null, function (r) {
                start.setup.busy = false
                if (start.win.view !== "server") return
                const items = (r && r.certificates ? r.certificates : []).map(c => ({ id: "file:" + c.path, label: c.name, detail: c.folder }))
                items.push({ id: "type", label: qsTr("Type the file's path") })
                items.push({ id: "no", label: qsTr("Cancel") })
                start.menu.open(qsTr("Choose the server's certificate"),
                                (why || qsTr("This computer does not know who signed the certificate of %1.").arg(url)) + "\n" + qsTr("Copy the file of the authority that signed it to this computer's Downloads folder (with Caddy: root.crt), then choose it here. Only choose a file from your own server."),
                                items, function (c) {
                    if (c === "type") start.win.askText(qsTr("Path of the certificate"), "", function (p) { start.setup.connect(url, p) }, "/home/…/root.crt")
                    else if (c && c.indexOf("file:") === 0) start.setup.connect(url, c.slice(5))
                })
            })
        }
        onSubmit: (url) => {
            const current = start.win.status && start.win.status.server_url ? start.win.status.server_url : ""
            const paired = start.win.status && start.win.status.profiles ? start.win.status.profiles.some(p => p.paired) : false
            // Another server: every profile has to be paired again. Asked first.
            if (current && paired && url.replace(/\/+$/, "").toLowerCase() !== current.toLowerCase())
                start.menu.open(qsTr("Change the RomM server?"), qsTr("Every profile will have to be paired again with the new server."),
                          [{ id: "no", label: qsTr("Cancel") }, { id: "yes", label: qsTr("Change the server") }],
                          function (c) { if (c === "yes") start.setup.connect(url) })
            else connect(url)
        }
        onCancelled: if (start.win.status && start.win.status.server_url) start.win.showProfiles()
        // First start: RomM looked for on the local network, so its address is already there.
        onVisibleChanged: {
            if (!visible || (start.win.status && start.win.status.server_url) || searching) return
            searching = true
            start.win.api("GET", "/api/v1/server/discover", null, function (r) {
                start.setup.searching = false
                if (r) start.setup.offer(r.servers)
            })
        }
    }
    ProfilePicker {
        id: picker
        anchors.fill: parent
        // Stays while the chosen profile's library opens (its avatar ringed by a loading ring),
        // then fades onto it.
        readonly property bool shown: (start.win.view === "profiles" || (start.win.view === "library" && !start.win.ready && start.win.enteringProfile !== ""))
                                      && start.win.overlay !== "settings"
        opacity: shown ? 1 : 0
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 380 * start.graphite.motion; easing.type: Easing.InOutQuad } }
        loading: start.win.enteringProfile
        theme: start.win.theme
        brandShown: !start.win.onboarding
        serverUrl: start.win.status && start.win.status.server_url ? start.win.status.server_url : ""
        online: start.win.status ? start.win.status.online : false
        onChoose: (p) => { if (p.paired) { start.win.enteringProfile = p.id; start.win.enterLibrary(p) } else start.win.startPairing(p) }
        onAdd: start.win.addProfile()
        onOptions: (p) => start.win.profileOptions(p)
        onSettings: start.settingsActions.settingsMenu()
    }
    PairingScreen {
        id: pairingScreen
        anchors.fill: parent
        visible: start.win.view === "pairing" && start.win.overlay !== "settings"
        theme: start.win.theme
        brandShown: !start.win.onboarding
        serverUrl: start.win.status && start.win.status.server_url ? start.win.status.server_url : ""
        pairing: start.win.pairing
        profileName: start.win.pairingProfile ? start.win.pairingProfile.name : ""
        qrUrl: start.win.apiBase + "/api/v1/pairing/qr.svg"
        qrRevision: start.win.qrRevision
        onRetry: start.win.startPairing(start.win.pairingProfile)
        onBack: { start.win.api("DELETE", "/api/v1/pairing", null, null); start.win.showProfiles() }
    }
}
