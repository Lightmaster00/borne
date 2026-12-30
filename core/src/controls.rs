//! A game's controls, chosen in its settings: which controller is player 1, the face buttons as
//! they are or swapped (A↔B, X↔Y), the left stick also as the D-pad (RetroArch), and which
//! button each pad button acts as. Applied to every emulator Borne sets up: RetroArch through a
//! remap file for the game, the standalone ones through their controller settings, written before
//! each game (gamesettings::controllers).

use crate::state::Shared;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// The pad's buttons, as RetroArch's RetroPad names them, with their RetroPad ids.
pub const BUTTONS: [(&str, u8); 10] =
    [("a", 8), ("b", 0), ("x", 9), ("y", 1), ("l", 10), ("r", 11), ("l2", 12), ("r2", 13), ("start", 3), ("select", 2)];
/// The other RetroPad buttons, kept as they are in the remap file.
const OTHERS: [(&str, u8); 6] = [("up", 4), ("down", 5), ("left", 6), ("right", 7), ("l3", 14), ("r3", 15)];

/// The programs whose controller Borne writes (the others read the pad as they find it).
const APPLIES: [&str; 12] =
    ["retroarch", "dolphin", "pcsx2", "duckstation", "eden", "citron", "ryubing", "rpcs3", "azahar", "shadps4", "cemu", "vita3k"];

/// For each pad-space button (a, b, x, y, l, r, l2, r2, start, select), the pad button that gives
/// it in this game, or None when the game's controls leave it on no button.
pub fn sources(app: &Shared, group: &str) -> Vec<(&'static str, Option<&'static str>)> {
    let m = mapping(app, group);
    BUTTONS.iter().map(|(logical, id)| (*logical, m.iter().find(|(_, target)| target == id).map(|(pad, _)| *pad))).collect()
}

/// Player 1's controller for this game, among the `pads` connected now (with their GUIDs): the
/// pad chosen for it, found again by name and GUID wherever it is plugged now; the pad last used
/// in Borne when none was chosen (the one in the player's hands); else the first.
pub fn pad_index(app: &Shared, group: &str, pads: &[String], guids: &[String], last: Option<usize>) -> usize {
    let count = pads.len();
    let chosen = get(app, group, "pad").0.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
    let id = app.db.setting(&key(group, "pad.id")).unwrap_or_default();
    if chosen.is_some() && !id.is_empty() {
        let at = |i: usize| format!("{}|{}", pads[i], guids.get(i).map(String::as_str).unwrap_or(""));
        // The same pad at the place chosen, else the first of its kind.
        if let Some(i) = chosen.filter(|i| *i < count && at(*i) == id).or_else(|| (0..count).find(|i| at(*i) == id)) {
            return i;
        }
    }
    chosen.filter(|i| *i < count).or_else(|| last.filter(|i| *i < count)).unwrap_or(0)
}

/// How many players a console's emulators take, one pad each: eight on the Switch (its
/// emulators have eight player slots), five on the Super Nintendo (a pad and a multitap of four),
/// four elsewhere.
pub fn max_players(slug: &str) -> usize {
    match slug {
        "switch" => 8,
        "snes" | "sfam" => 5,
        _ => 4,
    }
}

/// The multitap a console needed for more than two players, and which one this game takes:
/// "snes" (Super Multitap), "teamplayer" (Sega's Team Player), "wayplay" (EA's 4 Way Play, for
/// EA's own games), "psx" or "ps2" (the multitap in port 1). Only for a game made for more than
/// two players with three pads or more connected: a multitap plugged in can upset a game that
/// does not expect one.
pub fn multitap(app: &Shared, group: &str, players: usize) -> Option<&'static str> {
    if players < 3 {
        return None;
    }
    let games = app.db.group(group);
    let first = games.first()?;
    let extras: Vec<Value> =
        games.iter().filter_map(|g| app.db.game_extra(g.rom_id)).filter_map(|e| serde_json::from_str(&e).ok()).collect();
    let (most, _, _) = crate::criteria::of(&extras, first.players.as_deref().unwrap_or(""), first.genres.as_deref().unwrap_or(""));
    if most <= 2 {
        return None;
    }
    let by_ea = extras.iter().any(|e| {
        e["companies"].as_array().into_iter().flatten().filter_map(|c| c.as_str()).any(|c| {
            let c = c.to_lowercase();
            c.contains("electronic arts") || c.starts_with("ea ")
        })
    });
    match first.platform_slug.as_str() {
        "snes" | "sfam" => Some("snes"),
        "genesis" | "megadrive" => Some(if by_ea { "wayplay" } else { "teamplayer" }),
        "psx" => Some("psx"),
        "ps2" => Some("ps2"),
        _ => None,
    }
}

/// The players of a game: player 1's pad first, then the other connected pads in order (local
/// multiplayer), as many as its console takes (`max_players`).
pub fn players(app: &Shared, group: &str) -> Vec<crate::gamesettings::PadRef> {
    players_placed(app, group).into_iter().map(|(p, _)| p).collect()
}

/// The players chosen on the "Who's playing?" screen for the game being started: its group and
/// the pads' places (PadState.pads), player 1 first. Set by each start of a game (POST …/play),
/// cleared when the next one comes without it.
static CHOSEN: std::sync::Mutex<Option<(String, Vec<usize>)>> = std::sync::Mutex::new(None);

/// The players the next game starts with: Some(places) from the "Who's playing?" screen, None
/// for every pad connected.
pub fn choose_players(group: &str, places: Option<Vec<usize>>) {
    *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()) = places.map(|p| (group.to_string(), p));
}

/// The number SDL gives each pad ("SDL-1" in PCSX2 and DuckStation), from the pads' system names:
/// in their order, but Steam's virtual pads carry their own ("Microsoft X-Box 360 pad 1"), which is
/// not 0 when Steam holds, or held, another.
fn sdl_numbers(names: &[&str]) -> Vec<usize> {
    let mut taken: Vec<usize> = vec![];
    for name in names {
        let steams = name.strip_prefix("Microsoft X-Box 360 pad ").and_then(|n| n.trim().parse::<usize>().ok());
        let free = || (0..).find(|n| !taken.contains(n)).unwrap_or(0);
        let number = steams.filter(|n| !taken.contains(n)).unwrap_or_else(free);
        taken.push(number);
    }
    taken
}

/// The players, each with its pad's place among every pad connected (Steam's hidden ones too):
/// RetroArch reads the pads itself and numbers them all.
pub fn players_placed(app: &Shared, group: &str) -> Vec<(crate::gamesettings::PadRef, usize)> {
    let (all, all_guids, ids, names, last, mirrors) = {
        let s = app.pads.lock().unwrap_or_else(|e| e.into_inner());
        (s.pads.clone(), s.guids.clone(), s.ids.clone(), s.os_names.clone(), s.last, s.mirrors.clone())
    };
    // Started from Steam, the emulators do not see the pads Steam hides (they play through its
    // virtual pad): those are left out, and the numbering is that of the pads they see.
    let hidden = crate::pad::steam_hidden();
    let visible: Vec<usize> = (0..all.len()).filter(|i| !hidden.contains(ids.get(*i).unwrap_or(&(0, 0)))).collect();
    let pads: Vec<String> = visible.iter().map(|i| all[*i].clone()).collect();
    let guids: Vec<String> = visible.iter().filter_map(|i| all_guids.get(*i).cloned()).collect();
    if pads.is_empty() {
        return vec![];
    }
    let numbers = sdl_numbers(&visible.iter().map(|i| names.get(*i).map(String::as_str).unwrap_or("")).collect::<Vec<_>>());
    // The pad in the player's hands (among those seen); when Steam hides it, Steam's virtual pad
    // (vendor 0x28de) stands for it.
    let last = last
        .and_then(|l| visible.iter().position(|i| *i == l))
        .or_else(|| last.and(visible.iter().position(|i| ids.get(*i).map(|x| x.0 == 0x28de).unwrap_or(false))));
    // The players who joined on the "Who's playing?" screen, in that order (and only them); else
    // the game's pad (or the one in hand) first, then every other one.
    let chosen: Option<Vec<usize>> = CHOSEN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|(g, _)| g == group)
        .map(|(_, places)| places.iter().filter_map(|p| visible.iter().position(|v| v == p)).collect())
        .filter(|v: &Vec<usize>| !v.is_empty());
    let order: Vec<usize> = match chosen {
        Some(v) => v,
        None => {
            let first = pad_index(app, group, &pads, &guids, last);
            std::iter::once(first).chain((0..pads.len()).filter(|i| *i != first)).collect()
        }
    };
    order
        .into_iter()
        // One controller seen twice is one player (its other face stays counted in the numbering:
        // the emulators see it too).
        .filter(|i| !mirrors.contains(&visible[*i]))
        .take(max_players(&group.strip_prefix("@console:").map(String::from).or_else(|| console_of(app, group)).unwrap_or_default()))
        .map(|i| {
            (
                crate::gamesettings::PadRef {
                    index: numbers[i],
                    name: pads[i].clone(),
                    guid: guids.get(i).cloned(),
                    rank: pads[..=i].iter().filter(|n| **n == pads[i]).count(),
                },
                visible[i],
            )
        })
        .collect()
}

/// RetroArch's names of a core's library: its remaps live in a folder of that name. The display
/// name is tried too, for a core missing here.
fn library_names(core: &str, display: &str) -> Vec<String> {
    let known = match core {
        "nestopia" => "Nestopia",
        "mednafen_wswan" => "Beetle WonderSwan",
        "mednafen_ngp" => "Beetle NeoPop",
        "stella" => "Stella",
        "fbneo" => "FinalBurn Neo",
        "vecx" => "VecX",
        _ => display,
    };
    let mut v = vec![known.to_string()];
    if known != display {
        v.push(display.to_string());
    }
    v
}

fn key(group: &str, k: &str) -> String {
    format!("controls.game.{group}.{k}")
}

/// The values a setting takes; the first is the default.
fn values(k: &str) -> Vec<String> {
    match k {
        "pad" => ["auto", "1", "2", "3", "4"].iter().map(|s| s.to_string()).collect(),
        "face" => vec!["same".into(), "swap".into()],
        "stick" => vec!["stick".into(), "dpad".into()],
        "pointer" => vec!["right".into(), "left".into()],
        "pointer.move" => vec!["stay".into(), "follow".into()],
        "pointer.reach" => vec!["normal".into(), "wide".into()],
        _ if k.starts_with("map.") => std::iter::once("same".to_string()).chain(BUTTONS.iter().map(|b| b.0.to_string())).collect(),
        _ => vec![],
    }
}

/// How the Wii Remote is pointed: which stick, how the pointer moves, how far it goes. Kept for
/// the Wii and its games only.
const POINTER: [&str; 3] = ["pointer", "pointer.move", "pointer.reach"];

/// The pointer's settings for a Wii game.
pub fn pointer(app: &Shared, group: &str) -> crate::gamesettings::Pointer {
    let is = |k: &str, v: &str| get(app, group, k).0 == v;
    crate::gamesettings::Pointer { left: is("pointer", "left"), follow: is("pointer.move", "follow"), wide: is("pointer.reach", "wide") }
}

fn keys() -> Vec<String> {
    let mut k: Vec<String> = vec!["pad".into(), "face".into(), "stick".into()];
    k.extend(POINTER.map(String::from));
    k.extend(BUTTONS.iter().map(|b| format!("map.{}", b.0)));
    k
}

/// The group under which the controls for every game are kept.
pub const ALL_GAMES: &str = "@all";

/// The group under which a console's controls are kept (between every game's and a game's own).
pub fn console_group(slug: &str) -> String {
    format!("@console:{slug}")
}

/// The console a game's group belongs to.
fn console_of(app: &Shared, group: &str) -> Option<String> {
    app.db.group(group).into_iter().next().map(|g| g.platform_slug)
}

// ---------- The controller the console sees ----------
//
// Some consoles had several controllers, and some games want one of them: a Switch game made for
// the Joy-Con (no Pro Controller), a Wii game played with the Wii Remote held sideways. "device"
// is the one the emulator shows the game, chosen for the console (Settings → Consoles) or the
// game, the first of the list by default. Written by gamesettings::controllers_as.

/// The controllers a console's games can be shown, the first the default.
pub fn devices(console: &str) -> &'static [&'static str] {
    match console {
        "switch" => &["pro", "dual", "handheld"],
        "wii" => &["nunchuk", "remote", "sideways", "classic"],
        "wiiu" => &["gamepad", "pro"],
        _ => &[],
    }
}

/// The controller a game is known to want, when it does not take the console's usual one: the
/// Pokémon Let's Go games refuse the Pro Controller and, on a TV, want a single Joy-Con shaken to
/// throw a Poké Ball; in hand (undocked) they play with the buttons alone, so they are shown the
/// handheld console (and run undocked, emulators/launch.rs). These Wii games are played sideways.
pub fn wanted_device(console: &str, name: &str) -> Option<&'static str> {
    let n = name.to_lowercase().replace(['’', '‘'], "'").replace("pokémon", "pokemon");
    let squeezed: String = n.chars().filter(|c| c.is_alphanumeric()).collect();
    match console {
        "switch" if squeezed.contains("letsgopikachu") || squeezed.contains("letsgoeevee") => Some("handheld"),
        "wii"
            if n.contains("new super mario bros. wii")
                || n.contains("new super mario bros wii")
                || n.contains("super paper mario")
                || n.contains("kirby's return to dream land")
                || n.contains("kirby's adventure wii")
                || n.contains("warioware: smooth moves") =>
        {
            Some("sideways")
        }
        _ => None,
    }
}

fn console_level(app: &Shared, group: &str) -> String {
    if group == ALL_GAMES {
        String::new()
    } else if let Some(c) = group.strip_prefix("@console:") {
        c.to_string()
    } else {
        console_of(app, group).unwrap_or_default()
    }
}

fn own_device(app: &Shared, group: &str, console: &str) -> Option<String> {
    app.db.setting(&key(group, "device")).filter(|v| devices(console).contains(&v.as_str()))
}

/// The controller of a level without one of its own: for a game, the one it is known to want,
/// else its console's; for a console, the first of its list.
fn device_inherited(app: &Shared, group: &str, console: &str) -> String {
    let list = devices(console);
    if list.is_empty() {
        return String::new();
    }
    if !group.starts_with('@') {
        let name = app.db.group(group).into_iter().next().map(|g| g.name).unwrap_or_default();
        if let Some(d) = wanted_device(console, &name) {
            return d.to_string();
        }
        if let Some(d) = own_device(app, &console_group(console), console) {
            return d;
        }
    }
    list[0].to_string()
}

/// The controller the emulator shows this game ("" for a console without a choice).
pub fn device(app: &Shared, group: &str) -> String {
    let console = console_level(app, group);
    own_device(app, group, &console).unwrap_or_else(|| device_inherited(app, group, &console))
}

fn set_device(app: &Shared, group: &str, value: &str) -> Result<(), String> {
    let console = console_level(app, group);
    let list = devices(&console);
    if list.is_empty() {
        return Err("unknown setting".into());
    }
    if value == "default" || value == device_inherited(app, group, &console) {
        app.db.set_setting(&key(group, "device"), "");
        return Ok(());
    }
    if !list.contains(&value) {
        return Err("unknown value".into());
    }
    app.db.set_setting(&key(group, "device"), value);
    Ok(())
}

fn own(app: &Shared, group: &str, k: &str) -> Option<String> {
    let vals = values(k);
    app.db.setting(&key(group, k)).filter(|v| vals.contains(v))
}

/// The level above this one: a game's console, then every game.
fn parent(app: &Shared, group: &str) -> Option<String> {
    if group == ALL_GAMES {
        None
    } else if group.starts_with("@console:") {
        Some(ALL_GAMES.to_string())
    } else {
        Some(console_of(app, group).map(|c| console_group(&c)).unwrap_or_else(|| ALL_GAMES.to_string()))
    }
}

/// What a level gets without a value of its own: its console's, else every game's (the pad is
/// always chosen per game), else the default.
fn inherited(app: &Shared, group: &str, k: &str) -> String {
    let mut up = if k == "pad" { None } else { parent(app, group) };
    while let Some(g) = up {
        if let Some(v) = own(app, &g, k) {
            return v;
        }
        up = parent(app, &g);
    }
    values(k)[0].clone()
}

fn get(app: &Shared, group: &str, k: &str) -> (String, bool) {
    match own(app, group, k) {
        Some(v) => (v, true),
        None => (inherited(app, group, k), false),
    }
}

/// The game's controls: each setting with its values and whether the game has its own, the
/// connected controllers, and whether the game's emulator takes them (RetroArch).
pub fn view(app: &Shared, group: &str, program: &str) -> Value {
    let (pads, ids) = {
        let p = app.pads.lock().unwrap_or_else(|e| e.into_inner());
        (p.pads.clone(), p.ids.clone())
    };
    // The kind of pad in the player's hands, to name its buttons as printed on it.
    let vendor = players(app, if group.starts_with('@') { "" } else { group })
        .first()
        .and_then(|p| pads.iter().position(|n| *n == p.name))
        .and_then(|i| ids.get(i))
        .map(|x| x.0)
        .unwrap_or(0);
    let family = match vendor {
        0x057e => "nintendo",
        0x054c => "playstation",
        _ => "xbox",
    };
    // Which pad button gives each of the console's buttons now.
    let buttons: Vec<Value> = sources(app, group).iter().map(|(l, p)| json!({ "button": l, "pad": p })).collect();
    let level = if group == ALL_GAMES {
        "all"
    } else if group.starts_with("@console:") {
        "console"
    } else {
        "game"
    };
    let console =
        if level == "console" { group.trim_start_matches("@console:").to_string() } else { console_of(app, group).unwrap_or_default() };
    // The pointer is the Wii Remote's, held to point.
    let points = console == "wii" && matches!(device(app, group).as_str(), "nunchuk" | "remote");
    let mut options: Vec<Value> = keys()
        .iter()
        .filter(|k| level == "game" || k.as_str() != "pad")
        .filter(|k| !POINTER.contains(&k.as_str()) || points)
        .map(|k| {
            let (value, own) = get(app, group, k);
            json!({ "key": k, "value": value, "own": own, "inherited": inherited(app, group, k), "values": values(k) })
        })
        .collect();
    // The controller the console sees, where it has a choice.
    let list = devices(&console);
    let wanted = if level == "game" {
        let name = app.db.group(group).into_iter().next().map(|g| g.name).unwrap_or_default();
        wanted_device(&console, &name)
    } else {
        None
    };
    if !list.is_empty() {
        let mine = own_device(app, group, &console);
        options.insert(
            0,
            json!({ "key": "device", "value": device(app, group), "own": mine.is_some(),
                    "inherited": device_inherited(app, group, &console), "values": list, "wanted": wanted }),
        );
    }
    json!({
        "applies": program.is_empty() && level != "game" || APPLIES.contains(&program),
        "stick": program.is_empty() && level != "game" || program == "retroarch",
        "emulator": crate::emulators::program(program).map(|p| p.name.clone()),
        "program": program,
        "pads": pads,
        "options": options,
        "level": level,
        "console": console,
        "family": family,
        "buttons": buttons,
        // The PlayStation's cross can be chosen by pressing it (null: nothing to choose).
        "cross": nintendo_behind_steam(app).then(|| app.db.setting(CROSS).unwrap_or_default()),
    })
}

pub fn set(app: &Shared, group: &str, k: &str, value: &str) -> Result<(), String> {
    if k == "device" {
        return set_device(app, group, value);
    }
    // Everything of this level back to the level above.
    if k == "*" {
        for k in keys() {
            app.db.set_setting(&key(group, &k), "");
        }
        app.db.set_setting(&key(group, "device"), "");
        app.db.set_setting(&key(group, "pad.id"), "");
        return Ok(());
    }
    // The buttons only (the layout and the stick kept).
    if k == "map.*" {
        for (b, _) in BUTTONS {
            app.db.set_setting(&key(group, &format!("map.{b}")), "");
        }
        return Ok(());
    }
    let vals = values(k);
    if vals.is_empty() || (group.starts_with('@') && k == "pad") || (POINTER.contains(&k) && console_level(app, group) != "wii") {
        return Err("unknown setting".into());
    }
    // A game set back to what it would get anyway keeps nothing of its own.
    if value == "default" || (value == vals[0] && group == ALL_GAMES) || (group != ALL_GAMES && value == inherited(app, group, k)) {
        app.db.set_setting(&key(group, k), "");
        if k == "pad" {
            app.db.set_setting(&key(group, "pad.id"), "");
        }
        return Ok(());
    }
    if !vals.iter().any(|v| v == value) {
        return Err("unknown value".into());
    }
    app.db.set_setting(&key(group, k), value);
    if k == "pad" {
        // The pad itself is remembered (name and GUID), not only its place.
        let s = app.pads.lock().unwrap_or_else(|e| e.into_inner());
        let i = value.parse::<usize>().unwrap_or(1).saturating_sub(1);
        let id = s.pads.get(i).map(|n| format!("{n}|{}", s.guids.get(i).map(String::as_str).unwrap_or(""))).unwrap_or_default();
        app.db.set_setting(&key(group, "pad.id"), &id);
    }
    Ok(())
}

/// "Press the button for…": the pad button `pad` now gives the console's button `button` (both in
/// the controls' names), at this level. The level's buttons are first written out as they are
/// now (so nothing else moves), then the two pad buttons concerned trade what they give.
pub fn assign(app: &Shared, group: &str, button: &str, pad: &str) -> Result<(), String> {
    let name = |id: u8| BUTTONS.iter().find(|b| b.1 == id).map(|b| b.0);
    if name_ok(button).is_none() || name_ok(pad).is_none() {
        return Err("unknown button".into());
    }
    let now: Vec<(&'static str, &'static str)> = mapping(app, group).into_iter().filter_map(|(p, id)| Some((p, name(id)?))).collect();
    let mut gives: std::collections::HashMap<&str, &str> = now.iter().copied().collect();
    let before = gives.get(pad).copied().unwrap_or(pad);
    // The pad button that gave `button` until now takes what `pad` gave.
    if let Some((other, _)) = now.iter().find(|(p, b)| *b == button && *p != pad) {
        gives.insert(other, before);
    }
    gives.insert(pad, button);
    for (p, b) in gives {
        app.db.set_setting(&key(group, &format!("map.{p}")), b);
    }
    Ok(())
}

fn name_ok(b: &str) -> Option<&'static str> {
    BUTTONS.iter().find(|x| x.0 == b).map(|x| x.0)
}

/// The button the player wants for the PlayStation's cross, on a Nintendo pad behind Steam: "a" or
/// "b" (bottom or right, as the emulators hear it), "later" when the question was left.
const CROSS: &str = "controls.cross.raw";

/// The answers and swaps of before: they were made while some emulators' SDL swapped the buttons a
/// second time (`neutral_note`), and would now be wrong. Dropped once.
const CROSS_BEFORE: &str = "controls.cross";

pub fn forget_old_cross(app: &Shared) {
    forget_plain_maps(app);
    if app.db.setting(CROSS_BEFORE).is_none_or(|v| v.is_empty()) || !nintendo_behind_steam(app) {
        return;
    }
    for c in ["psx", "ps", "ps2", "ps3", "psp"] {
        if own(app, &console_group(c), "face").as_deref() == Some("swap") {
            app.db.set_setting(&key(&console_group(c), "face"), "");
        }
    }
    app.db.set_setting(CROSS_BEFORE, "");
    app.db.log("controls", "PlayStation buttons: the old answer is dropped, they are put in their places");
}

/// The PlayStations' buttons written out one by one, each as itself: left by a button chosen, then
/// chosen back, while they were exchanged twice. They say nothing, and would keep the buttons from
/// being put in their places. Dropped once; one that says something stays.
fn forget_plain_maps(app: &Shared) {
    const DONE: &str = "controls.plain_maps";
    if app.db.setting(DONE).is_some() || !nintendo_behind_steam(app) {
        return;
    }
    let mut groups: std::collections::BTreeMap<String, usize> = Default::default();
    for (k, v) in app.db.settings_with_prefix("controls.game.") {
        let Some((group, button)) = k.strip_prefix("controls.game.").and_then(|r| r.rsplit_once(".map.")) else { continue };
        let console = group.strip_prefix("@console:").unwrap_or(group).split(':').next().unwrap_or("");
        if ["psx", "ps", "ps2", "ps3", "psp"].contains(&console) && v == button {
            *groups.entry(group.to_string()).or_default() += 1;
        }
    }
    for (group, _) in groups.iter().filter(|(_, n)| **n == BUTTONS.len()) {
        BUTTONS.iter().for_each(|b| app.db.set_setting(&key(group, &format!("map.{}", b.0)), ""));
        app.db.log("controls", &format!("{group}: buttons written out as they are by default, dropped"));
    }
    app.db.set_setting(DONE, "1");
}

fn is_playstation(app: &Shared, group: &str) -> bool {
    let c = if let Some(c) = group.strip_prefix("@console:") { Some(c.to_string()) } else { console_of(app, group) };
    c.is_some_and(|c| matches!(c.as_str(), "psx" | "ps" | "ps2" | "ps3" | "psp") || c.starts_with("ps4"))
}

/// A Nintendo pad played through Steam's virtual one, hidden by Steam or not (on some systems it
/// leaves the real pad visible beside its own). Steam lays its buttons out by letters or by place,
/// as set there, and says nowhere which.
fn nintendo_behind_steam(app: &Shared) -> bool {
    let s = app.pads.lock().unwrap_or_else(|e| e.into_inner());
    s.ids.iter().any(|x| x.0 == 0x28de) && (crate::pad::steam_hidden().iter().any(|x| x.0 == 0x057e) || s.ids.iter().any(|x| x.0 == 0x057e))
}

/// A Nintendo pad in the player's hands, heard without Steam: its buttons are given by place.
fn nintendo_direct(app: &Shared) -> bool {
    let s = app.pads.lock().unwrap_or_else(|e| e.into_inner());
    !s.ids.iter().any(|x| x.0 == 0x28de) && s.ids.get(s.last.unwrap_or(0)).is_some_and(|x| x.0 == 0x057e)
}

/// Whether to ask, before this game, which button is the cross: only when no press was heard on
/// both the pad and Steam's own, which says how Steam lays it out.
pub fn asks_cross(app: &Shared, group: &str) -> bool {
    !crate::pad::steam_layout_seen()
        && app.db.setting(CROSS).is_none_or(|c| c.is_empty())
        && is_playstation(app, group)
        && nintendo_behind_steam(app)
}

/// The player's answer: the button pressed, or "later" (not asked again; Settings has it).
pub fn choose_cross(app: &Shared, pressed: &str) -> Result<(), String> {
    if !["a", "b", "later"].contains(&pressed) {
        return Err("the cross is on the bottom button or the right one".into());
    }
    if pressed != "later" {
        // The answer is the whole truth: a layout swapped by hand to make up for it would undo it.
        for g in std::iter::once(ALL_GAMES.to_string()).chain(["psx", "ps2", "ps3", "psp"].iter().map(|c| console_group(c))) {
            if own(app, &g, "face").as_deref() == Some("swap") {
                app.db.set_setting(&key(&g, "face"), "");
            }
        }
    }
    app.db.set_setting(CROSS, pressed);
    app.db.log("controls", &format!("PlayStation cross on Steam's button: {pressed}"));
    Ok(())
}

/// Which RetroPad button each pad button presses for this game (by RetroPad id).
fn mapping(app: &Shared, group: &str) -> Vec<(&'static str, u8)> {
    let id = |name: &str| BUTTONS.iter().find(|b| b.0 == name).map(|b| b.1);
    // Started from Steam with a Nintendo pad, the game plays on Steam's virtual pad, which Steam
    // lays out by the letters (its A where the Nintendo A is, on the right): its buttons are put
    // back in their places, as with the pad itself.
    // Steam's "Nintendo button layout" can be off, though: then it lays them out by place already.
    // Which one is seen from the presses heard on both pads (pad.rs).
    let behind = nintendo_behind_steam(app);
    let swapped = get(app, group, "face").0 == "swap";
    // The two pairs exchanged: A and B, X and Y.
    let (ab, xy) = if is_playstation(app, group) && (behind || nintendo_direct(app)) {
        // A PlayStation's games: ✕ on A and ○ on B, as a Switch confirms and goes back, unless the
        // player answered otherwise (`choose_cross`); □ and △ where they are, on Y and X.
        let letters = behind && crate::pad::steam_by_letters();
        let answer = app.db.setting(CROSS).filter(|c| behind && matches!(c.as_str(), "a" | "b"));
        (answer.map_or(!letters, |c| c == "b") != swapped, letters != swapped)
    } else {
        let swap = swapped != (behind && crate::pad::steam_by_letters());
        (swap, swap)
    };
    BUTTONS
        .iter()
        .map(|(name, own)| {
            let swapped = match *name {
                "a" if ab => id("b").unwrap(),
                "b" if ab => id("a").unwrap(),
                "x" if xy => id("y").unwrap(),
                "y" if xy => id("x").unwrap(),
                _ => *own,
            };
            let chosen = get(app, group, &format!("map.{name}")).0;
            (*name, if chosen == "same" { swapped } else { id(&chosen).unwrap_or(*own) })
        })
        .collect()
}

/// Cores of consoles whose pads had no analog stick: there the left stick also moves as the D-pad
/// unless chosen otherwise (the games read the D-pad only).
const DIGITAL_CORES: &[&str] = &[
    "snes9x",
    "bsnes",
    "nestopia",
    "fceumm",
    "mesen",
    "genesis_plus_gx",
    "picodrive",
    "blastem",
    "mgba",
    "gambatte",
    "sameboy",
    "gearboy",
    "mednafen_pce",
    "mednafen_pce_fast",
    "mednafen_supergrafx",
    "fbneo",
    "mame",
    "mame2003_plus",
    "stella",
    "mednafen_ngp",
    "mednafen_wswan",
    "mednafen_saturn",
    "yabause",
    "yabasanshiro",
    "kronos",
    "vecx",
    "prosystem",
    "handy",
    "bluemsx",
    "opera",
    "gearsystem",
    "smsplus",
    "virtualjaguar",
    "mednafen_vb",
    "pokemini",
    "atari800",
];

/// Whether the left stick also moves as the D-pad: as chosen for the game, else for every game,
/// else on consoles without analog stick.
fn stick_moves_dpad(app: &Shared, group: &str, core: &str) -> bool {
    let console = console_of(app, group).map(|c| console_group(&c)).unwrap_or_default();
    match own(app, group, "stick").or_else(|| own(app, &console, "stick")).or_else(|| own(app, ALL_GAMES, "stick")) {
        Some(v) => v == "dpad",
        None => DIGITAL_CORES.contains(&core),
    }
}

/// RetroArch: the settings for the main configuration, and the game's remap file written under
/// `remaps` for the core (`core`, `display`: its id and name), named after the game file.
pub fn retroarch(app: &Shared, group: &str, remaps: &Path, core: &str, display: &str, rom: &Path, language: &str) -> Vec<(String, String)> {
    let mut v = vec![
        ("auto_remaps_enable".to_string(), "true".to_string()),
        ("input_remap_binds_enable".into(), "true".into()),
        ("input_remapping_directory".into(), remaps.to_string_lossy().replace('"', "")),
        ("input_player1_analog_dpad_mode".into(), if stick_moves_dpad(app, group, core) { "1" } else { "0" }.into()),
    ];
    // One player per pad in hands: a pad is never two players at once (with Steam Input, the
    // pad itself and Steam's virtual pad are both seen by RetroArch; only one of them plays).
    let placed = players_placed(app, group);
    for (n, (_, full)) in placed.iter().enumerate() {
        v.push((format!("input_player{}_joypad_index", n + 1), full.to_string()));
    }
    // A pad plugged in during the game joins it: the places left (up to the console's players)
    // wait for the pads RetroArch numbers next, after every pad connected now. Pads connected now
    // but not chosen on "Who's playing?" keep out.
    let connected = app.pads.lock().unwrap_or_else(|e| e.into_inner()).pads.len();
    let most = max_players(&group.strip_prefix("@console:").map(String::from).or_else(|| console_of(app, group)).unwrap_or_default());
    for (k, n) in (placed.len()..most).enumerate() {
        v.push((format!("input_player{}_joypad_index", n + 1), (connected + k).to_string()));
    }
    v.push(("input_max_users".into(), most.max(placed.len()).max(1).to_string()));
    // The console's multitap for a game made for more than two (`multitap`), in the core's own
    // device numbers (RETRO_DEVICE_SUBCLASS of the joypad, from each core's sources). This file is
    // written anew for each game: the next one starts without it.
    let tap = multitap(app, group, placed.len());
    match (core, tap) {
        // Snes9x and bsnes: the Super Multitap in port 2, players 2 to 5 on it.
        ("snes9x", Some("snes")) => v.push(("input_libretro_device_p2".into(), "257".into())),
        (c, Some("snes")) if c.starts_with("bsnes") => v.push(("input_libretro_device_p2".into(), "257".into())),
        // Genesis Plus GX: Sega's Team Player in port 1 (6-button pads), players 1 to 4 on it; EA's
        // 4 Way Play takes both ports.
        ("genesis_plus_gx", Some("teamplayer")) => v.push(("input_libretro_device_p1".into(), "1793".into())),
        ("genesis_plus_gx", Some("wayplay")) => {
            v.push(("input_libretro_device_p1".into(), "1281".into()));
            v.push(("input_libretro_device_p2".into(), "1281".into()));
        }
        _ => {}
    }
    // Cores that set their multitap among their core options (SwanStation, PicoDrive, Beetle PSX):
    // a file of options of its own, written each time (none for a game without it).
    let options: Vec<(&str, &str)> = match (core, tap) {
        ("swanstation", t) => vec![("swanstation_ControllerPorts_MultitapMode", if t == Some("psx") { "Port1Only" } else { "Disabled" })],
        ("picodrive", Some("teamplayer")) => vec![("picodrive_input1", "team player")],
        ("picodrive", Some("wayplay")) => vec![("picodrive_input1", "4way play")],
        ("mednafen_psx_hw", Some("psx")) => vec![("beetle_psx_hw_enable_multitap_port1", "enabled")],
        ("mednafen_psx", Some("psx")) => vec![("beetle_psx_enable_multitap_port1", "enabled")],
        // NeoCD: a save file for each game (one for all of them otherwise, which would never go to
        // RomM with its game), and a console that speaks English unless Borne speaks Japanese.
        // Dreamcast and Saturn: the language is the console's, not the frontend's (English unless
        // told); these consoles know six.
        ("flycast", _) => vec![(
            "reicast_language",
            match language {
                "ja" => "Japanese",
                "de" => "German",
                "fr" => "French",
                "es" => "Spanish",
                "it" => "Italian",
                _ => "English",
            },
        )],
        ("mednafen_saturn", _) => vec![(
            "beetle_saturn_autortc_lang",
            match language {
                "ja" => "japanese",
                "de" => "german",
                "fr" => "french",
                "es" => "spanish",
                "it" => "italian",
                _ => "english",
            },
        )],
        ("yabasanshiro", _) => vec![(
            "yabasanshiro_system_language",
            match language {
                "ja" => "japanese",
                "de" => "deutsch",
                "fr" => "french",
                "es" => "spanish",
                "it" => "italian",
                _ => "english",
            },
        )],
        ("neocd", _) => {
            let japanese = language == "ja";
            vec![("neocd_per_content_saves", "On"), ("neocd_region", if japanese { "Japan" } else { "USA" })]
        }
        _ => vec![],
    };
    if !options.is_empty() {
        let opt = remaps.with_file_name(format!("{core}.opt"));
        // The core's other options, changed in RetroArch's own menu, stay.
        let mut text: String = std::fs::read_to_string(&opt)
            .unwrap_or_default()
            .lines()
            .filter(|l| l.split_once('=').is_some_and(|(k, _)| !options.iter().any(|(o, _)| *o == k.trim())))
            .map(|l| format!("{l}\n"))
            .collect();
        text.extend(options.iter().map(|(k, v)| format!("{k} = \"{v}\"\n")));
        if crate::paths::write_atomic(&opt, text).is_ok() {
            v.push(("global_core_options".into(), "true".into()));
            v.push(("core_options_path".into(), opt.to_string_lossy().replace('"', "")));
        }
    }
    if let Some(t) = tap {
        app.db.log("pads", &format!("{core}: multitap {t} for {} players", placed.len()));
    }
    let stem = rom.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut text = String::from("input_remap_port_p1 = \"0\"\n");
    for (name, target) in mapping(app, group) {
        text.push_str(&format!("input_player1_btn_{name} = \"{target}\"\n"));
    }
    for (name, id) in OTHERS {
        text.push_str(&format!("input_player1_btn_{name} = \"{id}\"\n"));
    }
    for lib in library_names(core, display) {
        let file: PathBuf = remaps.join(&lib).join(format!("{stem}.rmp"));
        if std::fs::create_dir_all(file.parent().unwrap()).is_ok() {
            let _ = crate::paths::write_atomic(&file, &text);
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_keys() {
        assert_eq!(values("face"), vec!["same", "swap"]);
        assert_eq!(values("map.a")[0], "same");
        assert!(values("map.a").contains(&"select".to_string()));
        assert_eq!(keys().len(), 16);
        assert!(values("nope").is_empty());
    }

    /// Seen on a console: Steam's only pad was its number 1, the emulator listened to number 0, and no
    /// button did anything.
    #[test]
    fn steams_pads_carry_their_own_number() {
        assert_eq!(sdl_numbers(&["Pro Controller", "DualSense"]), [0, 1]);
        assert_eq!(sdl_numbers(&["Microsoft X-Box 360 pad 0"]), [0]);
        assert_eq!(sdl_numbers(&["Microsoft X-Box 360 pad 1"]), [1]);
        assert_eq!(sdl_numbers(&["Microsoft X-Box 360 pad 1", "Microsoft X-Box 360 pad 0"]), [1, 0]);
        assert_eq!(sdl_numbers(&["Microsoft X-Box 360 pad 1", "DualSense"]), [1, 0]);
        assert_eq!(sdl_numbers(&["DualSense", "Microsoft X-Box 360 pad 0"]), [0, 1], "taken already");
        // A real pad of that name has no number.
        assert_eq!(sdl_numbers(&["Microsoft X-Box 360 pad"]), [0]);

        let d = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(d.path(), Default::default());
        {
            let mut p = app.pads.lock().unwrap();
            p.pads = vec!["Steam Virtual Gamepad".into()];
            p.ids = vec![(0x28de, 0x11ff)];
            p.guids = vec!["03000000de280000ff11000001000000".into()];
            p.os_names = vec!["Microsoft X-Box 360 pad 1".into()];
        }
        let players = players(&app, "g");
        assert_eq!((players.len(), players[0].index), (1, 1));
        let (data, src) = (d.path().join("pcsx2"), |b: &str| BUTTONS.iter().find(|x| x.0 == b).map(|x| x.0));
        std::fs::create_dir_all(data.join("PCSX2/inis")).unwrap();
        crate::gamesettings::controllers_as("pcsx2", &data, d.path(), &players, &src, "", false).unwrap();
        let ini = std::fs::read_to_string(data.join("PCSX2/inis/PCSX2.ini")).unwrap();
        assert!(ini.contains("Cross = SDL-1/FaceSouth") && !ini.contains("SDL-0"), "{ini}");
    }

    /// Answered while an emulator's SDL swapped the buttons once more: the answer, and the swap made
    /// by hand to get round it, are dropped once, and only behind Steam.
    #[test]
    fn the_old_answer_is_dropped_once() {
        let d = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(d.path(), Default::default());
        let ps2 = console_group("ps2");
        app.db.set_setting(CROSS_BEFORE, "a");
        app.db.set_setting(&key(&ps2, "face"), "swap");
        forget_old_cross(&app);
        assert_eq!(own(&app, &ps2, "face").as_deref(), Some("swap"), "an ordinary pad: a choice of the player's");
        app.pads.lock().unwrap().ids = vec![(0x057e, 0x2009), (0x28de, 0x11ff)];
        forget_old_cross(&app);
        assert_ne!(own(&app, &ps2, "face").as_deref(), Some("swap"));
        assert!(sources(&app, &ps2).contains(&("a", Some("a"))));
        app.db.set_setting(&key(&ps2, "face"), "swap");
        forget_old_cross(&app);
        assert_eq!(own(&app, &ps2, "face").as_deref(), Some("swap"), "made since: kept");
    }

    /// On a Switch controller: ✕ is A, ○ is B, □ is Y and △ is X, through Steam (which gives them by
    /// their letters) or without it (by their places); and the buttons once written out one by one,
    /// as they were found on a console, do not stand in the way.
    #[test]
    fn a_playstation_on_a_switch_controller() {
        let d = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(d.path(), Default::default());
        let (ps2, snes) = (console_group("ps2"), console_group("snes"));
        // The button heard for ✕, ○, □ and △.
        let heard = |g: &str| {
            let s = sources(&app, g);
            ["a", "b", "x", "y"].map(|b| s.iter().find(|x| x.0 == b).unwrap().1.unwrap())
        };
        for g in [&ps2, &"ps2:igdb_id:1".to_string(), &snes] {
            BUTTONS.iter().for_each(|b| app.db.set_setting(&key(g, &format!("map.{}", b.0)), b.0));
        }
        app.db.set_setting(&key(&console_group("psx"), "map.a"), "b");
        app.pads.lock().unwrap().ids = vec![(0x28de, 0x11ff), (0x057e, 0x2009)];
        assert_eq!(heard(&ps2), ["a", "b", "x", "y"], "what the player had: square on X, triangle on Y");
        forget_old_cross(&app);
        assert_eq!(heard(&ps2), ["a", "b", "y", "x"], "Steam's A, B, Y and X");
        assert_eq!(own(&app, "ps2:igdb_id:1", "map.a"), None);
        assert_eq!(own(&app, &snes, "map.a").as_deref(), Some("a"), "another console's stay");
        assert_eq!(own(&app, &console_group("psx"), "map.a").as_deref(), Some("b"), "and what was chosen");
        // Without Steam: A is on the right, B at the bottom, Y on the left, X at the top.
        app.pads.lock().unwrap().ids = vec![(0x057e, 0x2009)];
        assert_eq!(heard(&ps2), ["b", "a", "x", "y"]);
        // Another maker's pad: by place.
        app.pads.lock().unwrap().ids = vec![(0x054c, 0x0ce6)];
        assert_eq!(heard(&ps2), ["a", "b", "x", "y"]);
    }

    /// A Switch Pro Controller behind Steam: whatever Steam does with its buttons, the one the
    /// player pressed for the cross is the cross, and only on PlayStations.
    #[test]
    fn the_cross_is_the_button_the_player_pressed() {
        let d = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(d.path(), Default::default());
        let (ps2, snes) = (console_group("ps2"), console_group("snes"));
        let id = |n: &str| BUTTONS.iter().find(|b| b.0 == n).unwrap().1;
        // The pad's button that gives `button` in this console's games.
        let gives = |g: &str, button: &str| mapping(&app, g).into_iter().find(|(_, i)| *i == id(button)).unwrap().0;
        assert!(!asks_cross(&app, &ps2), "an ordinary pad: nothing to ask");
        app.pads.lock().unwrap().ids = vec![(0x057e, 0x2009), (0x28de, 0x11ff)];
        assert!(asks_cross(&app, &ps2) && !asks_cross(&app, &snes));
        let before = gives(&snes, "a");
        // A layout swapped by hand before is dropped: the answer says it all.
        app.db.set_setting(&key(ALL_GAMES, "face"), "swap");
        for (pressed, circle, square, triangle) in [("a", "b", "y", "x"), ("b", "a", "y", "x")] {
            choose_cross(&app, pressed).unwrap();
            assert_eq!([gives(&ps2, "a"), gives(&ps2, "b"), gives(&ps2, "x"), gives(&ps2, "y")], [pressed, circle, square, triangle]);
        }
        assert_eq!(gives(&snes, "a"), before);
        assert!(!asks_cross(&app, &ps2));
        // Swapped afterwards for one console, on purpose: it is.
        app.db.set_setting(&key(&ps2, "face"), "swap");
        assert_eq!(gives(&ps2, "a"), "a");
        app.db.set_setting(&key(&ps2, "face"), "");
        assert!(choose_cross(&app, "start").is_err());
        // Left without an answer: Borne's guess, and not asked again.
        choose_cross(&app, "later").unwrap();
        assert!(!asks_cross(&app, &ps2));
    }

    #[test]
    fn consoles_and_their_controllers() {
        assert_eq!(devices("switch")[0], "pro");
        assert_eq!(devices("wii"), &["nunchuk", "remote", "sideways", "classic"]);
        assert!(devices("snes").is_empty());
        assert_eq!(wanted_device("switch", "Pokémon: Let’s Go, Pikachu!"), Some("handheld"));
        assert_eq!(wanted_device("switch", "Pokemon - Lets Go Eevee! (Europe)"), Some("handheld"));
        assert_eq!(wanted_device("wii", "New Super Mario Bros. Wii"), Some("sideways"));
        assert_eq!(wanted_device("wii", "Mario Kart Wii"), None);
        assert_eq!(wanted_device("switch", "Super Mario Odyssey"), None);
    }

    /// The pointer is the Wii's: its console's choice, then the game's; nothing elsewhere, nor
    /// for a Wii Remote that does not point.
    #[test]
    fn the_pointer_is_for_the_wii_held_to_point() {
        let d = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(d.path(), Default::default());
        let (wii, snes) = (console_group("wii"), console_group("snes"));
        let shown = |g: &str| view(&app, g, "")["options"].as_array().unwrap().iter().any(|o| o["key"] == "pointer.move");
        assert!(shown(&wii) && !shown(&snes) && !shown(ALL_GAMES));
        assert!(set(&app, &snes, "pointer", "left").is_err() && set(&app, ALL_GAMES, "pointer", "left").is_err());
        assert!(set(&app, &wii, "pointer", "up").is_err());
        assert_eq!(pointer(&app, &wii), Default::default());
        set(&app, &wii, "pointer", "left").unwrap();
        set(&app, &wii, "pointer.move", "follow").unwrap();
        assert_eq!(pointer(&app, &wii), crate::gamesettings::Pointer { left: true, follow: true, wide: false });
        set(&app, &wii, "device", "sideways").unwrap();
        assert!(!shown(&wii));
        set(&app, &wii, "*", "default").unwrap();
        assert_eq!(pointer(&app, &wii), Default::default());
    }

    #[test]
    fn library_folders() {
        assert_eq!(library_names("mgba", "mGBA"), vec!["mGBA"]);
        assert_eq!(library_names("nestopia", "Nestopia UE"), vec!["Nestopia", "Nestopia UE"]);
    }
}

#[cfg(test)]
mod multitap_tests {
    use crate::db::GameUpsert;

    fn game(id: i64, slug: &str, players: &str, companies: &[&str]) -> GameUpsert {
        GameUpsert {
            rom_id: id,
            platform_id: 1,
            platform_slug: slug.into(),
            platform_name: slug.into(),
            name: format!("Game {id}"),
            sort_key: format!("game {id}"),
            fs_name: format!("g{id}.bin"),
            group_key: format!("g{id}"),
            players: Some(players.into()),
            extra: Some(serde_json::json!({ "companies": companies }).to_string()),
            ..Default::default()
        }
    }

    fn device(cfg: &[(String, String)], key: &str) -> Option<String> {
        cfg.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    #[test]
    fn the_right_multitap_for_the_game_and_the_pads() {
        let root = std::env::temp_dir().join(format!("borne-tap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let three = crate::pad::PadState {
            pads: vec!["Pad".into(); 3],
            guids: vec!["030000005e0400008e02000014010000".into(); 3],
            ids: vec![(0x045e, 0x028e); 3],
            ..Default::default()
        };
        let app = crate::state::test_app(&root, three);
        app.db.upsert_games(
            &[
                game(1, "snes", "1-4", &[]),
                game(2, "genesis", "1-4", &["Sega"]),
                game(3, "genesis", "1-4", &["Electronic Arts"]),
                game(4, "snes", "1-2", &[]),
                game(5, "psx", "1-4", &[]),
            ],
            1,
        );
        let remaps = root.join("remaps");
        let cfg = |g: &str, core: &str| super::retroarch(&app, g, &remaps, core, core, std::path::Path::new("g.bin"), "fr");
        // Snes9x: the Super Multitap in port 2, players 1 to 3 in RetroArch.
        let c = cfg("g1", "snes9x");
        assert_eq!(device(&c, "input_libretro_device_p2").as_deref(), Some("257"));
        // Five places on the Super Nintendo: the two free ones wait for pads plugged in later.
        assert_eq!(device(&c, "input_max_users").as_deref(), Some("5"));
        assert_eq!(device(&c, "input_player4_joypad_index").as_deref(), Some("3"));
        assert_eq!(device(&c, "input_player5_joypad_index").as_deref(), Some("4"));
        // Genesis Plus GX: Sega's Team Player in port 1; EA's 4 Way Play on both ports for EA.
        assert_eq!(device(&cfg("g2", "genesis_plus_gx"), "input_libretro_device_p1").as_deref(), Some("1793"));
        let ea = cfg("g3", "genesis_plus_gx");
        assert_eq!(
            (device(&ea, "input_libretro_device_p1"), device(&ea, "input_libretro_device_p2")),
            (Some("1281".into()), Some("1281".into()))
        );
        // A game for two never gets one, even with three pads.
        assert_eq!(device(&cfg("g4", "snes9x"), "input_libretro_device_p2"), None);
        // SwanStation: its option file says Port1Only.
        let c = cfg("g5", "swanstation");
        let opt = device(&c, "core_options_path").unwrap();
        assert!(std::fs::read_to_string(opt).unwrap().contains("swanstation_ControllerPorts_MultitapMode = \"Port1Only\""));
        // bsnes as Snes9x; PicoDrive and Beetle PSX by their core options.
        assert_eq!(device(&cfg("g1", "bsnes"), "input_libretro_device_p2").as_deref(), Some("257"));
        let opt_of = |c: &[(String, String)]| std::fs::read_to_string(device(c, "core_options_path").unwrap()).unwrap();
        assert!(opt_of(&cfg("g2", "picodrive")).contains("picodrive_input1 = \"team player\""));
        assert!(opt_of(&cfg("g3", "picodrive")).contains("picodrive_input1 = \"4way play\""));
        assert!(opt_of(&cfg("g5", "mednafen_psx_hw")).contains("beetle_psx_hw_enable_multitap_port1 = \"enabled\""));
        assert_eq!(device(&cfg("g4", "picodrive"), "core_options_path"), None);
        // The console's language, and the player's own options kept.
        std::fs::write(
            remaps.with_file_name("flycast.opt"),
            "reicast_internal_resolution = \"1280x960\"\nreicast_language = \"English\"\n",
        )
        .unwrap();
        assert_eq!(opt_of(&cfg("g4", "flycast")), "reicast_internal_resolution = \"1280x960\"\nreicast_language = \"French\"\n");
        // NeoCD: a save file for each game.
        assert!(opt_of(&cfg("g4", "neocd")).contains("neocd_per_content_saves = \"On\"\n"));
        // Chosen on the "Who's playing?" screen: the third pad then the first, and only them.
        super::choose_players("g1", Some(vec![2, 0]));
        let order: Vec<usize> = super::players(&app, "g1").iter().map(|p| p.index).collect();
        assert_eq!(order, [2, 0]);
        // Another game, or none chosen: every pad, as before.
        assert_eq!(super::players(&app, "g4").len(), 3);
        super::choose_players("g1", None);
        assert_eq!(super::players(&app, "g1").len(), 3);
        // With two pads, no multitap anywhere.
        app.pads.lock().unwrap().pads.truncate(2);
        assert_eq!(super::multitap(&app, "g1", 2), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
