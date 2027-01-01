// The library's shelf: which games show (My library: ready to play here; Store: the others),
// in what order, gathered in groups the order explains (This week, A – D, the 1990s…), and where
// each cover stands. Covers of a shelf are all the same height; each keeps its own proportions
// (the cover's, else its console's case), so a Game Boy Advance box stands square and a Switch
// case narrow. Three layouts, chosen in the Sort menu or Settings:
//   grid   large covers in rows that fill the width, the groups one under the other (scrolls down)
//   row    one row of large covers (the selected game's title and summary shown above it)
//   rows2  two rows (scrolls sideways)
// Pure functions: the QML only draws.
.pragma library
.import "Cases.js" as Cases

const CAPTION = 52, ROW_GAP = 34, GAP = 46, GROUP_GAP = 130, HEAD = 66, GRID_GAP = 40, GRID_ROW_GAP = 30, GRID_GROUP_GAP = 34

function layouts() {
    return [
        { id: "grid", label: qsTr("Grid"), hint: qsTr("Large covers, scroll down by sections") },
        { id: "row", label: qsTr("Large row"), hint: qsTr("One row, the selected game large above it") },
        { id: "rows2", label: qsTr("Two rows"), hint: qsTr("More games on screen") }
    ]
}
function layoutOf(id) { return ["grid", "row", "rows2"].indexOf(id) >= 0 ? id : "grid" }

// Covers' height for a shelf `width` × `height` (its rows, captions and group titles).
function sizes(layout, width, height) {
    const w = width || 1600, h = height || 720
    const clamp = (v, lo, hi) => Math.round(Math.max(lo, Math.min(hi, v)))
    if (layout === "row") return { tileH: clamp(h - HEAD, 160, 460), caption: 0, rows: 1 }
    if (layout === "rows2") return { tileH: clamp((h - HEAD - ROW_GAP - 2 * CAPTION) / 2, 140, 340), caption: CAPTION, rows: 2 }
    // Grid: about five cases of a DVD's shape to a row, never taller than most of the view.
    return { tileH: clamp(Math.min((w - 4 * GRID_GAP) / (5 * 0.72), (h - HEAD - CAPTION) * 0.66), 180, 420), caption: CAPTION, rows: 0 }
}

// Consoles that are one in practice share a tab (core: library::JOINED).
function tabOf(slug) { return slug === "gbc" ? "gb" : (slug || "") }

function ready(g) { return g.local_state === "local" || !!g.linked }

function ratioOf(g) {
    const r = g.cover_ar
    if (r >= 0.45 && r <= 2.2) return r
    return Cases.ratio(g.platform_slug)
}

function maxPlayers(g) {
    const m = String(g.players || "").match(/\d+/g)
    return m ? Math.max.apply(null, m.map(Number)) : 1
}

const KEYS = {}
function sortKey(name) {
    // Kept: a sort asks for each name many times.
    return KEYS[name] === undefined ? KEYS[name] = keyOf(name) : KEYS[name]
}
function keyOf(name) {
    return String(name || "").normalize("NFD").replace(/[̀-ͯ]/g, "")
        .replace(/^(the|a|an|le|la|les|l'|l’|der|die|das|el|los|las|il|lo|gli)\s+/i, "").toLowerCase()
}

function letterOf(name) {
    const c = sortKey(name).charAt(0).toUpperCase()
    return c >= "A" && c <= "Z" ? c : "#"
}

// "Yesterday", "3 days ago"…, from a time in seconds.
function ago(secs, now) {
    const d = Math.floor((now / 1000 - secs) / 86400)
    if (d <= 0) return qsTr("Today")
    if (d === 1) return qsTr("Yesterday")
    if (d < 14) return qsTr("%n day(s) ago", "", d)
    if (d < 60) return qsTr("%n week(s) ago", "", Math.round(d / 7))
    if (d < 730) return qsTr("%n month(s) ago", "", Math.round(d / 30))
    return qsTr("%n year(s) ago", "", Math.round(d / 365))
}

// A time, the way people say it: "45 min", "3 h", "12 h 05".
function playTime(secs) {
    const m = secs > 0 ? Math.max(1, Math.round(secs / 60)) : 0
    if (m < 60) return qsTr("%1 min").arg(m)
    return m % 60 ? qsTr("%1 h %2").arg(Math.floor(m / 60)).arg(String(m % 60).padStart(2, "0")) : qsTr("%1 h").arg(m / 60)
}

// The orders offered, each with how it groups the games. home: offered in My library; store: in
// the Store (no play record there).
function sorts() {
    return [
        { id: "played", label: qsTr("Last played"), hint: qsTr("What you launched lately first"), home: true, store: false },
        { id: "added", label: qsTr("Added to the server"), hint: qsTr("Newest first"), home: true, store: true },
        { id: "name", label: qsTr("Name"), hint: qsTr("From A to Z"), home: true, store: true },
        { id: "time", label: qsTr("Play time"), hint: qsTr("Your most played first"), home: true, store: false },
        { id: "year", label: qsTr("Release date"), hint: qsTr("By decade, newest first"), home: true, store: true }
    ]
}

function sortsFor(tab) { return sorts().filter(s => tab === "store" ? s.store : s.home) }

function compare(sort) {
    const byName = (a, b) => sortKey(a.name).localeCompare(sortKey(b.name))
    switch (sort) {
    case "played": return (a, b) => (b.last_played || 0) - (a.last_played || 0) || byName(a, b)
    case "added": return (a, b) => b.rom_id - a.rom_id
    case "time": return (a, b) => (b.play_seconds || 0) - (a.play_seconds || 0) || byName(a, b)
    case "year": return (a, b) => (b.year || 0) - (a.year || 0) || byName(a, b)
    default: return byName
    }
}

// The group a game falls in, for a sort. rank: its place in the sorted list.
function groupOf(sort, g, rank, now) {
    const day = 86400
    switch (sort) {
    case "played": {
        if (!g.last_played) return qsTr("Not played yet")
        const d = (now / 1000 - g.last_played) / day
        return d <= 7 ? qsTr("This week") : d <= 31 ? qsTr("This month") : qsTr("Earlier")
    }
    case "time": {
        const h = (g.play_seconds || 0) / 3600
        return h <= 0 ? qsTr("Not played yet") : h >= 20 ? qsTr("Over 20 hours") : h >= 5 ? qsTr("5 to 20 hours") : qsTr("Under 5 hours")
    }
    case "year": return g.year > 0 ? qsTr("The %1s").arg(Math.floor(g.year / 10) * 10) : qsTr("Date unknown")
    case "added": return rank < 12 ? qsTr("Recently added") : qsTr("Earlier")
    default: return letterOf(g.name)
    }
}

// RomM lists it, its file is gone from there and it is not here: nothing to play.
function gone(g) { return !!g.missing && g.local_state !== "local" && !g.linked }

// Where and when a game was left off on another device ("" when RomM does not name it). now: ms.
function leftOn(device, secs, now) {
    const min = Math.max(0, Math.floor((now / 1000 - secs) / 60))
    const when = min < 1 ? qsTr("just now") : min < 60 ? qsTr("%n min ago", "", min) : min < 1440 ? qsTr("%n h ago", "", Math.floor(min / 60)) : ago(secs, now).toLowerCase()
    return (device ? qsTr("left off on %1").arg(device) : qsTr("left off on another device")) + ", " + when
}

// A game left off longer ago is not offered to go on with (seconds).
const RESUME_AFTER = 30 * 86400

// Played within 30 days on an account's other device (or here before it was removed), and not
// here: to download, then to go on with.
function waitsHere(g, now) {
    return !ready(g) && !gone(g) && !!g.last_played && (now || Date.now()) / 1000 - g.last_played <= RESUME_AFTER
}

// The line under a cover, after the order shown. mixed: the Store's every game, whose console is
// not said elsewhere.
function subOf(sort, g, tab, filtered, now, fmtSize, mixed) {
    if (gone(g)) return qsTr("Not on the server any more")
    if (mixed) return [g.platform_short || g.platform_name, sort === "year" ? g.year || "" : fmtSize(g.fs_size)].filter(x => x).join(" · ")
    if (tab === "store" && sort !== "year") return fmtSize(g.fs_size)
    switch (sort) {
    case "played": return g.last_played ? ago(g.last_played, now) : qsTr("Never played")
    case "time": return g.play_seconds > 0 ? qsTr("%1 played").arg(playTime(g.play_seconds)) : qsTr("Never played")
    case "year": return g.year > 0 ? String(g.year) : ""
    default: return filtered ? (g.year > 0 ? String(g.year) : "") : (g.platform_name || "")
    }
}

// The quick filters, on top of the console.
function quickFilters(tab) {
    const all = [
        { id: "fav", label: qsTr("Favourites"), home: true, store: false, test: g => !!g.favourite },
        { id: "never", label: qsTr("Never played"), home: true, store: false, test: g => !g.last_played },
        { id: "multi", label: qsTr("2 players or more"), home: true, store: true, test: g => maxPlayers(g) >= 2 }
    ]
    return all.filter(q => tab === "store" ? q.store : q.home)
}

// The games a shelf holds before its filters (opt: as `build`): their places in `rows`.
function pick(rows, opt) {
    const tab = opt.tab, now = opt.now
    const quick = quickFilters(tab).filter(q => opt.quick && opt.quick[q.id])
    const picked = []
    for (let i = 0; i < rows.length; i++) {
        const g = rows[i]
        // The only collection of games that are not here.
        const away = !!opt.collection && opt.collection.kind === "elsewhere"
        if ((tab === "store" || away) === ready(g)) continue
        if (!!g.hack !== !!opt.hacks) continue
        if (opt.console && tabOf(g.platform_slug) !== opt.console) continue
        if (quick.some(q => !q.test(g))) continue
        if (opt.collection && !inCollection(opt.collection, g, now)) continue
        if (opt.genre && String(g.genres || "").split(", ").indexOf(opt.genre) < 0) continue
        picked.push(i)
    }
    return picked
}

// The shelf. rows: the library (every game); opt: { tab: "home" | "store", console: tab slug or
// "", hacks (the hack-ROMs' side: only them, else none of them), quick: { id: true }, collection (a home collection's { kind, groups }), genre, sort, layout, width, height (of the shelf), consoles: [{ slug,
// name }] in their order, now, fmtSize, tileH (the covers' height, else from the shelf's size),
// justify (grid: each line fills the width), mixed (the Store's every game: in groups the order
// explains, not by console), passes (g → bool: the filters picked) }.
// Returns { tiles: [{ idx, x, cx, y, w, h, row, sub, group, caption }], groups: [{ x, y, w, label,
// count, slug }], total (width), totalH (height), vertical, count }. idx points into rows; row
// counts the lines of covers from the top (grid) or 0 / 1 (two rows).
function build(rows, opt) {
    const tab = opt.tab, sort = opt.sort, now = opt.now
    const layout = layoutOf(opt.layout)
    const picked = pick(rows, opt).filter(i => !opt.passes || opt.passes(rows[i]))
    const cmp = compare(sort)
    picked.sort((a, b) => cmp(rows[a], rows[b]))

    // The groups, in order of appearance (the Store without a console: by console, in the
    // consoles' order).
    let list = []
    const byConsole = tab === "store" && !opt.console && !opt.mixed
    if (byConsole) {
        for (const c of opt.consoles || []) {
            const items = picked.filter(i => tabOf(rows[i].platform_slug) === c.slug)
            if (items.length) list.push({ label: c.name, slug: c.slug, items })
        }
        const known = {}
        for (const c of opt.consoles || []) known[c.slug] = true
        const others = picked.filter(i => !known[tabOf(rows[i].platform_slug)])
        if (others.length) list.push({ label: qsTr("Other consoles"), slug: "", items: others })
    } else {
        picked.forEach((i, k) => {
            const label = groupOf(sort, rows[i], k, now)
            const last = list[list.length - 1]
            if (last && last.label === label) last.items.push(i)
            else list.push({ label, slug: "", items: [i] })
        })
        // By name: letters with few games are gathered (A – C) so the shelf is not a row of
        // one-game groups.
        if (sort === "name") {
            const merged = []
            for (const gr of list) {
                const last = merged[merged.length - 1]
                if (last && last.items.length < 6) { last.items = last.items.concat(gr.items); last.to = gr.label }
                else merged.push({ label: gr.label, to: gr.label, slug: "", items: gr.items.slice() })
            }
            list = merged.map(m => ({ label: m.label === m.to ? m.label : m.label + " – " + m.to, slug: "", items: m.items }))
        }
    }

    const z = sizes(layout, opt.width, opt.height)
    const H = opt.tileH || z.tileH
    const sub = i => subOf(sort, rows[i], tab, !!opt.console, now, opt.fmtSize, opt.mixed)
    const widthOf = i => Math.round(H * ratioOf(rows[i]))
    const tiles = [], groups = []
    if (layout === "grid") {
        const W = Math.max(400, opt.width || 1600)
        let y = 0, row = -1
        // Lines filling the width: each line's covers scaled together so its ends meet the edges
        // (one more cover, a little smaller, when that is closer to their height than fewer,
        // larger); the group's last line keeps the height unless it would overflow.
        const lineOf = (ids, scale) => {
            const ws = ids.map(i => Math.round(widthOf(i) * scale))
            return { ids, ws, h: Math.round(H * scale) }
        }
        for (const gr of list) {
            const gi = groups.length
            groups.push({ x: 0, y, w: W, label: gr.label, count: String(gr.items.length), slug: gr.slug })
            y += HEAD
            const lines = []
            let cur = []
            const fit = ids => (W - GRID_GAP * (ids.length - 1)) / ids.reduce((a, i) => a + widthOf(i), 0)
            for (const i of gr.items) {
                const next = cur.concat([i])
                if (cur.length && fit(next) < 1) {
                    const up = fit(cur), down = fit(next)
                    // Fewer covers made larger, or this one in too, made smaller.
                    if (opt.justify && Math.abs(Math.log(down)) < Math.abs(Math.log(up)) && down >= 0.72) { lines.push(lineOf(next, down)); cur = []; continue }
                    lines.push(lineOf(cur, opt.justify ? Math.min(up, 1.3) : 1))
                    cur = [i]
                } else cur = next
            }
            if (cur.length) lines.push(lineOf(cur, Math.min(1, fit(cur))))
            for (const ln of lines) {
                row++
                let x = 0
                ln.ids.forEach((i, k) => {
                    const w = ln.ws[k]
                    tiles.push({ idx: i, x, cx: x + w / 2, y, w, h: ln.h, row, group: gi, sub: sub(i), caption: true })
                    x += w + GRID_GAP
                })
                y += ln.h + CAPTION + GRID_ROW_GAP
            }
            y += GRID_GROUP_GAP
        }
        return { tiles, groups, total: W, totalH: Math.max(0, y - GRID_ROW_GAP - GRID_GROUP_GAP), vertical: true, count: picked.length }
    }
    const n = z.rows
    const minCol = Math.round(H * 0.6)
    let x = 0
    for (const gr of list) {
        const start = x, gi = groups.length
        let cx = x
        for (let k = 0; k < gr.items.length; k += n) {
            const col = gr.items.slice(k, k + n)
            const widths = col.map(widthOf)
            const colW = Math.max(minCol, Math.max.apply(null, widths))
            col.forEach((i, row) => {
                tiles.push({ idx: i, x: cx + (colW - widths[row]) / 2, cx, y: HEAD + row * (H + z.caption + ROW_GAP), w: widths[row], h: H,
                             row, group: gi, sub: sub(i), caption: n > 1 })
            })
            cx += colW + GAP
        }
        const w = Math.max(cx - GAP - start, 240)
        groups.push({ x: start, y: 0, w, label: gr.label, count: String(gr.items.length), slug: gr.slug })
        x = start + w + GROUP_GAP
    }
    return { tiles, groups, total: Math.max(0, x - GROUP_GAP), totalH: HEAD + n * (H + z.caption) + (n - 1) * ROW_GAP, vertical: false, count: picked.length }
}

// The tile reached from tile f going "left", "right", "up" or "down"; f when there is none.
function move(tiles, f, dir, vertical) {
    const cur = tiles[f]
    if (!cur) return f
    if (vertical) {
        // The grid: left and right along the covers, up and down to the nearest cover of the line
        // above or below.
        if (dir === "left") return f > 0 ? f - 1 : f
        if (dir === "right") return f < tiles.length - 1 ? f + 1 : f
        const want = cur.row + (dir === "down" ? 1 : -1)
        let best = f, bd = Infinity
        for (let j = 0; j < tiles.length; j++) {
            const t = tiles[j]
            if (t.row !== want) continue
            const d = Math.abs(t.cx - cur.cx)
            if (d < bd) { bd = d; best = j }
        }
        return best
    }
    if (dir === "up" || dir === "down") {
        const want = dir === "down" ? 1 : 0
        const j = tiles.findIndex(t => t.cx === cur.cx && t.row === want)
        return j >= 0 ? j : f
    }
    const right = dir === "right"
    let edge = null
    for (const t of tiles) {
        if (right ? t.cx > cur.cx + 1 : t.cx < cur.cx - 1)
            edge = edge === null ? t.cx : right ? Math.min(edge, t.cx) : Math.max(edge, t.cx)
    }
    if (edge === null) return f
    let first = -1
    for (let j = 0; j < tiles.length; j++) {
        const t = tiles[j]
        if (t.cx !== edge) continue
        if (t.row === cur.row) return j
        if (first < 0) first = j
    }
    return first
}

// The grid's tiles are drawn by a few delegates that change game as it scrolls: a folder may hold
// thousands. How many are needed to fill any stretch `span` high, and the first tile that shows
// below `top` (the tiles come line by line, from the top).
function poolSize(tiles, span) {
    let most = 0
    for (let a = 0, b = 0; b < tiles.length; b++) {
        while (tiles[b].y - (tiles[a].y + tiles[a].h + CAPTION) > span) a++
        most = Math.max(most, b - a + 1)
    }
    return most
}
function firstShown(tiles, top, pool) {
    let lo = 0, hi = tiles.length
    while (lo < hi) {
        const mid = (lo + hi) >> 1
        if (tiles[mid].y + tiles[mid].h + CAPTION < top) lo = mid + 1; else hi = mid
    }
    return Math.max(0, Math.min(lo, tiles.length - pool))
}

// The tile of the next / previous group (LT / RT): its first one.
function jumpGroup(tiles, f, d) {
    const cur = tiles[f]
    if (!cur) return f
    const want = cur.group + d
    const j = tiles.findIndex(t => t.group === want)
    return j >= 0 ? j : f
}

// ---------- the consoles' order ----------
// Who made each console and when it came out (for the orders by maker and by date).
const MADE = {
    nes: ["Nintendo", 1983], famicom: ["Nintendo", 1983], fds: ["Nintendo", 1986], snes: ["Nintendo", 1990], sfam: ["Nintendo", 1990],
    n64: ["Nintendo", 1996], ngc: ["Nintendo", 2001], wii: ["Nintendo", 2006], wiiu: ["Nintendo", 2012], switch: ["Nintendo", 2017], "switch-2": ["Nintendo", 2025],
    gb: ["Nintendo", 1989], gbc: ["Nintendo", 1998], gba: ["Nintendo", 2001], nds: ["Nintendo", 2004], "3ds": ["Nintendo", 2011],
    n3ds: ["Nintendo", 2014], virtualboy: ["Nintendo", 1995], "pokemon-mini": ["Nintendo", 2001],
    psx: ["Sony", 1994], ps: ["Sony", 1994], ps2: ["Sony", 2000], ps3: ["Sony", 2006], ps4: ["Sony", 2013], ps5: ["Sony", 2020], psp: ["Sony", 2004], psvita: ["Sony", 2011],
    sms: ["Sega", 1985], genesis: ["Sega", 1988], megadrive: ["Sega", 1988], segacd: ["Sega", 1991], sega32: ["Sega", 1994],
    saturn: ["Sega", 1994], dc: ["Sega", 1998], gamegear: ["Sega", 1990],
    xbox: ["Microsoft", 2001], xbox360: ["Microsoft", 2005], xboxone: ["Microsoft", 2013], "series-x-s": ["Microsoft", 2020], "tg16": ["NEC", 1987], pce: ["NEC", 1987], ngp: ["SNK", 1998], neogeo: ["SNK", 1990], neogeoaes: ["SNK", 1990], neogeomvs: ["SNK", 1990], "neo-geo-cd": ["SNK", 1994],
    atari2600: ["Atari", 1977], lynx: ["Atari", 1989], jaguar: ["Atari", 1993], wonderswan: ["Bandai", 1999], arcade: ["Arcade", 1978]
}
function madeBy(slug) { return (MADE[slug] || ["", 0])[0] }
function madeIn(slug) { return (MADE[slug] || ["", 0])[1] }

function consoleOrders() {
    return [
        { id: "played", label: qsTr("Most played"), hint: qsTr("By your play time") },
        { id: "count", label: qsTr("Most games"), hint: qsTr("By their number of games") },
        { id: "year", label: qsTr("Release date"), hint: qsTr("Newest first") },
        { id: "name", label: qsTr("Name"), hint: qsTr("From A to Z") },
        { id: "maker", label: qsTr("Maker, then release"), hint: qsTr("Nintendo, Sony, Sega…, each from its first console to its latest") },
        { id: "maker-name", label: qsTr("Maker, then name"), hint: qsTr("Nintendo, Sony, Sega…, each from A to Z") },
        { id: "custom", label: qsTr("Your order"), hint: qsTr("Move them with LT and RT in the Store") }
    ]
}

// The consoles [{ slug, name, … }] in the order chosen. rows: the library, for the play time and
// the counts (of `tab`'s games); custom: slugs in the order the player put them.
function orderConsoles(consoles, order, rows, tab, custom) {
    const played = {}, count = {}
    for (const g of rows || []) {
        const s = tabOf(g.platform_slug)
        played[s] = (played[s] || 0) + (g.play_seconds || 0)
        if ((tab === "store") !== ready(g)) count[s] = (count[s] || 0) + 1
    }
    const name = (a, b) => String(a.name).localeCompare(String(b.name))
    const keep = consoles.map((c, i) => ({ c, i }))
    const by = {
        played: (a, b) => (played[b.c.slug] || 0) - (played[a.c.slug] || 0) || a.i - b.i,
        count: (a, b) => (count[b.c.slug] || 0) - (count[a.c.slug] || 0) || a.i - b.i,
        year: (a, b) => madeIn(b.c.slug) - madeIn(a.c.slug) || name(a.c, b.c),
        name: (a, b) => name(a.c, b.c),
        maker: (a, b) => (madeBy(a.c.slug) || "~").localeCompare(madeBy(b.c.slug) || "~") || madeIn(a.c.slug) - madeIn(b.c.slug) || name(a.c, b.c),
        "maker-name": (a, b) => (madeBy(a.c.slug) || "~").localeCompare(madeBy(b.c.slug) || "~") || name(a.c, b.c),
        custom: (a, b) => {
            const pa = (custom || []).indexOf(a.c.slug), pb = (custom || []).indexOf(b.c.slug)
            return (pa < 0 ? 1e6 + a.i : pa) - (pb < 0 ? 1e6 + b.i : pb)
        }
    }
    return keep.sort(by[order] || by.played).map(x => x.c)
}

// ---------- the home (P11) ----------

// The library has two sides, never mixed on screen: the games, and the hack-ROMs (X goes from one
// to the other). The games of a side.
function sideOf(rows, hacks) { return (rows || []).filter(g => !!g.hack === !!hacks) }

// The home's row: the games ready here, the last played first (those never played after them, by
// name). Their rom ids, at most n.
function recents(rows, n) {
    const list = (rows || []).filter(ready).sort(compare("played"))
    return list.slice(0, n).map(g => g.rom_id)
}

// The resume offer on the home's first card: the last game played within 30 days of `now`
// (seconds), and its newest save state under 30 days when there is one — the "auto" slot first,
// as the game page resumes it. { rom_id, state: name|null, modified, picture } or null for no
// offer; a null state means "Continue": the game starts normally.
function resumeOffer(firstGame, states, now) {
    if (!firstGame || !firstGame.last_played) return null
    if (now - firstGame.last_played > RESUME_AFTER) return null
    const fresh = (states || []).filter(s => now - s.modified <= RESUME_AFTER)
    const st = fresh.find(s => s.slot === "auto") || fresh[0] || null
    return { rom_id: firstGame.rom_id, state: st ? st.name : null, modified: st ? st.modified : 0, device: st && st.device !== undefined ? st.device : null, picture: !!(st && st.picture) }
}

// Not played for this long, a game played before is to play again (seconds).
const AGAIN_AFTER = 45 * 86400

// Where the player is with a game (its `status`, shared with RomM).
function statusName(s) {
    return ({ todo: qsTr("To play"), playing: qsTr("Playing"), finished: qsTr("Completed"), dropped: qsTr("Dropped") })[s] || ""
}

// Whether a game of the home is in a collection (c: { kind, groups }; now: ms).
function inCollection(c, g, now) {
    switch (c.kind) {
    case "fav": return !!g.favourite
    case "multi": return maxPlayers(g) >= 2
    case "never": return !g.last_played
    case "elsewhere": return waitsHere(g, now)
    case "todo": case "playing": case "finished": return g.status === c.kind
    case "again": return !!g.last_played && (now || Date.now()) / 1000 - g.last_played > AGAIN_AFTER
    case "romm": return (c.groups || []).indexOf(g.group_key) >= 0
    case "console": return tabOf(g.platform_slug) === c.slug
    default: return true
    }
}

// The home's collections: Favourites (always, so it says how to fill it), Two players, Never
// played, To play again, the profile's RomM collections (`romm`: [{ key, name, groups }]), one
// per console with games ready here (in `consoles`' order), then Surprise me (a game at random).
// [{ id, kind: "fav" | "multi" | "never" | "again" | "romm" | "console" | "random", slug, name,
//    count, covers: [up to 4 cover URLs], groups (romm) }]
function collections(rows, consoles, romm, now) {
    const home = (rows || []).filter(ready).sort(compare("played"))
    const make = (id, kind, slug, name, list, logo, groups) => ({ id, kind, slug, name, logo: logo || "", count: list.length,
                                                                  covers: list.filter(g => g.cover).slice(0, 4).map(g => g.cover), groups: groups || [] })
    const of = c => home.filter(g => inCollection(c, g, now))
    const out = [make("fav", "fav", "", qsTr("Favourites"), of({ kind: "fav" }))]
    const away = (rows || []).filter(g => waitsHere(g, now)).sort(compare("played"))
    if (away.length) out.push(make("elsewhere", "elsewhere", "", qsTr("To pick up here"), away))
    for (const [kind, name] of [["playing", statusName("playing")], ["todo", statusName("todo")], ["finished", statusName("finished")], ["multi", qsTr("Two players")], ["never", qsTr("Never played")], ["again", qsTr("To play again")]]) {
        const list = of({ kind })
        if (list.length) out.push(make(kind, kind, "", name, list))
    }
    for (const r of romm || []) {
        const list = of({ kind: "romm", groups: r.groups })
        if (list.length) out.push(make("romm:" + r.key, "romm", "", r.name, list, "", r.groups))
    }
    for (const c of consoles || []) {
        const list = home.filter(g => tabOf(g.platform_slug) === c.slug)
        if (list.length) out.push(make("c:" + c.slug, "console", c.slug, c.name, list, c.logo))
    }
    // Two games at least, or there is nothing to be surprised by. Its covers: the least recently
    // played, the ones a surprise would bring back.
    if (home.length >= 2) out.push(make("random", "random", "", qsTr("Surprise me"), home.slice().reverse()))
    return out
}

// A game of the home at random, not the one played last (its rom id), or -1.
function surprise(rows) {
    const home = (rows || []).filter(ready).sort(compare("played"))
    const pool = home.length > 1 ? home.slice(1) : home
    return pool.length ? pool[Math.floor(Math.random() * pool.length)].rom_id : -1
}

// The Store's consoles, as cards: those with games to discover, in `consoles`' order; before them,
// when there are several, every game together (all: true, slug "").
// [{ slug, name, logo, count (to discover), installed, covers: [up to 3, the newest first], first (its
// newest game's rom id), made ("Nintendo, 2017") }]
function storeCards(rows, consoles) {
    const store = {}, installed = {}
    for (const g of rows || []) {
        const c = tabOf(g.platform_slug)
        if (ready(g)) installed[c] = (installed[c] || 0) + 1
        else (store[c] = store[c] || []).push(g)
    }
    const newest = compare("added")
    const cards = (consoles || []).filter(c => store[c.slug] && store[c.slug].length).map(c => {
        const list = store[c.slug].sort(newest)
        return { slug: c.slug, name: c.name, logo: c.logo || "", photo: c.photo || "", count: list.length, installed: installed[c.slug] || 0,
                 covers: list.filter(g => g.cover).slice(0, 3).map(g => g.cover), first: list[0].rom_id,
                 made: madeBy(c.slug) ? madeBy(c.slug) + (madeIn(c.slug) ? ", " + madeIn(c.slug) : "") : "",
                 year: madeIn(c.slug) || 0 }
    })
    if (cards.length < 2) return cards
    const every = cards.reduce((l, c) => l.concat(store[c.slug]), []).sort(newest)
    const hacks = every.every(g => g.hack)
    return [{ all: true, slug: "", name: hacks ? qsTr("All hack-ROMs") : qsTr("All games"), logo: "", photo: "", count: every.length,
              installed: cards.reduce((n, c) => n + c.installed, 0), covers: every.filter(g => g.cover).slice(0, 3).map(g => g.cover),
              first: every[0].rom_id, made: "", year: 0 }].concat(cards)
}
