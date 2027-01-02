//! Saves and save states kept in step with RomM, per profile (each profile is a RomM account).
//!
//! Before a game starts, what RomM has that is newer replaces the local copy; after the game, what
//! changed goes to RomM. When both sides changed since the last sync, the newest wins and the other
//! is archived (`profiles/<id>/archive/`): a local copy is always archived before it is replaced.
//!
//! What is synced, per emulator (each game has its own files, so nothing is shared between games):
//! - RetroArch: the battery save `<game>.srm` and the save states `<game>.state*`, sent with the
//!   core's name as the emulator, as RomM's own player (EmulatorJS) does;
//! - Dolphin: the game's own memory card (`GC/cards/<game>.<region>.raw`: set by Borne, the region
//!   added by Dolphin), as `<game>.raw`;
//! - DuckStation: the game's own memory card (`memcards/<game>_1.mcd`, cards per game file);
//! - PCSX2: a memory card per game (`memcards/<game>.ps2`, set by Borne);
//! - Eden and Citron: the game's save folder in the emulated console (by its title id), as a zip;
//! - RPCS3: the game's save folders (by the serial in its name), as zips;
//! - shadPS4, Ryujinx, Xenia: the game's save folder (title id), as a zip;
//! - Dolphin for the Wii, Azahar, Cemu, Vita3K: the game's save folder in the emulated console, named
//!   by the id read in the game, as a zip (a Wii U .wud or .wux, encrypted, does not say its id).
//!
//! Offline, the game starts with the local copy; sends are retried at the next start.

use crate::state::Shared;
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn enabled(app: &Shared) -> bool {
    app.db.setting("save_sync").as_deref() != Some("off")
}

/// One thing kept in step: a file, or a folder sent as a zip.
#[derive(Clone, Debug)]
pub struct Item {
    pub kind: &'static str, // "saves" or "states"
    pub local: PathBuf,
    pub remote_name: String,
    pub folder: bool,
}

pub fn stem(rom: &Path) -> String {
    rom.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The Switch title id in a file name ("Zelda [0100F2C0115B6000][v0].nsp").
pub fn title_id(rom: &Path) -> Option<String> {
    let n = rom.file_name()?.to_string_lossy().to_string();
    n.split('[')
        .skip(1)
        .filter_map(|p| p.split(']').next())
        .find(|t| t.len() == 16 && t.starts_with("01") && t.chars().all(|c| c.is_ascii_hexdigit()))
        .map(|t| t.to_uppercase())
}

/// The PS3 serial in a file or folder name ("Demon's Souls [BLES00932]").
pub fn ps3_serial(rom: &Path) -> Option<String> {
    let n = rom.to_string_lossy().to_uppercase();
    // Byte windows: a name with accents ("Pokémon") must not be cut inside a character.
    n.as_bytes().windows(9).find_map(|w| {
        let ok = w[..4].iter().all(|c| c.is_ascii_uppercase())
            && w[4..].iter().all(|c| c.is_ascii_digit())
            && matches!(&w[..2], b"BL" | b"BC" | b"NP");
        ok.then(|| String::from_utf8_lossy(w).into_owned())
    })
}

/// An Xbox 360 game's title id (8 hex digits), from its default.xex: a game folder, a .xex, or
/// an ISO (XDVDFS at any of the usual partition offsets).
pub fn xenia_title_id(rom: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let xex: Vec<u8> = if rom.is_dir() {
        std::fs::read(rom.join("default.xex")).ok()?
    } else if rom.extension().map(|e| e.eq_ignore_ascii_case("xex")).unwrap_or(false) {
        std::fs::read(rom).ok()?
    } else {
        let mut f = std::fs::File::open(rom).ok()?;
        let mut at = |o: u64, n: usize| -> Option<Vec<u8>> {
            let mut b = vec![0u8; n];
            f.seek(SeekFrom::Start(o)).ok()?;
            f.read_exact(&mut b).ok()?;
            Some(b)
        };
        let mut found = None;
        for base in [0u64, 0xFD90000, 0x2080000, 0x18300000] {
            let Some(vd) = at(base + 0x10000, 0x20) else { continue };
            if &vd[..20] != b"MICROSOFT*XBOX*MEDIA" {
                continue;
            }
            let le = |b: &[u8], o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as u64;
            let (sector, size) = (le(&vd, 0x14), le(&vd, 0x18) as usize);
            let dir = at(base + sector * 2048, size.min(1 << 20))?;
            let mut o = 0;
            while o + 14 <= dir.len() {
                if dir[o] == 0xFF && dir[o + 1] == 0xFF {
                    o = (o / 2048 + 1) * 2048;
                    continue;
                }
                let n = dir[o + 13] as usize;
                let name = String::from_utf8_lossy(dir.get(o + 14..o + 14 + n)?).to_lowercase();
                if name == "default.xex" {
                    let (s2, len) = (le(&dir, o + 4), le(&dir, o + 8) as usize);
                    found = at(base + s2 * 2048, len.clamp(0x1000, 1 << 20));
                    break;
                }
                o = (o + 14 + n + 3) & !3;
            }
            if found.is_some() {
                break;
            }
        }
        found?
    };
    let be = |o: usize| xex.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    if xex.get(0..4)? != b"XEX2" {
        return None;
    }
    let count = be(0x14)? as usize;
    for i in 0..count.min(64) {
        let (key, val) = (be(0x18 + i * 8)?, be(0x1C + i * 8)?);
        if key == 0x0004_0006 {
            return be(val as usize + 0xC).filter(|t| *t != 0).map(|t| format!("{t:08X}"));
        }
    }
    None
}

/// Ryujinx's save folder of a game: the numbered folder whose ExtraData0/1 starts with the
/// game's program id (the save's attribute, little endian), for an account save (type 1).
pub fn ryujinx_save_dir(root: &Path, program_id: u64) -> Option<PathBuf> {
    for e in std::fs::read_dir(root).ok()?.flatten() {
        let dir = e.path();
        for x in ["ExtraData0", "ExtraData1"] {
            let Ok(b) = std::fs::read(dir.join(x)) else { continue };
            if b.len() >= 0x21 && u64::from_le_bytes(b[0..8].try_into().unwrap()) == program_id && b[0x20] == 1 {
                return Some(dir);
            }
        }
    }
    None
}

/// A PS4 game's title id (CUSA…), from its param.sfo (the game folder, or the folder of its
/// eboot.bin).
pub fn ps4_title_id(rom: &Path) -> Option<String> {
    let root = if rom.is_dir() { rom.to_path_buf() } else { rom.parent()?.to_path_buf() };
    let sfo = std::fs::read(root.join("sce_sys/param.sfo")).ok()?;
    sfo_value(&sfo, "TITLE_ID")
}

/// A text value of a PlayStation SFO file.
pub fn sfo_value(sfo: &[u8], key: &str) -> Option<String> {
    let u32_at = |o: usize| sfo.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let u16_at = |o: usize| sfo.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
    if sfo.get(0..4)? != b"\0PSF" {
        return None;
    }
    let (keys, data, count) = (u32_at(8)?, u32_at(12)?, u32_at(16)?);
    for i in 0..count.min(256) {
        let e = 20 + i * 16;
        let k = keys + u16_at(e)?;
        let name_end = sfo.get(k..)?.iter().position(|&b| b == 0)? + k;
        if &sfo[k..name_end] == key.as_bytes() {
            let len = u32_at(e + 4)?;
            let off = data + u32_at(e + 12)?;
            let raw = sfo.get(off..off + len)?;
            let text = String::from_utf8_lossy(raw).trim_end_matches('\0').trim().to_string();
            return (!text.is_empty()).then_some(text);
        }
    }
    None
}

/// A Switch game's title id: in its file name, else read in the game itself with the player's keys.
/// A game named without it had no saves for Borne: never sent to RomM, never brought back.
fn switch_title(app: &Shared, rom: &Path) -> Option<String> {
    title_id(rom).or_else(|| {
        let keys = std::fs::read_to_string(crate::systemfiles::first_file(app, "switch", "prod-keys")?).ok()?;
        crate::switchcheck::game_title(rom, &keys).map(|t| format!("{t:016X}"))
    })
}

/// The console's first user in Eden's and Citron's list (profiles.dat): the name of the folder of
/// its saves, its 16 bytes read backwards.
fn switch_user(data: &Path) -> Option<String> {
    let b = std::fs::read(data.join(SWITCH_USERS)).ok()?;
    let id = b.get(0x10..0x20)?;
    (id.iter().any(|x| *x != 0)).then(|| id.iter().rev().map(|x| format!("{x:02X}")).collect())
}

const SWITCH_USERS: &str = "nand/system/save/8000000000000010/su/avators/profiles.dat";

/// A console that has never been started has no user, so nowhere to put a save brought back from
/// RomM: the first game started without it, and its new, empty save then went over RomM's. The
/// user is made here, as Eden makes it, before the first game.
fn first_switch_user(data: &Path, profile: &str) -> Result<(), String> {
    let path = data.join(SWITCH_USERS);
    if path.exists() {
        return Ok(());
    }
    let hash = crate::emuinstall::sha256_bytes(format!("borne switch user {profile}").as_bytes());
    let id: Vec<u8> = (0..16).filter_map(|i| u8::from_str_radix(&hash[i * 2..i * 2 + 2], 16).ok()).collect();
    let mut b = vec![0u8; 0x650];
    b[0x10..0x20].copy_from_slice(&id);
    b[0x20..0x30].copy_from_slice(&id);
    b[0x38..0x3D].copy_from_slice(b"Borne");
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    crate::paths::write_atomic(&path, b).map_err(|e| e.to_string())
}

/// The game's save folder in Eden / Citron's emulated console, once a console user exists. The
/// console's own user first. Super Smash Bros. Ultimate makes a second folder under a garbled user
/// (its id shifted by seven bytes), with nothing in it but a size: never taken for the save.
fn switch_save_dir(data: &Path, tid: &str) -> Option<PathBuf> {
    let base = data.join("nand/user/save/0000000000000000");
    let mut users: Vec<PathBuf> =
        std::fs::read_dir(&base).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    users.sort();
    let mine = switch_user(data).map(|u| base.join(u));
    let played = |u: &PathBuf| has_save(&u.join(tid));
    let real = |u: &&PathBuf| !u.file_name().map(|n| n.to_string_lossy().chars().all(|c| c == '0')).unwrap_or(true);
    mine.clone()
        .filter(played)
        .or_else(|| users.iter().find(|u| played(u)).cloned())
        .or(mine)
        .or_else(|| users.iter().find(real).cloned())
        .map(|u| u.join(tid))
}

/// The 3DS's SD card in Azahar's folder.
const N3DS_CARD: &str = "sdmc/Nintendo 3DS";

/// A 3DS game's title id, from its header: a cartridge (NCSD, its first partition) or a program
/// alone (NCCH: a .cxi, or the .app a .cia was installed as).
pub fn n3ds_title_id(rom: &Path) -> Option<u64> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(rom).ok()?;
    let mut head = [0u8; 0x200];
    f.read_exact(&mut head).ok()?;
    if &head[0x100..0x104] == b"NCSD" {
        let at = u32::from_le_bytes(head[0x120..0x124].try_into().ok()?) as u64 * 0x200;
        f.seek(SeekFrom::Start(at)).ok()?;
        f.read_exact(&mut head).ok()?;
    }
    let id = u64::from_le_bytes(head[0x118..0x120].try_into().ok()?);
    (&head[0x100..0x104] == b"NCCH" && id != 0).then_some(id)
}

/// A Wii U game's title id: from the meta.xml or app.xml beside its program (a game in a folder), or
/// the folder's name inside a .wua ("0005000010101c00_v0", in the archive's list of names).
pub fn wiiu_title_id(rom: &Path) -> Option<u64> {
    let ext = rom.extension()?.to_string_lossy().to_lowercase();
    let hex16 = |s: &str| s.get(..16).and_then(|h| u64::from_str_radix(h, 16).ok());
    if ext == "rpx" {
        let code = rom.parent()?;
        return [code.join("../meta/meta.xml"), code.join("app.xml")].iter().find_map(|p| {
            let text = std::fs::read_to_string(p).ok()?;
            let tag = text.split("<title_id").nth(1)?;
            hex16(tag.split_once('>')?.1.trim_start())
        });
    }
    if ext != "wua" {
        return None;
    }
    // Its end (ZArchive's footer, big endian): where each section is, the names the third.
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(rom).ok()?;
    f.seek(SeekFrom::End(-144)).ok()?;
    let mut foot = [0u8; 144];
    f.read_exact(&mut foot).ok()?;
    if foot[140..] != [0x16, 0x9f, 0x52, 0xd6] {
        return None;
    }
    let be = |o: usize| u64::from_be_bytes(foot[o..o + 8].try_into().unwrap());
    let (at, size) = (be(32), be(40));
    if size > 64 << 20 {
        return None;
    }
    f.seek(SeekFrom::Start(at)).ok()?;
    let mut names = vec![0u8; size as usize];
    f.read_exact(&mut names).ok()?;
    // The game's own folder, not its update's (0005000e) nor its extra content's (0005000c).
    names.windows(18).filter(|w| &w[16..] == b"_v").filter_map(|w| hex16(std::str::from_utf8(w).ok()?)).find(|t| {
        let kind = t >> 32;
        kind == 0x0005_0000 || kind == 0x0005_0002
    })
}

/// Whether a Switch save's folder holds a save (not only the size the emulator writes beside it).
fn has_save(dir: &Path) -> bool {
    walk(dir).iter().any(|f| f.file_name().map(|n| n != ".yuzu_save_size").unwrap_or(false))
}

/// Dolphin's memory card for this game (Borne points slot A to it).
pub fn dolphin_card(app: &Shared, profile: &str, rom: &Path) -> PathBuf {
    app.paths.profiles().join(profile).join("dolphin/GC/cards").join(format!("{}.raw", stem(rom)))
}

/// The file Dolphin really keeps that card in: it puts the disc's region before the extension
/// (`Game.EUR.raw`, Dolphin's GetMemcardPath). The region read on the disc, else the card already
/// there. None: a disc that does not say (a .gcz), not played here yet.
fn dolphin_card_file(app: &Shared, profile: &str, rom: &Path) -> Option<PathBuf> {
    let card = dolphin_card(app, profile, rom);
    let name = stem(rom);
    // A region already at the end of the name is replaced, not doubled.
    let name = [".USA", ".JAP", ".EUR", ".DEV"].iter().find_map(|r| name.strip_suffix(r)).unwrap_or(&name);
    let of = |region: &str| card.with_file_name(format!("{name}.{region}.raw"));
    if let Some(id) = crate::cheats::disc_id(rom) {
        return Some(of(match id.as_bytes()[3] {
            b'E' | b'N' => "USA",
            b'J' | b'K' | b'W' => "JAP",
            _ => "EUR",
        }));
    }
    ["EUR", "USA", "JAP"].iter().map(|r| of(r)).filter(|p| p.is_file()).max_by_key(|p| mtime(p))
}

/// What is synced for this game with this emulator (save states are listed apart).
pub fn items(app: &Shared, profile: &str, system: &str, program: &str, rom: &Path) -> Vec<Item> {
    let base = app.paths.profiles().join(profile);
    let data = crate::emulators::data_dir(app, profile, program);
    let st = stem(rom);
    match program {
        "retroarch" => vec![Item {
            kind: "saves",
            local: base.join("saves").join(system).join(format!("{st}.srm")),
            remote_name: format!("{st}.srm"),
            folder: false,
        }],
        // The Wii's own memory: a folder per game, by the first four letters of its disc id.
        "dolphin" if system == "wii" => match crate::cheats::disc_id(rom).map(|id| id[..4].to_string()) {
            Some(id) => {
                let hex: String = id.bytes().map(|b| format!("{b:02x}")).collect();
                let dir = base.join("dolphin/Wii/title/00010000").join(hex).join("data");
                vec![Item { kind: "saves", local: dir, remote_name: format!("{id}.zip"), folder: true }]
            }
            None => vec![],
        },
        // Azahar: the console's SD card.
        "azahar" => match n3ds_title_id(rom) {
            Some(t) => {
                let dir = data
                    .join(N3DS_CARD)
                    .join("00000000000000000000000000000000/00000000000000000000000000000000/title")
                    .join(format!("{:08x}/{:08x}/data", t >> 32, t & 0xffff_ffff));
                vec![Item { kind: "saves", local: dir, remote_name: format!("{t:016X}.zip"), folder: true }]
            }
            None => vec![],
        },
        "cemu" => match wiiu_title_id(rom) {
            Some(t) => {
                let dir = data.join("mlc01/usr/save").join(format!("{:08x}/{:08x}/user", t >> 32, t & 0xffff_ffff));
                vec![Item { kind: "saves", local: dir, remote_name: format!("{t:016X}.zip"), folder: true }]
            }
            None => vec![],
        },
        "vita3k" => match crate::emulators::vita_title_id(rom) {
            Some(id) => {
                let dir = data.join("ux0/user/00/savedata").join(&id);
                vec![Item { kind: "saves", local: dir, remote_name: format!("{id}.zip"), folder: true }]
            }
            None => vec![],
        },
        "dolphin" => dolphin_card_file(app, profile, rom)
            .map(|local| vec![Item { kind: "saves", local, remote_name: format!("{st}.raw"), folder: false }])
            .unwrap_or_default(),
        "duckstation" => {
            let name = format!("{st}_1.mcd");
            vec![Item { kind: "saves", local: data.join("data/duckstation/memcards").join(&name), remote_name: name, folder: false }]
        }
        "pcsx2" => {
            let name = format!("{st}.ps2");
            vec![Item { kind: "saves", local: data.join("PCSX2/memcards").join(&name), remote_name: name, folder: false }]
        }
        // RPCS3: the game's save folders, named after its serial ("BLES01807…").
        "rpcs3" => match ps3_serial(rom) {
            Some(serial) => std::fs::read_dir(data.join("dev_hdd0/home/00000001/savedata"))
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.path().is_dir() && e.file_name().to_string_lossy().starts_with(&serial))
                .map(|e| Item {
                    kind: "saves",
                    local: e.path(),
                    remote_name: format!("{}.zip", e.file_name().to_string_lossy()),
                    folder: true,
                })
                .collect(),
            None => vec![],
        },
        // Xenia: the game's saves (content/<profile>/<title id>/00000001), by the title id read
        // from its program; the game must have saved once on this computer.
        "xenia" => match xenia_title_id(rom) {
            Some(tid) => {
                let content = data.join("content");
                let mut found = content.join(&tid).join("00000001");
                for e in std::fs::read_dir(&content).into_iter().flatten().flatten() {
                    let d = e.path().join(&tid).join("00000001");
                    if d.is_dir() {
                        found = d;
                        break;
                    }
                }
                if found.is_dir() {
                    vec![Item { kind: "saves", local: found, remote_name: format!("{tid}.zip"), folder: true }]
                } else {
                    vec![]
                }
            }
            None => vec![],
        },
        // Ryujinx: the save folder whose extra data names the game's title id (folders are
        // numbered; the game must have made its save once on this computer).
        "ryubing" => match switch_title(app, rom).and_then(|t| u64::from_str_radix(&t, 16).ok().map(|n| (t, n))) {
            Some((tid, n)) => ryujinx_save_dir(&data.join("bis/user/save"), n)
                .map(|dir| vec![Item { kind: "saves", local: dir, remote_name: format!("{tid}.zip"), folder: true }])
                .unwrap_or_default(),
            None => vec![],
        },
        // shadPS4: the game's save folder, named after its title id (CUSA…).
        "shadps4" => match ps4_title_id(rom) {
            Some(id) => {
                let dir = data.join("savedata/1").join(&id);
                vec![Item { kind: "saves", local: dir, remote_name: format!("{id}.zip"), folder: true }]
            }
            None => vec![],
        },
        "eden" | "citron" => match switch_title(app, rom).and_then(|t| switch_save_dir(&data, &t).map(|d| (t, d))) {
            Some((tid, dir)) => vec![Item { kind: "saves", local: dir, remote_name: format!("{tid}.zip"), folder: true }],
            None => vec![],
        },
        _ => vec![],
    }
}

/// Where an emulator keeps every game's saves, relative to its data folder.
fn save_root(program: &str) -> Option<&'static str> {
    Some(match program {
        "pcsx2" => "PCSX2/memcards",
        "duckstation" => "data/duckstation/memcards",
        "rpcs3" => "dev_hdd0/home/00000001/savedata",
        "eden" | "citron" => "nand/user/save",
        "ryubing" => "bis/user/save",
        "shadps4" => "savedata",
        "xenia" => "content",
        // (The games installed from a .cia are on the same card, and go with it.)
        "azahar" => N3DS_CARD,
        "cemu" => "mlc01/usr/save",
        "vita3k" => "ux0/user/00/savedata",
        _ => return None,
    })
}

/// Profiles never share saves. Most emulators keep theirs in each profile's own folder; on macOS,
/// Eden, Citron, Ryujinx, RPCS3, PCSX2, Azahar, Cemu and Vita3K keep theirs in one folder for the whole Mac. Before a
/// game, the saves there are set aside for the profile that last played (`profiles/<id>/stash/`)
/// and the playing profile's own are put back, so a profile never sees, nor sends to its RomM
/// account, another's saves.
pub fn claim(app: &Shared, profile: &str, program: &str) -> Result<(), String> {
    let Some(rel) = save_root(program) else { return Ok(()) };
    let data = crate::emulators::data_dir(app, profile, program);
    if data.starts_with(app.paths.profiles()) {
        return Ok(()); // already per profile
    }
    // The shared folder is moved about: one profile at a time, never two at once.
    let alone = alone_program(program);
    let _alone = alone.lock().unwrap_or_else(|e| e.into_inner());
    let root = data.join(rel);
    let key = format!("saveowner.{program}");
    let owner = app.db.setting(&key);
    if owner.as_deref() == Some(profile) {
        return Ok(());
    }
    let stash = |p: &str| app.paths.profiles().join(p).join("stash").join(program);
    let moved = |from: &Path, to: &Path| -> Result<(), String> {
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if to.exists() {
            // Never delete saves: an older copy left there (an earlier move that failed half
            // way) is kept beside it rather than overwritten.
            let empty = std::fs::read_dir(to).map(|mut d| d.next().is_none()).unwrap_or(false);
            if empty {
                let _ = std::fs::remove_dir(to);
            } else {
                let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let aside = to.with_file_name(format!("{}-{secs}", to.file_name().and_then(|n| n.to_str()).unwrap_or("saves")));
                std::fs::rename(to, &aside).map_err(|e| e.to_string())?;
            }
        }
        if std::fs::rename(from, to).is_ok() {
            return Ok(());
        }
        // Another volume: copy, then remove.
        copy_tree(from, to)?;
        std::fs::remove_dir_all(from).map_err(|e| e.to_string())
    };
    // Saves made before Borne knew whose they were belong to the profile playing now.
    if let Some(prev) = owner {
        if root.exists() {
            // The saves of another profile in the way: the game must not start over them (this
            // profile would play, and send to its own account, another's saves). Said, not
            // swallowed: the caller stops the start.
            moved(&root, &stash(&prev).join("saves")).map_err(|e| format!("{program}: saves of another profile not set aside ({e})"))?;
        }
        let mine = stash(profile).join("saves");
        if mine.exists() {
            if let Err(e) = moved(&mine, &root) {
                // They stay in the stash; a later move there keeps them aside (see `moved`).
                app.db.log("saves", &format!("{program}: this profile's saves not restored ({e})"));
            }
        }
    }
    let _ = std::fs::create_dir_all(&root);
    app.db.set_setting(&key, profile);
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if src.is_dir() {
            copy_tree(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// RetroArch's save states of this game, on this device: their files (shown on the game's page).
pub fn retroarch_states(app: &Shared, profile: &str, system: &str, rom: &Path) -> Vec<PathBuf> {
    local_states(app, profile, system, rom).into_iter().map(|i| i.local).collect()
}

/// RetroArch's save states of this game, on this device.
fn local_states(app: &Shared, profile: &str, system: &str, rom: &Path) -> Vec<Item> {
    let dir = app.paths.profiles().join(profile).join("states").join(system);
    let prefix = format!("{}.state", stem(rom));
    std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            (n.starts_with(&prefix) && !n.ends_with(".png")).then(|| Item {
                kind: "states",
                local: e.path(),
                remote_name: n,
                folder: false,
            })
        })
        .collect()
}

fn state_key(profile: &str, rom_id: i64, item: &Item) -> String {
    format!("savesync.{profile}.{rom_id}.{}.{}", item.kind, item.remote_name)
}

fn last(app: &Shared, key: &str) -> Value {
    app.db.setting(key).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)
}

/// A save Borne put there itself (another edition's): nothing to send to RomM until the game has
/// written in it.
pub fn given(app: &Shared, profile: &str, rom_id: i64, item: &Item) {
    let key = state_key(profile, rom_id, item);
    let mut v = last(app, &key);
    if !v.is_object() {
        v = json!({});
    }
    v["hash"] = json!(hash(item));
    v["pending"] = json!(false);
    v["force"] = json!(false);
    // Asked about while it was the last one: it is not any more.
    v["conflict"] = Value::Null;
    app.db.set_setting(&key, &v.to_string());
}

/// Whether this device's save is not on RomM yet.
pub fn unsent(app: &Shared, profile: &str, rom_id: i64, item: &Item) -> bool {
    let v = last(app, &state_key(profile, rom_id, item));
    hash(item).is_some_and(|h| v["pending"] == true || v["hash"].as_str() != Some(h.as_str()))
}

/// Whether RomM holds a later version of this save than the one this device last saw.
pub fn news(app: &Shared, client: &crate::romm::Client, profile: &str, rom_id: i64, item: &Item) -> Result<bool, String> {
    let list = client.assets_for("saves", rom_id, device(app, profile).as_deref()).map_err(|e| e.to_string())?;
    let there = newest_remote(&list, &item.remote_name).map_or(0, |r| parse_time(r["updated_at"].as_str().unwrap_or("")));
    Ok(there > last(app, &state_key(profile, rom_id, item))["remote"].as_i64().unwrap_or(0))
}

/// When a save was written: RomM's date for one taken from there, else the file's own.
pub fn saved_at(app: &Shared, profile: &str, rom_id: i64, item: &Item) -> i64 {
    let v = last(app, &state_key(profile, rom_id, item));
    let from_romm = v["remote"].as_i64().filter(|t| *t > 0 && v["hash"] == json!(hash(item)));
    from_romm.unwrap_or_else(|| mtime(&item.local))
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                stack.push(p);
            } else {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// A file's or a folder's content hash (paths and bytes), to tell a change.
pub fn hash(item: &Item) -> Option<String> {
    if !item.folder {
        return std::fs::read(&item.local).ok().map(|b| crate::emuinstall::sha256_bytes(&b));
    }
    // A folder with no file is no save: nothing to send, and RomM's can be brought back.
    let files = walk(&item.local);
    if files.is_empty() || files.iter().all(|f| f.file_name().map(|n| n == ".yuzu_save_size").unwrap_or(false)) {
        return None;
    }
    let mut all = vec![];
    for f in files {
        all.extend_from_slice(f.strip_prefix(&item.local).unwrap().to_string_lossy().as_bytes());
        all.extend(std::fs::read(&f).unwrap_or_default());
    }
    Some(crate::emuinstall::sha256_bytes(&all))
}

pub fn mtime(p: &Path) -> i64 {
    let files = if p.is_dir() { walk(p) } else { vec![p.to_path_buf()] };
    files
        .iter()
        .filter_map(|f| f.metadata().and_then(|m| m.modified()).ok())
        .filter_map(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .max()
        .unwrap_or(0)
}

pub fn now() -> i64 {
    #[cfg(test)]
    if let Some(t) = tests::CLOCK.with(|c| c.get()) {
        return t;
    }
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// RomM's time ("2026-11-11T21:07:11Z", with an offset, or with a space or a lower-case "t"
/// between the date and the hour — some servers are not strict) in seconds.
pub fn parse_time(s: &str) -> i64 {
    let s = s.trim();
    let (date, time) = match s.split_once(['T', 't', ' ']) {
        Some(x) => x,
        None => return 0,
    };
    let d: Vec<i64> = date.split('-').filter_map(|x| x.parse().ok()).collect();
    if d.len() != 3 {
        return 0;
    }
    let (clock, offset) = {
        let t = time.trim_end_matches('Z');
        match t.rfind(['+', '-']) {
            Some(i) if i > 0 => {
                let off = &t[i..];
                let sign = if off.starts_with('-') { -1 } else { 1 };
                let parts: Vec<i64> = off[1..].split(':').filter_map(|x| x.parse().ok()).collect();
                let secs = parts.first().copied().unwrap_or(0) * 3600 + parts.get(1).copied().unwrap_or(0) * 60;
                (&t[..i], sign * secs)
            }
            _ => (t, 0),
        }
    };
    let c: Vec<f64> = clock.split(':').filter_map(|x| x.parse().ok()).collect();
    if c.len() < 2 {
        return 0;
    }
    // Days from the civil date (Howard Hinnant's algorithm).
    let (y, m, day) = (if d[1] <= 2 { d[0] - 1 } else { d[0] }, d[1], d[2]);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    days * 86400 + (c[0] as i64) * 3600 + (c[1] as i64) * 60 + c.get(2).copied().unwrap_or(0.0) as i64 - offset
}

/// Copies a local file or folder to the profile's archive before it is replaced. An error (a full
/// disk): it is not to be replaced.
pub fn archive(app: &Shared, profile: &str, item: &Item) -> Result<(), String> {
    if hash(item).is_none() {
        return Ok(()); // nothing there
    }
    let kept = || -> Result<(), String> {
        let dir = app.paths.profiles().join(profile).join("archive").join(item.kind);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        // Two within a second: both kept.
        let (mut time, at) = (now(), |t: i64| dir.join(format!("{}.{t}", item.remote_name)));
        while at(time).exists() {
            time += 1;
        }
        let dest = at(time);
        if item.folder {
            crate::paths::write_atomic(dest, zip_dir(&item.local)?).map_err(|e| e.to_string())
        } else {
            let data = std::fs::read(&item.local).map_err(|e| e.to_string())?;
            crate::paths::write_atomic(dest, data).map_err(|e| e.to_string())
        }
    };
    kept()?;
    // The archive is a safety net, not a history: the 100 most recent copies per kind stay, the
    // oldest go (a save replaced every session would otherwise fill the disk).
    prune_archive(app, profile, item.kind);
    Ok(())
}

/// The archive's oldest copies beyond the 100 most recent, per kind. An archive entry is a file
/// named `<name>.<time>`: sorted by that time, not by the file's own date (a copy keeps neither).
fn prune_archive(app: &Shared, profile: &str, kind: &str) {
    const KEEP: usize = 100;
    let dir = app.paths.profiles().join(profile).join("archive").join(kind);
    let Ok(rd) = std::fs::read_dir(&dir) else { return };
    let mut entries: Vec<(i64, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let time = name.rsplit('.').next()?.parse().ok()?;
            Some((time, e.path()))
        })
        .collect();
    if entries.len() <= KEEP {
        return;
    }
    entries.sort();
    for (_, path) in entries.iter().take(entries.len() - KEEP) {
        let _ = std::fs::remove_file(path);
    }
    // A save archived more than a month ago and never touched since: its folder goes too, so the
    // archive cannot grow without end (the 100 most recent copies of each stay).
    let old = now() - 31 * 86_400;
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten().filter(|e| e.path().is_dir()) {
            let mtime = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
            if mtime.is_some_and(|m| m < old) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}

fn empty_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for p in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() && !p.is_symlink()) {
        if std::fs::read_dir(&p).is_ok_and(|mut d| d.next().is_none()) {
            out.push(p);
        } else {
            out.extend(empty_dirs(&p));
        }
    }
    out.sort();
    out
}

pub fn zip_dir(dir: &Path) -> Result<Vec<u8>, String> {
    let mut buf = std::io::Cursor::new(vec![]);
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        // A folder a game made and left empty is part of its save too.
        for d in empty_dirs(dir) {
            z.add_directory(d.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/"), opts).map_err(|e| e.to_string())?;
        }
        for f in walk(dir) {
            let rel = f.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
            z.start_file(rel, opts).map_err(|e| e.to_string())?;
            z.write_all(&std::fs::read(&f).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        }
        z.finish().map_err(|e| e.to_string())?;
    }
    Ok(buf.into_inner())
}

/// The newest copy on RomM of one file (by name, any emulator).
fn newest_remote(list: &[Value], name: &str) -> Option<Value> {
    list.iter()
        .filter(|s| s["file_name"].as_str().map(|n| n.eq_ignore_ascii_case(name)).unwrap_or(false) && s["missing_from_fs"] != true)
        .max_by_key(|s| parse_time(s["updated_at"].as_str().unwrap_or("")))
        .cloned()
}

/// This profile's device on RomM (given at pairing), for RomM's Device Sync of saves.
fn device(app: &Shared, profile: &str) -> Option<String> {
    app.db.profile(profile).and_then(|p| p.device_id).filter(|d| !d.is_empty())
}

/// The device that last sent a save to RomM, by its name: the other device whose copy is current.
fn other_device(remote: &Value, mine: Option<&str>) -> String {
    remote["device_syncs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["is_current"] == true && d["device_id"].as_str() != mine)
        .max_by_key(|d| parse_time(d["last_synced_at"].as_str().unwrap_or("")))
        .and_then(|d| d["device_name"].as_str())
        .unwrap_or("")
        .to_string()
}

/// A save changed both here and on RomM since they were last in step: the player chooses.
fn conflict_of(app: &Shared, rom_id: i64, it: &Item, remote_time: i64, remote_id: i64, device: &str) -> Value {
    json!({
        "rom_id": rom_id,
        "game": app.db.game(rom_id).map(|g| g.name).unwrap_or_default(),
        "name": it.remote_name,
        "kind": it.kind,
        "here": mtime(&it.local),
        "there": remote_time,
        "remote_id": remote_id,
        "device": device,
    })
}

/// Replaces the local copy with RomM's (the local one archived first).
fn take(app: &Shared, client: &crate::romm::Client, profile: &str, it: &Item, remote_id: i64, dev: Option<&str>) -> Result<(), String> {
    let safe: String = it.remote_name.chars().map(|c| if c == '/' || c == '\\' { '_' } else { c }).collect();
    let tmp = app.paths.profiles().join(profile).join(format!(".download-{safe}"));
    let _ = std::fs::create_dir_all(tmp.parent().unwrap());
    // With the device's id, RomM notes that this device now has that version.
    let dev = dev.filter(|_| it.kind == "saves").map(|d| format!("?device_id={}", crate::romm::percent_encode(d))).unwrap_or_default();
    client.fetch_to_file(&format!("/api/{}/{remote_id}/content{dev}", it.kind), &tmp, 512 << 20).map_err(|e| e.to_string())?;
    if let Err(e) = archive(app, profile, it) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if it.folder {
        let staging = it.local.with_extension("borne-new");
        let _ = std::fs::remove_dir_all(&staging);
        crate::downloads::extract_zip(&tmp, &staging, &std::sync::atomic::AtomicBool::new(false))?;
        // Set aside until the new one is in its place, and back if it cannot be.
        let old = it.local.with_extension("borne-old");
        let _ = std::fs::remove_dir_all(&old);
        let had = it.local.exists();
        if had {
            std::fs::rename(&it.local, &old).map_err(|e| e.to_string())?;
        }
        if let Err(e) = std::fs::rename(&staging, &it.local) {
            if had {
                let _ = std::fs::rename(&old, &it.local);
            }
            return Err(e.to_string());
        }
        let _ = std::fs::remove_dir_all(&old);
        let _ = std::fs::remove_file(&tmp);
    } else {
        std::fs::create_dir_all(it.local.parent().unwrap()).map_err(|e| e.to_string())?;
        // On the disk before it takes the place of the other.
        std::fs::File::options().write(true).open(&tmp).and_then(|f| f.sync_all()).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &it.local).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Keeps RomM's copy in the archive before this device's replaces it (nothing is lost). An error:
/// it is not to be replaced. One gone from RomM has nothing left to keep.
fn archive_remote(app: &Shared, client: &crate::romm::Client, profile: &str, it: &Item, remote_id: i64) -> Result<(), String> {
    let dir = app.paths.profiles().join(profile).join("archive").join(it.kind);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(format!("{}.romm.{}", it.remote_name.replace(['/', '\\'], "_"), now()));
    match client.fetch_to_file(&format!("/api/{}/{remote_id}/content", it.kind), &dest, 512 << 20) {
        Ok(_) | Err(crate::romm::RommError::Http(404, _)) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&dest);
            Err(format!("{}: RomM's copy could not be kept in the archive ({e}): not replaced", it.remote_name))
        }
    }
}

/// What `pull` did: notes for the log, and the saves that changed on both sides, to ask about.
#[derive(Default)]
pub struct Pulled {
    pub notes: Vec<String>,
    pub conflicts: Vec<Value>,
}

/// Before a game: RomM's copies when they are newer. A save changed both here and elsewhere since
/// they were last in step is asked about (`conflicts`) unless `choices` answers it ({name: "here"
/// or "there"}); save states keep the newest (the other archived).
#[allow(clippy::too_many_arguments)]
pub fn pull(
    app: &Shared,
    profile: &str,
    rom_id: i64,
    system: &str,
    program: &str,
    rom: &Path,
    emulator: &str,
    choices: &Value,
) -> Result<Pulled, String> {
    if !enabled(app) {
        return Ok(Pulled::default());
    }
    let lock = alone(rom_id);
    let _alone = lock.lock().unwrap_or_else(|e| e.into_inner());
    // The profile's own client: its saves come from and go to its account, never to the one
    // shown on screen (a game played as a child pulls its own saves, not the parent's).
    let client = app.client_for(profile).ok_or("offline")?;
    let dev = device(app, profile);
    let saves = client.assets_for("saves", rom_id, dev.as_deref()).map_err(|e| e.to_string())?;
    let mut list: Vec<(Item, Value)> = vec![];
    if matches!(program, "eden" | "citron") {
        first_switch_user(&crate::emulators::data_dir(app, profile, program), profile)?;
        if switch_title(app, rom).is_none() {
            app.db.log("saves", &format!("game {rom_id}: its title id is unknown (file name, keys): its saves stay on this device"));
        }
    }
    if program == "cemu" && wiiu_title_id(rom).is_none() {
        app.db.log("saves", &format!("game {rom_id}: this Wii U file does not say its title id: its saves stay on this device"));
    }
    // RPCS3: the folders it has not made here yet, by their names on RomM.
    if program == "rpcs3" {
        if let Some(serial) = ps3_serial(rom) {
            let root = crate::emulators::data_dir(app, profile, program).join("dev_hdd0/home/00000001/savedata");
            let mut names: Vec<&str> = saves.iter().filter_map(|s| s["file_name"].as_str()).collect();
            names.sort();
            names.dedup();
            for n in names {
                let Some(folder) = n.strip_suffix(".zip").filter(|f| f.starts_with(&serial) && !f.contains(['/', '\\'])) else { continue };
                if !root.join(folder).is_dir() {
                    let it = Item { kind: "saves", local: root.join(folder), remote_name: n.to_string(), folder: true };
                    list.extend(newest_remote(&saves, n).map(|r| (it, r)));
                }
            }
        }
    }
    for it in items(app, profile, system, program, rom) {
        if let Some(r) = newest_remote(&saves, &it.remote_name) {
            list.push((it, r));
        }
    }
    if program == "retroarch" {
        let dir = app.paths.profiles().join(profile).join("states").join(system);
        list.extend(newer_states(&client, &dir, rom_id, rom, emulator).unwrap_or_default());
    }
    settle(app, &client, profile, rom_id, list, dev.as_deref(), choices)
}

/// One thing at a time for a game: its files are not taken while they are sent, nor twice.
pub fn alone(rom_id: i64) -> std::sync::Arc<std::sync::Mutex<()>> {
    type Locks = std::sync::Mutex<std::collections::HashMap<i64, std::sync::Arc<std::sync::Mutex<()>>>>;
    static LOCKS: std::sync::OnceLock<Locks> = std::sync::OnceLock::new();
    LOCKS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner()).entry(rom_id).or_default().clone()
}

/// The same for a program's shared save folder, which `claim` moves about: one claim at a time,
/// or two profiles starting a game at once would each move the other's saves.
fn alone_program(program: &str) -> std::sync::Arc<std::sync::Mutex<()>> {
    type Locks = std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<std::sync::Mutex<()>>>>;
    static LOCKS: std::sync::OnceLock<Locks> = std::sync::OnceLock::new();
    LOCKS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner()).entry(program.to_string()).or_default().clone()
}

/// RomM's save states of a game that this emulator can read: another core's would not load.
fn newer_states(client: &crate::romm::Client, dir: &Path, rom_id: i64, rom: &Path, emulator: &str) -> Result<Vec<(Item, Value)>, String> {
    let mut states = client.assets("states", rom_id).map_err(|e| e.to_string())?;
    states.retain(|s| s["emulator"].as_str().is_none_or(|e| e.eq_ignore_ascii_case(emulator)));
    let prefix = format!("{}.state", stem(rom));
    let plain = |n: &str| n.starts_with(&prefix) && !n.contains(['/', '\\']);
    let mut names: Vec<String> = states.iter().filter_map(|s| s["file_name"].as_str()).filter(|n| plain(n)).map(String::from).collect();
    names.sort();
    names.dedup();
    Ok(names
        .into_iter()
        .filter_map(|n| {
            newest_remote(&states, &n).map(|r| (Item { kind: "states", local: dir.join(&n), remote_name: n, folder: false }, r))
        })
        .collect())
}

/// The save states another device left on RomM since, with their picture: brought here before the
/// game is started (elsewhere.rs). Nothing for the game being played.
pub fn pull_states(
    app: &Shared,
    client: &crate::romm::Client,
    profile: &str,
    rom_id: i64,
    system: &str,
    rom: &Path,
    emulator: &str,
) -> Result<Vec<String>, String> {
    let lock = alone(rom_id);
    let _alone = lock.lock().unwrap_or_else(|e| e.into_inner());
    if crate::emulators::playing_rom() == Some(rom_id) {
        return Ok(vec![]);
    }
    let dir = app.paths.profiles().join(profile).join("states").join(system);
    let list = newer_states(client, &dir, rom_id, rom, emulator)?;
    let out = settle(app, client, profile, rom_id, list, None, &Value::Null)?;
    // What stays as it is here is no news.
    Ok(out.notes.into_iter().filter(|n| n.ends_with("taken from RomM")).collect())
}

/// Where a save state was left off, when it came from another device and was not played since.
pub fn left_on(app: &Shared, profile: &str, rom_id: i64, name: &str, modified: i64) -> Value {
    let v = last(app, &format!("savesync.{profile}.{rom_id}.states.{name}"));
    if v["device"].is_string() && v["remote"].as_i64() == Some(modified) {
        v["device"].clone()
    } else {
        Value::Null
    }
}

/// A state's picture, which RomM ties to the game more than to the state: only its own is taken.
fn take_picture(app: &Shared, client: &crate::romm::Client, profile: &str, it: &Item, remote: &Value) {
    let picture = PathBuf::from(format!("{}.png", it.local.display()));
    let shot = &remote["screenshot"];
    let own = shot["file_name"].as_str() == Some(&format!("{}.png", it.remote_name));
    let tmp = app.paths.profiles().join(profile).join(".download-picture");
    // The new one first: the old picture is gone only once the new one is in its place, so a
    // download that fails leaves the state with a picture rather than without.
    if let Some(id) = shot["id"].as_i64().filter(|_| own) {
        if client.fetch_to_file(&format!("/api/screenshots/{id}/content"), &tmp, 32 << 20).is_ok() {
            let _ = std::fs::remove_file(&picture);
            let _ = std::fs::rename(&tmp, &picture);
        }
    }
}

/// Takes what RomM has newer; what changed on both sides is asked about (see `pull`).
fn settle(
    app: &Shared,
    client: &crate::romm::Client,
    profile: &str,
    rom_id: i64,
    list: Vec<(Item, Value)>,
    dev: Option<&str>,
    choices: &Value,
) -> Result<Pulled, String> {
    let mut out = Pulled::default();
    let mut names = None;
    for (it, remote) in list {
        let key = state_key(profile, rom_id, &it);
        let prev = last(app, &key);
        let remote_time = parse_time(remote["updated_at"].as_str().unwrap_or(""));
        let local_hash = hash(&it);
        // A save gone from this device (an emulator's folder erased) comes back, seen before or not.
        let gone = it.kind == "saves" && local_hash.is_none();
        if remote_time <= prev["remote"].as_i64().unwrap_or(0) && !gone {
            continue;
        }
        let id = remote["id"].as_i64().ok_or("asset without id")?;
        let local_changed = local_hash.is_some() && local_hash.as_deref() != prev["hash"].as_str();
        if local_changed {
            if it.kind == "states" {
                if mtime(&it.local) > remote_time {
                    out.notes.push(format!("{}: the local copy is newer", it.remote_name));
                    continue;
                }
            } else {
                match choices[&it.remote_name].as_str() {
                    Some("there") => {}
                    Some("here") => {
                        // This device's copy goes to RomM after the game, RomM's kept in the
                        // archive.
                        archive_remote(app, client, profile, &it, id)?;
                        let mut v = prev.clone();
                        v["remote"] = json!(remote_time);
                        v["force"] = json!(true);
                        v["conflict"] = Value::Null;
                        app.db.set_setting(&key, &v.to_string());
                        out.notes.push(format!("{}: this device's copy kept", it.remote_name));
                        continue;
                    }
                    _ => {
                        out.conflicts.push(conflict_of(app, rom_id, &it, remote_time, id, &other_device(&remote, dev)));
                        continue;
                    }
                }
            }
        }
        take(app, client, profile, &it, id, dev)?;
        let mut v = json!({ "hash": hash(&it), "remote": remote_time });
        if it.kind == "states" {
            take_picture(app, client, profile, &it, &remote);
            // As old as it is, not as its download: "20 minutes ago", and newer than what comes next.
            let when = UNIX_EPOCH + std::time::Duration::from_secs(remote_time.max(0) as u64);
            let _ = std::fs::File::options().write(true).open(&it.local).and_then(|f| f.set_modified(when));
            v["device"] = json!(crate::elsewhere::origin(client, &mut names, &remote));
        }
        app.db.set_setting(&key, &v.to_string());
        out.notes.push(format!("{}: taken from RomM", it.remote_name));
    }
    Ok(out)
}

/// After a game: what changed goes to RomM (and what was still waiting). Returns how many files
/// were sent, or why some wait. A save RomM refuses because another device changed it meanwhile
/// (Device Sync) waits for the player's choice (`conflicts`, `resolve`).
pub fn push(app: &Shared, profile: &str, rom_id: i64, system: &str, program: &str, rom: &Path, emulator: &str) -> Result<usize, String> {
    if !enabled(app) {
        return Ok(0);
    }
    let lock = alone(rom_id);
    let _alone = lock.lock().unwrap_or_else(|e| e.into_inner());
    let mut list = items(app, profile, system, program, rom);
    if program == "retroarch" {
        list.extend(local_states(app, profile, system, rom));
    }
    let dev = device(app, profile);
    let mut sent = 0;
    let mut waiting: Option<String> = None;
    for it in list {
        let Some(h) = hash(&it) else { continue };
        let key = state_key(profile, rom_id, &it);
        let prev = last(app, &key);
        if !prev["conflict"].is_null() {
            waiting = Some("a save changed on another device: Borne asks which to keep".into());
            continue;
        }
        if prev["hash"].as_str() == Some(h.as_str()) && prev["pending"] != true {
            continue;
        }
        let keep = |extra: Value| {
            let mut v = json!({ "hash": prev["hash"], "remote": prev["remote"], "pending": true, "system": system, "program": program, "rom": rom, "emulator": emulator });
            if prev["force"] == true {
                v["force"] = json!(true);
            }
            if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
                o.extend(e.clone());
            }
            app.db.set_setting(&key, &v.to_string());
        };
        let Some(client) = app.client_for(profile) else {
            keep(json!({}));
            waiting = Some("RomM unreachable".into());
            continue;
        };
        // RomM refuses an older copy only from a device it knows had the save: one it never saw
        // here (a console just reinstalled) would replace it without a word. Asked first.
        if it.kind == "saves" && prev["force"] != true {
            let there = match client.assets_for("saves", rom_id, dev.as_deref()) {
                Ok(l) => newest_remote(&l, &it.remote_name),
                Err(e) => {
                    keep(json!({}));
                    waiting = Some(e.to_string());
                    continue;
                }
            };
            if let Some(r) = there {
                let t = parse_time(r["updated_at"].as_str().unwrap_or(""));
                if t > prev["remote"].as_i64().unwrap_or(0) {
                    let c = conflict_of(app, rom_id, &it, t, r["id"].as_i64().unwrap_or(0), &other_device(&r, dev.as_deref()));
                    keep(json!({ "conflict": c }));
                    waiting = Some("a save changed on another device: Borne asks which to keep".into());
                    continue;
                }
            }
        }
        // Another version of the game played elsewhere meanwhile: asked about before the next game.
        if it.kind == "saves" {
            match crate::editions::unseen(app, &client, profile, rom_id, system, program) {
                Ok(false) => {}
                Ok(true) => {
                    keep(json!({}));
                    waiting = Some("a save changed on another device: Borne asks which to keep".into());
                    continue;
                }
                Err(e) => {
                    keep(json!({}));
                    waiting = Some(e);
                    continue;
                }
            }
        }
        let data = if it.folder { zip_dir(&it.local)? } else { std::fs::read(&it.local).map_err(|e| e.to_string())? };
        let state = it.kind == "states";
        let as_device = dev.as_deref().filter(|_| !state);
        let overwrite = as_device.is_none() || prev["force"] == true;
        // A state goes with the name of its device, and where the player left off with its picture
        // (RomM keeps one a game: the one worth showing).
        let picture =
            std::fs::read(format!("{}.png", it.local.display())).ok().filter(|_| state && it.remote_name.ends_with(".state.auto"));
        let send =
            |d: Option<&str>| client.upload_asset_as(it.kind, rom_id, emulator, &it.remote_name, &data, d, overwrite, picture.as_deref());
        let sending = match send(dev.as_deref()) {
            // A device RomM forgot: the state all the same.
            Err(crate::romm::RommError::Http(404, _)) if state && dev.is_some() => send(None),
            r => r,
        };
        match sending {
            Ok(v) => {
                let t = parse_time(v["updated_at"].as_str().unwrap_or(""));
                app.db.set_setting(&key, &json!({ "hash": h, "remote": if t > 0 { t } else { now() } }).to_string());
                sent += 1;
            }
            Err(crate::romm::RommError::Http(409, _)) if !state => {
                let saves = client.assets_for("saves", rom_id, as_device).unwrap_or_default();
                let remote = newest_remote(&saves, &it.remote_name).unwrap_or(Value::Null);
                let c = conflict_of(
                    app,
                    rom_id,
                    &it,
                    parse_time(remote["updated_at"].as_str().unwrap_or("")),
                    remote["id"].as_i64().unwrap_or(0),
                    &other_device(&remote, as_device),
                );
                keep(json!({ "conflict": c }));
                waiting = Some("a save changed on another device: Borne asks which to keep".into());
            }
            Err(e) => {
                keep(json!({}));
                waiting = Some(e.to_string());
            }
        }
    }
    match waiting {
        Some(w) => Err(format!("sent later: {w}")),
        None => Ok(sent),
    }
}

/// The saves waiting for the player's choice (a game's, or all of the profile's).
pub fn conflicts(app: &Shared, profile: &str, rom_id: Option<i64>) -> Vec<Value> {
    let prefix = format!("savesync.{profile}.");
    let mut out: Vec<Value> = app
        .db
        .settings_with_prefix(&prefix)
        .into_iter()
        .filter_map(|(_, v)| serde_json::from_str::<Value>(&v).ok())
        .filter_map(|v| v.get("conflict").filter(|c| c.is_object()).cloned())
        .filter(|c| rom_id.is_none() || c["rom_id"].as_i64() == rom_id)
        .collect();
    out.sort_by_key(|c| (c["rom_id"].as_i64(), c["name"].as_str().map(String::from)));
    out
}

/// The player's choice for saves RomM refused after a game ({name: "here" or "there"}): this
/// device's copy replaces RomM's (RomM's archived here first), or RomM's replaces this one (this
/// one archived). Returns what is still waiting.
pub fn resolve(app: &Shared, profile: &str, rom_id: i64, choices: &Value) -> Result<Vec<Value>, String> {
    // The game's saves are settled one at a time: not taken from RomM while a game still sends
    // its own, and not twice by two answers at once.
    let client = app.client_for(profile).ok_or("RomM unreachable")?;
    let prefix = format!("savesync.{profile}.{rom_id}.");
    let mut push_again: Option<(String, String, String, String)> = None;
    // The choices are settled one at a time, and not while a game still sends its own. The lock
    // is held for the choices only: `push`, below, takes it itself.
    {
        let lock = alone(rom_id);
        let _alone = lock.lock().unwrap_or_else(|e| e.into_inner());
        resolve_choices(app, &client, profile, &prefix, choices, &mut push_again)?;
    }
    if let Some((system, program, rom, emu)) = push_again {
        push(app, profile, rom_id, &system, &program, Path::new(&rom), &emu)?;
    }
    Ok(conflicts(app, profile, Some(rom_id)))
}

fn resolve_choices(
    app: &Shared,
    client: &crate::romm::Client,
    profile: &str,
    prefix: &str,
    choices: &Value,
    push_again: &mut Option<(String, String, String, String)>,
) -> Result<(), String> {
    let dev = device(app, profile);
    for (key, v) in app.db.settings_with_prefix(prefix) {
        let Ok(v) = serde_json::from_str::<Value>(&v) else { continue };
        let c = &v["conflict"];
        let (Some(name), Some(choice)) = (c["name"].as_str(), c["name"].as_str().and_then(|n| choices[n].as_str())) else { continue };
        let (Some(system), Some(program), Some(rom), Some(emu)) =
            (v["system"].as_str(), v["program"].as_str(), v["rom"].as_str(), v["emulator"].as_str())
        else {
            continue;
        };
        let Some(it) = items(app, profile, system, program, Path::new(rom)).into_iter().find(|i| i.remote_name == name) else { continue };
        let remote_id = c["remote_id"].as_i64().unwrap_or(0);
        let remote_time = c["there"].as_i64().unwrap_or(0);
        match choice {
            "here" => {
                if remote_id > 0 {
                    archive_remote(app, &client, profile, &it, remote_id)?;
                }
                let mut n = v.clone();
                n["conflict"] = Value::Null;
                n["force"] = json!(true);
                n["pending"] = json!(true);
                n["remote"] = json!(remote_time);
                app.db.set_setting(&key, &n.to_string());
                *push_again = Some((system.into(), program.into(), rom.into(), emu.into()));
            }
            "there" if remote_id > 0 => {
                take(app, &client, profile, &it, remote_id, dev.as_deref())?;
                app.db.set_setting(&key, &json!({ "hash": hash(&it), "remote": remote_time }).to_string());
                app.db.log("saves", &format!("{name}: RomM's copy kept, this device's archived"));
            }
            _ => {}
        }
    }
    Ok(())
}

fn playing_key(profile: &str) -> String {
    format!("playing.{profile}")
}

/// A game starts: noted until its save has been sent. Borne closed from Steam with the game open,
/// or the power cut, never saw the game end, and its save stayed here without a word.
#[allow(clippy::too_many_arguments)]
pub fn playing(app: &Shared, profile: &str, rom_id: i64, system: &str, program: &str, rom: &Path, emulator: &str, pid: u32) {
    let v = json!({ "rom_id": rom_id, "system": system, "program": program, "rom": rom, "emulator": emulator, "pid": pid });
    app.db.set_setting(&playing_key(profile), &v.to_string());
}

/// The game ended and its save was sent, or is noted as waiting.
pub fn played(app: &Shared, profile: &str) {
    app.db.delete_setting(&playing_key(profile));
}

/// The save of a game whose end was never seen.
fn send_interrupted(app: &Shared, profile: &str) {
    let key = playing_key(profile);
    let Some(noted) = app.db.setting(&key) else { return };
    if crate::emulators::session()["running"] == true {
        return;
    }
    let v: Value = serde_json::from_str(&noted).unwrap_or(Value::Null);
    if let (Some(rom_id), Some(system), Some(program), Some(rom), Some(emu)) =
        (v["rom_id"].as_i64(), v["system"].as_str(), v["program"].as_str(), v["rom"].as_str(), v["emulator"].as_str())
    {
        // The power cut while the game saved: the last whole save first, never the broken one.
        crate::savecopies::mend(app, profile, rom_id, system, program, Path::new(rom));
        crate::editions::after(app, profile, rom_id, system, program, Path::new(rom));
        match push(app, profile, rom_id, system, program, Path::new(rom), emu) {
            Ok(n) => app.db.log("saves", &format!("game {rom_id}: closed with Borne, {n} file(s) sent since")),
            Err(e) => app.db.log("saves", &format!("game {rom_id}: closed with Borne, its save not sent yet ({e})")),
        }
    }
    // Another game may have started meanwhile: its own note stays.
    if app.db.setting(&key).as_deref() == Some(noted.as_str()) {
        app.db.delete_setting(&key);
    }
}

/// As Borne starts, or once it is closed (the background process): what was left unsent, once
/// the game is really gone and RomM answers.
pub fn resume(app: &Shared) {
    let Some(p) = app.active_profile() else { return };
    let waiting = app.db.setting(&playing_key(&p.id));
    let pid = waiting.and_then(|s| serde_json::from_str::<Value>(&s).ok()).and_then(|v| v["pid"].as_u64()).unwrap_or(0) as u32;
    let start = std::time::Instant::now();
    while pid > 0 && crate::sys::group_alive(pid) && start.elapsed().as_secs() < 30 {
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    let start = std::time::Instant::now();
    // Patience for RomM to answer (at home it does at once; away from home it is worth a few
    // tries) — but a start must not wait on it for long.
    while start.elapsed().as_secs() < 90 {
        let answers = app
            .db
            .profiles()
            .into_iter()
            .find(|p| p.paired)
            .and_then(|p| app.client_for(&p.id))
            .is_some_and(|c| c.heartbeat().is_ok());
        if answers {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    retry_pending(app);
}

/// Sends what is still waiting (RomM was unreachable, a game closed with Borne), for every
/// profile: a game closed with Borne under one profile is sent under its own token, whichever
/// profile is shown on screen now.
pub fn retry_pending(app: &Shared) {
    let profiles: Vec<String> = app.db.profiles().into_iter().map(|p| p.id).collect();
    for id in profiles {
        retry_profile(app, &id);
    }
}

fn retry_profile(app: &Shared, id: &str) {
    send_interrupted(app, id);
    let prefix = format!("savesync.{id}.");
    let mut done = std::collections::HashSet::new();
    for (k, v) in app.db.settings_with_prefix(&prefix) {
        let Ok(v) = serde_json::from_str::<Value>(&v) else { continue };
        if v["pending"] != true || !v["conflict"].is_null() {
            continue;
        }
        let Some(rom_id) = k.strip_prefix(&prefix).and_then(|r| r.split('.').next()).and_then(|r| r.parse::<i64>().ok()) else { continue };
        if !done.insert(rom_id) {
            continue;
        }
        let (Some(system), Some(program), Some(rom), Some(emu)) =
            (v["system"].as_str(), v["program"].as_str(), v["rom"].as_str(), v["emulator"].as_str())
        else {
            continue;
        };
        crate::savecopies::mend(app, id, rom_id, system, program, Path::new(rom));
        match push(app, id, rom_id, system, program, Path::new(rom), emu) {
            Ok(n) if n > 0 => app.db.log("saves", &format!("game {rom_id}: {n} waiting file(s) sent")),
            Err(e) => app.db.log("saves", &format!("game {rom_id}: {e}")),
            _ => {}
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    thread_local! {
        /// The time a test sets, for what it does on its own thread.
        pub static CLOCK: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
    }

    #[test]
    fn a_new_consoles_user_has_a_save_folder() {
        let d = std::env::temp_dir().join(format!("borne-swuser-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(switch_save_dir(&d, "01006A800016E000"), None);
        first_switch_user(&d, "light").unwrap();
        let users = std::fs::read(d.join(SWITCH_USERS)).unwrap();
        assert_eq!(users.len(), 0x650);
        let id: String = users[0x10..0x20].iter().rev().map(|x| format!("{x:02X}")).collect();
        let dir = switch_save_dir(&d, "01006A800016E000").unwrap();
        assert_eq!(dir, d.join("nand/user/save/0000000000000000").join(id).join("01006A800016E000"));
        // The user Eden has is kept.
        first_switch_user(&d, "kira").unwrap();
        assert_eq!(std::fs::read(d.join(SWITCH_USERS)).unwrap(), users);
        // A game's saves already there under another user: those.
        let old = d.join("nand/user/save/0000000000000000/AA/01006A800016E000");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("system_data.bin"), b"x").unwrap();
        assert_eq!(switch_save_dir(&d, "01006A800016E000"), Some(old));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Seen on a console: Smash Bros' save under the console's user, and a folder under a garbled one.
    #[test]
    fn smash_bros_garbled_second_user_is_not_its_save() {
        let d = tempfile::tempdir().unwrap();
        let tid = "01006A800016E000";
        let base = d.path().join("nand/user/save/0000000000000000");
        let (user, garbled) = ("4A8E427FE27F25ECDEBEC2103BCEB342", "ECDEBEC2103BCEB34200000000000000");
        // In both orders of their names: the folders are not listed in a set order.
        for (user, garbled) in [(user, garbled), ("FA8E427FE27F25ECDEBEC2103BCEB342", garbled)] {
            let _ = std::fs::remove_dir_all(d.path().join("nand"));
            let mut b = vec![0u8; 0x650];
            for i in 0..16 {
                b[0x10 + i] = u8::from_str_radix(&user[30 - i * 2..32 - i * 2], 16).unwrap();
            }
            std::fs::create_dir_all(d.path().join(SWITCH_USERS).parent().unwrap()).unwrap();
            std::fs::write(d.path().join(SWITCH_USERS), b).unwrap();
            std::fs::create_dir_all(base.join(garbled).join(tid)).unwrap();
            std::fs::write(base.join(garbled).join(tid).join(".yuzu_save_size"), [0u8; 16]).unwrap();
            assert_eq!(switch_save_dir(d.path(), tid), Some(base.join(user).join(tid)));
            std::fs::create_dir_all(base.join(user).join(tid)).unwrap();
            std::fs::write(base.join(user).join(tid).join("system_data.bin"), b"fighters").unwrap();
            assert_eq!(switch_save_dir(d.path(), tid), Some(base.join(user).join(tid)));
            let it = |u: &str| Item { kind: "saves", local: base.join(u).join(tid), remote_name: format!("{tid}.zip"), folder: true };
            assert!(hash(&it(garbled)).is_none() && hash(&it(user)).is_some());
        }
    }

    /// A console just set up again, RomM holding the game's save from before.
    #[test]
    fn a_reinstalled_console_gets_its_switch_save_back_and_never_replaces_it() {
        use std::sync::{Arc, Mutex};
        let before = tempfile::tempdir().unwrap();
        std::fs::write(before.path().join("system_data.bin"), b"all the fighters").unwrap();
        let old = zip_dir(before.path()).unwrap();
        let sent = Arc::new(Mutex::new(vec![]));
        let s = sent.clone();
        let base = crate::romm::fake(move |m, p, _| match (m, p) {
            ("GET", p) if p.starts_with("/api/saves?") => (
                200,
                json!([{ "id": 7, "file_name": "01006A800016E000.zip", "emulator": "eden", "updated_at": "2026-11-11T21:07:11Z" }])
                    .to_string()
                    .into_bytes(),
            ),
            ("GET", p) if p.starts_with("/api/saves/7/content") => (200, old.clone()),
            ("POST", p) => {
                s.lock().unwrap().push(p.to_string());
                (200, json!({ "id": 7, "updated_at": "2026-12-23T16:00:00Z" }).to_string().into_bytes())
            }
            _ => (404, vec![]),
        });
        let console = || {
            let root = tempfile::tempdir().unwrap();
            let app = crate::state::test_app(root.path(), Default::default());
            app.paths.ensure().unwrap();
            app.db.set_setting("romm_url", &base);
            app.db.add_profile("p", "Light").unwrap();
            app.db.set_paired("p", "light", 1, "new-device");
            app.db.set_setting("active_profile", "p");
            crate::secrets::store(&app.paths, "p", "t").unwrap();
            (app, root)
        };
        let rom = Path::new("Super Smash Bros. Ultimate [01006A800016E000][v0].nsp");
        // On macOS and Windows these emulators keep one folder for the whole computer.
        if !cfg!(target_os = "linux") {
            return;
        }

        // Before its first game: the save is brought back.
        let (app, _root) = console();
        let out = pull(&app, "p", 1, "switch", "eden", rom, "eden", &Value::Null).unwrap();
        assert_eq!(out.notes, ["01006A800016E000.zip: taken from RomM"]);
        let dir = items(&app, "p", "switch", "eden", rom)[0].local.clone();
        assert_eq!(std::fs::read(dir.join("system_data.bin")).unwrap(), b"all the fighters");
        assert_eq!(push(&app, "p", 1, "switch", "eden", rom, "eden"), Ok(0), "nothing new to send");
        // Played on: sent.
        std::fs::write(dir.join("system_data.bin"), b"one more fighter").unwrap();
        assert_eq!(push(&app, "p", 1, "switch", "eden", rom, "eden"), Ok(1));
        assert_eq!(sent.lock().unwrap().len(), 1);
        // Borne closed with the game open: sent the next time, once.
        playing(&app, "p", 1, "switch", "eden", rom, "eden", 0);
        std::fs::write(dir.join("system_data.bin"), b"a third fighter").unwrap();
        retry_pending(&app);
        assert_eq!(sent.lock().unwrap().len(), 2);
        assert_eq!(app.db.setting("playing.p"), None);
        std::fs::write(dir.join("system_data.bin"), b"not noted").unwrap();
        retry_pending(&app);
        assert_eq!(sent.lock().unwrap().len(), 2);

        // A new save made without having seen RomM's: asked about, RomM's untouched.
        let (app, _root) = console();
        first_switch_user(&crate::emulators::data_dir(&app, "p", "eden"), "p").unwrap();
        let dir = items(&app, "p", "switch", "eden", rom)[0].local.clone();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("system_data.bin"), b"empty").unwrap();
        assert!(push(&app, "p", 1, "switch", "eden", rom, "eden").is_err());
        assert_eq!(sent.lock().unwrap().len(), 2, "nothing sent over it");
        let c = conflicts(&app, "p", Some(1));
        assert_eq!((c.len(), c[0]["remote_id"].as_i64()), (1, Some(7)));
        // RomM's chosen: back, this one in the archive.
        assert!(resolve(&app, "p", 1, &json!({ "01006A800016E000.zip": "there" })).unwrap().is_empty());
        assert_eq!(std::fs::read(dir.join("system_data.bin")).unwrap(), b"all the fighters");
        assert_eq!(std::fs::read_dir(app.paths.profiles().join("p/archive/saves")).unwrap().count(), 1);
    }

    /// A profile of a RomM that holds these saves (its game, their name, what they hold), and what
    /// it was sent.
    #[allow(clippy::type_complexity)]
    fn with_romm(
        there: &'static [(i64, &str, &[u8])],
    ) -> (Shared, tempfile::TempDir, std::sync::Arc<std::sync::Mutex<Vec<(String, Vec<u8>)>>>) {
        let sent = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let s = sent.clone();
        let base = crate::romm::fake(move |m, path, body| {
            let file = path.strip_prefix("/api/saves/").and_then(|r| r.split('/').next()).and_then(|i| i.parse::<usize>().ok());
            match (m, file) {
                ("GET", Some(i)) if path.contains("/content") => (200, there[i - 1].2.to_vec()),
                ("GET", None) if path.starts_with("/api/saves?") => {
                    let of = |g: i64| path.contains(&format!("rom_id={g}&")) || path.ends_with(&format!("rom_id={g}"));
                    let list: Vec<Value> = there
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| of(f.0))
                        .map(|(i, f)| json!({ "id": i + 1, "file_name": f.1, "updated_at": "2026-12-01T10:00:00Z" }))
                        .collect();
                    (200, json!(list).to_string().into_bytes())
                }
                ("POST", None) if path.starts_with("/api/saves") => {
                    s.lock().unwrap().push((path.to_string(), body.to_vec()));
                    (200, json!({ "id": 9, "updated_at": "2026-12-02T10:00:00Z" }).to_string().into_bytes())
                }
                _ => (404, vec![]),
            }
        });
        let root = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(root.path(), Default::default());
        app.paths.ensure().unwrap();
        app.db.set_setting("romm_url", &base);
        app.db.add_profile("p", "Light").unwrap();
        app.db.set_paired("p", "light", 1, "");
        app.db.set_setting("active_profile", "p");
        crate::secrets::store(&app.paths, "p", "t").unwrap();
        (app, root, sent)
    }

    /// The power cut as the game saved, Borne gone with it: the broken save never goes to RomM.
    #[test]
    fn a_save_broken_by_a_power_cut_never_reaches_romm() {
        let (app, _root, sent) = with_romm(&[]);
        let rom = Path::new("Game (Europe).gba");
        let save = items(&app, "p", "gba", "retroarch", rom)[0].local.clone();
        std::fs::create_dir_all(save.parent().unwrap()).unwrap();
        std::fs::write(&save, b"forty hours").unwrap();
        crate::savecopies::keep(&app, "p", 1, "gba", "retroarch", rom, "core").unwrap();
        playing(&app, "p", 1, "gba", "retroarch", rom, "core", 0);
        std::fs::write(&save, [0u8; 11]).unwrap();
        retry_pending(&app);
        assert_eq!(std::fs::read(&save).unwrap(), b"forty hours");
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].1.windows(11).any(|w| w == b"forty hours"));
    }

    /// Another edition's save that is only on RomM: fetched, given, and sent for this edition once
    /// the game has written in it.
    #[test]
    fn another_editions_save_comes_from_romm() {
        const OLD: &[u8] = b"Pallet Town, Viridian City, Pewter City, Cerulean City: 4 badges";
        const NEW: &[u8] = b"Pallet Town, Viridian City, Pewter City, Cerulean City: 5 badges";
        let (app, _root, sent) = with_romm(&[(1, "Game (USA).srm", OLD)]);
        let names = ["Game (USA).gba", "Game (France).gba"];
        let roms = names
            .iter()
            .zip(1..)
            .map(|(n, id)| json!({ "id": id, "platform_slug": "gba", "fs_name": n, "name": "Game", "igdb_id": 3, "regions": ["Europe"] }));
        app.db.upsert_games(&roms.filter_map(|v| crate::catalog::map_rom(&v)).collect::<Vec<_>>(), 1);
        let (system, program, rom) = ("gba", "retroarch", Path::new(names[1]));
        let start = || {
            pull(&app, "p", 2, system, program, rom, "core", &Value::Null).unwrap();
            crate::editions::before(&app, "p", 2, system, program, rom, "core", None, true, &Value::Null).unwrap()
        };
        let save = items(&app, "p", system, program, rom)[0].local.clone();
        assert!(start());
        assert_eq!(std::fs::read(&save).unwrap(), OLD);
        // Closed without saving: nothing of its own to send.
        assert!(crate::editions::after(&app, "p", 2, system, program, rom)["erased"] == false);
        assert_eq!(push(&app, "p", 2, system, program, rom, "core"), Ok(0));
        assert!(!start(), "given once");
        std::fs::write(&save, NEW).unwrap();
        crate::editions::after(&app, "p", 2, system, program, rom);
        assert_eq!(push(&app, "p", 2, system, program, rom, "core"), Ok(1));
        let sent = sent.lock().unwrap();
        assert!(sent.len() == 1 && sent[0].0.contains("rom_id=2"), "{:?}", sent.iter().map(|s| &s.0).collect::<Vec<_>>());
    }

    /// What RomM holds: a game and a file name, then what it is, when it came, and who had it last.
    type There = std::collections::BTreeMap<(i64, String), (Vec<u8>, i64)>;

    /// Two devices, one RomM, two versions of a game, played in any order, on line or not, their
    /// clocks and RomM's a little apart, Borne sometimes gone before the end, saves sometimes cut
    /// off: the version started always has the last save this device can know of, and none written
    /// is ever out of reach.
    #[test]
    fn two_devices_and_one_romm_never_go_back_in_time() {
        use std::collections::HashMap;
        use std::sync::{Arc, Mutex};
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut roll = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let iso = |t: i64| {
            let (days, s) = (t.div_euclid(86400), t.rem_euclid(86400));
            let z = days + 719_468;
            let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
            let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
            format!("{:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", yoe + era * 400 + (m <= 2) as i64, s / 3600, s / 60 % 60, s % 60)
        };
        assert_eq!(parse_time(&iso(1_798_500_000)), 1_798_500_000);
        let (system, program) = ("gba", "retroarch");
        let names = ["Game (Europe).gba", "Game (USA).gba"];
        let (mut crossed, mut offline, mut asked) = (0, 0, 0);
        for world in
            0..std::env::var("BORNE_TEST_WORLDS").ok().and_then(|w| w.parse().ok()).unwrap_or(if cfg!(windows) { 5u64 } else { 25 })
        {
            let there: Arc<Mutex<There>> = Default::default();
            // The time on RomM's clock.
            let server = Arc::new(Mutex::new(0i64));
            let (t, clock) = (there.clone(), server.clone());
            let base = crate::romm::fake(move |m, path, body| {
                let mut t = t.lock().unwrap();
                let rom = path.split("rom_id=").nth(1).and_then(|r| r.split('&').next()).and_then(|r| r.parse::<i64>().ok());
                let of = |i: usize, k: &(i64, String), v: &(Vec<u8>, i64)| json!({ "id": i + 1, "file_name": k.1, "updated_at": iso(v.1) });
                if m == "GET" && path.contains("/content") {
                    let id: usize = path.split('/').nth(3).unwrap().parse().unwrap();
                    return (200, t.values().nth(id - 1).unwrap().0.clone());
                }
                if m == "GET" && path.starts_with("/api/saves?") {
                    let l: Vec<Value> =
                        t.iter().enumerate().filter(|(_, (k, _))| Some(k.0) == rom).map(|(i, (k, v))| of(i, k, v)).collect();
                    return (200, json!(l).to_string().into_bytes());
                }
                if m == "POST" && path.starts_with("/api/saves") {
                    let find = |b: &[u8], w: &[u8]| b.windows(w.len()).position(|x| x == w);
                    let name = find(body, b"filename=\"").unwrap() + 10;
                    let end = name + find(&body[name..], b"\"").unwrap();
                    let data = end + find(&body[end..], b"\r\n\r\n").unwrap() + 4;
                    let last = data + find(&body[data..], b"\r\n--").unwrap();
                    let k = (rom.unwrap(), String::from_utf8_lossy(&body[name..end]).into_owned());
                    t.insert(k.clone(), (body[data..last].to_vec(), *clock.lock().unwrap()));
                    let i = t.keys().position(|x| *x == k).unwrap();
                    return (200, of(i, &k, &t[&k]).to_string().into_bytes());
                }
                (404, vec![])
            });
            let device = |_: usize| {
                let root = tempfile::tempdir().unwrap();
                let app = crate::state::test_app(root.path(), Default::default());
                app.paths.ensure().unwrap();
                app.db.set_setting("romm_url", &base);
                app.db.add_profile("p", "Light").unwrap();
                app.db.set_paired("p", "light", 1, "");
                app.db.set_setting("active_profile", "p");
                crate::secrets::store(&app.paths, "p", "t").unwrap();
                let rom = |(n, id): (&str, i64)| {
                    let l = if id == 1 { vec!["English", "French"] } else { vec!["English"] };
                    crate::catalog::map_rom(
                        &json!({ "id": id, "platform_slug": "gba", "fs_name": n, "name": "Game", "igdb_id": 3, "languages": l }),
                    )
                };
                app.db.upsert_games(&names.into_iter().zip(1..).filter_map(rom).collect::<Vec<_>>(), 1);
                (app, root)
            };
            let devices = [device(0), device(1)];
            // Each clock's lead on the others, in seconds.
            let lead: Vec<i64> = (0..3).map(|_| roll(240) as i64 - 120).collect();
            let mut time = 1_798_500_000i64;
            // Each save written: its turn.
            let mut turn: HashMap<Vec<u8>, u64> = HashMap::new();
            for step in 1..=40u64 {
                time += 900 + roll(4000) as i64;
                let (who, id) = (roll(2) as usize, roll(2) as usize + 1);
                let (app, on) = (&devices[who].0, roll(4) != 0);
                offline += !on as i32;
                CLOCK.with(|c| c.set(Some(time + lead[who])));
                *server.lock().unwrap() = time + lead[2];
                app.db.set_setting("romm_url", if on { &base } else { "http://127.0.0.1:9" });
                let rom = Path::new(names[id - 1]);
                let file = |i: usize| {
                    items(app, "p", system, program, Path::new(names[i - 1])).into_iter().find(|i| i.kind == "saves").unwrap().local
                };
                let read = |i: usize| std::fs::read(file(i)).ok();
                let turn_of = |b: &Option<Vec<u8>>| b.as_ref().and_then(|b| turn.get(b)).copied().unwrap_or(0);
                // A game starts, as `play_from` does it; a save changed on both devices is the
                // player's to choose: the last played.
                retry_pending(app);
                let mut out = pull(app, "p", id as i64, system, program, rom, "core", &Value::Null);
                if let Ok(Pulled { conflicts, .. }) = &out {
                    if let Some(c) = conflicts.first() {
                        let n = c["name"].as_str().unwrap().to_string();
                        let romms = there.lock().unwrap().get(&(id as i64, n.clone())).map(|v| v.0.clone());
                        let choice = if turn_of(&romms) > turn_of(&read(id)) { "there" } else { "here" };
                        asked += 1;
                        out = pull(app, "p", id as i64, system, program, rom, "core", &json!({ n: choice }));
                        assert!(out.as_ref().is_ok_and(|p| p.conflicts.is_empty()));
                    }
                }
                crate::savecopies::mend(app, "p", id as i64, system, program, rom);
                let own = turn_of(&read(id));
                let mut choices = Value::Null;
                while let Err(c) = crate::editions::before(app, "p", id as i64, system, program, rom, "core", None, out.is_ok(), &choices) {
                    // The other version's, played on both devices; or one here and the other there.
                    let (n, other) = (c[0]["name"].as_str().unwrap().to_string(), 3 - id);
                    let last = |a: &[Option<Vec<u8>>]| a.iter().map(turn_of).max().unwrap();
                    let romms = there.lock().unwrap().get(&(other as i64, names[other - 1].replace(".gba", ".srm"))).map(|v| v.0.clone());
                    let sure = |i: usize| {
                        unsent(
                            app,
                            "p",
                            i as i64,
                            &items(app, "p", system, program, Path::new(names[i - 1])).into_iter().find(|i| i.kind == "saves").unwrap(),
                        )
                    };
                    let (here, theirs) = if n.starts_with("last:") {
                        let (a, b): (Vec<usize>, Vec<usize>) = (1..=2).partition(|i| sure(*i));
                        (last(&a.iter().map(|i| read(*i)).collect::<Vec<_>>()), last(&b.iter().map(|i| read(*i)).collect::<Vec<_>>()))
                    } else {
                        (turn_of(&read(other)), turn_of(&romms))
                    };
                    asked += 1;
                    choices = json!({ n: if theirs > here { "there" } else { "here" } });
                }
                crate::savecopies::keep(app, "p", id as i64, system, program, rom, "core").unwrap();
                let has = turn_of(&read(id));
                crossed += (has > own) as i32;
                let mut best = turn_of(&read(1)).max(turn_of(&read(2)));
                if on {
                    best = there.lock().unwrap().values().map(|v| turn_of(&Some(v.0.clone()))).fold(best, u64::max);
                }
                assert_eq!(has, best, "world {world}, step {step}: device {who} starts version {id} from an older save");
                playing(app, "p", id as i64, system, program, rom, "core", 0);
                // It is played: saved, or not, or cut off as it saves.
                *server.lock().unwrap() += 300;
                // The network goes or comes back meanwhile, one time in five.
                let on = on != (roll(5) == 0);
                app.db.set_setting("romm_url", if on { &base } else { "http://127.0.0.1:9" });
                let end = roll(10);
                if end < 7 {
                    let new: Vec<u8> = (0..300u64).map(|i| ((step * 7919 + world * 131 + i * (step * 2 + 1)) % 253 + 1) as u8).collect();
                    std::fs::create_dir_all(file(id).parent().unwrap()).unwrap();
                    std::fs::write(file(id), &new).unwrap();
                    let when = UNIX_EPOCH + std::time::Duration::from_secs((time + lead[who]) as u64);
                    std::fs::File::options().write(true).open(file(id)).unwrap().set_modified(when).unwrap();
                    turn.insert(new, step);
                    crate::savecopies::keep(app, "p", id as i64, system, program, rom, "core").unwrap();
                } else if end == 7 && has > 0 {
                    std::fs::write(file(id), [0u8; 300]).unwrap();
                }
                // Borne gone before the end, one time in five.
                if roll(5) != 0 {
                    crate::savecopies::mend(app, "p", id as i64, system, program, rom);
                    crate::editions::after(app, "p", id as i64, system, program, rom);
                    crate::savecopies::keep(app, "p", id as i64, system, program, rom, "core").unwrap();
                    let _ = push(app, "p", id as i64, system, program, rom, "core");
                    played(app, "p");
                }
                assert!(there.lock().unwrap().values().all(|v| !crate::savecheck::blank(&v.0)), "a broken save on RomM");
            }
            // The last of those written can all be gone back to, on one device or the other.
            let mut listed = vec![];
            for (app, _) in &devices {
                let h = crate::editions::history(app, "p", 1);
                for c in h["copies"].as_array().unwrap() {
                    listed.extend(crate::savecopies::read(app, "p", c["rom_id"].as_i64().unwrap(), c["time"].as_i64().unwrap()));
                }
            }
            let mut last: Vec<_> = turn.iter().collect();
            last.sort_by_key(|x| std::cmp::Reverse(x.1));
            for (b, n) in last.into_iter().take(12) {
                assert!(listed.contains(b), "world {world}: the save of step {n} is out of reach");
            }
        }
        CLOCK.with(|c| c.set(None));
        let least = if cfg!(windows) { 10 } else { 1 };
        assert!(crossed > 100 / least && offline > 100 / least && asked > 20 / least, "{crossed} given, {offline} off line, {asked} asked");
    }

    /// Dolphin adds the disc's region to the card's name: the file Borne sends and brings back.
    #[test]
    fn a_gamecube_card_is_the_one_dolphin_keeps_and_comes_back_when_lost() {
        let sent = std::sync::Arc::new(std::sync::Mutex::new(0));
        let s = sent.clone();
        let base = crate::romm::fake(move |m, path, _| match (m, path.split('?').next().unwrap()) {
            ("GET", "/api/saves") => {
                let there = json!([{ "id": 7, "file_name": "Melee.raw", "updated_at": "2026-12-01T10:00:00Z" }]);
                (200, if *s.lock().unwrap() > 0 { there } else { json!([]) }.to_string().into_bytes())
            }
            ("GET", "/api/saves/7/content") => (200, b"card".to_vec()),
            ("POST", "/api/saves") => {
                *s.lock().unwrap() += 1;
                (200, json!({ "id": 7, "updated_at": "2026-12-01T10:00:00Z" }).to_string().into_bytes())
            }
            _ => (404, vec![]),
        });
        let root = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(root.path(), Default::default());
        app.paths.ensure().unwrap();
        app.db.set_setting("romm_url", &base);
        app.db.add_profile("p", "Light").unwrap();
        app.db.set_paired("p", "light", 1, "");
        app.db.set_setting("active_profile", "p");
        crate::secrets::store(&app.paths, "p", "t").unwrap();
        let rom = root.path().join("Melee.iso");
        for (id, region) in [("GALE01", "USA"), ("GALJ01", "JAP"), ("GALP01", "EUR")] {
            std::fs::write(&rom, id).unwrap();
            assert!(items(&app, "p", "ngc", "dolphin", &rom)[0].local.ends_with(format!("Melee.{region}.raw")));
        }
        let it = items(&app, "p", "ngc", "dolphin", &rom).remove(0);
        assert_eq!(it.remote_name, "Melee.raw");
        std::fs::create_dir_all(it.local.parent().unwrap()).unwrap();
        std::fs::write(&it.local, b"card").unwrap();
        assert_eq!(push(&app, "p", 1, "ngc", "dolphin", &rom, "dolphin"), Ok(1));
        // A disc that does not say its region: the card already there.
        std::fs::write(&rom, [0u8; 16]).unwrap();
        assert_eq!(items(&app, "p", "ngc", "dolphin", &rom)[0].local, it.local);
        assert!(items(&app, "p", "ngc", "dolphin", Path::new("/g/Other.gcz")).is_empty());
        std::fs::write(&rom, "GALP01").unwrap();
        // Erased here since: RomM's comes back, though it is not newer than what was sent.
        std::fs::remove_file(&it.local).unwrap();
        pull(&app, "p", 1, "ngc", "dolphin", &rom, "dolphin", &Value::Null).unwrap();
        assert_eq!(std::fs::read(&it.local).unwrap(), b"card");
        // An archive that cannot be written: the copy here is not replaced.
        std::fs::write(app.paths.profiles().join("p/archive"), b"in the way").unwrap();
        std::fs::write(&it.local, b"played since").unwrap();
        let client = app.client().unwrap();
        assert!(take(&app, &client, "p", &it, 7, None).is_err());
        assert_eq!(std::fs::read(&it.local).unwrap(), b"played since");
    }

    #[test]
    fn saves_of_the_wii_3ds_wii_u_and_vita_are_found_by_the_games_id() {
        let root = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(root.path(), Default::default());
        let g = root.path();
        let one = |system: &str, program: &str, rom: &Path| {
            let it = items(&app, "p", system, program, rom).remove(0);
            assert!(it.folder);
            (it.local.to_string_lossy().replace('\\', "/"), it.remote_name)
        };
        // Wii: "RMCP" (Mario Kart Wii, Europe).
        std::fs::write(g.join("kart.iso"), b"RMCP01").unwrap();
        let (dir, name) = one("wii", "dolphin", &g.join("kart.iso"));
        assert!(dir.ends_with("dolphin/Wii/title/00010000/524d4350/data"), "{dir}");
        assert_eq!(name, "RMCP.zip");
        // 3DS: a cartridge, then its program alone.
        let mut ncch = vec![0u8; 0x200];
        ncch[0x100..0x104].copy_from_slice(b"NCCH");
        ncch[0x118..0x120].copy_from_slice(&0x0004_0000_0003_3500u64.to_le_bytes());
        let mut ncsd = vec![0u8; 0x4000];
        ncsd[0x100..0x104].copy_from_slice(b"NCSD");
        ncsd[0x120..0x124].copy_from_slice(&0x20u32.to_le_bytes());
        ncsd.extend(&ncch);
        for (file, bytes) in [("oot.3ds", &ncsd), ("oot.app", &ncch)] {
            std::fs::write(g.join(file), bytes).unwrap();
            let (dir, name) = one("3ds", "azahar", &g.join(file));
            assert!(dir.ends_with("title/00040000/00033500/data"), "{dir}");
            assert_eq!(name, "0004000000033500.zip");
        }
        // Wii U: a game in a folder, then a .wua holding its update first.
        for d in ["code", "meta"] {
            std::fs::create_dir_all(g.join("mk8").join(d)).unwrap();
        }
        std::fs::write(g.join("mk8/code/Turbo.rpx"), b"x").unwrap();
        std::fs::write(g.join("mk8/meta/meta.xml"), r#"<menu><title_id type="hexBinary" length="8">000500001010ED00</title_id></menu>"#)
            .unwrap();
        let mut wua = b"data\x130005000e1010ed00_v64\x130005000c1010ed00_v16\x130005000 01010ed00_v0".to_vec();
        wua.retain(|b| *b != b' ');
        let names = wua.len() as u64 - 4;
        let mut foot = vec![0u8; 144];
        foot[32..40].copy_from_slice(&4u64.to_be_bytes());
        foot[40..48].copy_from_slice(&names.to_be_bytes());
        foot[140..].copy_from_slice(&0x169f_52d6u32.to_be_bytes());
        wua.extend(foot);
        std::fs::write(g.join("mk8.wua"), wua).unwrap();
        for rom in ["mk8/code/Turbo.rpx", "mk8.wua"] {
            let (dir, name) = one("wiiu", "cemu", &g.join(rom));
            assert!(dir.ends_with("mlc01/usr/save/00050000/1010ed00/user"), "{dir}");
            assert_eq!(name, "000500001010ED00.zip");
        }
        assert!(items(&app, "p", "wiiu", "cemu", &g.join("mk8.wux")).is_empty());
        // A folder left empty by the game comes back with the save.
        let save = g.join("save");
        std::fs::create_dir_all(save.join("00000001/photos")).unwrap();
        std::fs::write(save.join("00000001/main"), b"x").unwrap();
        std::fs::write(g.join("save.zip"), zip_dir(&save).unwrap()).unwrap();
        crate::downloads::extract_zip(&g.join("save.zip"), &g.join("back"), &std::sync::atomic::AtomicBool::new(false)).unwrap();
        assert!(g.join("back/00000001/photos").is_dir() && g.join("back/00000001/main").is_file());
    }

    #[test]
    fn romm_times() {
        assert_eq!(parse_time("1970-01-01T00:00:10Z"), 10);
        assert_eq!(parse_time("2026-11-11T21:07:11Z"), 1_794_431_231);
        assert_eq!(parse_time("2026-11-11T22:07:11+01:00"), 1_794_431_231);
        assert_eq!(parse_time("2026-11-11T21:07:11.123456"), 1_794_431_231);
        assert_eq!(parse_time("nonsense"), 0);
    }

    #[test]
    fn the_newest_copy_of_the_same_file_is_chosen() {
        let saves = vec![
            json!({ "id": 1, "file_name": "Game (World).srm", "updated_at": "2026-01-01T00:00:00Z" }),
            json!({ "id": 2, "file_name": "Game (World).srm", "updated_at": "2026-02-01T00:00:00Z" }),
            json!({ "id": 3, "file_name": "Other.srm", "updated_at": "2026-03-01T00:00:00Z" }),
        ];
        assert_eq!(newest_remote(&saves, "game (world).srm").unwrap()["id"], 2);
        assert!(newest_remote(&saves, "None.srm").is_none());
    }

    #[test]
    fn xbox360_title_id() {
        let mut xex = b"XEX2".to_vec();
        xex.resize(0x14, 0);
        xex.extend(1u32.to_be_bytes());
        xex.extend(0x0004_0006u32.to_be_bytes());
        xex.extend(0x40u32.to_be_bytes());
        xex.resize(0x40 + 0xC, 0);
        xex.extend(0x4D5307E6u32.to_be_bytes());
        xex.resize(0x100, 0);
        let p = std::env::temp_dir().join(format!("borne-xex-{}.xex", std::process::id()));
        crate::paths::write_atomic(&p, &xex).unwrap();
        assert_eq!(super::xenia_title_id(&p).as_deref(), Some("4D5307E6"));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn ryujinx_saves_found_by_program_id() {
        let root = std::env::temp_dir().join(format!("borne-ryu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (dir, id, kind) in [
            ("0000000000000001", 0x0100000000010000u64, 1u8),
            ("0000000000000002", 0x01007EF00011E000, 1),
            ("0000000000000003", 0x0100000000010000, 3),
        ] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
            let mut b = id.to_le_bytes().to_vec();
            b.resize(0x40, 0);
            b[0x20] = kind;
            crate::paths::write_atomic(root.join(dir).join("ExtraData0"), b).unwrap();
        }
        assert_eq!(super::ryujinx_save_dir(&root, 0x01007EF00011E000), Some(root.join("0000000000000002")));
        assert_eq!(super::ryujinx_save_dir(&root, 0x0100000000010000), Some(root.join("0000000000000001")));
        assert_eq!(super::ryujinx_save_dir(&root, 0x0100000000099000), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sfo_title_id() {
        // A minimal SFO with one key, TITLE_ID = CUSA00001.
        let mut sfo = b"\0PSF".to_vec();
        sfo.extend(1u32.to_le_bytes()); // version
        sfo.extend(36u32.to_le_bytes()); // key table
        sfo.extend(48u32.to_le_bytes()); // data table
        sfo.extend(1u32.to_le_bytes()); // entries
        sfo.extend(0u16.to_le_bytes());
        sfo.extend(0x0204u16.to_le_bytes());
        sfo.extend(10u32.to_le_bytes());
        sfo.extend(12u32.to_le_bytes());
        sfo.extend(0u32.to_le_bytes());
        sfo.extend(b"TITLE_ID\0\0\0\0");
        sfo.extend(b"CUSA00001\0\0\0");
        assert_eq!(super::sfo_value(&sfo, "TITLE_ID").as_deref(), Some("CUSA00001"));
        assert_eq!(super::sfo_value(&sfo, "TITLE"), None);
    }

    #[test]
    fn ps3_serials() {
        assert_eq!(ps3_serial(Path::new("/g/Demon's Souls [BLES00932]/PS3_GAME")).as_deref(), Some("BLES00932"));
        assert_eq!(ps3_serial(Path::new("/g/Game.iso")), None);
        assert_eq!(ps3_serial(Path::new("/g/Pokémon Ü [BCES01234].iso")).as_deref(), Some("BCES01234"));
    }

    #[test]
    fn switch_title_ids_and_save_folders() {
        assert_eq!(title_id(Path::new("/g/Zelda TotK [0100F2C0115B6000][v0].nsp")).as_deref(), Some("0100F2C0115B6000"));
        assert_eq!(title_id(Path::new("/g/Game.nsp")), None);
        let d = std::env::temp_dir().join(format!("borne-sw-{}", std::process::id()));
        let users = d.join("nand/user/save/0000000000000000");
        std::fs::create_dir_all(users.join("00000000000000000000000000000000")).unwrap();
        std::fs::create_dir_all(users.join("ABCDEF0123456789ABCDEF0123456789/0100F2C0115B6000")).unwrap();
        crate::paths::write_atomic(users.join("ABCDEF0123456789ABCDEF0123456789/0100F2C0115B6000/save.bin"), b"x").unwrap();
        let dir = switch_save_dir(&d, "0100F2C0115B6000").unwrap();
        assert!(dir.ends_with("ABCDEF0123456789ABCDEF0123456789/0100F2C0115B6000"));
        let it = Item { kind: "saves", local: dir.clone(), remote_name: "x.zip".into(), folder: true };
        assert!(hash(&it).is_some());
        let z = zip::ZipArchive::new(std::io::Cursor::new(zip_dir(&dir).unwrap())).unwrap();
        assert_eq!(z.file_names().map(|n| n.unwrap().into_owned()).collect::<Vec<_>>(), vec!["save.bin"]);
        let _ = std::fs::remove_dir_all(d);
    }
}
