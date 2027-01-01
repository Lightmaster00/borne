// The criteria of the search and of the Store's filters: what a game is like beyond its name (core/src/criteria.rs gives each
// library row players_max, criteria ",coop,lan," and themes), and the genres and themes RomM
// names in English, in the player's words.
.pragma library

// Criteria always offered: [id, label, test on a library row].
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

// What a list of games can be narrowed by: the fixed criteria, its genres (at most `genres`, the
// most common first) and its consoles by name. [{ id, group, label, count, test }]
function offered(rows, genres) {
    const out = fixed().map(c => Object.assign({}, c, { count: rows.filter(c.test).length }))
    const byGenre = {}, byConsole = {}
    for (const g of rows) {
        for (const w of (g.genres || "").split(", ")) if (w) byGenre[w] = (byGenre[w] || 0) + 1
        if (!g.platform_slug) continue
        const c = byConsole[g.platform_slug] = byConsole[g.platform_slug] || { n: 0, label: g.platform_short || g.platform_name }
        c.n++
    }
    Object.keys(byGenre).sort((a, b) => byGenre[b] - byGenre[a]).slice(0, genres).forEach(w =>
        out.push({ id: "g:" + w, group: "genre", label: word(w), count: byGenre[w], test: g => (", " + g.genres + ", ").indexOf(", " + w + ", ") >= 0 }))
    Object.keys(byConsole).sort((a, b) => byConsole[a].label.localeCompare(byConsole[b].label)).forEach(slug =>
        out.push({ id: "c:" + slug, group: "console", label: byConsole[slug].label, count: byConsole[slug].n, test: g => g.platform_slug === slug }))
    return out
}

// The criteria picked ({ id: true }) once `c` is pressed: one player count at a time.
function toggled(chips, active, c) {
    const a = Object.assign({}, active)
    if (a[c.id]) { delete a[c.id]; return a }
    if (c.group === "players") for (const o of chips) if (o.group === "players") delete a[o.id]
    a[c.id] = true
    return a
}

// Whether a game has what is picked (`picked`: chips): several genres or consoles are any of them,
// the rest all together.
function passes(picked, g) {
    for (const grp of ["genre", "console"]) {
        const any = picked.filter(c => c.group === grp)
        if (any.length && !any.some(c => c.test(g))) return false
    }
    return picked.every(c => c.group === "genre" || c.group === "console" || c.test(g))
}

// The games of each chip among those the other criteria picked leave: { id: count }, and "" for
// the games left now. hits: chip id → one test result per game (`tests`).
function tests(chips, rows) {
    const out = {}
    for (const c of chips) out[c.id] = rows.map(g => !!c.test(g))
    return out
}
function counts(chips, active, hits, total) {
    const any = { genre: [], console: [], players: [] }, all = []
    for (const c of chips) if (active[c.id]) (any[c.group] || all).push(hits[c.id])
    const out = { "": 0 }
    for (const c of chips) out[c.id] = 0
    for (let i = 0; i < total; i++) {
        if (!all.every(h => h[i])) continue
        // Without the group a chip belongs to: another genre or player count takes the place of,
        // or comes beside, the ones picked there.
        const ok = {}
        let missing = 0
        for (const grp in any) { ok[grp] = !any[grp].length || any[grp].some(h => h[i]); if (!ok[grp]) missing++ }
        if (!missing) out[""]++
        for (const c of chips)
            if (hits[c.id][i] && (missing === 0 || (missing === 1 && ok[c.group] === false))) out[c.id]++
    }
    return out
}
