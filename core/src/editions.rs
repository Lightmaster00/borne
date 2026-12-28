//! One game in several editions (another region, other languages, a revision): the player's save
//! follows them, by itself. A console keeps a save under its edition's product code, and Borne
//! gives each file its own memory card: a second edition would start from nothing.
//!
//! No list says which editions read each other's saves, so Borne tries. Before the game: the save
//! must be whole, for the same part of the world, and be able to take the edition's product code,
//! the one its program looks for. After it: a save the game went on writing in was read; one it
//! emptied or wiped was not, and the edition goes on with its own, for good. The
//! edition the save comes from keeps its own all along.
//!
//! Once the game has gone on with it, the two editions are one game: whichever was played last
//! gives its save to the other. Never over something Borne is not sure of: both moved on, a save
//! that does not go on from the one it would replace (a new game begun), a choice still to be
//! made, and each keeps its own. The save replaced is kept first, read back, and held.

use crate::savecheck::{self, card_files, card_renamed};
use crate::savesync::{self, Item};
use crate::state::Shared;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Consoles whose save is the cartridge's own memory: nothing in it says the edition.
const CARTRIDGES: &[&str] =
    &["nes", "famicom", "snes", "sfam", "gb", "gbc", "gba", "genesis", "megadrive", "genesis-slash-megadrive", "sms", "gamegear", "n64"];

/// A game closed this soon without having saved, twice in a row: it does not get past the save.
const SHORT: u64 = 120;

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

/// What the game made of the save it was given.
#[derive(Debug, PartialEq)]
enum Verdict {
    /// It saved, and what it was given is still there: it goes on from there.
    Read,
    /// It emptied it, or does not get past it.
    Refused,
    /// It saved something else in its place: another game begun, as far as Borne can tell.
    Apart,
    /// It has not saved.
    Unknown,
}

fn verdict(given: &[u8], now: Option<&[u8]>) -> Verdict {
    let Some(now) = now else { return Verdict::Refused };
    if now == given {
        return Verdict::Unknown;
    }
    if let Some(before) = card_files(given) {
        let Some(after) = card_files(now) else { return Verdict::Refused };
        // Saves of its own beside those it was given take nothing from them.
        let whole = before.iter().filter(|(_, d)| !d.is_empty()).all(|(n, _)| after.get(n).is_some_and(|d| !d.is_empty()));
        return match whole {
            _ if before == after => Verdict::Unknown,
            false => Verdict::Refused,
            true if goes_on(given, now) => Verdict::Read,
            true => Verdict::Apart,
        };
    }
    // A cartridge's memory: a game that does not know what it finds there wipes it.
    let said = |b: &&u8| **b != 0 && **b != 0xff;
    match now.iter().filter(said).count() * 2 < given.iter().filter(said).count() {
        true => Verdict::Refused,
        false if goes_on(given, now) => Verdict::Read,
        false => Verdict::Apart,
    }
}

/// Whether a save goes on from another: most of what the old one says is still said in the new
/// one, wherever it moved to (games write in turns in several places). A new game begun in its
/// place, or a save sealed anew each time, does not show it: never taken for it.
fn goes_on(old: &[u8], new: &[u8]) -> bool {
    let alike = |old: &[u8], new: &[u8]| {
        const N: usize = 8;
        let there: std::collections::HashSet<&[u8]> = new.windows(N).collect();
        // Filling says nothing.
        let said: Vec<&[u8]> = old.as_chunks::<N>().0.iter().filter(|c| c.iter().any(|b| *b != c[0])).map(|c| &c[..]).collect();
        (said.iter().filter(|c| there.contains(*c)).count(), said.len())
    };
    let (same, all) = match (card_files(old), card_files(new)) {
        // Only the files that changed: an icon is the same in any game begun.
        (Some(a), Some(b)) => a
            .iter()
            .filter(|(n, d)| b.get(*n) != Some(d))
            .map(|(n, d)| b.get(n).map_or((0, d.len() / 8), |now| alike(d, now)))
            .fold((0, 0), |t, x| (t.0 + x.0, t.1 + x.1)),
        _ => alike(old, new),
    };
    same * 3 >= all * 2
}

/// What Borne knows of two editions: which was given the other's save last (`to`), whether it is
/// still being tried, those that read it (`read`), both saves as they were then (`seen`).
fn key(profile: &str, program: &str, a: i64, b: i64) -> String {
    format!("editions.{profile}.{program}.{}.{}", a.min(b), a.max(b))
}

fn known(app: &Shared, key: &str) -> Value {
    app.db.setting(key).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)
}

/// The save as it was given, to be compared after the game.
fn given_file(app: &Shared, profile: &str, rom_id: i64) -> PathBuf {
    app.paths.profiles().join(profile).join("archive/given").join(rom_id.to_string())
}

fn save_of(app: &Shared, profile: &str, system: &str, program: &str, rom: &Path) -> Option<Item> {
    savesync::items(app, profile, system, program, rom).into_iter().find(|i| i.kind == "saves" && !i.folder)
}

/// An edition: its id, its file here or the name RomM gives it, its regions, its name.
type Edition = (i64, PathBuf, String, String);

/// The other editions of a game. A hack is a game of its own, and its versions have their own way (`hacks::carry_save`).
fn others(app: &Shared, rom_id: i64) -> Vec<Edition> {
    let Some(g) = app.db.game(rom_id).filter(|g| !g.group_key.is_empty() && !crate::hacks::is_hack(&g.group_key)) else { return vec![] };
    let group = app.db.group(&g.group_key);
    group
        .into_iter()
        .filter(|o| o.rom_id != rom_id && o.platform_slug == g.platform_slug)
        // Another disc of the game is no other edition of it.
        .filter(|o| crate::discs::disc_number(&o.fs_name) == crate::discs::disc_number(&g.fs_name))
        .map(|o| (o.rom_id, PathBuf::from(o.local_main.as_deref().unwrap_or(&o.fs_name)), o.regions.unwrap_or_default(), o.fs_name))
        .collect()
}

/// Only for Japan, whose games write their own letters.
fn japan(regions: &str) -> bool {
    let mut r = regions.split(',').map(str::trim).filter(|r| !r.is_empty()).peekable();
    r.peek().is_some() && r.all(|r| r == "Japan")
}

/// The other edition's save as this one reads it. None: it would not.
fn fit(app: &Shared, rom_id: i64, system: &str, rom: &Path, save: &[u8], from: &Edition) -> Option<Vec<u8>> {
    if savecheck::blank(save) {
        return None;
    }
    if card_files(save).is_some() {
        let ps2 = system == "ps2";
        let program = if ps2 { crate::cheats::ps2_program(rom).map(|p| p.1) } else { image_start(rom, 48 << 20) };
        return converted(save, serial(&from.1).as_deref(), &serial(rom)?, program.as_deref(), !ps2);
    }
    let mine = app.db.game(rom_id).and_then(|g| g.regions).unwrap_or_default();
    (CARTRIDGES.contains(&system) && japan(&mine) == japan(&from.2)).then(|| save.to_vec())
}

/// Before a game (its own save taken from RomM first): the save of another of its editions, when
/// this one has none, or when they are one game already and the other was played last.
#[allow(clippy::too_many_arguments)]
pub fn before(app: &Shared, profile: &str, rom_id: i64, system: &str, program: &str, rom: &Path, emulator: &str, online: bool) -> bool {
    if !matches!(program, "retroarch" | "pcsx2" | "duckstation") {
        return false;
    }
    let Some(mine) = save_of(app, profile, system, program, rom) else { return false };
    let here = savesync::hash(&mine);
    let states = if program == "retroarch" { savesync::retroarch_states(app, profile, system, rom) } else { vec![] };
    // Played without saving in the game, by its save states alone: it has a game of its own. And
    // a choice between two of its saves is the player's to make first.
    if (here.is_none() && !states.is_empty()) || !savesync::conflicts(app, profile, Some(rom_id)).is_empty() {
        return false;
    }
    let left_at = states.iter().map(|p| savesync::mtime(p)).max().unwrap_or(0);
    let current = std::fs::read(&mine.local).ok();
    let mut found: Vec<(i64, i64, Edition, Vec<u8>)> = vec![];
    for o in others(app, rom_id) {
        let k = known(app, &key(profile, program, rom_id, o.0));
        let Some(theirs) = save_of(app, profile, system, program, &o.1).filter(|t| t.local != mine.local) else { continue };
        // Gone on since by a save state alone: moved on all the same.
        if here.is_some() && left_at > k["at"].as_i64().unwrap_or(0) {
            continue;
        }
        if k["refused"] == true || (here.is_some() && k["seen"][rom_id.to_string()].as_str() != here.as_deref()) {
            continue;
        }
        // Played on another device only: its save is on RomM.
        if online && here.is_none() && !theirs.local.exists() {
            let _ = savesync::pull(app, profile, o.0, system, program, &o.1, emulator, &Value::Null);
        }
        if !savesync::conflicts(app, profile, Some(o.0)).is_empty() {
            continue;
        }
        // Cut off as it was written, and not played since.
        crate::savecopies::mend(app, profile, o.0, system, program, &o.1);
        let now = savesync::hash(&theirs);
        if now.is_none() || (here.is_some() && k["seen"][o.0.to_string()].as_str() == now.as_deref()) {
            continue;
        }
        let Some(save) = std::fs::read(&theirs.local).ok() else { continue };
        match fit(app, rom_id, system, rom, &save, &o) {
            // Over a save, only what goes on from it: a new game begun on the other edition stays there.
            Some(ready) if current.as_ref().is_some_and(|c| !goes_on(c, &ready)) => {
                app.db.log("saves", &format!("game {rom_id}: the save of {} is another game: each keeps its own", o.3))
            }
            Some(ready) => found.push((savesync::mtime(&theirs.local), o.0, o, ready)),
            None => app.db.log("saves", &format!("game {rom_id}: the save of {} is not for this edition", o.3)),
        }
    }
    let Some((_, id, from, ready)) = found.into_iter().max_by_key(|f| (f.0, f.1)) else { return false };
    let Some(theirs) = save_of(app, profile, system, program, &from.1) else { return false };
    // This edition's own save, kept to be put back if it does not read the other.
    let mut undo = Value::Null;
    if here.is_some() {
        match crate::savecopies::hold(app, profile, rom_id, system, program, rom, emulator) {
            Ok(t) => undo = json!(t),
            Err(e) => {
                app.db.log("saves", &format!("game {rom_id}: its save stays, no copy of it could be kept ({e})"));
                return false;
            }
        }
    }
    let lock = savesync::alone(rom_id);
    let _alone = lock.lock().unwrap_or_else(|e| e.into_inner());
    let given = given_file(app, profile, rom_id);
    let write = || -> Result<(), String> {
        for p in [&given, &mine.local] {
            std::fs::create_dir_all(p.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
            crate::paths::write_atomic(p, &ready).map_err(|e| e.to_string())?;
        }
        Ok(())
    };
    if let Err(e) = write() {
        app.db.log("saves", &format!("game {rom_id}: the save of {} could not be written ({e})", from.3));
        return false;
    }
    let k = key(profile, program, rom_id, id);
    let read = known(app, &k)["read"].as_array().cloned().unwrap_or_default();
    let seen = json!({ rom_id.to_string(): savesync::hash(&mine), id.to_string(): savesync::hash(&theirs) });
    let v = json!({ "to": rom_id, "trying": !read.contains(&json!(rom_id)), "read": read, "seen": seen, "undo": undo, "short": 0, "at": savesync::now() });
    app.db.set_setting(&k, &v.to_string());
    savesync::given(app, profile, rom_id, &mine);
    app.db.log("saves", &format!("game {rom_id}: given the save of {}", from.3));
    true
}

/// After a game that was given another edition's save: whether it went on with it. What to tell
/// the player: { read, from }, or null.
#[allow(clippy::too_many_arguments)]
pub fn after(app: &Shared, profile: &str, rom_id: i64, system: &str, program: &str, rom: &Path, played: u64, well: bool) -> Value {
    let tried = others(app, rom_id).into_iter().find_map(|o| {
        let k = key(profile, program, rom_id, o.0);
        let v = known(app, &k);
        (v["to"] == json!(rom_id) && v["trying"] == true).then_some((o, k, v))
    });
    let Some((from, k, mut v)) = tried else { return Value::Null };
    let Some(mine) = save_of(app, profile, system, program, rom) else { return Value::Null };
    let given = given_file(app, profile, rom_id);
    let Ok(before) = std::fs::read(&given) else { return Value::Null };
    let now = std::fs::read(&mine.local).ok();
    let mut said = verdict(&before, now.as_deref());
    // Closed at once, twice, nothing saved: the game does not get past this save.
    let stuck = said == Verdict::Unknown && well && played < SHORT;
    if stuck && v["short"].as_i64().unwrap_or(0) > 0 {
        said = Verdict::Refused;
    }
    match said {
        Verdict::Unknown => {
            v["short"] = json!(if stuck { 1 } else { 0 });
            app.db.set_setting(&k, &v.to_string());
            return Value::Null;
        }
        Verdict::Read => {
            v["trying"] = json!(false);
            if let Some(r) = v["read"].as_array_mut() {
                r.push(json!(rom_id));
            }
        }
        Verdict::Refused | Verdict::Apart => {
            v["refused"] = json!(true);
            v["trying"] = json!(false);
            // Its own save again, unless it has begun another; without one, what the game made, or nothing at all.
            if let Some(t) = v["undo"].as_i64().filter(|_| said == Verdict::Refused) {
                if let Err(e) = crate::savecopies::put_back(app, profile, rom_id, t) {
                    app.db.log("saves", &format!("game {rom_id}: its own save could not be put back ({e})"));
                }
            } else if now.as_deref() == Some(before.as_slice()) {
                let _ = std::fs::remove_file(&mine.local);
            }
        }
    }
    let _ = std::fs::remove_file(&given);
    app.db.set_setting(&k, &v.to_string());
    let read = said == Verdict::Read;
    app.db.log("saves", &format!("game {rom_id}: {} the save of {}", if read { "goes on with" } else { "does not read" }, from.3));
    json!({ "read": read, "from": label(&from.3) })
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

    #[test]
    fn what_a_game_made_of_a_save() {
        let (given, emptied) = (card(1500), card(0));
        let mut on = given.clone();
        on[8 * 1024 + 5] = 9;
        assert_eq!(verdict(&given, Some(&given)), Verdict::Unknown);
        assert_eq!(verdict(&given, Some(&on)), Verdict::Read);
        assert_eq!(verdict(&given, Some(&emptied)), Verdict::Refused);
        assert_eq!(verdict(&given, Some(&vec![0xff; given.len()])), Verdict::Refused);
        assert_eq!(verdict(&given, None), Verdict::Refused);
        // A cartridge: a few bytes on, or wiped and begun again.
        let srm: Vec<u8> = (0..200u8).collect();
        let mut on = srm.clone();
        on[10..20].fill(1);
        assert_eq!(verdict(&srm, Some(&on)), Verdict::Read);
        assert_eq!(verdict(&srm, Some(&[0u8; 200])), Verdict::Refused);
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
        names: Vec<&'static str>,
        system: &'static str,
        program: &'static str,
    }

    impl Desk {
        fn new(system: &'static str, program: &'static str, names: &[&'static str], regions: &[&str]) -> Self {
            let d = tempfile::tempdir().unwrap();
            let app = crate::state::test_app(d.path(), Default::default());
            let roms: Vec<_> = names
                .iter()
                .zip(regions)
                .zip(1..)
                .map(
                    |((n, r), id)| json!({ "id": id, "platform_slug": system, "fs_name": n, "name": "Game", "igdb_id": 3, "regions": [r] }),
                )
                .filter_map(|v| crate::catalog::map_rom(&v))
                .collect();
            app.db.upsert_games(&roms, 1);
            Desk { _d: d, app, names: names.to_vec(), system, program }
        }
        fn rom(&self, id: i64) -> PathBuf {
            PathBuf::from(self.names[id as usize - 1])
        }
        fn save(&self, id: i64) -> PathBuf {
            save_of(&self.app, "p", self.system, self.program, &self.rom(id)).unwrap().local
        }
        fn write(&self, id: i64, b: &[u8]) {
            std::fs::create_dir_all(self.save(id).parent().unwrap()).unwrap();
            std::fs::write(self.save(id), b).unwrap();
        }
        fn read(&self, id: i64) -> Option<Vec<u8>> {
            std::fs::read(self.save(id)).ok()
        }
        fn start(&self, id: i64) {
            before(&self.app, "p", id, self.system, self.program, &self.rom(id), "core", false);
        }
        fn end(&self, id: i64, played: u64) -> Value {
            after(&self.app, "p", id, self.system, self.program, &self.rom(id), played, true)
        }
    }

    fn sram(n: u8) -> Vec<u8> {
        let mut b: Vec<u8> = (0..250u8).collect();
        b[0] = n;
        b
    }

    #[test]
    fn two_editions_become_one_game() {
        let d = Desk::new("gba", "retroarch", &["Game (USA).gba", "Game (France).gba", "Game (Japan).gba"], &["USA", "France", "Japan"]);
        d.write(1, &sram(1));
        // Japan's writes other letters: from nothing.
        d.start(3);
        assert_eq!(d.read(3), None);
        d.start(2);
        assert_eq!(d.read(2), Some(sram(1)));
        assert_eq!(d.end(2, 600), Value::Null, "nothing saved yet: not known");
        d.start(2);
        d.write(2, &sram(2));
        assert_eq!(d.end(2, 600), json!({ "read": true, "from": "USA" }));
        assert_eq!(d.read(1), Some(sram(1)), "the first keeps its own until it is played");
        // Back to the first: it goes on from the second's, and the other way round.
        d.start(1);
        assert_eq!(d.read(1), Some(sram(2)));
        d.write(1, &sram(3));
        assert_eq!(d.end(1, 600)["read"], true);
        d.start(2);
        assert_eq!(d.read(2), Some(sram(3)));
        // Both moved on: each keeps its own.
        d.write(1, &sram(4));
        d.write(2, &sram(5));
        d.start(1);
        d.start(2);
        assert_eq!((d.read(1), d.read(2)), (Some(sram(4)), Some(sram(5))));
    }

    #[test]
    fn an_edition_that_does_not_read_it_goes_its_own_way() {
        let names = ["Game (USA).gba", "Game (France).gba"];
        // Wiped by the game, which begins its own.
        let d = Desk::new("gba", "retroarch", &names, &["USA", "France"]);
        d.write(1, &sram(1));
        d.start(2);
        let own = [vec![0xff; 249], vec![1]].concat();
        d.write(2, &own);
        assert_eq!(d.end(2, 600), json!({ "read": false, "from": "USA" }));
        d.write(1, &sram(2));
        d.start(2);
        assert_eq!((d.read(1), d.read(2)), (Some(sram(2)), Some(own)));
        // Never past its first screen: the third time it starts without a save.
        let d = Desk::new("gba", "retroarch", &names, &["USA", "France"]);
        d.write(1, &sram(1));
        for said in [Value::Null, json!({ "read": false, "from": "USA" })] {
            d.start(2);
            assert_eq!(d.read(2), Some(sram(1)));
            assert_eq!(d.end(2, 40), said);
        }
        d.start(2);
        assert_eq!((d.read(1), d.read(2)), (Some(sram(1)), None));
    }

    #[test]
    fn the_first_edition_has_its_own_save_again_if_it_does_not_read_the_others() {
        let d = Desk::new("gba", "retroarch", &["Game (USA).gba", "Game (France).gba"], &["USA", "France"]);
        d.write(1, &sram(1));
        d.start(2);
        d.write(2, &sram(2));
        d.end(2, 600);
        d.start(1);
        assert_eq!(d.read(1), Some(sram(2)));
        d.write(1, &[0xff; 250]);
        assert_eq!(d.end(1, 600)["read"], false);
        assert_eq!((d.read(1), d.read(2)), (Some(sram(1)), Some(sram(2))));
        d.start(1);
        assert_eq!(d.read(1), Some(sram(1)));
    }

    /// A new game begun over a save the edition could not read, in the same file: nothing says it
    /// was refused, and it must never take the place of the other edition's.
    #[test]
    fn a_new_game_never_replaces_a_save() {
        let d = Desk::new("gba", "retroarch", &["Game (USA).gba", "Game (France).gba"], &["USA", "France"]);
        d.write(1, &sram(1));
        d.start(2);
        let new_game: Vec<u8> = (0..250u32).map(|x| (x * 37 % 251) as u8).collect();
        d.write(2, &new_game);
        assert_eq!(d.end(2, 600)["read"], false);
        d.start(1);
        assert_eq!((d.read(1), d.read(2)), (Some(sram(1)), Some(new_game.clone())));
        // Begun later on, once the two were one game.
        let d = Desk::new("gba", "retroarch", &["Game (USA).gba", "Game (France).gba"], &["USA", "France"]);
        d.write(1, &sram(1));
        d.start(2);
        d.write(2, &sram(2));
        assert_eq!(d.end(2, 600)["read"], true);
        d.write(2, &new_game);
        d.start(1);
        assert_eq!(d.read(1), Some(sram(1)));
    }

    #[test]
    fn a_save_state_is_a_game_of_its_own() {
        let d = Desk::new("gba", "retroarch", &["Game (USA).gba", "Game (France).gba"], &["USA", "France"]);
        let states = d.app.paths.profiles().join("p/states/gba");
        std::fs::create_dir_all(&states).unwrap();
        d.write(1, &sram(1));
        // Played without ever saving in the game: its state would write its own save over.
        std::fs::write(states.join("Game (France).state.auto"), b"state").unwrap();
        d.start(2);
        assert_eq!(d.read(2), None);
        std::fs::remove_file(states.join("Game (France).state.auto")).unwrap();
        d.start(2);
        d.write(2, &sram(2));
        d.end(2, 600);
        // The first went on by a state since.
        let state = states.join("Game (USA).state.auto");
        std::fs::write(&state, b"state").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        std::fs::File::options().write(true).open(&state).unwrap().set_modified(later).unwrap();
        d.start(1);
        assert_eq!(d.read(1), Some(sram(1)));
    }

    #[test]
    fn a_long_evening_never_pushes_out_the_save_replaced() {
        let d = Desk::new("gba", "retroarch", &["Game (USA).gba", "Game (France).gba"], &["USA", "France"]);
        d.write(1, &sram(1));
        d.start(2);
        d.write(2, &sram(2));
        d.end(2, 600);
        d.start(1);
        for n in 3..40 {
            d.write(1, &sram(n));
            assert!(d.keep(1));
        }
        assert!(d.kept(1).contains(&sram(1)), "the one it had before it was given the other's");
    }

    /// Two discs of a game, an edition with one code for all, a card emptied by a cut.
    #[test]
    fn what_is_left_alone() {
        let d = Desk::new("gba", "retroarch", &["Game (France) (Disc 1).gba", "Game (France) (Disc 2).gba"], &["France", "France"]);
        d.write(1, &sram(1));
        d.start(2);
        assert_eq!(d.read(2), None);
        let one = ps1_card("BESLES-01234SAVE", 7);
        assert_eq!(converted(&one, Some("SLES-05555"), "SLES-06666", None, true).unwrap(), one);
        assert_eq!(converted(&card(0), None, "SLES-06666", None, false), None);
    }

    impl Desk {
        fn keep(&self, id: i64) -> bool {
            crate::savecopies::keep(&self.app, "p", id, self.system, self.program, &self.rom(id), "core").unwrap()
        }
        /// Every save held in the copies of an edition, as it would be put back.
        fn kept(&self, id: i64) -> Vec<Vec<u8>> {
            let dir = self.app.paths.profiles().join("p/archive/before").join(id.to_string());
            let mut out = vec![];
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let Ok(f) = std::fs::File::open(e.path().join("0.zip")) else { continue };
                let mut b = vec![];
                zip::ZipArchive::new(f).unwrap().by_name("save").unwrap().read_to_end(&mut b).unwrap();
                out.push(b);
            }
            out
        }
    }

    /// Thousands of games on three editions, in any order, that go on, begin again, wipe the save,
    /// crash as they write it or are closed at once: whatever Borne puts in place of a save, the
    /// one that was there can be put back, and a save never comes from another game.
    #[test]
    fn whatever_happens_no_save_is_lost() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut roll = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let (mut shared, mut wiped) = (0, 0);
        for _ in 0..60 {
            let names = ["Game (USA).gba", "Game (France).gba", "Game (Spain).gba"];
            let d = Desk::new("gba", "retroarch", &names, &["USA", "France", "Spain"]);
            // What each edition holds: the game begun (its first bytes) and how far it is.
            let mut games = 0u64;
            let begin = |games: &mut u64| {
                *games += 1;
                let mut b: Vec<u8> = (0..400).map(|i| ((*games * 7919 + i * (*games * 2 + 1) * 31) % 253 + 1) as u8).collect();
                b[..8].copy_from_slice(&games.to_le_bytes());
                b
            };
            let far = |b: &[u8]| u64::from_le_bytes(b[8..16].try_into().unwrap());
            let set = |b: &mut Vec<u8>, n: u64| b[8..16].copy_from_slice(&n.to_le_bytes());
            let mut first = begin(&mut games);
            set(&mut first, 1);
            d.write(1, &first);
            for _ in 0..50 {
                let id = roll(3) as i64 + 1;
                let was: Vec<_> = (1..=3).map(|i| d.read(i)).collect();
                d.start(id);
                for i in 1..=3 {
                    let (old, now) = (&was[i as usize - 1], d.read(i));
                    if *old == now {
                        continue;
                    }
                    assert_eq!(i, id, "only the edition started is given a save");
                    let now = now.expect("never taken away before a game");
                    shared += 1;
                    if let Some(old) = old {
                        assert_eq!(old[..8], now[..8], "another game took its place");
                        assert!(far(&now) > far(old), "an older save took its place");
                        assert!(d.kept(id).contains(old), "the save replaced cannot be put back");
                    }
                }
                d.keepable(id);
                let mut mid = d.read(id);
                match roll(10) {
                    0..=4 => {
                        let mut b = mid.clone().unwrap_or_else(|| begin(&mut games));
                        let n = if mid.is_some() { far(&b) + 1 } else { 1 };
                        set(&mut b, n);
                        d.write(id, &b);
                        mid = Some(b);
                    }
                    5 => {
                        let mut b = begin(&mut games);
                        set(&mut b, 1);
                        d.write(id, &b);
                        mid = Some(b);
                    }
                    6 if mid.is_some() => {
                        d.write(id, &[0xff; 400]);
                        wiped += 1;
                        crate::savecopies::mend(&d.app, "p", id, d.system, d.program, &d.rom(id));
                        assert_eq!(d.read(id), mid, "cut off: the last whole one is back");
                    }
                    _ => {}
                }
                d.end(id, if roll(3) == 0 { 30 } else { 600 });
                d.keepable(id);
                let after = d.read(id);
                if after != mid {
                    // Taken back: the copy given (another edition still has it), or its own save again.
                    let mid = mid.unwrap();
                    assert!(d.kept(id).contains(&mid) || (1..=3).any(|i| d.read(i).as_ref() == Some(&mid)));
                }
            }
        }
        assert!(shared > 100 && wiped > 100, "{shared} given, {wiped} cut off");
    }

    impl Desk {
        fn keepable(&self, id: i64) {
            let _ = crate::savecopies::keep(&self.app, "p", id, self.system, self.program, &self.rom(id), "core").unwrap();
        }
    }
}
