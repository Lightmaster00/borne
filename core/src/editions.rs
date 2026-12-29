//! One save for a game, whichever of its versions is played (region, languages, revision): as a
//! single memory card would be. The last save written, in any of them, is the one the next version
//! started goes on from. A console keeps a save under its version's product code, and Borne gives
//! each file its own memory card: the save is made to fit on the way.
//!
//! Versions share it when they have a language in common: a French and an English cartridge each
//! have their own, two European discs that both hold French have one. A version whose save Borne
//! cannot make fit, or that the player keeps apart, has its own.
//!
//! Nothing is worked out from what is in a save. Whatever a save takes the place of is kept first,
//! read back and held (`savecopies.rs`): the player goes back to any of them, from any version.
//! One thing is looked at after a game: a version that erased the save it was given (a cartridge
//! wiped, a card's save gone) could not read it, and is kept apart by itself.

use crate::savecheck::{self, card_files, card_renamed};
use crate::savesync::{self, Item};
use crate::state::Shared;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Consoles whose save is the cartridge's own memory: nothing in it says the edition.
const CARTRIDGES: &[&str] =
    &["nes", "famicom", "snes", "sfam", "gb", "gbc", "gba", "genesis", "megadrive", "genesis-slash-megadrive", "sms", "gamegear", "n64"];

/// The save's product codes: the console's prefix for the edition's part of the world, and the
/// disc's number ("BESLES-53559").
fn save_code(serial: &str) -> Option<String> {
    let world = match serial.get(..4)? {
        "SLES" | "SCES" => "BE",
        "SLUS" | "SCUS" => "BA",
        "SLPS" | "SLPM" | "SCPS" | "SCPM" => "BI",
        _ => return None,
    };
    Some(format!("{world}{serial}"))
}

/// The code at the start of a save's name, if it has one.
fn code_of(name: &str) -> Option<&str> {
    let c = name.get(..12)?;
    let b = c.as_bytes();
    (b[0] == b'B' && b[1..6].iter().all(u8::is_ascii_uppercase) && b[6] == b'-' && b[7..].iter().all(u8::is_ascii_digit)).then_some(c)
}

/// The serial of a PlayStation disc ("SLES-53559"), written at the start of its image.
fn serial(rom: &Path) -> Option<String> {
    let head = image_start(rom, 4 << 20)?;
    head.windows(11).find_map(|w| {
        let ok = w[0] == b'S'
            && w[1..4].iter().all(u8::is_ascii_uppercase)
            && w[4] == b'_'
            && w[5..8].iter().all(u8::is_ascii_digit)
            && w[8] == b'.'
            && w[9..].iter().all(u8::is_ascii_digit);
        let s = String::from_utf8_lossy(w);
        let s = ok.then(|| format!("{}-{}{}", &s[..4], &s[5..8], &s[9..]))?;
        save_code(&s).map(|_| s)
    })
}

/// The start of a disc's image (its first, for a playlist).
fn image_start(rom: &Path, len: u64) -> Option<Vec<u8>> {
    let ext = rom.extension()?.to_string_lossy().to_lowercase();
    let image = match ext.as_str() {
        "m3u" => return crate::discs::read_playlist(rom).first().and_then(|d| image_start(d, len)),
        "cue" => {
            let text = std::fs::read_to_string(rom).ok()?;
            let line = text.lines().find(|l| l.trim_start().to_uppercase().starts_with("FILE"))?;
            rom.with_file_name(line.split('"').nth(1)?)
        }
        _ => rom.to_path_buf(),
    };
    let mut head = vec![];
    std::fs::File::open(image).ok()?.take(len).read_to_end(&mut head).ok()?;
    Some(head)
}

/// Whether a program names this disc, in any of the ways they are written.
fn names(program: &[u8], serial: &str) -> bool {
    let (letters, digits) = serial.split_at(4);
    let digits = &digits[1..];
    [format!("{letters}-{digits}"), format!("{letters}_{digits}"), format!("{letters}_{}.{}", &digits[..3], &digits[3..])]
        .iter()
        .any(|n| program.windows(n.len()).any(|w| w == n.as_bytes()))
}

fn holds(data: &[u8], text: &[u8]) -> bool {
    data.windows(text.len()).any(|w| w == text)
}

/// A memory card's saves under the product code this edition looks for. None: it cannot be made.
/// `program`: the disc's program, where its serial alone says nothing (`bare`: PlayStation, the
/// start of the disc's image, where the serial is always written).
fn converted(card: &[u8], from: Option<&str>, to: &str, program: Option<&[u8]>, bare: bool) -> Option<Vec<u8>> {
    let files = card_files(card)?;
    // Emptied by a write cut short: never handed on.
    if files.values().any(|d| d.is_empty()) {
        return None;
    }
    let mut codes: Vec<&str> = files.keys().filter_map(|n| code_of(n)).collect();
    codes.sort();
    codes.dedup();
    let from = from.and_then(save_code);
    let old = match codes.as_slice() {
        [one] => *one,
        many => many.iter().copied().find(|c| Some(*c) == from.as_deref())?,
    };
    let new = save_code(to)?;
    // The program looks for the other edition's code, not its own: the save is right as it is. So
    // is one that does not carry its own disc's code: the game has one for all its editions.
    let looks = |p: &[u8]| if bare { holds(p, old.as_bytes()) && !holds(p, new.as_bytes()) } else { names(p, &old[2..]) && !names(p, to) };
    let as_is = program.is_some_and(looks) || from.as_deref().is_some_and(|f| f != old);
    if old == new || as_is {
        return Some(card.to_vec());
    }
    // Japan's games write their own letters: never the same save as the rest of the world's.
    if old.starts_with("BI") != new.starts_with("BI") {
        return None;
    }
    // A save that says its code inside too is sealed with it.
    let inside = files.iter().filter(|(n, _)| n.starts_with(old)).any(|(_, d)| holds(d, &old.as_bytes()[2..]));
    (!inside).then(|| card_renamed(card, old, &new)).flatten()
}

/// The save as it was given, to be compared after the game.
fn given_file(app: &Shared, profile: &str, rom_id: i64) -> PathBuf {
    app.paths.profiles().join(profile).join("archive/given").join(rom_id.to_string())
}

fn save_of(app: &Shared, profile: &str, system: &str, program: &str, rom: &Path) -> Option<Item> {
    savesync::items(app, profile, system, program, rom).into_iter().find(|i| i.kind == "saves" && !i.folder)
}

/// An edition: its id, its file here or the name RomM gives it, its name.
type Edition = (i64, PathBuf, String);

/// The other editions of a game. A hack is a game of its own, and its versions have their own way (`hacks::carry_save`).
fn others(app: &Shared, rom_id: i64) -> Vec<Edition> {
    let Some(g) = app.db.game(rom_id).filter(|g| !g.group_key.is_empty() && !crate::hacks::is_hack(&g.group_key)) else { return vec![] };
    let group = app.db.group(&g.group_key);
    group
        .into_iter()
        .filter(|o| o.rom_id != rom_id && o.platform_slug == g.platform_slug)
        // Another disc of the game is no other edition of it.
        .filter(|o| crate::discs::disc_number(&o.fs_name) == crate::discs::disc_number(&g.fs_name))
        .map(|o| (o.rom_id, PathBuf::from(o.local_main.as_deref().unwrap_or(&o.fs_name)), o.fs_name))
        .collect()
}

/// The other edition's save as this one reads it. None: it would not.
fn fit(system: &str, rom: &Path, save: &[u8], from: &Edition) -> Option<Vec<u8>> {
    if savecheck::blank(save) {
        return None;
    }
    if card_files(save).is_some() {
        let ps2 = system == "ps2";
        let program = if ps2 { crate::cheats::ps2_program(rom).map(|p| p.1) } else { image_start(rom, 48 << 20) };
        return converted(save, serial(&from.1).as_deref(), &serial(rom)?, program.as_deref(), !ps2);
    }
    CARTRIDGES.contains(&system).then(|| save.to_vec())
}

/// What Borne knows of a version's save, on this computer: `hash`, the save as Borne last saw it;
/// `n`, its place among the game's (the highest is the last written); `given`, the saves put there
/// from other versions ([{ hash, from, of }]: whose, and what it was there); `still`, whether the
/// one in place is one of them, not written in since; `own`, the copy of the one it had before; `from`, whose it goes on from in
/// the game being played; `apart`.
fn key(profile: &str, rom_id: i64) -> String {
    format!("edition.{profile}.{rom_id}")
}

fn known(app: &Shared, profile: &str, rom_id: i64) -> Value {
    app.db.setting(&key(profile, rom_id)).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| json!({}))
}

fn note(app: &Shared, profile: &str, rom_id: i64, v: &Value) {
    app.db.set_setting(&key(profile, rom_id), &v.to_string());
}

/// The highest place given to a save of the game, all versions together.
fn last_place(app: &Shared, profile: &str, rom_id: i64) -> i64 {
    let ids = others(app, rom_id).into_iter().map(|o| o.0).chain([rom_id]);
    ids.map(|id| known(app, profile, id)["n"].as_i64().unwrap_or(0)).max().unwrap_or(0)
}

/// A version's languages (Europe alone says English), or its regions when nothing says them.
fn languages(app: &Shared, rom_id: i64) -> Vec<String> {
    let Some(g) = app.db.game(rom_id) else { return vec![] };
    let said = crate::library::languages_of(&g);
    let regions = g.regions.unwrap_or_default();
    match said.is_empty() {
        false => said,
        true if regions.contains("Europe") => vec!["English".into()],
        true => vec![format!("({regions})")],
    }
}

/// The versions this one shares its save with.
fn sharing(app: &Shared, profile: &str, rom_id: i64) -> Vec<Edition> {
    if known(app, profile, rom_id)["apart"] == true {
        return vec![];
    }
    let mine = languages(app, rom_id);
    let one = |o: &Edition| known(app, profile, o.0)["apart"] != true && languages(app, o.0).iter().any(|l| mine.contains(l));
    others(app, rom_id).into_iter().filter(one).collect()
}

/// Emulators whose saves Borne makes fit another version.
fn shares(program: &str) -> bool {
    matches!(program, "retroarch" | "pcsx2" | "duckstation")
}

/// Before a game, its own save taken from RomM first: the last save of the game, when another
/// version wrote it. True: it was given one. `state`: the save state the player goes on from; one
/// left since that save is further on, and is what is played. `choices`: as for `savesync::pull`.
/// Err: another version's save changed on two devices, to be asked about first.
#[allow(clippy::too_many_arguments)]
pub fn before(
    app: &Shared,
    profile: &str,
    rom_id: i64,
    system: &str,
    program: &str,
    rom: &Path,
    emulator: &str,
    state: Option<&str>,
    online: bool,
    choices: &Value,
) -> Result<bool, Vec<Value>> {
    let with = if shares(program) { sharing(app, profile, rom_id) } else { vec![] };
    let Some(mine) = save_of(app, profile, system, program, rom).filter(|_| !with.is_empty()) else { return Ok(false) };
    let mut asked = vec![];
    let me = (rom_id, rom.to_path_buf(), String::new());
    let mut all = vec![(me, mine.clone())];
    for o in with {
        let Some(theirs) = save_of(app, profile, system, program, &o.1).filter(|t| t.local != mine.local) else { continue };
        // Played on another device: its save is on RomM.
        if online {
            match savesync::pull(app, profile, o.0, system, program, &o.1, emulator, choices) {
                Ok(p) if !p.conflicts.is_empty() => {
                    asked.extend(p.conflicts.into_iter().map(|mut c| {
                        c["game"] = json!(format!("{} ({})", c["game"].as_str().unwrap_or(""), label(&o.2)));
                        c
                    }));
                    continue;
                }
                Ok(_) => {}
                Err(e) => app.db.log("saves", &format!("game {}: no sync before playing ({e})", o.0)),
            }
        }
        // Cut off as it was written, and not played since.
        crate::savecopies::mend(app, profile, o.0, system, program, &o.1);
        // In the list with the others, though it was never played here.
        if let Err(e) = crate::savecopies::keep(app, profile, o.0, system, program, &o.1, emulator) {
            app.db.log("saves", &format!("game {}: no copy kept ({e})", o.0));
        }
        all.push((o, theirs));
    }
    if !asked.is_empty() {
        return Err(asked);
    }
    // The saves Borne has not seen take their places after the others. RomM's, in the order they
    // were sent: a device sends one only once it has seen all the others (`unseen`). One of this
    // device's that is not sent yet, when RomM has news: the two went on apart, the player says.
    let hash = |it: &Item| std::fs::read(&it.local).ok().filter(|b| !savecheck::blank(b)).and_then(|_| savesync::hash(it));
    let first = all.iter().all(|(o, _)| known(app, profile, o.0)["hash"].is_null());
    let (mut theirs, mut ours) = (vec![], vec![]);
    for (o, it) in &all {
        let Some(h) = hash(it) else { continue };
        let v = known(app, profile, o.0);
        let (new, unsent) = (v["hash"] != json!(h), savesync::unsent(app, profile, o.0, it));
        let one = (savesync::saved_at(app, profile, o.0, it), o.0, h);
        match (new, unsent) {
            (true, false) => theirs.push(one),
            (true, true) if first => theirs.push(one),
            (true, true) => ours.push((i64::MAX, one)),
            (false, true) => ours.push((v["n"].as_i64().unwrap_or(0), one)),
            (false, false) => {}
        }
    }
    theirs.sort();
    ours.sort();
    let last = last_place(app, profile, rom_id);
    let latest = ours.pop();
    // Older ones written with Borne gone before the end: before all the others.
    let older: Vec<_> = ours.into_iter().filter(|o| o.0 == i64::MAX).map(|o| o.1).collect();
    let mut ours = latest.filter(|o| o.0 >= last).map(|o| o.1);
    let mut news = theirs;
    let mut send = None;
    if let (Some(o), Some(t)) = (ours.clone(), news.last().cloned()) {
        let of = |id: i64| all.iter().find(|a| a.0 .0 == id);
        let name = of(t.1).map(|a| format!("{BOTH}{}", a.1.remote_name)).unwrap_or_default();
        match choices[&name].as_str() {
            Some("here") => send = Some(o.1),
            Some("there") => {
                if let Some((_, it)) = of(o.1) {
                    savesync::given(app, profile, o.1, it);
                }
                news.insert(0, o);
                ours = None;
            }
            _ => {
                let g = app.db.game(rom_id).map(|g| g.name).unwrap_or_default();
                return Err(vec![
                    json!({ "rom_id": rom_id, "game": g, "name": name, "kind": "saves", "here": o.0, "there": t.0, "device": "" }),
                ]);
            }
        }
    }
    let mut n = last;
    for (_, id, h) in older.into_iter().chain(news).chain(ours) {
        let v = known(app, profile, id);
        // (This device's last one, with nothing before it: there already.)
        if n > last || v["hash"] != json!(h) || v["n"] != json!(last) {
            n += 1;
            written(app, profile, id, &h, n);
        }
    }
    // This device's kept: RomM has it at once, no game of that version is about to end.
    if let Some((o, _)) = send.filter(|id| *id != rom_id).and_then(|id| all.iter().find(|a| a.0 .0 == id)) {
        if let Err(e) = savesync::push(app, profile, o.0, system, program, &o.1, emulator) {
            app.db.log("saves", &format!("game {}: {e}", o.0));
        }
    }
    // The last one this version can be given, if it is not its own.
    let place = |id: i64| known(app, profile, id)["n"].as_i64().unwrap_or(0);
    let here = if hash(&mine).is_some() { place(rom_id) } else { 0 };
    // The state it goes on from is further on than any save: that is what is played.
    if let Some(name) = state.filter(|_| program == "retroarch") {
        let states = savesync::retroarch_states(app, profile, system, rom);
        let chosen = states.iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy() == name));
        let latest = all.iter().filter(|(_, it)| hash(it).is_some()).max_by_key(|(o, _)| place(o.0));
        if let (Some(p), Some((o, it))) = (chosen, latest) {
            if savesync::mtime(p) > savesync::saved_at(app, profile, o.0, it) {
                return Ok(false);
            }
        }
    }
    all.retain(|(o, it)| o.0 != rom_id && hash(it).is_some() && place(o.0) > here);
    all.sort_by_key(|(o, _)| std::cmp::Reverse(place(o.0)));
    let found = all.into_iter().find_map(|(o, it)| {
        let ready = std::fs::read(&it.local).ok().and_then(|save| fit(system, rom, &save, &o));
        if ready.is_none() {
            app.db.log("saves", &format!("game {rom_id}: the save of {} cannot be made to fit", o.2));
        }
        ready.map(|r| (o, r))
    });
    let Some((from, ready)) = found else { return Ok(false) };
    let mut v = known(app, profile, rom_id);
    if savesync::hash(&mine).is_some() {
        match crate::savecopies::hold(app, profile, rom_id, system, program, rom, emulator) {
            Ok(t) if v["own"].is_null() => v["own"] = json!(t),
            Ok(_) => {}
            Err(e) => {
                app.db.log("saves", &format!("game {rom_id}: its save stays, no copy of it could be kept ({e})"));
                return Ok(false);
            }
        }
    }
    // Its state left on closing would bring the old save back: not resumed, and kept.
    if program == "retroarch" {
        for local in
            savesync::retroarch_states(app, profile, system, rom).into_iter().filter(|p| p.extension().is_some_and(|e| e == "auto"))
        {
            let remote_name = local.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if let Err(e) = savesync::archive(app, profile, &Item { kind: "states", local, remote_name, folder: false }) {
                app.db.log("saves", &format!("game {rom_id}: its save stays ({e})"));
                return Ok(false);
            }
        }
    }
    let lock = savesync::alone(rom_id);
    let _alone = lock.lock().unwrap_or_else(|e| e.into_inner());
    let write = || -> Result<(), String> {
        for p in [&given_file(app, profile, rom_id), &mine.local] {
            std::fs::create_dir_all(p.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
            crate::paths::write_atomic(p, &ready).map_err(|e| e.to_string())?;
        }
        Ok(())
    };
    if let Err(e) = write() {
        app.db.log("saves", &format!("game {rom_id}: the save of {} could not be written ({e})", from.2));
        return Ok(false);
    }
    let h = savesync::hash(&mine);
    v["n"] = json!(place(from.0));
    v["hash"] = json!(h);
    v["from"] = json!(from.2);
    let mut given = v["given"].as_array().cloned().unwrap_or_default();
    given.retain(|g| g["hash"] != json!(h));
    given.insert(0, json!({ "hash": h, "from": from.0, "of": known(app, profile, from.0)["hash"] }));
    given.truncate(200);
    v["given"] = json!(given);
    v["still"] = json!(true);
    note(app, profile, rom_id, &v);
    savesync::given(app, profile, rom_id, &mine);
    app.db.log("saves", &format!("game {rom_id}: goes on from the save of {}", from.2));
    Ok(true)
}

/// What begins the name of a choice between this device's last save and another version's.
const BOTH: &str = "last:";

/// Whether RomM holds a save, of any version this one shares with, that this device has not seen:
/// played on another one meanwhile. Nothing is sent until it has, so that on RomM the last sent is
/// the last played.
pub fn unseen(app: &Shared, client: &crate::romm::Client, profile: &str, rom_id: i64, system: &str, program: &str) -> Result<bool, String> {
    if !shares(program) {
        return Ok(false);
    }
    for o in sharing(app, profile, rom_id) {
        let Some(it) = save_of(app, profile, system, program, &o.1) else { continue };
        if savesync::news(app, client, profile, o.0, &it)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A version's save as a game wrote it, at this place among the game's.
fn written(app: &Shared, profile: &str, rom_id: i64, hash: &str, n: i64) {
    let mut v = known(app, profile, rom_id);
    v["hash"] = json!(hash);
    v["n"] = json!(n);
    v["own"] = Value::Null;
    v["still"] = json!(false);
    note(app, profile, rom_id, &v);
}

/// After a game: its save, if it wrote one, is the game's. What to tell the player when it went on
/// from another version's: { from, erased }, or null.
pub fn after(app: &Shared, profile: &str, rom_id: i64, system: &str, program: &str, rom: &Path) -> Value {
    if !shares(program) || others(app, rom_id).is_empty() {
        return Value::Null;
    }
    let Some(mine) = save_of(app, profile, system, program, rom) else { return Value::Null };
    let mut v = known(app, profile, rom_id);
    let (from, given) = (v["from"].take(), given_file(app, profile, rom_id));
    let before = std::fs::read(&given).ok();
    let _ = std::fs::remove_file(&given);
    note(app, profile, rom_id, &v);
    let now = std::fs::read(&mine.local).unwrap_or_default();
    let erased = from.is_string() && before.is_some_and(|b| erased(&b, &now));
    if erased {
        v["apart"] = json!(true);
        note(app, profile, rom_id, &v);
        app.db.log("saves", &format!("game {rom_id}: erased the save it was given: kept apart"));
    }
    if let Some(h) = savesync::hash(&mine).filter(|h| v["hash"] != json!(h) && !savecheck::blank(&now)) {
        written(app, profile, rom_id, &h, last_place(app, profile, rom_id) + 1);
        // One of another version still to be sent has had its turn: sent after this one, it would
        // pass for the last.
        for o in sharing(app, profile, rom_id) {
            if let Some(it) = save_of(app, profile, system, program, &o.1).filter(|it| savesync::unsent(app, profile, o.0, it)) {
                savesync::given(app, profile, o.0, &it);
            }
        }
    }
    match from.as_str() {
        Some(f) => json!({ "from": label(f), "erased": erased }),
        None => Value::Null,
    }
}

/// Whether a game erased the save it was given: one of a card's saves is gone or empty, or a
/// cartridge's memory holds less than half of what it did.
fn erased(given: &[u8], now: &[u8]) -> bool {
    if let Some(before) = card_files(given) {
        let after = card_files(now).unwrap_or_default();
        return before.iter().any(|(n, d)| !d.is_empty() && after.get(n).is_none_or(|d| d.is_empty()));
    }
    let said = |b: &[u8]| b.iter().filter(|b| **b != 0 && **b != 0xff).count();
    said(now) * 2 < said(given)
}

/// Keeps a version apart, with a save of its own, or not any more. The save it was given and has
/// not written in goes: the one it had before is back, or it starts without one.
pub fn set_apart(app: &Shared, profile: &str, rom_id: i64, system: &str, program: &str, rom: &Path, on: bool) -> Result<(), String> {
    let mut v = known(app, profile, rom_id);
    let mine = save_of(app, profile, system, program, rom);
    let given = |h: &str| v["still"] == true && v["hash"] == json!(h);
    if on && v["apart"] != true {
        if let Some(it) = mine.filter(|it| savesync::hash(it).is_some_and(|h| given(&h))) {
            match v["own"].as_i64() {
                Some(t) => crate::savecopies::put_back(app, profile, rom_id, t).map(|_| ())?,
                None => {
                    let lock = savesync::alone(rom_id);
                    let _alone = lock.lock().unwrap_or_else(|e| e.into_inner());
                    std::fs::remove_file(&it.local).map_err(|e| e.to_string())?
                }
            }
            v["hash"] = json!(savesync::hash(&it));
        }
        v["own"] = Value::Null;
        v["still"] = json!(false);
        v["n"] = json!(0);
    }
    v["apart"] = json!(on);
    note(app, profile, rom_id, &v);
    app.db.log("saves", &format!("game {rom_id}: {}", if on { "keeps a save of its own" } else { "shares the game's save again" }));
    Ok(())
}

/// The game's saves kept on this computer, the newest first, whichever version wrote them:
/// { copies: [{ time, rom_id, edition, broken }], versions, apart }.
pub fn history(app: &Shared, profile: &str, rom_id: i64) -> Value {
    let with = sharing(app, profile, rom_id);
    let several = !others(app, rom_id).is_empty();
    let name = app.db.game(rom_id).map(|g| g.fs_name).unwrap_or_default();
    let mut all = vec![];
    for (id, name) in with.iter().map(|o| (o.0, o.2.clone())).chain([(rom_id, name)]) {
        // One cut off is only for the version it is from.
        let of = |c: &Value| id == rom_id || (c["broken"] != true && shares(c["program"].as_str().unwrap_or("")));
        all.extend(crate::savecopies::list(app, profile, id).into_iter().filter(of).map(|c| (id, name.clone(), c)));
    }
    all.sort_by_key(|(_, _, c)| c["time"].as_i64());
    // One save, given to other versions: listed once, where it was first seen.
    let mut seen = std::collections::HashSet::new();
    let mut copies = vec![];
    for (id, name, c) in all {
        let at = |id: &Value, hash: &Value| format!("{id} {hash}");
        let given = known(app, profile, id)["given"].as_array().and_then(|g| g.iter().find(|g| g["hash"] == c["hash"]).cloned());
        let twice = given.is_some_and(|g| seen.contains(&at(&g["from"], &g["of"])));
        seen.insert(at(&json!(id), &c["hash"]));
        if !twice {
            copies.push(json!({ "time": c["time"], "broken": c["broken"], "rom_id": id, "edition": if several { label(&name) } else { String::new() } }));
        }
    }
    copies.reverse();
    let apart = known(app, profile, rom_id)["apart"] == true;
    json!({ "copies": copies, "versions": with.len() + 1, "apart": apart, "can_part": apart || !with.is_empty() })
}

/// Goes back to one of them, for this version and those it shares with. The save in place is kept.
pub fn go_back(app: &Shared, profile: &str, rom_id: i64, from: i64, time: i64, here: (&str, &str, &Path, &str)) -> Result<(), String> {
    let (system, program, rom, emulator) = here;
    if from == rom_id {
        crate::savecopies::go_back(app, profile, rom_id, time)?;
        if let Some(h) = save_of(app, profile, system, program, rom).and_then(|it| savesync::hash(&it)) {
            written(app, profile, rom_id, &h, last_place(app, profile, rom_id) + 1);
        }
        return Ok(());
    }
    let o = sharing(app, profile, rom_id).into_iter().find(|o| o.0 == from).ok_or("this copy of the save is gone")?;
    let save = crate::savecopies::read(app, profile, from, time).ok_or("this copy of the save is gone")?;
    let ready =
        fit(system, rom, &save, &o).ok_or("Borne cannot make this save fit this version: go back to it from the version that wrote it")?;
    let mine = save_of(app, profile, system, program, rom).ok_or("this save has no place on this computer any more")?;
    if savesync::hash(&mine).is_some() {
        crate::savecopies::hold(app, profile, rom_id, system, program, rom, emulator)?;
    }
    {
        let lock = savesync::alone(rom_id);
        let _alone = lock.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::create_dir_all(mine.local.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
        crate::paths::write_atomic(&mine.local, &ready).map_err(|e| e.to_string())?;
    }
    if let Some(h) = savesync::hash(&mine) {
        written(app, profile, rom_id, &h, last_place(app, profile, rom_id) + 1);
    }
    app.db.log("saves", &format!("game {rom_id}: back to the save of {} kept at {time}", o.2));
    // RomM out of reach: noted, sent later.
    if let Err(e) = savesync::push(app, profile, rom_id, system, program, rom, emulator) {
        app.db.log("saves", &format!("game {rom_id}: {e}"));
    }
    Ok(())
}

/// What tells an edition apart, from its file name: "Europe, En,Fr,De".
fn label(fs_name: &str) -> String {
    let name = savesync::stem(Path::new(fs_name));
    match name.find('(') {
        Some(at) => name[at..].replace(") (", ", ").trim_matches(['(', ')', ' ']).to_string(),
        None => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::savecheck::tests::card;

    #[test]
    fn product_codes() {
        assert_eq!(save_code("SLES-53558").as_deref(), Some("BESLES-53558"));
        assert_eq!(save_code("SCUS-97101").as_deref(), Some("BASCUS-97101"));
        assert_eq!(save_code("XXXX-1"), None);
        assert_eq!(code_of("BESLES-53559LIGHT/BESLES"), Some("BESLES-53559"));
        assert_eq!((code_of("BESLES-1"), code_of("Pokémon FireRed")), (None, None));
        assert!(
            names(b"..SLES_53558..", "SLES-53558") && names(b"cdrom0:SLES_535.58;1", "SLES-53558") && !names(b"SLES_53559", "SLES-53558")
        );
        assert_eq!(label("Game (Europe) (En,Fr,De).zip"), "Europe, En,Fr,De");
        assert_eq!(label("Game.zip"), "Game");
    }

    /// A PlayStation card with one save of one block.
    fn ps1_card(name: &str, fill: u8) -> Vec<u8> {
        let mut b = vec![0u8; 128 * 1024];
        b[..2].copy_from_slice(b"MC");
        let f = &mut b[128..256];
        f[0] = 0x51;
        f[8..10].copy_from_slice(&[0xff, 0xff]);
        f[10..10 + name.len()].copy_from_slice(name.as_bytes());
        f[127] = f[..127].iter().fold(0, |a, x| a ^ x);
        b[8192..16384].fill(fill);
        b
    }

    #[test]
    fn a_playstation_card_takes_the_editions_code() {
        let from = ps1_card("BESLES-01234SAVE", 7);
        let made = converted(&from, None, "SLUS-00999", None, true).unwrap();
        assert_eq!(made, ps1_card("BASLUS-00999SAVE", 7), "its frame's checksum included");
        assert_eq!(converted(&from, None, "SLPS-00999", None, true), None, "Japan's own");
        assert_eq!(converted(&from, None, "SLES-01234", None, true).unwrap(), from, "the same disc");
        // The program looks for the other edition's code.
        assert_eq!(converted(&from, None, "SLES-09999", Some(b"mc0:BESLES-01234"), true).unwrap(), from);
        // The code inside the save too: sealed with it.
        let mut sealed = from.clone();
        sealed[9000..9010].copy_from_slice(b"SLES-01234");
        assert_eq!(converted(&sealed, None, "SLUS-00999", None, true), None);
    }

    struct Desk {
        _d: tempfile::TempDir,
        app: Shared,
        names: Vec<String>,
    }

    impl Desk {
        /// Versions of one GBA game: (region, languages).
        fn new(versions: &[(&str, &[&str])]) -> Self {
            let d = tempfile::tempdir().unwrap();
            let app = crate::state::test_app(d.path(), Default::default());
            let names: Vec<String> = versions.iter().map(|(r, l)| format!("Game ({r}) ({}).gba", l.join(","))).collect();
            let rom = |(n, id): (usize, i64)| {
                let v = json!({ "id": id, "platform_slug": "gba", "fs_name": names[n], "name": "Game", "igdb_id": 3, "regions": [versions[n].0], "languages": versions[n].1 });
                crate::catalog::map_rom(&v)
            };
            app.db.upsert_games(&(0..names.len()).zip(1..).filter_map(rom).collect::<Vec<_>>(), 1);
            Desk { _d: d, app, names }
        }
        fn rom(&self, id: i64) -> PathBuf {
            PathBuf::from(&self.names[id as usize - 1])
        }
        fn save(&self, id: i64) -> PathBuf {
            save_of(&self.app, "p", "gba", "retroarch", &self.rom(id)).unwrap().local
        }
        fn write(&self, id: i64, b: &[u8]) {
            std::fs::create_dir_all(self.save(id).parent().unwrap()).unwrap();
            std::fs::write(self.save(id), b).unwrap();
        }
        fn read(&self, id: i64) -> Option<Vec<u8>> {
            std::fs::read(self.save(id)).ok()
        }
        /// As a game starts: what it is given, then a copy.
        fn start(&self, id: i64) -> Option<Vec<u8>> {
            crate::savecopies::mend(&self.app, "p", id, "gba", "retroarch", &self.rom(id));
            before(&self.app, "p", id, "gba", "retroarch", &self.rom(id), "core", None, false, &Value::Null).unwrap();
            self.keep(id);
            self.read(id)
        }
        fn end(&self, id: i64) -> Value {
            crate::savecopies::mend(&self.app, "p", id, "gba", "retroarch", &self.rom(id));
            let said = after(&self.app, "p", id, "gba", "retroarch", &self.rom(id));
            self.keep(id);
            said
        }
        fn play(&self, id: i64, b: &[u8]) {
            self.start(id);
            self.write(id, b);
            self.end(id);
        }
        fn keep(&self, id: i64) {
            crate::savecopies::keep(&self.app, "p", id, "gba", "retroarch", &self.rom(id), "core").unwrap();
        }
        fn part(&self, id: i64, on: bool) {
            set_apart(&self.app, "p", id, "gba", "retroarch", &self.rom(id), on).unwrap();
        }
        /// The game's page: each save listed, as it would be put back.
        fn listed(&self, id: i64) -> Vec<(i64, i64, Vec<u8>)> {
            let h = history(&self.app, "p", id);
            let l = h["copies"].as_array().unwrap().iter();
            l.map(|c| (c["rom_id"].as_i64().unwrap(), c["time"].as_i64().unwrap()))
                .map(|(r, t)| (r, t, crate::savecopies::read(&self.app, "p", r, t).unwrap()))
                .collect()
        }
        fn back(&self, id: i64, (from, time): (i64, i64)) {
            go_back(&self.app, "p", id, from, time, ("gba", "retroarch", &self.rom(id), "core")).unwrap();
        }
    }

    fn sram(n: u8) -> Vec<u8> {
        (0..250u8).map(|i| i ^ n).collect()
    }

    const EN: &[&str] = &["English"];
    const FR: &[&str] = &["French"];
    const EN_FR: &[&str] = &["English", "French"];

    #[test]
    fn one_save_for_the_versions_with_a_language_in_common() {
        let d = Desk::new(&[("Europe", EN_FR), ("USA", EN), ("France", FR), ("Japan", &["Japanese"])]);
        d.play(1, &sram(1));
        assert_eq!(d.start(4), None, "no language in common");
        assert_eq!(d.start(2), Some(sram(1)));
        d.write(2, &sram(2));
        assert_eq!(d.end(2), json!({ "from": "Europe, English,French", "erased": false }));
        // French and English cartridges have nothing in common, but the European one has with both.
        assert_eq!(d.start(3), Some(sram(1)));
        d.end(3);
        assert_eq!(d.start(1), Some(sram(2)), "the last written");
        d.write(1, &sram(3));
        d.end(1);
        assert_eq!((d.start(2), d.start(3)), (Some(sram(3)), Some(sram(3))));
        // A new game over it is the game's save; the one before is one press away, from any version.
        d.play(2, &[9; 250]);
        assert_eq!(d.start(1), Some(vec![9; 250]));
        d.end(1);
        let (from, time, _) = d.listed(2).into_iter().find(|c| c.2 == sram(3)).unwrap();
        d.back(2, (from, time));
        assert_eq!((d.start(2), d.start(1)), (Some(sram(3)), Some(sram(3))));
    }

    #[test]
    fn languages_said_or_not() {
        let d = Desk::new(&[("Europe", &[]), ("USA", &[]), ("France", &[]), ("", &[]), ("", &[]), ("Germany", &[])]);
        let with = |id| sharing(&d.app, "p", id).iter().map(|o| o.0).collect::<Vec<_>>();
        assert_eq!((with(1), with(3), with(6)), (vec![2], vec![], vec![]));
        assert_eq!(with(4), [5], "nothing said of either: two dumps of one version");
    }

    #[test]
    fn a_version_kept_apart() {
        let d = Desk::new(&[("Europe", EN_FR), ("USA", EN)]);
        d.play(1, &sram(1));
        // The game says the save is broken: this version starts without it.
        d.start(2);
        d.end(2);
        d.part(2, true);
        assert_eq!(d.start(2), None);
        d.write(2, &sram(7));
        d.end(2);
        assert_eq!(d.start(1), Some(sram(1)));
        assert!(d.listed(1).iter().all(|c| c.0 == 1));
        // The game's again: the last one written, its own kept.
        d.play(1, &sram(2));
        d.part(2, false);
        assert_eq!(d.start(2), Some(sram(2)));
        assert!(d.listed(1).iter().any(|c| c.2 == sram(7)));
        // Apart once more: the one it had before.
        d.end(2);
        d.part(2, true);
        assert_eq!(d.start(2), Some(sram(7)));
    }

    #[test]
    fn a_version_that_erases_the_save_is_kept_apart_by_itself() {
        let d = Desk::new(&[("Europe", EN_FR), ("USA", EN)]);
        d.play(1, &sram(1));
        d.start(2);
        let own = [vec![0xff; 249], vec![1]].concat();
        d.write(2, &own);
        assert_eq!(d.end(2)["erased"], true);
        assert_eq!((d.start(1), d.start(2)), (Some(sram(1)), Some(own)));
        assert!(erased(&card(1500), &card(0)) && erased(&card(1500), &[0xff; 50]) && !erased(&card(1500), &card(1500)));
    }

    /// Played on another device, and brought here by RomM: the last written wins, whichever it is.
    #[test]
    fn a_save_from_another_device_takes_its_place_by_its_date() {
        let d = Desk::new(&[("Europe", EN_FR), ("USA", EN)]);
        let at = |id: i64, secs: i64| {
            let t = std::time::SystemTime::now();
            let t =
                if secs < 0 { t - std::time::Duration::from_secs(-secs as u64) } else { t + std::time::Duration::from_secs(secs as u64) };
            std::fs::File::options().write(true).open(d.save(id)).unwrap().set_modified(t).unwrap();
            savesync::tests::CLOCK.with(|c| c.set(Some(t.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 + 10)));
        };
        // Both already there when Borne first looks.
        d.write(1, &sram(1));
        d.write(2, &sram(2));
        at(2, -200);
        at(1, -100);
        assert_eq!(d.start(2), Some(sram(1)));
        assert!(d.listed(2).iter().any(|c| c.2 == sram(2)));
        d.write(2, &sram(3));
        d.end(2);
        // The first has gone on elsewhere since.
        d.write(1, &sram(4));
        at(1, 5);
        assert_eq!(d.start(2), Some(sram(4)));
        d.end(2);
        // Both have, elsewhere: the later one.
        d.write(1, &sram(5));
        d.write(2, &sram(6));
        at(2, 10);
        at(1, 20);
        assert_eq!((d.start(1), d.start(2)), (Some(sram(5)), Some(sram(5))));
        savesync::tests::CLOCK.with(|c| c.set(None));
    }

    /// Resumed, a state from before would write the old save over.
    #[test]
    fn a_state_left_on_closing_is_kept() {
        let d = Desk::new(&[("Europe", EN_FR), ("USA", EN)]);
        d.play(2, &sram(9));
        d.play(1, &sram(1));
        let states = d.app.paths.profiles().join("p/states/gba");
        std::fs::create_dir_all(&states).unwrap();
        std::fs::write(states.join(format!("{}.state.auto", savesync::stem(&d.rom(2)))), b"state").unwrap();
        assert!(
            before(&d.app, "p", 2, "gba", "retroarch", &d.rom(2), "core", None, false, &Value::Null).unwrap(),
            "so that nothing is resumed"
        );
        assert_eq!(std::fs::read_dir(d.app.paths.profiles().join("p/archive/states")).unwrap().count(), 1);
    }

    #[test]
    fn what_cannot_be_made_to_fit() {
        let one = ps1_card("BESLES-01234SAVE", 7);
        assert_eq!(converted(&one, Some("SLES-05555"), "SLES-06666", None, true).unwrap(), one);
        assert_eq!(converted(&card(0), None, "SLES-06666", None, false), None);
    }

    /// Cards damaged in every way: never a crash, nor a card made from one that cannot be read.
    #[test]
    fn a_damaged_card_is_never_handed_on_as_whole() {
        let mut seed = 77u64;
        let mut roll = move |n: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % n
        };
        for whole in [ps1_card("BESLES-01234SAVE", 7), card(1500)] {
            for n in 0..3000 {
                let mut b = whole.clone();
                for _ in 0..1 + roll(12) {
                    // Mostly where the card says what is where.
                    let at = if roll(3) > 0 { roll(b.len().min(24 * 1024)) } else { roll(b.len()) };
                    b[at] = roll(256) as u8;
                }
                if n % 10 == 0 {
                    b.truncate(roll(b.len()));
                }
                if let Some(made) = converted(&b, None, "SLES-09999", None, n % 2 == 0) {
                    let (from, to) = (card_files(&b).unwrap(), card_files(&made).expect("what is made can be read"));
                    let sum = |c: &std::collections::BTreeMap<String, Vec<u8>>| c.values().map(|d| d.len()).sum::<usize>();
                    assert!(from.len() != to.len() || sum(&from) == sum(&to));
                }
                let _ = erased(&whole, &b);
            }
        }
    }

    /// Thousands of games on four versions, in any order: played on, begun again, cut off as they
    /// save, erased, put back, kept apart. The version started always has the last save of those
    /// it shares with, and every save ever taken the place of is in the list.
    #[test]
    fn whatever_happens_no_save_is_lost() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut roll = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let (mut given, mut back) = (0, 0);
        for _ in 0..if cfg!(windows) { 8 } else { 60 } {
            let d = Desk::new(&[("Europe", EN_FR), ("USA", EN), ("France", FR), ("Japan", &["Japanese"])]);
            let speaks: [&[usize]; 5] = [&[], &[1, 2, 3], &[1, 2], &[1, 3], &[4]];
            // What each version should start with: when it was written, and what it is.
            let mut now: Vec<Option<(u64, Vec<u8>)>> = vec![None; 5];
            let (mut clock, mut apart) = (0u64, [false; 5]);
            let mut wrote: Vec<Vec<u8>> = vec![];
            for _ in 0..50 {
                let id = roll(4) as usize + 1;
                if !apart[id] {
                    let last = speaks[id].iter().filter(|o| !apart[**o]).filter_map(|o| now[*o].clone()).max_by_key(|s| s.0);
                    given += (last != now[id]) as i32;
                    now[id] = last;
                }
                let has = d.start(id as i64);
                assert_eq!(has, now[id].clone().map(|s| s.1), "version {id} starts with the last save");
                clock += 1;
                let new: Vec<u8> = (0..300u64).map(|i| ((clock * 7919 + i * (clock * 2 + 1)) % 253 + 1) as u8).collect();
                match roll(10) {
                    0..=5 => {
                        d.write(id as i64, &new);
                        d.end(id as i64);
                        wrote.push(new.clone());
                        now[id] = Some((clock, new));
                    }
                    6 => {
                        d.write(id as i64, &[0xff; 300]);
                        d.end(id as i64);
                        if has.is_none() {
                            std::fs::remove_file(d.save(id as i64)).unwrap();
                        }
                    }
                    7 => {
                        d.end(id as i64);
                        let l: Vec<_> = d.listed(id as i64).into_iter().filter(|c| !savecheck::blank(&c.2)).collect();
                        if !l.is_empty() {
                            let (from, time, save) = l[roll(l.len() as u64) as usize].clone();
                            d.back(id as i64, (from, time));
                            assert_eq!(d.read(id as i64), Some(save.clone()));
                            back += 1;
                            now[id] = Some((clock, save));
                        }
                    }
                    8 if !apart[id] && id != 4 => {
                        d.end(id as i64);
                        d.part(id as i64, true);
                        apart[id] = true;
                        now[id] = d.read(id as i64).map(|b| (0, b));
                    }
                    _ => {
                        d.end(id as i64);
                    }
                }
            }
            // Each as it was written. (Copies are thinned out past the last ones of each version.)
            let kept: Vec<Vec<u8>> = (1..=4).flat_map(|id| d.listed(id)).map(|c| c.2).collect();
            for w in wrote.iter().rev().take(8) {
                assert!(kept.contains(w), "a save is no longer in the list");
            }
        }
        // (Fewer turns on Windows, whose disk is slow.)
        let least = if cfg!(windows) { 10 } else { 1 };
        assert!(given > 300 / least && back > 100 / least, "{given} given, {back} put back");
    }
}
