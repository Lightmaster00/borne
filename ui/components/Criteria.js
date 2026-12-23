// The search's criteria: what a game is like beyond its name (core/src/criteria.rs gives each
// library row players_max, criteria ",coop,lan," and themes), and the genres and themes RomM
// names in English, in the player's words.
.pragma library

// Criteria the search always offers: [id, label, test on a library row].
function fixed() {
    const has = (g, c) => (g.criteria || "").indexOf("," + c + ",") >= 0
    return [
        { id: "p2", group: "players", label: qsTr("2 players"), test: g => g.players_max >= 2 },
        { id: "p4", group: "players", label: qsTr("4 players"), test: g => g.players_max >= 4 },
        { id: "p5", group: "players", label: qsTr("More than 4"), test: g => g.players_max > 4 },
        { id: "coop", label: qsTr("Co-op"), test: g => has(g, "coop") },
        { id: "split", label: qsTr("Split screen"), test: g => has(g, "split") },
        { id: "lan", label: qsTr("LAN"), test: g => has(g, "lan") },
        { id: "online", label: qsTr("Online"), test: g => has(g, "online") },
        { id: "horror", label: qsTr("Horror"), test: g => has(g, "horror") },
        { id: "feelgood", label: qsTr("Feel-good"), test: g => has(g, "feelgood") },
        { id: "hack", label: qsTr("Hack-ROMs"), test: g => !!g.hack }
    ]
}

// IGDB's genres and themes (as RomM gives them) in the player's language; others as they are.
function word(w) {
    return ({
        "Action": qsTr("Action"), "Adventure": qsTr("Adventure"), "Arcade": qsTr("Arcade"),
        "Card & Board Game": qsTr("Card and board games"), "Fighting": qsTr("Fighting"),
        "Hack and slash/Beat 'em up": qsTr("Beat 'em up"), "Indie": qsTr("Indie"), "Music": qsTr("Music"),
        "Pinball": qsTr("Pinball"), "Platform": qsTr("Platform"), "Point-and-click": qsTr("Point-and-click"),
        "Puzzle": qsTr("Puzzle"), "Quiz/Trivia": qsTr("Quiz"), "Racing": qsTr("Racing"),
        "Real Time Strategy (RTS)": qsTr("Real-time strategy"), "Role-playing (RPG)": qsTr("Role-playing"),
        "Shooter": qsTr("Shooter"), "Simulator": qsTr("Simulation"), "Sport": qsTr("Sport"),
        "Strategy": qsTr("Strategy"), "Tactical": qsTr("Tactics"), "Turn-based strategy (TBS)": qsTr("Turn-based strategy"),
        "Visual Novel": qsTr("Visual novel"), "Fantasy": qsTr("Fantasy"), "Science fiction": qsTr("Science fiction"),
        "Horror": qsTr("Horror"), "Thriller": qsTr("Thriller"), "Survival": qsTr("Survival"), "Historical": qsTr("Historical"),
        "Stealth": qsTr("Stealth"), "Comedy": qsTr("Comedy"), "Drama": qsTr("Drama"), "Sandbox": qsTr("Sandbox"),
        "Educational": qsTr("Educational"), "Kids": qsTr("Kids"), "Open world": qsTr("Open world"),
        "Warfare": qsTr("War"), "Party": qsTr("Party"), "Mystery": qsTr("Mystery"), "Romance": qsTr("Romance")
    })[w] || w
}

// The words the search looks in, beyond a game's titles: its console, genres, themes and
// criteria, in English and in the player's language.
function words(g) {
    const list = [g.platform_name, g.platform_short]
    for (const w of (g.genres || "").split(", ").concat((g.themes || "").split(", "))) if (w) list.push(w, word(w))
    for (const c of fixed()) if (c.group !== "players" && c.test(g)) list.push(c.label)
    return list.join(" | ")
}
