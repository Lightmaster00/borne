//! Copies of a game's save kept on this computer: one before each game, when it changed since the
//! last. A game or an emulator that crashes while it saves can leave a broken memory card, which
//! then replaces RomM's good one: these are what the player goes back to (the game's settings,
//! Saves), the save in place being kept first, so that going back can be undone.
//!
//! `profiles/<id>/archive/before/<rom id>/<time>/`: `what.json` and each file or folder, zipped.

use crate::savesync::{self, Item};
use crate::state::Shared;
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// The copies kept for one game.
const KEPT: usize = 10;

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
    if old.first().is_some_and(|t| what(&dir, *t)["files"] == json!(list)) {
        return Ok(false);
    }
    // Two within a second: the later one keeps its place after the other.
    let time = savesync::now().max(old.first().map_or(0, |t| t + 1));
    // Written aside, then named: a copy cut short is never one to go back to.
    let new = dir.join(".new");
    let _ = std::fs::remove_dir_all(&new);
    let write = || -> Result<(), String> {
        std::fs::create_dir_all(&new).map_err(|e| e.to_string())?;
        for (n, (it, _)) in items.iter().enumerate() {
            std::fs::write(new.join(format!("{n}.zip")), zipped(it)?).map_err(|e| e.to_string())?;
        }
        let v = json!({ "files": list, "system": system, "program": program, "rom": rom, "emulator": emulator });
        std::fs::write(new.join("what.json"), v.to_string()).map_err(|e| e.to_string())?;
        std::fs::rename(&new, dir.join(time.to_string())).map_err(|e| e.to_string())
    };
    if let Err(e) = write() {
        let _ = std::fs::remove_dir_all(&new);
        return Err(e);
    }
    for t in old.iter().skip(KEPT - 1) {
        let _ = std::fs::remove_dir_all(dir.join(t.to_string()));
    }
    Ok(true)
}

/// A game's copies, the newest first: [{ time, program }].
pub fn list(app: &Shared, profile: &str, rom_id: i64) -> Value {
    let dir = dir_of(app, profile, rom_id);
    let l: Vec<Value> = times(&dir).iter().map(|t| json!({ "time": t, "program": what(&dir, *t)["program"] })).collect();
    json!({ "copies": l })
}

/// A working name beside a save, its whole name kept: a PS3 game's folders differ by their ends.
fn beside(p: &Path, end: &str) -> PathBuf {
    let mut n = p.file_name().unwrap_or_default().to_os_string();
    n.push(format!(".{end}"));
    p.with_file_name(n)
}

/// Puts a copy back in place of the save, itself kept first. It then goes to RomM.
pub fn go_back(app: &Shared, profile: &str, rom_id: i64, time: i64) -> Result<(), String> {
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
        savesync::claim(app, profile, program);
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
    app.db.log("saves", &format!("game {rom_id}: back to the save kept at {time}"));
    // RomM out of reach: noted, sent later.
    if let Err(e) = savesync::push(app, profile, rom_id, system, program, rom, emulator) {
        app.db.log("saves", &format!("game {rom_id}: {e}"));
    }
    Ok(())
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
        for n in 0..20 {
            std::fs::write(&card, format!("save {n}")).unwrap();
            assert!(keep());
        }
        let t = times(&dir_of(&app, "p", 7));
        assert_eq!(t.len(), KEPT);
        std::fs::write(&card, b"last").unwrap();
        go_back(&app, "p", 7, t[KEPT - 1]).unwrap();
        assert_eq!(std::fs::read(&card).unwrap(), b"save 10");
        assert_eq!(std::fs::read_dir(card.parent().unwrap()).unwrap().count(), 1, "nothing left beside the card");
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
}
