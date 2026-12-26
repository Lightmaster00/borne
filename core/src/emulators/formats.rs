//! Games that need preparing: PS Vita (content, packages, licences), 3DS (CIA, encryption),
//! Switch (base, updates, unpacking), Wii U disc keys.

use super::*;

/// The folder of a PS Vita game dumped as files (the one holding sce_sys/param.sfo), when the
/// file Borne picked is one of them: looked for above the file, then below its folder. None for
/// a .vpk or .zip, given as they are.
pub(super) fn vita_content(rom: &Path) -> Option<PathBuf> {
    let ext = rom.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if rom.is_file() && ext == "vpk" {
        return None;
    }
    // A .zip with the game at its root goes as it is; another one (NoNpDrm's app/<TITLE ID>/…, a
    // folder inside) is extracted once next to it, and its game folder given.
    if rom.is_file() && ext == "zip" {
        let at_root =
            std::fs::File::open(rom).ok().and_then(|f| zip::ZipArchive::new(f).ok()).map(|mut z| z.by_name("sce_sys/param.sfo").is_ok());
        if at_root != Some(false) {
            return None;
        }
        let out = rom.with_extension("");
        if !out.is_dir() {
            let tmp = rom.with_extension("extracting");
            let _ = std::fs::remove_dir_all(&tmp);
            let ok = std::fs::File::open(rom)
                .ok()
                .and_then(|f| zip::ZipArchive::new(f).ok())
                .map(|mut z| z.extract(&tmp).is_ok())
                .unwrap_or(false);
            if !ok || std::fs::rename(&tmp, &out).is_err() {
                let _ = std::fs::remove_dir_all(&tmp);
                return None;
            }
        }
        return if out.join("sce_sys/param.sfo").is_file() { Some(out) } else { vita_content(&out) };
    }
    let has = |d: &Path| d.join("sce_sys/param.sfo").is_file();
    if rom.is_dir() && has(rom) {
        return None;
    }
    let start = if rom.is_dir() { rom } else { rom.parent()? };
    if let Some(d) = start.ancestors().take(4).find(|d| has(d)) {
        return Some(d.to_path_buf());
    }
    let mut stack = vec![(start.to_path_buf(), 0)];
    while let Some((d, depth)) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                if has(&p) {
                    return Some(p);
                }
                if depth < 3 {
                    stack.push((p, depth + 1));
                }
            }
        }
    }
    None
}

/// A zip holding a PS Vita .pkg (as the store sells games): the .pkg entry, the title ID in its
/// header (content ID "EP1024-PCSB01061_00-…"), and a license (zRIF) found beside it in the zip.
pub(super) fn vita_pkg_of(zip_path: &Path) -> Option<(String, String, Option<String>)> {
    if !zip_path.extension().map(|e| e.eq_ignore_ascii_case("zip")).unwrap_or(false) {
        return None;
    }
    let f = std::fs::File::open(zip_path).ok()?;
    let mut z = zip::ZipArchive::new(f).ok()?;
    let names: Vec<String> = z.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).collect();
    if names.iter().any(|n| n.ends_with("sce_sys/param.sfo")) {
        return None; // a dumped game: installed by Vita3K as it is
    }
    let pkg = names.iter().find(|n| n.to_lowercase().ends_with(".pkg"))?.clone();
    let mut head = [0u8; 0x60];
    std::io::Read::read_exact(&mut z.by_name(&pkg).ok()?, &mut head).ok()?;
    if &head[..4] != b"\x7fPKG" {
        return None;
    }
    let content = String::from_utf8_lossy(&head[0x30..0x54]).to_string();
    let tid = content.get(7..16)?.to_string();
    if !(tid.len() == 9 && tid.chars().all(|c| c.is_ascii_alphanumeric())) {
        return None;
    }
    // A zRIF: base64 starting "KO5i", in a small text file of the zip (or the .zrif one).
    let mut zrif = None;
    for n in names.iter().filter(|n| {
        let l = n.to_lowercase();
        [".zrif", ".txt", ".tsv", ".json", ".nfo"].iter().any(|e| l.ends_with(e))
    }) {
        let Ok(mut e) = z.by_name(n) else { continue };
        if e.size() > 1 << 20 {
            continue;
        }
        let mut text = String::new();
        if std::io::Read::read_to_string(&mut e, &mut text).is_err() {
            continue;
        }
        zrif = text
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '='))
            .find(|w| w.starts_with("KO5i") && w.len() >= 40)
            .map(String::from);
        if zrif.is_some() {
            break;
        }
    }
    Some((pkg, tid, zrif))
}

/// A zip of a PS Vita game to extract (any zip but one holding a store .pkg): Vita3K's own zip
/// reader fails on large ones and on zips whose central directory is missing or past 4 GB,
/// which Borne's readers (or the system's) still extract.
pub(super) fn vita_zip_to_extract(rom: &Path) -> bool {
    rom.is_file() && rom.extension().map(|e| e.eq_ignore_ascii_case("zip")).unwrap_or(false) && vita_pkg_of(rom).is_none()
}

/// Extracts a dumped PS Vita game's zip next to it, then keeps the folder only: the game's
/// file becomes its param.sfo (the folder holding it is what Vita3K installs).
pub(super) fn vita_extract(app: &Shared, rom_id: i64, zip_path: &Path) -> Result<(), String> {
    let out = zip_path.with_extension("");
    let tmp = zip_path.with_extension("extracting");
    let _ = std::fs::remove_dir_all(&tmp);
    let flag = std::sync::atomic::AtomicBool::new(false);
    let started = Instant::now();
    let mut strict = true;
    if let Err(e) = crate::downloads::extract_zip(zip_path, &tmp, &flag) {
        strict = false;
        // The built-in reader refused it (no central directory): the system's tools read the
        // zip entry by entry.
        app.db.log("play", &format!("{}: {e}; trying the system's tools", zip_path.display()));
        let _ = std::fs::remove_dir_all(&tmp);
        if let Err(x) = crate::downloads::extract_external(zip_path, &tmp, &e) {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(format!("the PS Vita game could not be extracted: {x}"));
        }
    }
    let _ = std::fs::remove_dir_all(&out);
    std::fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
    let game = vita_content(&out.join("x")).or_else(|| out.join("sce_sys/param.sfo").is_file().then(|| out.clone()));
    let Some(game) = game else {
        return Err("no PS Vita game (sce_sys/param.sfo) in this zip".into());
    };
    // The zip goes once read whole and checked; one read by the system's tools (damaged) stays,
    // in case a file came out short.
    if strict {
        let _ = std::fs::remove_file(zip_path);
    }
    if let Some(g) = app.db.game(rom_id) {
        let dir = g.local_dir.clone().unwrap_or_else(|| out.to_string_lossy().into_owned());
        let size = crate::downloads::dir_size(Path::new(&dir)) as i64;
        app.db.set_local(rom_id, &dir, &game.join("sce_sys/param.sfo").to_string_lossy(), size);
    }
    app.db.log("play", &format!("{}: extracted in {:.0} s", zip_path.display(), started.elapsed().as_secs_f64()));
    Ok(())
}

/// The installed folder of a PS Vita .pkg game (`ux0/app/<ID>`), installed first with its zRIF
/// (`--pkg … --zrif …`). None for another kind of file.
pub(super) fn vita_pkg_installed(app: &Shared, found: &Found, rom: &Path) -> Result<Option<PathBuf>, String> {
    let Some((entry, tid, zrif)) = vita_pkg_of(rom) else { return Ok(None) };
    let profile = app.active_profile().map(|p| p.id).unwrap_or_else(|| "default".into());
    let installed = data_dir(app, &profile, "vita3k").join("ux0/app").join(&tid);
    if installed.join("sce_sys/param.sfo").is_file() {
        return Ok(Some(installed));
    }
    let Some(zrif) = zrif else {
        return Err("this PS Vita game is a .pkg without its license (zRIF): Vita3K cannot install it. Put on RomM a zip of the dumped game (NoNpDrm) or a .vpk, or add its zRIF in a text file inside the zip".into());
    };
    let Found::Program(exe) = found else { return Ok(None) };
    // The .pkg out of the zip, beside it, for the installation only.
    let pkg = rom.with_extension("pkg");
    let r = (|| {
        let f = std::fs::File::open(rom).map_err(|e| e.to_string())?;
        let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
        let mut src = z.by_name(&entry).map_err(|e| e.to_string())?;
        let mut out = std::fs::File::create(&pkg).map_err(|e| e.to_string())?;
        std::io::copy(&mut src, &mut out).map_err(|e| format!("the .pkg could not be taken out of the zip: {e}"))?;
        app.db.log("play", &format!("Vita3K: installing {tid} from its .pkg"));
        let out = Command::new(exe)
            .arg("--pkg")
            .arg(&pkg)
            .args(["--zrif", &zrif, "--frontend", "sdl"])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("Vita3K could not start: {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
        crate::logfile::write("play", &format!("Vita3K --pkg: {}", text.lines().rev().take(15).collect::<Vec<_>>().join(" | ")));
        Ok::<(), String>(())
    })();
    let _ = std::fs::remove_file(&pkg);
    r?;
    if installed.join("sce_sys/param.sfo").is_file() {
        Ok(Some(installed))
    } else {
        Err("Vita3K could not install this .pkg with its license (zRIF): its log is in the diagnostic report".into())
    }
}

/// A PS Vita game's title ID (PCSE00001…), from the param.sfo of its .vpk (a zip), when Vita3K
/// has it installed already (`ux0/app/<ID>` in its file system).
pub(super) fn vita_installed(data: &Path, vpk: &Path) -> Option<String> {
    vita_title_id(vpk).filter(|tid| data.join("ux0/app").join(tid).is_dir())
}

/// A PS Vita game's title ID, from the param.sfo of its .vpk (a zip) or of its folder.
pub fn vita_title_id(rom: &Path) -> Option<String> {
    let dir = vita_content(rom);
    let vpk = dir.as_deref().unwrap_or(rom);
    let sfo = if vpk.is_dir() {
        std::fs::read(vpk.join("sce_sys/param.sfo")).ok()?
    } else {
        let f = std::fs::File::open(vpk).ok()?;
        let mut z = zip::ZipArchive::new(f).ok()?;
        let mut sfo = Vec::new();
        std::io::Read::read_to_end(&mut z.by_name("sce_sys/param.sfo").ok()?, &mut sfo).ok()?;
        sfo
    };
    let tid = crate::savesync::sfo_value(&sfo, "TITLE_ID")?;
    let ok = tid.len() == 9 && tid.chars().all(|c| c.is_ascii_alphanumeric());
    ok.then_some(tid)
}

/// The title ID of a CIA, read from its TMD (CIA header, then certificate chain and ticket,
/// each aligned to 64 bytes; the TMD's signature block, then the ID at 0x4C past it).
pub(super) fn cia_title_id(path: &Path) -> Option<u64> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = [0u8; 0x20];
    f.read_exact(&mut h).ok()?;
    let le = |o: usize| u32::from_le_bytes(h[o..o + 4].try_into().unwrap()) as u64;
    let align = |n: u64| n.div_ceil(64) * 64;
    let tmd = align(le(0)) + align(le(8)) + align(le(0x0c));
    f.seek(SeekFrom::Start(tmd)).ok()?;
    let mut t = [0u8; 4];
    f.read_exact(&mut t).ok()?;
    let sig = match u32::from_be_bytes(t) {
        0x10000 | 0x10003 => 0x200 + 0x3c,
        0x10001 | 0x10004 => 0x100 + 0x3c,
        0x10002 | 0x10005 => 0x3c + 0x40,
        _ => return None,
    };
    f.seek(SeekFrom::Start(tmd + 4 + sig + 0x4c)).ok()?;
    let mut id = [0u8; 8];
    f.read_exact(&mut id).ok()?;
    Some(u64::from_be_bytes(id))
}

/// The installed program of a CIA in Azahar's SD card, installed first if it is not there yet
/// (`azahar -i`, which prints its result and quits). Its largest content is the game.
pub(super) fn cia_installed(app: &Shared, profile: &str, found: &Found, cia: &Path) -> Result<PathBuf, String> {
    let tid = cia_title_id(cia).ok_or("the .cia file is not readable")?;
    let content = data_dir(app, profile, "azahar")
        .join("sdmc/Nintendo 3DS/00000000000000000000000000000000/00000000000000000000000000000000/title")
        .join(format!("{:08x}", tid >> 32))
        .join(format!("{:08x}", tid & 0xffff_ffff))
        .join("content");
    let largest = || {
        std::fs::read_dir(&content)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().map(|x| x.eq_ignore_ascii_case("app")).unwrap_or(false))
            .max_by_key(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
    };
    if let Some(app_file) = largest() {
        return Ok(app_file);
    }
    app.db.log("play", &format!("installing {} into Azahar", cia.display()));
    let mut cmd = match found {
        Found::Program(exe) => Command::new(exe),
        Found::Flatpak(id) => {
            let mut c = Command::new("flatpak");
            c.arg("run");
            if let Some(dir) = cia.parent() {
                c.arg(format!("--filesystem={}:ro", dir.to_string_lossy()));
            }
            c.arg(format!("--filesystem={}", app.paths.profiles().to_string_lossy())).arg(id);
            c
        }
    };
    cmd.arg("-i").arg(cia).env("APPIMAGE_EXTRACT_AND_RUN", "1").envs(xdg_env(app, profile, "azahar"));
    let mut cmd = through_host(cmd);
    let out = cmd.stdin(Stdio::null()).output().map_err(|e| format!("Azahar could not start: {e}"))?;
    let said = String::from_utf8_lossy(&out.stdout);
    let said = said.lines().rev().find(|l| l.contains("CIA")).unwrap_or("").trim().to_string();
    largest().ok_or_else(|| {
        if said.contains("encrypted") {
            "the game file is encrypted: the emulator needs a decrypted copy".to_string()
        } else {
            format!("Azahar could not install the game: {}", if said.is_empty() { "no answer".into() } else { said })
        }
    })
}

/// A Switch package that holds an update or a DLC is not the game: the base game beside it is
/// started instead (an emulator given an update says "missing a program-type NCA"); with none
/// beside it, the player is told what is missing.
pub(super) fn switch_base(rom: &Path) -> Result<PathBuf, String> {
    let is_pkg = |p: &Path| p.extension().map(|e| e.eq_ignore_ascii_case("nsp") || e.eq_ignore_ascii_case("nsz")).unwrap_or(false);
    if !is_pkg(rom) {
        return Ok(rom.to_path_buf());
    }
    let kind = crate::downloads::switch_kind(rom);
    if kind.is_none() || kind == Some("base") {
        return Ok(rom.to_path_buf());
    }
    if let Some(dir) = rom.parent() {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p != rom && is_pkg(&p) && crate::downloads::switch_kind(&p) == Some("base") {
                    return Ok(p);
                }
            }
        }
    }
    Err(if kind == Some("update") {
        "this file is an update of the game, not the game: add the base game to this game on RomM".to_string()
    } else {
        "this file is a DLC of the game, not the game: add the base game to this game on RomM".to_string()
    })
}

/// A note on a downloaded game's file, shown on its page: a 3DS dump said encrypted (Azahar
/// cannot play it) or decrypted.
pub fn file_note(g: &crate::db::GameRow) -> Option<Value> {
    if g.local_state != "local" {
        return None;
    }
    let rom = PathBuf::from(g.local_main.as_deref()?);
    if g.platform_slug == "psvita" {
        return vita_license_note(&rom);
    }
    if g.platform_slug != "3ds" {
        return None;
    }
    let ext = rom.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !["3ds", "cci", "cxi"].contains(&ext.as_str()) {
        return None;
    }
    Some(if n3ds_encrypted(&rom) {
        json!({ "ok": false, "text": "this copy is encrypted: Azahar cannot play it. Put a decrypted copy of the game on RomM" })
    } else {
        json!({ "ok": true, "text": "decrypted copy: Azahar can play it" })
    })
}

/// What a PS Vita game folder (its `sce_sys/param.sfo` given) says of itself: a game dumped from a
/// console keeps its executable encrypted and needs its license (`sce_sys/package/work.bin`, a
/// NoNpDrm dump) for Vita3K to open it; a fully decrypted executable (an ELF) needs none. A raw
/// dump without its license cannot be played: said on the game's page rather than left to fail.
pub(super) fn vita_license_note(param_sfo: &Path) -> Option<Value> {
    use std::io::Read;
    let root = param_sfo.parent()?.parent()?;
    if !param_sfo.ends_with("sce_sys/param.sfo") || !root.is_dir() {
        return None;
    }
    let mut magic = [0u8; 4];
    let eboot = std::fs::File::open(root.join("eboot.bin")).and_then(|mut f| f.read_exact(&mut magic));
    if eboot.is_ok() && &magic == b"\x7fELF" {
        return Some(json!({ "ok": true, "text": "decrypted game: Vita3K can play it" }));
    }
    Some(if root.join("sce_sys/package/work.bin").is_file() {
        json!({ "ok": true, "text": "the game's license (work.bin) is there: Vita3K can play it" })
    } else {
        json!({ "ok": false, "text": "this dump has no license (sce_sys/package/work.bin): Vita3K cannot open it. Put on RomM a NoNpDrm dump with its work.bin, or the .pkg with its zRIF key" })
    })
}

/// Whether a 3DS game file (.3ds/.cci: an NCSD image; .cxi: an NCCH) is encrypted: its first
/// partition's NCCH header lacks the NoCrypto flag (bit 2 of flags[7], at 0x18F).
pub(super) fn n3ds_encrypted(rom: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let ext = rom.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !["3ds", "cci", "cxi"].contains(&ext.as_str()) {
        return false;
    }
    let Ok(mut f) = std::fs::File::open(rom) else { return false };
    let mut head = [0u8; 0x200];
    if f.read_exact(&mut head).is_err() {
        return false;
    }
    let ncch = match &head[0x100..0x104] {
        b"NCSD" => u32::from_le_bytes(head[0x120..0x124].try_into().unwrap()) as u64 * 0x200,
        b"NCCH" => 0,
        _ => return false,
    };
    let mut h = [0u8; 0x200];
    if f.seek(SeekFrom::Start(ncch)).is_err() || f.read_exact(&mut h).is_err() || &h[0x100..0x104] != b"NCCH" {
        return false;
    }
    h[0x18F] & 0x04 == 0
}

/// A Wii U disc image (.wud, .wux) comes with its disc key beside it (a 16-byte .key file): Cemu
/// reads disc keys from its keys.txt only, where the key is added (once).
pub(super) fn cemu_disc_keys(data: &Path, rom: &Path) {
    let disc = rom.extension().map(|e| e.eq_ignore_ascii_case("wud") || e.eq_ignore_ascii_case("wux")).unwrap_or(false);
    let Some(dir) = rom.parent().filter(|_| disc) else { return };
    let keys = data.join("keys.txt");
    let mut text = std::fs::read_to_string(&keys).unwrap_or_default();
    let before = text.len();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if !path.extension().map(|x| x.eq_ignore_ascii_case("key")).unwrap_or(false) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        // Raw 16 bytes, or already written as 32 hex digits.
        let hex = if bytes.len() == 16 {
            bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
        } else {
            let t = String::from_utf8_lossy(&bytes).trim().to_lowercase();
            if t.len() == 32 && t.chars().all(|c| c.is_ascii_hexdigit()) {
                t
            } else {
                continue;
            }
        };
        if !text.to_lowercase().contains(&hex) {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&format!("{hex} # {}\n", rom.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()));
        }
    }
    if text.len() != before {
        let _ = std::fs::create_dir_all(data);
        let _ = crate::paths::write_atomic(&keys, text);
    }
}

/// The folders holding a Switch game's update and DLC packages: its own folder and those below it
/// (RomM's update/ and dlc/), and the folders of the updates and DLC RomM keeps as games of their
/// own in the game's group (linked through the virtual mount, or downloaded).
pub(super) fn switch_content_dirs(app: &Shared, rom_id: i64, rom: &Path) -> Vec<PathBuf> {
    switch_content_dirs_raw(app, rom_id, rom).iter().map(|d| switch_unpacked_dir(app, d)).collect()
}

/// Where the .nsp unpacked from the .nsz of a folder Borne cannot write (a game played from
/// RomM through the mount) are kept.
pub(super) fn nsp_cache(app: &Shared, dir: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    dir.hash(&mut h);
    app.paths.root.join("cache").join("nsp").join(format!("{:016x}", h.finish()))
}

pub(super) fn in_library(app: &Shared, p: &Path) -> bool {
    p.starts_with(app.paths.library())
}

pub(super) fn top_nsz(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().map(|e| e.eq_ignore_ascii_case("nsz")).unwrap_or(false))
        .collect()
}

/// A folder of packages as the emulator gets it: one Borne cannot write is given as its
/// unpacked copy once there is one.
pub(super) fn switch_unpacked_dir(app: &Shared, dir: &Path) -> PathBuf {
    let cache = nsp_cache(app, dir);
    if !in_library(app, dir) && cache.is_dir() && !top_nsz(dir).is_empty() {
        cache
    } else {
        dir.to_path_buf()
    }
}

/// The game's package as the emulator gets it (its .nsp, for an .nsz played from RomM).
pub(super) fn switch_unpacked(app: &Shared, rom: &Path) -> PathBuf {
    let is_nsz = rom.extension().map(|e| e.eq_ignore_ascii_case("nsz")).unwrap_or(false);
    let Some(dir) = rom.parent().filter(|_| is_nsz) else { return rom.to_path_buf() };
    let nsp = nsp_cache(app, dir).join(Path::new(rom.file_name().unwrap_or_default()).with_extension("nsp"));
    if nsp.is_file() {
        nsp
    } else {
        rom.to_path_buf()
    }
}

/// Whether a Switch game or its update/DLC folders still hold .nsz packages to unpack.
pub(super) fn switch_needs_unpack(app: &Shared, rom: &Path, dirs: &[PathBuf]) -> bool {
    let mut all: Vec<PathBuf> = dirs.to_vec();
    if let Some(d) = rom.parent() {
        all.push(d.to_path_buf());
    }
    all.iter().any(|d| {
        if in_library(app, d) {
            !crate::nsz::found(d).is_empty()
        } else {
            let cache = nsp_cache(app, d);
            top_nsz(d).iter().any(|z| !cache.join(Path::new(z.file_name().unwrap_or_default()).with_extension("nsp")).is_file())
        }
    })
}

/// Unpacks a Switch game's .nsz packages: in place for downloaded games (their file in the
/// library updated), into the cache for those played from RomM.
pub(super) fn switch_unpack(app: &Shared, rom: &Path, dirs: &[PathBuf]) -> Result<(), String> {
    let flag = std::sync::atomic::AtomicBool::new(false);
    let mut all: Vec<PathBuf> = vec![];
    if let Some(d) = rom.parent() {
        all.push(d.to_path_buf());
    }
    all.extend(dirs.iter().cloned());
    let mut seen: Vec<PathBuf> = vec![];
    for d in all {
        if seen.iter().any(|s| d.starts_with(s)) {
            continue;
        }
        let started = std::time::Instant::now();
        if in_library(app, &d) {
            for (from, to) in crate::nsz::unpack_in_place(&d, &flag)? {
                app.db
                    .log("play", &format!("{}: unpacked to {} in {:.0} s", from.display(), to.display(), started.elapsed().as_secs_f64()));
                // The game whose file it was (this one, or its update or DLC) now has the .nsp.
                for (id, dir, main, _) in app.db.local_games() {
                    if Path::new(&main) == from {
                        let size = crate::downloads::dir_size(Path::new(&dir)) as i64;
                        app.db.set_local(id, &dir, &to.to_string_lossy(), size);
                    }
                }
            }
            seen.push(d);
        } else {
            crate::nsz::unpack_into(&d, &nsp_cache(app, &d), &flag)?;
            app.db.log("play", &format!("{}: unpacked into the cache in {:.0} s", d.display(), started.elapsed().as_secs_f64()));
        }
    }
    Ok(())
}

pub(super) fn switch_content_dirs_raw(app: &Shared, rom_id: i64, rom: &Path) -> Vec<PathBuf> {
    let is_pkg = |p: &Path| p.extension().map(|e| ["nsp", "nsz", "xci", "xcz"].iter().any(|x| e.eq_ignore_ascii_case(x))).unwrap_or(false);
    let holds_extra = |dir: &Path| {
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).any(|p| {
            p != rom
                && is_pkg(&p)
                && crate::downloads::switch_kind(&p).map(|k| k != "base").unwrap_or_else(|| crate::downloads::is_extra(&p))
        })
    };
    let mut dirs: Vec<PathBuf> = vec![];
    let add = |d: PathBuf, dirs: &mut Vec<PathBuf>| {
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    };
    if let Some(top) = rom.parent() {
        let mut stack = vec![(top.to_path_buf(), 0)];
        while let Some((d, depth)) = stack.pop() {
            if holds_extra(&d) {
                add(d.clone(), &mut dirs);
            }
            if depth < 2 {
                for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                    if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                        stack.push((e.path(), depth + 1));
                    }
                }
            }
        }
    }
    let group = app.db.game(rom_id).map(|g| g.group_key).unwrap_or_default();
    for g in app.db.group(&group) {
        if g.rom_id == rom_id || !crate::library::is_extra(&g) {
            continue;
        }
        let file = match (&g.local_main, g.local_state.as_str()) {
            (Some(m), "local") => Some(PathBuf::from(m)),
            _ => crate::stream::link(app, g.rom_id).ok(),
        };
        if let Some(d) = file.as_deref().and_then(Path::parent) {
            add(d.to_path_buf(), &mut dirs);
        }
    }
    dirs
}

/// A Switch update or DLC chosen as the game's version: the group's base game is played instead.
pub(super) fn switch_base_version(app: &Shared, rom_id: i64) -> i64 {
    let Some(g) = app.db.game(rom_id) else { return rom_id };
    if g.platform_slug != "switch" || !crate::library::is_extra(&g) {
        return rom_id;
    }
    app.db
        .group(&g.group_key)
        .into_iter()
        .filter(|x| !crate::library::is_extra(x))
        .max_by_key(|x| (x.local_state == "local" || x.linked, -x.rom_id))
        .map(|x| x.rom_id)
        .unwrap_or(rom_id)
}
