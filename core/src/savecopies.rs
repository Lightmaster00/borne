//! Copies of a game's save kept on this computer: before each game and each time the game has
//! saved, when it changed since the last. A game or an emulator that crashes while it saves can
//! leave a broken memory card, which would then replace RomM's good one: a save seen cut off
//! (`savecheck.rs`) is put back from the last whole copy by itself, before it goes to RomM, and
//! the player can go back to any copy (the game's settings, Saves). The save in place is kept
//! first, so that going back can be undone.
//!
//! `profiles/<id>/archive/before/<rom id>/<time>/`: `what.json` and each file or folder, zipped.

use crate::savesync::{self, Item};
use crate::state::Shared;
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// The copies kept for one game: the last ones, the last of each of the days before (a long evening
/// with a game that saves by itself does not push yesterday's out), then the last of each month.
const KEPT: usize = 30;
const DAYS: usize = 30;
/// A save is whole once nothing has been written to it for this long.
const QUIET: u64 = 6;

fn dir_of(app: &Shared, profile: &str, rom_id: i64) -> PathBuf {
    app.paths.profiles().join(profile).join("archive/before").join(rom_id.to_string())
}

/// The times of a game's copies, the newest first.
fn times(dir: &Path) -> Vec<i64> {
    let mut t: Vec<i64> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("what.json").is_file())
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.parse().ok()))
        .collect();
    t.sort_by(|a, b| b.cmp(a));
    t
}

fn what(dir: &Path, time: i64) -> Value {
    std::fs::read_to_string(dir.join(time.to_string()).join("what.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

fn zipped(it: &Item) -> Result<Vec<u8>, String> {
    if it.folder {
        return savesync::zip_dir(&it.local);
    }
    let mut buf = std::io::Cursor::new(vec![]);
    let mut z = zip::ZipWriter::new(&mut buf);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    z.start_file("save", opts).map_err(|e| e.to_string())?;
    z.write_all(&std::fs::read(&it.local).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    z.finish().map_err(|e| e.to_string())?;
    Ok(buf.into_inner())
}

/// Keeps the game's save as it is now. False: there is none, or it is the last one kept.
pub fn keep(app: &Shared, profile: &str, rom_id: i64, system: &str, program: &str, rom: &Path, emulator: &str) -> Result<bool, String> {
    let items: Vec<(Item, String)> = savesync::items(app, profile, system, program, rom)
        .into_iter()
        .filter(|i| i.kind == "saves")
        .filter_map(|i| savesync::hash(&i).map(|h| (i, h)))
        .collect();
    if items.is_empty() {
        return Ok(false);
    }
    let list: Vec<Value> = items.iter().map(|(i, h)| json!({ "name": i.remote_name, "hash": h })).collect();
    let dir = dir_of(app, profile, rom_id);
    let old = times(&dir);
    // Two at once (the game being watched, the player going back) would share the working folder.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if old.first().is_some_and(|t| what(&dir, *t)["files"] == json!(list)) {
        return Ok(false);
    }
    // Two within a second: the later one keeps its place after the other.
    let time = savesync::now().max(old.first().map_or(0, |t| t + 1));
    let broken = is_cut(&dir, &items.iter().map(|(i, _)| i).collect::<Vec<_>>()).is_some();
    // Written aside, then named: a copy cut short is never one to go back to.
    let new = dir.join(".new");
    let _ = std::fs::remove_dir_all(&new);
    let write = || -> Result<(), String> {
        std::fs::create_dir_all(&new).map_err(|e| e.to_string())?;
        for (n, (it, _)) in items.iter().enumerate() {
            synced(&new.join(format!("{n}.zip")), &zipped(it)?)?;
        }
        let v = json!({ "files": list, "system": system, "program": program, "rom": rom, "emulator": emulator, "broken": broken });
        synced(&new.join("what.json"), v.to_string().as_bytes())?;
        std::fs::rename(&new, dir.join(time.to_string())).map_err(|e| e.to_string())
    };
    if let Err(e) = write() {
        let _ = std::fs::remove_dir_all(&new);
        return Err(e);
    }
    prune(&dir);
    Ok(true)
}

/// Written, and on the disk before anything counts on it: the power may go.
fn synced(path: &Path, data: &[u8]) -> Result<(), String> {
    let write = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(path)?;
        f.write_all(data)?;
        f.sync_all()
    };
    write().map_err(|e| e.to_string())
}

/// The copies held whatever comes after: the last save an edition had before it was given
/// another's (`editions.rs`).
const HELD: usize = 5;

/// Keeps the save as it is now, and holds that copy. Its time.
pub fn hold(app: &Shared, profile: &str, rom_id: i64, system: &str, program: &str, rom: &Path, emulator: &str) -> Result<i64, String> {
    keep(app, profile, rom_id, system, program, rom, emulator)?;
    let dir = dir_of(app, profile, rom_id);
    let time = *times(&dir).first().ok_or("no save to keep")?;
    // What was kept is what is there, read back.
    let same = savesync::items(app, profile, system, program, rom)
        .iter()
        .filter(|i| i.kind == "saves" && !i.folder && i.local.exists())
        .all(|i| std::fs::read(&i.local).ok().is_some_and(|now| copied(&dir, time, &i.remote_name).as_ref() == Some(&now)));
    if !same {
        return Err("the copy is not the save".into());
    }
    synced(&dir.join(time.to_string()).join("held"), b"")?;
    Ok(time)
}

fn prune(dir: &Path) {
    let (mut days, mut months, all) = (std::collections::HashSet::new(), std::collections::HashSet::new(), times(dir));
    // The last whole one is what a broken save is put back from: it stays.
    let whole = all.iter().find(|t| what(dir, **t)["broken"] != true).copied();
    let held: Vec<i64> = all.iter().copied().filter(|t| dir.join(t.to_string()).join("held").exists()).take(HELD).collect();
    for (n, t) in all.iter().enumerate() {
        let of_its_day = days.insert(t / 86400) && days.len() <= DAYS;
        let of_its_month = months.insert(t / (30 * 86400));
        if n >= KEPT && !of_its_day && !of_its_month && Some(*t) != whole && !held.contains(t) {
            let _ = std::fs::remove_dir_all(dir.join(t.to_string()));
        }
    }
}

/// One of a copy's files, out of its zip (a save that is a file, not a folder).
fn copied(dir: &Path, time: i64, name: &str) -> Option<Vec<u8>> {
    let n = what(dir, time)["files"].as_array()?.iter().position(|f| f["name"] == name)?;
    let mut z = zip::ZipArchive::new(std::fs::File::open(dir.join(time.to_string()).join(format!("{n}.zip"))).ok()?).ok()?;
    let mut out = vec![];
    std::io::Read::read_to_end(&mut z.by_name("save").ok()?, &mut out).ok()?;
    Some(out)
}

/// The save in place was cut off while it was written: the time of the last whole copy.
/// (A save made of a folder is not judged: its emulator writes it beside, then swaps it.)
fn is_cut(dir: &Path, items: &[&Item]) -> Option<i64> {
    // One that cannot be read any more (the power cut as it was written) is no copy.
    let reads = |t: i64| items.iter().filter(|i| !i.folder && i.kind == "saves").all(|i| copied(dir, t, &i.remote_name).is_some());
    let whole = times(dir).into_iter().find(|t| what(dir, *t)["broken"] != true && reads(*t))?;
    let cut = items.iter().filter(|i| !i.folder && i.kind == "saves").any(|i| {
        let Some(before) = copied(dir, whole, &i.remote_name) else { return false };
        std::fs::read(&i.local).is_ok_and(|now| crate::savecheck::cut_off(&i.remote_name, &before, &now))
    });
    cut.then_some(whole)
}

/// A save cut off by a crash, put back from the last whole copy (the broken one kept too), before
/// it goes to RomM or the next game reads it. The time of the copy put back.
pub fn mend(app: &Shared, profile: &str, rom_id: i64, system: &str, program: &str, rom: &Path) -> Option<i64> {
    let items = savesync::items(app, profile, system, program, rom);
    let time = is_cut(&dir_of(app, profile, rom_id), &items.iter().collect::<Vec<_>>())?;
    match put_back(app, profile, rom_id, time) {
        Ok(_) => {
            app.db.log("saves", &format!("game {rom_id}: its save was cut off while it was written: the one kept at {time} is back"));
            Some(time)
        }
        Err(e) => {
            app.db.log("saves", &format!("game {rom_id}: its save was cut off while it was written, and could not be put back ({e})"));
            None
        }
    }
}

/// When the game last wrote its save.
fn written(items: &[Item]) -> u64 {
    items.iter().filter(|i| i.kind == "saves").map(|i| savesync::mtime(&i.local)).max().unwrap_or(0).max(0) as u64
}

/// While a game runs (`running`): a copy each time it has saved, once the save is whole.
pub fn watch(app: &Shared, profile: &str, rom_id: i64, sync: (String, String, PathBuf, String), running: impl Fn() -> bool) {
    let (system, program, rom, emulator) = sync;
    let list = || savesync::items(app, profile, &system, &program, &rom);
    let (mut items, mut looked) = (list(), std::time::Instant::now());
    let mut kept = written(&items);
    while running() {
        std::thread::sleep(std::time::Duration::from_secs(2));
        // A first save makes files that were not there.
        if looked.elapsed().as_secs() >= 30 {
            (items, looked) = (list(), std::time::Instant::now());
        }
        let at = written(&items);
        if at == kept || (savesync::now() as u64).saturating_sub(at) < QUIET || !running() {
            continue;
        }
        kept = at;
        if let Err(e) = keep(app, profile, rom_id, &system, &program, &rom, &emulator) {
            app.db.log("saves", &format!("game {rom_id}: no copy kept while playing ({e})"));
        }
    }
}

/// Waits for a save being written to be whole, a few seconds at most: closing the emulator in the
/// middle of it breaks it as a crash does.
pub fn settled(app: &Shared, profile: &str, system: &str, program: &str, rom: &Path, max: std::time::Duration) {
    let items = savesync::items(app, profile, system, program, rom);
    let start = std::time::Instant::now();
    while start.elapsed() < max && (savesync::now() as u64).saturating_sub(written(&items)) < 3 {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

/// A game's copies, the newest first: [{ time, program, hash, broken }].
pub fn list(app: &Shared, profile: &str, rom_id: i64) -> Vec<Value> {
    let dir = dir_of(app, profile, rom_id);
    times(&dir)
        .iter()
        .map(|t| {
            let v = what(&dir, *t);
            json!({ "time": t, "program": v["program"], "hash": v["files"][0]["hash"], "broken": v["broken"] == true })
        })
        .collect()
}

/// What one of a game's copies holds, for a save that is one file.
pub fn read(app: &Shared, profile: &str, rom_id: i64, time: i64) -> Option<Vec<u8>> {
    let dir = dir_of(app, profile, rom_id);
    copied(&dir, time, what(&dir, time)["files"][0]["name"].as_str()?)
}

/// A working name beside a save, its whole name kept: a PS3 game's folders differ by their ends.
fn beside(p: &Path, end: &str) -> PathBuf {
    let mut n = p.file_name().unwrap_or_default().to_os_string();
    n.push(format!(".{end}"));
    p.with_file_name(n)
}

/// Puts a copy back in place of the save, itself kept first. It then goes to RomM.
pub fn go_back(app: &Shared, profile: &str, rom_id: i64, time: i64) -> Result<(), String> {
    let v = put_back(app, profile, rom_id, time)?;
    app.db.log("saves", &format!("game {rom_id}: back to the save kept at {time}"));
    // RomM out of reach: noted, sent later.
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    if let Err(e) = savesync::push(app, profile, rom_id, &s("system"), &s("program"), Path::new(&s("rom")), &s("emulator")) {
        app.db.log("saves", &format!("game {rom_id}: {e}"));
    }
    Ok(())
}

/// The copy in place of the save, on this computer only. What the copy says of itself.
pub fn put_back(app: &Shared, profile: &str, rom_id: i64, time: i64) -> Result<Value, String> {
    let dir = dir_of(app, profile, rom_id);
    let v = what(&dir, time);
    let (Some(system), Some(program), Some(rom), Some(emulator), Some(files)) =
        (v["system"].as_str(), v["program"].as_str(), v["rom"].as_str(), v["emulator"].as_str(), v["files"].as_array())
    else {
        return Err("this copy of the save is gone".into());
    };
    let rom = Path::new(rom);
    {
        let lock = savesync::alone(rom_id);
        let _alone = lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = savesync::claim(app, profile, program) {
            app.db.log("saves", &e);
        }
        let items = savesync::items(app, profile, system, program, rom);
        // All read before anything is replaced (keeping the save in place may let the oldest go).
        let mut ready = vec![];
        for (n, f) in files.iter().enumerate() {
            let it =
                items.iter().find(|i| f["name"] == i.remote_name.as_str()).ok_or("this save has no place on this computer any more")?;
            let out = beside(&it.local, "borne-back");
            let _ = std::fs::remove_dir_all(&out);
            crate::downloads::extract_zip(&dir.join(time.to_string()).join(format!("{n}.zip")), &out, &AtomicBool::new(false))?;
            ready.push((it, out));
        }
        let put = || -> Result<(), String> {
            keep(app, profile, rom_id, system, program, rom, emulator)?;
            for (it, out) in &ready {
                if it.folder {
                    let old = beside(&it.local, "borne-old");
                    let _ = std::fs::remove_dir_all(&old);
                    if it.local.exists() {
                        std::fs::rename(&it.local, &old).map_err(|e| e.to_string())?;
                    }
                    if let Err(e) = std::fs::rename(out, &it.local) {
                        let _ = std::fs::rename(&old, &it.local);
                        return Err(e.to_string());
                    }
                    let _ = std::fs::remove_dir_all(&old);
                } else {
                    std::fs::rename(out.join("save"), &it.local).map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        };
        let done = put();
        for (_, out) in &ready {
            let _ = std::fs::remove_dir_all(out);
        }
        done?;
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_memory_card_is_undone() {
        if !cfg!(target_os = "linux") {
            return; // PCSX2 keeps one folder for the whole computer there
        }
        let d = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(d.path(), Default::default());
        let rom = Path::new("Game (Europe).iso");
        let keep = || keep(&app, "p", 7, "ps2", "pcsx2", rom, "pcsx2").unwrap();
        assert!(!keep(), "never saved: nothing to keep");
        let card = savesync::items(&app, "p", "ps2", "pcsx2", rom)[0].local.clone();
        std::fs::create_dir_all(card.parent().unwrap()).unwrap();
        std::fs::write(&card, b"good").unwrap();
        assert!(keep() && !keep(), "kept once");
        std::fs::write(&card, b"broken").unwrap();
        let good = times(&dir_of(&app, "p", 7))[0];
        go_back(&app, "p", 7, good).unwrap();
        assert_eq!(std::fs::read(&card).unwrap(), b"good");
        // The broken one was kept: going back can be undone.
        let t = times(&dir_of(&app, "p", 7));
        assert_eq!(t.len(), 2);
        go_back(&app, "p", 7, t[0]).unwrap();
        assert_eq!(std::fs::read(&card).unwrap(), b"broken");
        assert!(go_back(&app, "p", 7, 1).is_err());
        // The oldest goes, even as it is the one gone back to.
        for n in 0..KEPT + 10 {
            std::fs::write(&card, format!("save {n}")).unwrap();
            assert!(keep());
        }
        let t = times(&dir_of(&app, "p", 7));
        // The last ones, and the last of today, which is one of them.
        assert_eq!(t.len(), KEPT);
        std::fs::write(&card, b"last").unwrap();
        go_back(&app, "p", 7, t[KEPT - 1]).unwrap();
        assert_eq!(std::fs::read(&card).unwrap(), b"save 10");
        assert_eq!(std::fs::read_dir(card.parent().unwrap()).unwrap().count(), 1, "nothing left beside the card");
    }

    /// What happened to a real save: the game emptied it, then crashed before writing it anew.
    #[test]
    fn a_card_cut_off_by_a_crash_comes_back_by_itself() {
        if !cfg!(target_os = "linux") {
            return;
        }
        use crate::savecheck::tests::card;
        let d = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(d.path(), Default::default());
        let rom = Path::new("Game (Europe).iso");
        let mend = || mend(&app, "p", 7, "ps2", "pcsx2", rom);
        assert_eq!(mend(), None, "nothing kept yet");
        let file = savesync::items(&app, "p", "ps2", "pcsx2", rom)[0].local.clone();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, card(1500)).unwrap();
        assert!(keep(&app, "p", 7, "ps2", "pcsx2", rom, "pcsx2").unwrap());
        assert_eq!(mend(), None, "whole");
        std::fs::write(&file, card(0)).unwrap();
        // Kept as broken while the game ran: not what it is put back from.
        assert!(keep(&app, "p", 7, "ps2", "pcsx2", rom, "pcsx2").unwrap());
        assert_eq!(list(&app, "p", 7)[0]["broken"], true);
        assert!(mend().is_some());
        assert_eq!(std::fs::read(&file).unwrap(), card(1500));
        assert_eq!(mend(), None);
    }

    #[test]
    fn a_long_evening_keeps_the_days_before() {
        let d = tempfile::tempdir().unwrap();
        let add = |t: i64, broken: bool| {
            let p = d.path().join(t.to_string());
            std::fs::create_dir_all(&p).unwrap();
            std::fs::write(p.join("what.json"), json!({ "broken": broken }).to_string()).unwrap();
        };
        let day = 86400;
        // A copy a day for a hundred days, then a long evening.
        (0..100).for_each(|n| add(n * day + 100, false));
        (0..50).for_each(|n| add(100 * day + n, true));
        prune(d.path());
        let t = times(d.path());
        assert!(t[..KEPT].iter().all(|t| *t >= 100 * day), "the last ones");
        let days = |a: i64, b: i64| (a..b).filter(|n| t.contains(&(n * day + 100))).count();
        assert_eq!(days(71, 100), 29, "each of the days before");
        assert_eq!(days(0, 71), 2, "then one a month");
        // The last whole one always stays.
        (0..60).for_each(|n| add((101 + n) * day, true));
        prune(d.path());
        assert!(times(d.path()).contains(&(99 * day + 100)));
    }

    #[test]
    fn a_folder_goes_back_whole() {
        if !cfg!(target_os = "linux") {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(d.path(), Default::default());
        let rom = Path::new("Smash [01006A800016E000][v0].nsp");
        let user = crate::emulators::data_dir(&app, "p", "eden").join("nand/user/save/0000000000000000/00000000000000000000000000000001");
        let dir = user.join("01006A800016E000");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.bin"), b"good").unwrap();
        let there = savesync::items(&app, "p", "switch", "eden", rom)[0].local.clone();
        assert_eq!(there, dir);
        keep(&app, "p", 7, "switch", "eden", rom, "eden").unwrap();
        std::fs::write(dir.join("a.bin"), b"broken").unwrap();
        std::fs::write(dir.join("b.bin"), b"extra").unwrap();
        go_back(&app, "p", 7, times(&dir_of(&app, "p", 7))[0]).unwrap();
        assert_eq!(std::fs::read(dir.join("a.bin")).unwrap(), b"good");
        assert!(!dir.join("b.bin").exists());
    }

    /// The power cut as the last copy was written: the one before it is put back.
    #[test]
    fn a_copy_that_cannot_be_read_is_no_copy() {
        if !cfg!(target_os = "linux") {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(d.path(), Default::default());
        let rom = Path::new("Game (Europe).gba");
        let save = savesync::items(&app, "p", "gba", "retroarch", rom)[0].local.clone();
        std::fs::create_dir_all(save.parent().unwrap()).unwrap();
        for b in [b"one", b"two"] {
            std::fs::write(&save, b).unwrap();
            keep(&app, "p", 7, "gba", "retroarch", rom, "core").unwrap();
        }
        let dir = dir_of(&app, "p", 7);
        std::fs::write(dir.join(times(&dir)[0].to_string()).join("0.zip"), b"").unwrap();
        std::fs::write(&save, b"").unwrap();
        assert!(mend(&app, "p", 7, "gba", "retroarch", rom).is_some());
        assert_eq!(std::fs::read(&save).unwrap(), b"one");
    }
}
