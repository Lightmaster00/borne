//! Game downloads: persistent queue, resume (Range), verification
//! (size + SHA-1), safe archive extraction, atomic install.
//!
//!   library/.staging/<rom_id>/…        files in progress (.part), kept for resuming
//!   library/<platform>/<rom_id>/…      installed game, moved in one go once complete
//!
//! A final file never exists half-written (NFR-03).

use crate::romm::{RomDetail, RomFile};
use crate::state::Shared;
use std::io::{BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// "Main" file extensions in order of preference, to choose what to launch.
const MAIN_EXT: &[&str] = &[
    // Wii U first: a folder dump's game files include .bin data, its program is the .rpx.
    "wua", "wud", "wux", "rpx", "m3u", "cue", "gdi", "cdi", "chd", "iso", "rvz", "gcz", "wbfs", "ciso", "nsp", "xci", "nes", "fds", "md",
    "gen", "smd", "bin", "sfc", "smc", "gb", "gbc", "gba", "n64", "z64", "v64", "nds", "3ds", "cci", "cxi", "gg", "sms", "32x", "pce",
    "ws", "wsc", "ngp", "ngc", "a26", "lnx", "vb", "cso", "pbp", "a78", "j64", "col", "rom", "mx1", "mx2", "vec", "min", "cia", "vpk",
    // Home computers and the consoles added in 1.16: disks and tapes first, programs after.
    "hdf", "lha", "adf", "ipf", "st", "msa", "stx", "d64", "t64", "crt", "prg", "dsk", "cdt", "tzx", "tap", "z80", "sna", "p", "atr", "xex",
    "a52", "car", "cas", "int", "sg", "sc", "tic", "arduboy", "hex", "mgw", "sv", "bs", "chf",
];
/// The size of a folder's files (links not followed).
pub fn dir_size(dir: &Path) -> u64 {
    walk_size(dir)
}

/// Consoles whose games are archives by nature (arcade sets read zipped by MAME and FinalBurn):
/// kept as they are. Every other console's zip or 7z is extracted, as the standalone emulators
/// (Azahar, Eden, Dolphin…) do not read archives.
pub fn keeps_archive(platform: &str, archive: &Path) -> bool {
    match platform {
        "arcade" | "neogeo" | "neogeoaes" | "neogeomvs" | "cps1" | "cps2" | "cps3" | "mame" | "fbneo" | "naomi" | "atomiswave" => true,
        // DOSBox Pure plays a DOS game from its zip, as it was put together.
        "dos" => archive.extension().map(|e| e.eq_ignore_ascii_case("zip")).unwrap_or(false),
        // PS Vita: a .zip stays as it was downloaded. At launch Vita3K gets it as it is when the
        // game is at its root, else it is extracted once next to it (see `vita_content`); never
        // deleted and downloaded again.
        "psvita" => archive.extension().map(|e| e.eq_ignore_ascii_case("zip")).unwrap_or(false),
        _ => false,
    }
}

/// An archive Borne extracts (zip, 7z).
pub fn extractable(path: &Path) -> bool {
    path.extension().map(|e| ["zip", "7z", "rar"].iter().any(|x| e.eq_ignore_ascii_case(x))).unwrap_or(false)
}

/// A RAR archive, by the system's own tools (no RAR decoder may be bundled): bsdtar (libarchive,
/// on macOS and most Linux systems), else unrar, else 7z. None of them writes outside the folder
/// by default; links they made are removed all the same.
fn extract_rar(archive: &Path, out: &Path) -> Result<(), String> {
    extract_external(archive, out, "no tool to open RAR archives (bsdtar, unrar or 7z) on this system")
}

/// An archive by the system's own tools (bsdtar, unrar, 7z, unzip): for RAR, and for the zips the
/// built-in reader does not take (some large or unusual ones).
pub fn extract_external(archive: &Path, out: &Path, none: &str) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let o = out.to_string_lossy().into_owned();
    let a = archive.to_string_lossy().into_owned();
    let rar = archive.extension().map(|e| e.eq_ignore_ascii_case("rar")).unwrap_or(false);
    let tries: Vec<(&str, Vec<String>)> = vec![
        ("bsdtar", vec!["-xf".into(), a.clone(), "-C".into(), o.clone()]),
        (
            if rar { "unrar" } else { "unzip" },
            if rar {
                vec!["x".into(), "-o+".into(), "-idq".into(), a.clone(), format!("{o}/")]
            } else {
                vec!["-o".into(), "-q".into(), a.clone(), "-d".into(), o.clone()]
            },
        ),
        ("7z", vec!["x".into(), "-y".into(), format!("-o{o}"), a.clone()]),
    ];
    let mut last = none.to_string();
    for (tool, args) in tries {
        match std::process::Command::new(tool).args(&args).stdin(std::process::Stdio::null()).output() {
            Ok(r) if r.status.success() => {
                let mut stack = vec![out.to_path_buf()];
                let mut files = 0;
                while let Some(d) = stack.pop() {
                    for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                        match e.file_type() {
                            Ok(t) if t.is_symlink() => {
                                let _ = std::fs::remove_file(e.path());
                            }
                            Ok(t) if t.is_dir() => stack.push(e.path()),
                            _ => files += 1,
                        }
                    }
                }
                // A damaged archive can be "extracted" into nothing (bsdtar reading a zip whose
                // end is missing): not a success.
                if files > 0 {
                    return Ok(());
                }
                last = none.to_string();
            }
            Ok(r) => last = format!("the archive could not be extracted: {}", String::from_utf8_lossy(&r.stderr).trim()),
            Err(_) => continue,
        }
    }
    Err(last)
}

/// The cause of a failed download, one value per row of the diagnostics' table: the interface
/// explains it and proposes the action that fits, without reading the error's text.
pub fn error_kind(msg: &str) -> &'static str {
    if msg.starts_with("not enough disk space") {
        "disk_space"
    } else if msg.starts_with("RomM server unreachable") {
        "server_unreachable"
    } else if msg.contains("wrong size for") || msg.contains("(SHA-1 mismatch twice)") || msg.starts_with("corrupted file in the archive:")
    {
        // The file received is damaged or differs from the one RomM lists.
        "bad_file"
    } else if msg.contains("the zip on RomM is incomplete") || msg.contains("is not a zip archive") {
        // The file on RomM itself is damaged: only re-uploading it there helps.
        "server_file_bad"
    } else if msg.starts_with("RomM cannot find ") {
        // Listed by RomM, no longer where it was scanned: found again by a scan there.
        "server_file_missing"
    } else if msg.starts_with("transfer interrupted") {
        "interrupted"
    } else {
        "internal"
    }
}

enum Outcome {
    Done,
    Cancelled,
}

pub fn spawn_worker(app: Shared) {
    std::thread::Builder::new()
        .name("borne-downloads".into())
        .spawn(move || loop {
            match app.db.next_queued_download() {
                Some((id, rom_id)) => {
                    // A panic in one download (an unexpected archive, a damaged file…) must not end
                    // this thread: every later download would wait forever, the row "downloading".
                    if let Err(p) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&app, id, rom_id))) {
                        let what = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()));
                        failed_on_panic(&app, id, rom_id, &what.unwrap_or_default());
                    }
                }
                None => {
                    let (lock, cv) = &app.dl_wake;
                    let mut woken = lock.lock().unwrap_or_else(|e| e.into_inner());
                    while !*woken {
                        woken = cv.wait_timeout(woken, Duration::from_secs(30)).unwrap_or_else(|e| e.into_inner()).0;
                        if app.db.next_queued_download().is_some() {
                            break;
                        }
                    }
                    *woken = false;
                }
            }
        })
        .expect("download thread");
}

/// A download whose run panicked: marked failed (its partial files stay, a retry resumes them).
fn failed_on_panic(app: &Shared, id: i64, rom_id: i64, what: &str) {
    app.dl_cancel.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    app.dl_pause.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    let e = format!("the download stopped on an internal error ({what})");
    let (received, total) = app.db.download_progress(id);
    app.db.update_download(id, "failed", received, total, Some(&e));
    emit(app, id, rom_id, "failed", received, total, Some(&e), 0.0);
    app.db.log("download", &format!("game {rom_id}: {e}"));
    app.emit(serde_json::json!({ "type": "library" }));
}

pub fn enqueue(app: &Shared, rom_id: i64) -> Result<i64, String> {
    // Asked for itself: a kept copy, not a temporary one (the network route marks it after).
    crate::stream::clear_temporary(app, rom_id);
    let game = app.db.game(rom_id).ok_or("unknown game")?;
    if game.local_state == "local" {
        return Err("game already installed".into());
    }
    let id = app.db.enqueue_download(rom_id)?;
    emit(app, id, rom_id, "queued", 0, game.fs_size, None, 0.0);
    app.wake_downloads();
    Ok(id)
}

/// Several games at once (a selection in the Store, a collection). Refused as a whole when the
/// disk cannot hold them. Returns those put in the queue.
pub fn enqueue_all(app: &Shared, roms: &[i64]) -> Result<Vec<i64>, String> {
    let games: Vec<_> = roms.iter().filter_map(|id| app.db.game(*id)).filter(|g| g.local_state != "local" && !g.linked).collect();
    let needed: i64 = games.iter().map(|g| g.fs_size.max(0)).sum();
    if let Some(free) = crate::sys::free_space(&app.paths.library()) {
        if needed as u64 + SPARE > free {
            return Err("not enough room on the disk for all these games: choose fewer, or remove some".into());
        }
    }
    Ok(games.iter().filter(|g| enqueue(app, g.rom_id).is_ok()).map(|g| g.rom_id).collect())
}

/// Left free on the disk after a selection of games.
const SPARE: u64 = 1 << 30;

/// What the installed games take (Settings → Games & saves → Storage): the free space, and each
/// game's own, measured on the disk (a game unpacked takes more than its download).
pub fn storage(app: &Shared) -> serde_json::Value {
    let games: Vec<_> = app
        .db
        .local_games()
        .into_iter()
        .map(|(id, dir, _, _)| serde_json::json!({ "rom_id": id, "bytes": dir_size(Path::new(&dir)) }))
        .collect();
    let used: u64 = games.iter().filter_map(|g| g["bytes"].as_u64()).sum();
    serde_json::json!({ "free": crate::sys::free_space(&app.paths.library()), "used": used, "games": games })
}

/// Plays a game from the network where there is no virtual mount (macOS, Windows): a temporary
/// copy is downloaded. It is marked before the worker can finish it (so the cache limit applies to
/// it at once), and a download already asked for as a kept copy stays kept.
pub fn enqueue_temporary(app: &Shared, rom_id: i64) -> Result<i64, String> {
    let game = app.db.game(rom_id).ok_or("unknown game")?;
    if game.local_state == "local" {
        return Err("game already installed".into());
    }
    let kept = app.db.active_download(rom_id).is_some() && !crate::stream::is_temporary(app, rom_id);
    if !kept {
        crate::stream::mark_temporary(app, rom_id);
    }
    let id = app.db.enqueue_download(rom_id).inspect_err(|_| {
        if !kept {
            crate::stream::clear_temporary(app, rom_id);
        }
    })?;
    emit(app, id, rom_id, "queued", 0, game.fs_size, None, 0.0);
    app.wake_downloads();
    Ok(id)
}

pub fn cancel(app: &Shared, id: i64) -> bool {
    app.dl_pause.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    if let Some(flag) = app.dl_cancel.lock().unwrap_or_else(|e| e.into_inner()).get(&id) {
        flag.store(true, Ordering::SeqCst);
        return true;
    }
    let state = app.db.download_state(id);
    if matches!(state.as_deref(), Some("queued" | "failed" | "paused")) {
        // Nothing will resume it: its partial files go.
        if let Some(rom_id) = app.db.download_rom(id) {
            let _ = std::fs::remove_dir_all(app.paths.library().join(".staging").join(rom_id.to_string()));
        }
        app.db.update_download(id, "cancelled", 0, 0, None);
        app.emit(serde_json::json!({ "type": "download", "id": id, "state": "cancelled" }));
        app.emit(serde_json::json!({ "type": "library" }));
        return true;
    }
    false
}

/// Pauses a download: a running one stops and keeps its partial files, a queued one waits.
pub fn pause(app: &Shared, id: i64) -> bool {
    if let Some(flag) = app.dl_cancel.lock().unwrap_or_else(|e| e.into_inner()).get(&id) {
        app.dl_pause.lock().unwrap_or_else(|e| e.into_inner()).insert(id);
        flag.store(true, Ordering::SeqCst);
        return true;
    }
    if app.db.download_state(id).as_deref() == Some("queued") {
        let (received, total) = app.db.download_progress(id);
        app.db.update_download(id, "paused", received, total, None);
        app.emit(serde_json::json!({ "type": "download", "id": id, "state": "paused" }));
        app.emit(serde_json::json!({ "type": "library" }));
        return true;
    }
    false
}

/// Puts a paused (or failed) download back in the queue; it resumes where it stopped (Range).
pub fn resume(app: &Shared, id: i64) -> bool {
    if !matches!(app.db.download_state(id).as_deref(), Some("paused" | "failed")) {
        return false;
    }
    let (received, total) = app.db.download_progress(id);
    app.db.update_download(id, "queued", received, total, None);
    app.emit(serde_json::json!({ "type": "download", "id": id, "state": "queued" }));
    app.emit(serde_json::json!({ "type": "library" }));
    app.wake_downloads();
    true
}

#[allow(clippy::too_many_arguments)]
fn emit(app: &Shared, id: i64, rom_id: i64, state: &str, received: i64, total: i64, error: Option<&str>, speed: f64) {
    app.emit(serde_json::json!({
        "type": "download", "id": id, "rom_id": rom_id, "state": state,
        "received": received, "total": total, "error": error, "error_kind": error.map(error_kind), "speed": speed.round(),
    }));
}

/// Starts a failed download over from zero: its partial files go, so a file that came out wrong
/// is fetched again whole (the diagnostics' "retry from scratch", for a damaged file).
pub fn restart(app: &Shared, id: i64) -> bool {
    if app.db.download_state(id).as_deref() != Some("failed") {
        return false;
    }
    if let Some(rom_id) = app.db.download_rom(id) {
        let _ = std::fs::remove_dir_all(app.paths.library().join(".staging").join(rom_id.to_string()));
    }
    app.db.update_download(id, "queued", 0, 0, None);
    app.emit(serde_json::json!({ "type": "download", "id": id, "state": "queued" }));
    app.wake_downloads();
    true
}

/// A shareable text about a download: the game, its size, the cause, Borne's version and the
/// last log lines of this game. No token, no personal path (the data folder is folded away).
pub fn report(app: &Shared, id: i64) -> Result<String, String> {
    use std::fmt::Write as _;
    let d = app.db.downloads().into_iter().find(|d| d.id == id).ok_or("unknown download")?;
    let mut r = String::new();
    let _ = writeln!(r, "Borne download report");
    let _ = writeln!(r, "borne: {}", crate::update::VERSION);
    let _ = writeln!(r, "game: {} (rom {})", d.name, d.rom_id);
    let _ = writeln!(r, "size: {}/{} bytes", d.received, d.total);
    let _ = writeln!(r, "state: {}", d.state);
    if let Some(e) = &d.error {
        let _ = writeln!(r, "cause: {} ({e})", d.error_kind.clone().unwrap_or_else(|| error_kind(e).into()));
    }
    // The last lines of the log about this game, with Borne's own folders folded away.
    let fold = |s: String| -> String {
        let mut s = s;
        for root in [app.paths.root.to_string_lossy().into_owned(), app.paths.library().to_string_lossy().into_owned()] {
            if !root.is_empty() {
                s = s.replace(&root, "<borne>");
            }
        }
        s
    };
    let lines: Vec<String> = app
        .db
        .logs_of_kind("download", 40)
        .into_iter()
        .map(|(_, m)| m)
        .filter(|m| m.contains(&format!("game {}", d.rom_id)) || m.contains(&d.name))
        .take(12)
        .map(fold)
        .collect();
    if !lines.is_empty() {
        let _ = writeln!(r, "log:");
        for l in &lines {
            let _ = writeln!(r, "  {l}");
        }
    }
    Ok(r)
}

fn run(app: &Shared, id: i64, rom_id: i64) {
    let flag = Arc::new(AtomicBool::new(false));
    app.dl_cancel.lock().unwrap_or_else(|e| e.into_inner()).insert(id, flag.clone());
    let result = download(app, id, rom_id, &flag);
    app.dl_cancel.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    let staging = app.paths.library().join(".staging").join(rom_id.to_string());
    match result {
        Ok(Outcome::Done) => {
            let _ = std::fs::remove_dir_all(&staging);
            if crate::stream::is_temporary(app, rom_id) {
                crate::stream::mark_temporary(app, rom_id);
                crate::stream::evict_temporary(app, rom_id);
            }
            // Started now if it was the game waiting for its file.
            crate::emulators::play_waiting(app, Some(rom_id));
        }
        Ok(Outcome::Cancelled) if app.dl_pause.lock().unwrap_or_else(|e| e.into_inner()).remove(&id) => {
            // Paused: the partial files stay for resuming.
            let (received, total) = app.db.download_progress(id);
            app.db.update_download(id, "paused", received, total, None);
            emit(app, id, rom_id, "paused", received, total, None, 0.0);
            app.db.log("download", &format!("game {rom_id}: paused"));
        }
        Ok(Outcome::Cancelled) => {
            let _ = std::fs::remove_dir_all(&staging);
            app.db.update_download(id, "cancelled", 0, 0, None);
            emit(app, id, rom_id, "cancelled", 0, 0, None, 0.0);
            app.db.log("download", &format!("game {rom_id}: cancelled"));
        }
        Err(e) => {
            // Partial files stay in place: retrying resumes where it stopped.
            if e.starts_with("RomM server unreachable") {
                app.set_online(false);
            }
            // The progress stays: a retry resumes from the partial files.
            let (received, total) = app.db.download_progress(id);
            app.db.update_download(id, "failed", received, total, Some(&e));
            emit(app, id, rom_id, "failed", received, total, Some(&e), 0.0);
            app.db.log("download", &format!("game {rom_id}: {e}"));
        }
    }
    app.emit(serde_json::json!({ "type": "library" }));
}

/// Safe relative path of a file inside the game directory (no parent traversal, no absolute path).
pub fn safe_relative(rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            // Control characters (a newline) would break the playlists and configuration files
            // the path is written into.
            Component::Normal(s) if s.to_string_lossy().chars().any(char::is_control) => return None,
            Component::Normal(s) => out.push(s),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

pub fn relative_path(detail: &RomDetail, f: &RomFile) -> Option<PathBuf> {
    if detail.files.len() <= 1 {
        return safe_relative(&f.file_name);
    }
    // Multi-file game: keep the tree below the game's directory in RomM.
    let prefix = format!("{}/{}/", detail.fs_path.trim_end_matches('/'), detail.fs_name);
    let rel = f.full_path.strip_prefix(&prefix).unwrap_or(&f.file_name);
    safe_relative(rel)
}

/// Archive formats whose RomM hash may describe the content rather than the archive itself.
fn is_archive_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [".zip", ".7z", ".rar", ".tar", ".gz", ".tgz", ".xz", ".bz2"].iter().any(|e| n.ends_with(e))
}

fn sha1_file(path: &Path, flag: &AtomicBool) -> std::io::Result<Option<String>> {
    let mut h = sha1_smol::Sha1::new();
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if flag.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(Some(h.digest().to_string()))
}

/// The space a game takes while it is installed: its files, and for one that is unpacked what
/// comes out of it, both there until the end.
fn space_needed(platform: &str, files: &[RomFile]) -> u64 {
    let size = |f: &RomFile| f.file_size_bytes.max(0) as u64;
    let total: u64 = files.iter().map(size).sum();
    let unpacked = match files {
        [only] if extractable(Path::new(&only.file_name)) && !keeps_archive(platform, Path::new(&only.file_name)) => {
            let listed: u64 = only.archive_members.iter().flatten().map(|m| m.size.max(0) as u64).sum();
            // Not listed (an older RomM): as large again, as a rule of thumb.
            if listed > 0 {
                listed
            } else {
                total
            }
        }
        // An .nsz comes out up to about twice its size.
        _ if platform == "switch" => {
            files.iter().filter(|f| f.file_name.to_ascii_lowercase().ends_with(".nsz")).map(|f| size(f).saturating_mul(2)).sum()
        }
        _ => 0,
    };
    total.saturating_add(unpacked)
}

/// What a download does while a game is played (Settings → Games & saves; slow by default).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Beside {
    Full,
    Slow,
    Pause,
}

/// 2 MB/s: neither the disk nor an online game feels it, and an evening of play still brings a
/// few games.
const SLOW_BYTES_PER_SEC: f64 = 2.0 * 1024.0 * 1024.0;

impl Beside {
    pub fn of(app: &Shared) -> Self {
        match app.db.setting("downloads_playing").as_deref() {
            Some("full") => Beside::Full,
            Some("pause") => Beside::Pause,
            _ => Beside::Slow,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Beside::Full => "full",
            Beside::Slow => "slow",
            Beside::Pause => "pause",
        }
    }
}

/// How many times in a row a transfer that is cut is asked again by itself.
const CUTS: u32 = 5;

/// Before asking again: a little longer each time. True when the download was cancelled or paused
/// meanwhile.
fn wait_a_moment(flag: &AtomicBool, cuts: u32) -> bool {
    let until = Instant::now() + Duration::from_millis(if cfg!(test) { 20 } else { 2000 }) * cuts;
    while !flag.load(Ordering::SeqCst) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    flag.load(Ordering::SeqCst)
}

/// Waits for the end of the game being played, unless downloads are left at full speed. True when
/// the download was cancelled or paused meanwhile.
fn wait_for_the_game(app: &Shared, flag: &AtomicBool) -> bool {
    while !flag.load(Ordering::SeqCst) && crate::emulators::playing() && Beside::of(app) != Beside::Full {
        std::thread::sleep(Duration::from_millis(500));
    }
    flag.load(Ordering::SeqCst)
}

fn download(app: &Shared, id: i64, rom_id: i64, flag: &AtomicBool) -> Result<Outcome, String> {
    let game = app.db.game(rom_id).ok_or("unknown game")?;
    let client = app.client().ok_or("no paired profile or server offline")?;
    let detail = client.rom(rom_id).map_err(|e| e.to_string())?;
    app.set_online(true);
    let files: Vec<RomFile> = detail.installable_files().into_iter().cloned().collect();
    if files.is_empty() {
        return Err("RomM lists no game file for this title".into());
    }
    // RomM's last scan did not find one of them: said now, not after hours of the others.
    if let Some(f) = files.iter().find(|f| f.missing_from_fs) {
        return Err(crate::romm::RommError::Missing(f.file_name.clone()).to_string());
    }
    let total: i64 = files.iter().map(|f| f.file_size_bytes).sum();

    let staging = app.paths.library().join(".staging").join(rom_id.to_string());
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let already: u64 = walk_size(&staging);
    let needed = space_needed(&game.platform_slug, &files).saturating_sub(already) + 64 * 1024 * 1024;
    if let Some(free) = crate::sys::free_space(&staging) {
        if free < needed {
            return Err(format!("not enough disk space: {} MB needed, {} MB free", needed / 1_048_576, free / 1_048_576));
        }
    }

    // Rate limiting for tests (BORNE_DEBUG_DL_KBPS), no effect in normal use.
    let throttle_kbps: u64 = std::env::var("BORNE_DEBUG_DL_KBPS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut received_before: i64 = 0;
    let started = Instant::now();
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut bytes_this_run: u64 = 0;
    // Beside a game being played (Settings → Games & saves): what was read since it slowed down.
    let mut slowed: Option<(Instant, u64)> = None;
    let mut looked = Instant::now() - Duration::from_secs(1);
    let mut beside = Beside::Full;
    app.db.update_download(id, "downloading", 0, total, None);

    for f in &files {
        let rel = relative_path(&detail, f).ok_or_else(|| format!("file path refused: {}", f.full_path))?;
        let final_path = staging.join(&rel);
        let part = PathBuf::from(format!("{}.part", final_path.display()));
        if let Some(parent) = final_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        // File already finished during a previous attempt.
        if final_path.exists() && std::fs::metadata(&final_path).map(|m| m.len() as i64 == f.file_size_bytes).unwrap_or(false) {
            received_before += f.file_size_bytes;
            continue;
        }
        let mut previous_mismatch: Option<String> = None;
        // Cuts in a row that brought nothing more, and the last one's error.
        let (mut cuts, mut cut): (u32, Option<String>) = (0, None);
        let len = loop {
            let mut retry = false;
            let mut from = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            if f.file_size_bytes > 0 && from > f.file_size_bytes as u64 {
                from = 0;
            }
            let (mut reader, _total_file, resumed) = match client.open_file(f, from) {
                Ok(o) => o,
                // Cut a moment ago, and not back yet.
                Err(crate::romm::RommError::Offline(e)) if cut.is_some() && cuts < CUTS => {
                    cuts += 1;
                    cut = Some(e);
                    if wait_a_moment(flag, cuts) {
                        return Ok(Outcome::Cancelled);
                    }
                    continue;
                }
                Err(e) => {
                    app.db.log("download", &format!("{}: {e}", if f.full_path.is_empty() { &f.file_name } else { &f.full_path }));
                    return Err(e.to_string());
                }
            };
            let file = if resumed && from > 0 {
                std::fs::OpenOptions::new().append(true).open(&part)
            } else {
                from = 0;
                std::fs::File::create(&part)
            }
            .map_err(|e| e.to_string())?;
            let mut out = BufWriter::with_capacity(1 << 20, file);
            let mut buf = vec![0u8; 256 * 1024];
            let mut got = from as i64;
            let mut held = false;
            let mut broken: Option<String> = None;
            loop {
                if flag.load(Ordering::SeqCst) {
                    return Ok(Outcome::Cancelled);
                }
                if looked.elapsed() > Duration::from_millis(500) {
                    looked = Instant::now();
                    beside = if crate::emulators::playing() { Beside::of(app) } else { Beside::Full };
                    if beside != Beside::Slow {
                        slowed = None;
                    }
                }
                // The connection is closed rather than left waiting (the server would cut it): the
                // rest is asked for once the game ends.
                if beside == Beside::Pause {
                    held = true;
                    break;
                }
                // Never waiting on the server for long: a cancel or a pause is heard meanwhile.
                if !reader.ready(Duration::from_millis(250)) {
                    continue;
                }
                let n = match reader.read(&mut buf) {
                    Ok(n) => n,
                    Err(e) => {
                        broken = Some(e.to_string());
                        break;
                    }
                };
                if n == 0 {
                    break;
                }
                out.write_all(&buf[..n]).map_err(|e| format!("cannot write: {e}"))?;
                got += n as i64;
                bytes_this_run += n as u64;
                if beside == Beside::Slow {
                    let (since, read) = slowed.get_or_insert((Instant::now(), 0));
                    *read += n as u64;
                    let expected = Duration::from_secs_f64(*read as f64 / SLOW_BYTES_PER_SEC);
                    if let Some(wait) = expected.checked_sub(since.elapsed()) {
                        std::thread::sleep(wait.min(Duration::from_secs(1)));
                    }
                }
                if throttle_kbps > 0 {
                    let expected = Duration::from_secs_f64(bytes_this_run as f64 / (throttle_kbps as f64 * 1024.0));
                    if let Some(wait) = expected.checked_sub(started.elapsed()) {
                        std::thread::sleep(wait);
                    }
                }
                if last_emit.elapsed() > Duration::from_millis(250) {
                    last_emit = Instant::now();
                    let speed = bytes_this_run as f64 / started.elapsed().as_secs_f64().max(0.001);
                    let received = received_before + got;
                    app.db.update_download(id, "downloading", received, total, None);
                    emit(app, id, rom_id, "downloading", received, total, None, speed);
                }
            }
            out.flush().map_err(|e| e.to_string())?;
            drop(out);
            if held {
                drop(reader);
                if wait_for_the_game(app, flag) {
                    return Ok(Outcome::Cancelled);
                }
                looked = Instant::now() - Duration::from_secs(1);
                continue;
            }
            // Ended before its time, with no word of it: cut too.
            if broken.is_none() && got > from as i64 && got < f.file_size_bytes {
                broken = Some("the server closed the connection".into());
            }
            // The Wi-Fi gone for a moment, a server that restarts: asked again from where it stopped.
            if let Some(e) = broken {
                cuts = if got > from as i64 { 1 } else { cuts + 1 };
                if cuts > CUTS {
                    return Err(format!("transfer interrupted: {e}"));
                }
                app.db.log("download", &format!("{}: transfer interrupted ({e}), going on from {got}", f.file_name));
                cut = Some(e);
                if wait_a_moment(flag, cuts) {
                    return Ok(Outcome::Cancelled);
                }
                continue;
            }
            // Reading it all again, then unpacking it, weighs on the disk and the processor.
            if wait_for_the_game(app, flag) {
                return Ok(Outcome::Cancelled);
            }

            // Verification: size, then the SHA-1 provided by RomM.
            app.db.update_download(id, "verifying", received_before + got, total, None);
            emit(app, id, rom_id, "verifying", received_before + got, total, None, 0.0);
            let len = std::fs::metadata(&part).map(|m| m.len() as i64).unwrap_or(-1);
            if f.file_size_bytes > 0 && len != f.file_size_bytes {
                let _ = std::fs::remove_file(&part);
                return Err(format!("wrong size for {} ({len} instead of {})", f.file_name, f.file_size_bytes));
            }
            // Archive: RomM's hash covers the content, checked after extraction. A zip without
            // the member list (older RomM) cannot be checked against the server's hash.
            let archive = f.is_archive() || is_archive_name(&f.file_name);
            if let Some(expected) = f.sha1_hash.as_deref().filter(|s| !s.is_empty() && !archive) {
                match sha1_file(&part, flag).map_err(|e| e.to_string())? {
                    None => return Ok(Outcome::Cancelled),
                    Some(actual) if actual.eq_ignore_ascii_case(expected) => {}
                    Some(actual) => {
                        // Some RomM versions hash a file differently from its raw bytes (headers
                        // skipped). Download it again: identical bytes twice mean the server
                        // really serves this content, a transfer error would not repeat.
                        if previous_mismatch.as_deref() == Some(actual.as_str()) {
                            app.db.log(
                                "download",
                                &format!("{}: SHA-1 differs from RomM's but two downloads are identical; kept", f.file_name),
                            );
                        } else {
                            let _ = std::fs::remove_file(&part);
                            if previous_mismatch.is_some() {
                                return Err(format!("corrupted file: {} (SHA-1 mismatch twice)", f.file_name));
                            }
                            app.db.log("download", &format!("{}: SHA-1 mismatch, downloading again", f.file_name));
                            previous_mismatch = Some(actual);
                            retry = true;
                        }
                    }
                }
            }
            if retry {
                continue;
            }
            break len;
        };
        std::fs::rename(&part, &final_path).map_err(|e| e.to_string())?;
        received_before += f.file_size_bytes.max(len);
    }

    if wait_for_the_game(app, flag) {
        return Ok(Outcome::Cancelled);
    }
    // Extract archives for the systems that need it.
    let mut install_root = staging.clone();
    if files.len() == 1 {
        let only = staging.join(relative_path(&detail, &files[0]).unwrap());
        if extractable(&only) && !keeps_archive(&game.platform_slug, &only) {
            app.db.update_download(id, "extracting", total, total, None);
            emit(app, id, rom_id, "extracting", total, total, None, 0.0);
            let out_dir = staging.join(".extracted");
            let _ = std::fs::remove_dir_all(&out_dir);
            let ext = only.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ext == "7z" {
                // The 7z reader refuses entries leading outside the folder (see systemfiles).
                sevenz_rust2::decompress_file(&only, &out_dir).map_err(|e| format!("the archive could not be extracted: {e}"))?;
            } else if ext == "rar" {
                extract_rar(&only, &out_dir)?;
            } else if let Err(e) = extract_zip(&only, &out_dir, flag) {
                // The built-in reader refused it: the system's tools may read it.
                app.db.log("download", &format!("{}: {e}; trying the system's tools", only.display()));
                let _ = std::fs::remove_dir_all(&out_dir);
                extract_external(&only, &out_dir, &e).map_err(|x| {
                    let head = std::fs::File::open(&only).ok().and_then(|mut f| {
                        let mut b = [0u8; 4];
                        std::io::Read::read_exact(&mut f, &mut b).ok().map(|_| b)
                    });
                    if head != Some(*b"PK\x03\x04") {
                        "the file on RomM is named .zip but is not a zip archive".to_string()
                    } else if e.contains("EOCD") {
                        "the zip on RomM is incomplete (its end is missing): upload it to RomM again".to_string()
                    } else {
                        x
                    }
                })?;
            }
            if flag.load(Ordering::SeqCst) {
                return Ok(Outcome::Cancelled);
            }
            app.db.update_download(id, "verifying", total, total, None);
            emit(app, id, rom_id, "verifying", total, total, None, 0.0);
            for m in files[0].archive_members.as_deref().unwrap_or_default() {
                let Some(expected) = m.sha1_hash.as_deref().filter(|s| !s.is_empty()) else {
                    continue;
                };
                let path = out_dir.join(safe_relative(&m.name).ok_or("archive entry refused")?);
                match sha1_file(&path, flag).map_err(|e| format!("{} missing from the archive: {e}", m.name))? {
                    None => return Ok(Outcome::Cancelled),
                    Some(actual) if actual.eq_ignore_ascii_case(expected) => {}
                    Some(_) => return Err(format!("corrupted file in the archive: {}", m.name)),
                }
            }
            install_root = out_dir;
        }
    }

    // Switch packages compressed with nsz: unpacked to the .nsp the emulators read.
    if game.platform_slug == "switch" && !crate::nsz::found(&install_root).is_empty() {
        app.db.update_download(id, "extracting", total, total, None);
        emit(app, id, rom_id, "extracting", total, total, None, 0.0);
        match crate::nsz::unpack_in_place(&install_root, flag) {
            Err(e) if e == crate::nsz::CANCELLED => return Ok(Outcome::Cancelled),
            Err(e) => return Err(format!("the .nsz package could not be unpacked: {e}")),
            Ok(made) => app.db.log("download", &format!("{}: {} package(s) unpacked from .nsz", game.name, made.len())),
        }
    }
    // A game on several discs: a playlist next to disc 1, which the emulators that read one are
    // given (`discs.rs`).
    if crate::discs::reads_any(&game.platform_slug) {
        let mut files = vec![];
        collect_files(&install_root, &mut files);
        if let Some(m3u) = crate::discs::prepare_installed(&files) {
            app.db.log("download", &format!("{}: {} discs, playlist {}", game.name, crate::discs::count(&m3u), m3u.display()));
        }
    }
    let main = pick_main(&install_root).ok_or("no game file found after install")?;
    let final_dir = app.paths.library().join(&game.platform_slug).join(rom_id.to_string());
    if final_dir.exists() {
        std::fs::remove_dir_all(&final_dir).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(final_dir.parent().unwrap()).map_err(|e| e.to_string())?;
    if install_root != staging {
        std::fs::rename(&install_root, &final_dir).map_err(|e| e.to_string())?;
    } else {
        std::fs::rename(&staging, &final_dir).map_err(|e| e.to_string())?;
    }
    let main_final = final_dir.join(main.strip_prefix(&install_root).unwrap_or(&main));
    let size = walk_size(&final_dir) as i64;
    app.db.set_local(rom_id, &final_dir.to_string_lossy(), &main_final.to_string_lossy(), size);
    app.db.update_download(id, "done", total, total, None);
    emit(app, id, rom_id, "done", total, total, None, 0.0);
    app.db.log("download", &format!("{} installed ({} MB)", game.name, size / 1_048_576));
    Ok(Outcome::Done)
}

/// Extracts a zip, refusing any entry that would escape the target directory ("zip slip"), any
/// symbolic link, and any archive that would unpack more than 32 times its own size (a zip bomb:
/// the count is enforced while copying, not from what the entries claim, which a damaged or
/// crafted archive can lie about).
pub fn extract_zip(zip_path: &Path, out_dir: &Path, flag: &AtomicBool) -> Result<(), String> {
    let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(f).map_err(|e| format!("unreadable archive: {e}"))?;
    let packed = std::fs::metadata(zip_path).map(|m| m.len()).unwrap_or(0);
    let mut room = packed.saturating_mul(32).max(64 << 20);
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        if flag.load(Ordering::SeqCst) {
            return Ok(());
        }
        let entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_symlink() {
            return Err(format!("archive entry refused (a symbolic link): {}", entry.name().unwrap_or_default()));
        }
        let rel = entry
            .enclosed_name()
            .and_then(|p| safe_relative(&p.to_string_lossy()))
            .ok_or_else(|| format!("archive entry refused: {}", entry.name().unwrap_or_default()))?;
        let dest = out_dir.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(p) = dest.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::File::create(&dest).map_err(|e| e.to_string())?;
        // At most `room` bytes more, whatever the entry claims: one byte too many and the archive
        // is a bomb (the file it started is removed by the caller on the error).
        let bytes = std::io::copy(&mut entry.take(room + 1), &mut out).map_err(|e| e.to_string())?;
        if bytes > room {
            drop(out);
            let _ = std::fs::remove_file(&dest);
            return Err("the archive unpacks too much (a zip bomb?): refused".into());
        }
        room = room.saturating_sub(bytes);
    }
    Ok(())
}

fn walk_size(dir: &Path) -> u64 {
    let mut total = 0;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                total += walk_size(&p);
            } else if let Ok(m) = e.metadata() {
                total += m.len();
            }
        }
    }
    total
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                collect_files(&p, out);
            } else {
                out.push(p);
            }
        }
    }
}

/// File to hand to the emulator: preferred extension, otherwise the largest file.
pub fn pick_main(dir: &Path) -> Option<PathBuf> {
    let mut files = vec![];
    collect_files(dir, &mut files);
    let sized = files.into_iter().map(|p| (std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0), p)).collect();
    pick_main_of(sized)
}

/// Same choice from a list of (size, path), for files that are not on disk (virtual mount).
/// The game's main file comes before an update, a DLC or a patch shipped next to it (a Switch base
/// game before "Game Update [v131072].nsp" or a DLC title ID, which sort before it by name).
pub fn pick_main_of(mut files: Vec<(u64, PathBuf)>) -> Option<PathBuf> {
    files.sort_by(|a, b| (is_extra(&a.1), &a.1).cmp(&(is_extra(&b.1), &b.1)));
    for ext in MAIN_EXT {
        if let Some((_, p)) = files.iter().find(|(_, p)| p.extension().map(|e| e.eq_ignore_ascii_case(ext)).unwrap_or(false)) {
            return Some(p.clone());
        }
    }
    files.into_iter().max_by_key(|(size, p)| (!is_extra(p), *size)).map(|(_, p)| p)
}

/// The files inside a Switch package (.nsp, .nsz: a PFS0 archive), as listed in its header. None
/// for another format or a damaged header.
pub fn pfs0_names(path: &Path) -> Option<Vec<String>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut head = [0u8; 16];
    f.read_exact(&mut head).ok()?;
    if &head[..4] != b"PFS0" {
        return None;
    }
    let count = u32::from_le_bytes(head[4..8].try_into().ok()?) as usize;
    let strings = u32::from_le_bytes(head[8..12].try_into().ok()?) as usize;
    if count == 0 || count > 4096 || strings > 1 << 20 {
        return None;
    }
    let mut rest = vec![0u8; count * 24 + strings];
    f.read_exact(&mut rest).ok()?;
    let table = &rest[count * 24..];
    Some(
        (0..count)
            .filter_map(|i| {
                let at = u32::from_le_bytes(rest[i * 24 + 16..i * 24 + 20].try_into().ok()?) as usize;
                let end = table.get(at..)?.iter().position(|b| *b == 0)? + at;
                std::str::from_utf8(&table[at..end]).ok().map(String::from)
            })
            .collect(),
    )
}

/// What a Switch package (.nsp, .nsz: a PFS0 archive) holds, read from its ticket's name (the
/// rights ID starts with the title ID): "base", "update" or "dlc". None when it cannot tell (no
/// ticket, another format).
pub fn switch_kind(path: &Path) -> Option<&'static str> {
    let names = pfs0_names(path)?;
    let mut kind = None;
    for n in names {
        let Some(id) = n.strip_suffix(".tik").filter(|i| i.len() >= 16) else { continue };
        // A name is text: a multi-byte character straddling the 16th byte would panic a slice.
        let tid = u64::from_str_radix(id.get(..16).unwrap_or(id), 16).ok()?;
        let k = match tid & 0xfff {
            0x000 => "base",
            0x800 => "update",
            _ => "dlc",
        };
        // A package holding a base game is the game, whatever else it carries.
        if k == "base" {
            return Some("base");
        }
        kind = Some(k);
    }
    kind
}

/// An update, a DLC or a patch rather than the game itself, by its name: the words, a version tag
/// other than v0, or a Switch title ID that is not a base game's (those end in 000).
pub fn is_extra(p: &Path) -> bool {
    let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    // A whole game made by RomM's patcher ("… (patched-Radical Red).gba") is no patch.
    if name.contains("(patched-") {
        return false;
    }
    if ["update", "dlc", "patch", "[upd]"].iter().any(|w| name.contains(w)) {
        return true;
    }
    let bracketed = name.split('[').skip(1).filter_map(|s| s.split(']').next());
    for tag in bracketed {
        if let Some(v) = tag.strip_prefix('v') {
            if v.chars().all(|c| c.is_ascii_digit()) && !v.trim_start_matches('0').is_empty() {
                return true;
            }
        }
        if tag.len() == 16 && tag.chars().all(|c| c.is_ascii_hexdigit()) && !tag.ends_with("000") {
            return true;
        }
    }
    false
}

/// Local deletion of a game (never touches the RomM server).
pub fn delete_local(app: &Shared, rom_id: i64) -> Result<(), String> {
    if crate::emulators::playing_rom() == Some(rom_id) {
        return Err("a game is running: quit it first".into());
    }
    let dir = app.db.local_dir(rom_id).ok_or("game not installed")?;
    let dir = PathBuf::from(dir);
    let lib = app.paths.library().canonicalize().map_err(|e| e.to_string())?;
    if let Ok(canon) = dir.canonicalize() {
        if !canon.starts_with(&lib) || canon == lib {
            return Err("directory outside the library: deletion refused".into());
        }
        std::fs::remove_dir_all(&canon).map_err(|e| e.to_string())?;
    }
    // The entry goes only once the disk confirmed: a deletion that failed halfway would
    // otherwise leave files with no record.
    app.db.remove_local(rom_id);
    app.db.log("library", &format!("game {rom_id} deleted locally"));
    app.emit(serde_json::json!({ "type": "library" }));
    Ok(())
}

/// At startup: checks that installed games are still present.
pub fn verify_local(app: &Shared) {
    for (rom_id, _dir, main, status) in app.db.local_games() {
        let ok = Path::new(&main).exists();
        let new_status = if ok { "ok" } else { "missing" };
        if new_status != status {
            app.db.set_local_status(rom_id, new_status);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_failure_message_has_its_kind() {
        // One kind per row of the download-failure diagnostics' table.
        assert_eq!(error_kind("not enough disk space: 2048 MB needed, 100 MB free"), "disk_space");
        assert_eq!(error_kind("RomM server unreachable"), "server_unreachable");
        assert_eq!(error_kind("wrong size for Game.nes (10 instead of 40)"), "bad_file");
        assert_eq!(error_kind("corrupted file: Game.nes (SHA-1 mismatch twice)"), "bad_file");
        assert_eq!(error_kind("corrupted file in the archive: disc.bin"), "bad_file");
        assert_eq!(error_kind("the zip on RomM is incomplete (its end is missing): upload it to RomM again"), "server_file_bad");
        assert_eq!(error_kind(&crate::romm::RommError::Missing("Game.nsz".into()).to_string()), "server_file_missing");
        assert_eq!(error_kind("the file on RomM is named .zip but is not a zip archive"), "server_file_bad");
        assert_eq!(error_kind("transfer interrupted: connection reset"), "interrupted");
        // Anything else is an unexpected error of Borne.
        assert_eq!(error_kind("no game file found after install"), "internal");
        assert_eq!(error_kind("cannot write: no space left on device"), "internal");
    }

    #[test]
    fn switch_base_game_before_update_and_dlc() {
        let f = |n: &str| (1u64, PathBuf::from(n));
        let picked = pick_main_of(vec![
            f("Game/Game DLC Pack [0100ABCD00001001][v0].nsp"),
            f("Game/Game Update [0100ABCD00000800][v131072].nsp"),
            f("Game/Game [0100ABCD00000000][v0].nsp"),
        ]);
        assert_eq!(picked, Some(PathBuf::from("Game/Game [0100ABCD00000000][v0].nsp")));
        let picked = pick_main_of(vec![f("g/base/Game.nsp"), f("g/update/Game [v65536].nsp")]);
        assert_eq!(picked, Some(PathBuf::from("g/base/Game.nsp")));
        // Discs stay in order.
        let picked = pick_main_of(vec![f("Game (Disc 2).chd"), f("Game (Disc 1).chd")]);
        assert_eq!(picked, Some(PathBuf::from("Game (Disc 1).chd")));
    }
    use std::io::Write;

    #[test]
    fn rejects_unsafe_paths() {
        assert!(safe_relative("../etc/passwd").is_none());
        assert!(safe_relative("/etc/passwd").is_none());
        assert!(safe_relative("a/../../b").is_none());
        assert!(safe_relative("Game\nkey = value.iso").is_none());
        assert_eq!(safe_relative("./Game/disc1.iso").unwrap(), PathBuf::from("Game/disc1.iso"));
    }

    #[test]
    fn only_what_is_unpacked_asks_for_more_space() {
        let file = |name: &str, size: i64, inside: &[i64]| -> RomFile {
            serde_json::from_value(serde_json::json!({ "id": 1, "file_name": name, "file_size_bytes": size,
                "archive_members": inside.iter().map(|s| serde_json::json!({ "name": "x", "size": s })).collect::<Vec<_>>() }))
            .unwrap()
        };
        assert_eq!(space_needed("ps2", &[file("Game.iso", 100, &[])]), 100, "copied as it is");
        assert_eq!(space_needed("ps2", &[file("Game.zip", 60, &[90, 10])]), 160, "the archive and what it holds");
        assert_eq!(space_needed("ps2", &[file("Game.zip", 60, &[])]), 120, "its contents not listed");
        assert_eq!(space_needed("arcade", &[file("game.zip", 60, &[90])]), 60, "played from its archive");
        assert_eq!(space_needed("switch", &[file("Game.nsp", 100, &[]), file("dlc.nsz", 10, &[])]), 130);
        assert_eq!(space_needed("psx", &[file("a.zip", 5, &[]), file("b.zip", 5, &[])]), 10, "several files: kept as they are");
    }

    #[test]
    fn zip_slip_is_refused_and_normal_zip_extracts() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("good.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&good).unwrap());
            z.start_file("Game (Europe).md", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"rom").unwrap();
            z.finish().unwrap();
        }
        let out = dir.path().join("out");
        extract_zip(&good, &out, &AtomicBool::new(false)).unwrap();
        assert_eq!(std::fs::read(out.join("Game (Europe).md")).unwrap(), b"rom");
        assert_eq!(pick_main(&out).unwrap(), out.join("Game (Europe).md"));

        let bad = dir.path().join("bad.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&bad).unwrap());
            z.start_file("../../evil.txt", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"x").unwrap();
            z.finish().unwrap();
        }
        let out2 = dir.path().join("out2");
        assert!(extract_zip(&bad, &out2, &AtomicBool::new(false)).is_err());
        assert!(!dir.path().join("evil.txt").exists());
    }

    #[test]
    fn a_switch_package_says_what_it_holds() {
        fn pfs0(names: &[&str]) -> Vec<u8> {
            let mut table = vec![];
            let mut offs = vec![];
            for n in names {
                offs.push(table.len() as u32);
                table.extend_from_slice(n.as_bytes());
                table.push(0);
            }
            let mut v = b"PFS0".to_vec();
            v.extend((names.len() as u32).to_le_bytes());
            v.extend((table.len() as u32).to_le_bytes());
            v.extend(0u32.to_le_bytes());
            for o in offs {
                v.extend([0u8; 16]);
                v.extend(o.to_le_bytes());
                v.extend(0u32.to_le_bytes());
            }
            v.extend(table);
            v
        }
        let dir = tempfile::tempdir().unwrap();
        let w = |name: &str, files: &[&str]| {
            let p = dir.path().join(name);
            std::fs::write(&p, pfs0(files)).unwrap();
            p
        };
        assert_eq!(switch_kind(&w("a.nsp", &["0100abcd12340000000000000000000a.tik", "x.nca"])), Some("base"));
        assert_eq!(switch_kind(&w("b.nsp", &["0100abcd12340800000000000000000a.tik"])), Some("update"));
        assert_eq!(switch_kind(&w("c.nsp", &["0100abcd12341001000000000000000a.tik"])), Some("dlc"));
        assert_eq!(switch_kind(&w("d.nsp", &["only.nca"])), None);
        std::fs::write(dir.path().join("e.xci"), b"HEAD....").unwrap();
        assert_eq!(switch_kind(&dir.path().join("e.xci")), None);
    }

    #[test]
    fn a_temporary_copy_never_takes_the_place_of_a_kept_download() {
        let root = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(root.path(), Default::default());
        let game = |id: i64| crate::db::GameUpsert {
            rom_id: id,
            platform_id: 1,
            platform_slug: "nes".into(),
            platform_name: "NES".into(),
            name: format!("Game {id}"),
            sort_key: format!("game {id}"),
            fs_name: format!("game{id}.nes"),
            fs_size: 10,
            ..Default::default()
        };
        app.db.upsert_games(&[game(1), game(2)], 1);
        // Played from the network: marked temporary as soon as it is queued.
        let a = enqueue_temporary(&app, 1).unwrap();
        assert!(crate::stream::is_temporary(&app, 1));
        // Asked for as a kept copy first: playing it from the network leaves it kept.
        let b = enqueue(&app, 2).unwrap();
        assert_eq!(enqueue_temporary(&app, 2).unwrap(), b);
        assert!(!crate::stream::is_temporary(&app, 2));
        // And asking to keep a temporary one makes it kept.
        assert_eq!(enqueue(&app, 1).unwrap(), a);
        assert!(!crate::stream::is_temporary(&app, 1));
    }

    /// A small RomM holding one game of `body`; a game "starts" here once `after` bytes went out.
    /// Its address, and where each request for the file began.
    fn romm_with(body: Arc<Vec<u8>>, after: usize, playing: Arc<AtomicBool>) -> (String, Arc<std::sync::Mutex<Vec<usize>>>) {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let starts = Arc::new(std::sync::Mutex::new(vec![]));
        let seen = starts.clone();
        std::thread::spawn(move || {
            for c in l.incoming() {
                let mut c = c.unwrap();
                let mut head = vec![];
                let mut b = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && c.read(&mut b).unwrap_or(0) == 1 {
                    head.push(b[0]);
                }
                let head = String::from_utf8_lossy(&head).to_ascii_lowercase();
                if !head.contains("/files/content/") {
                    let v = serde_json::json!({ "id": 1, "fs_name": "Game.iso", "fs_path": "roms/ps2", "files": [
                        { "id": 1, "file_name": "Game.iso", "file_size_bytes": body.len() }] })
                    .to_string();
                    let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{v}", v.len());
                    continue;
                }
                let at = head.split("bytes=").nth(1).and_then(|r| r.split('-').next()).and_then(|n| n.parse::<usize>().ok());
                let from = at.unwrap_or(0);
                seen.lock().unwrap().push(from);
                let status = if at.is_some() { "206 Partial Content" } else { "200 OK" };
                let _ = write!(c, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len() - from);
                for (i, piece) in body[from..].chunks(64 << 10).enumerate() {
                    if from == 0 && i * (64 << 10) == after {
                        playing.store(true, Ordering::SeqCst);
                    }
                    if c.write_all(piece).is_err() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        });
        (base, starts)
    }

    /// Downloads a game of `size` bytes, a game being played meanwhile for `play`: how long it
    /// took, where each request began, and whether the game came whole.
    fn download_beside_a_game(setting: &str, size: usize, play: Duration) -> (Duration, Vec<usize>, bool) {
        let root = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(root.path(), Default::default());
        app.paths.ensure().unwrap();
        let body: Arc<Vec<u8>> = Arc::new((0..size).map(|i| (i / 1000) as u8).collect());
        let playing = Arc::new(AtomicBool::new(false));
        let (base, starts) = romm_with(body.clone(), 2 << 20, playing.clone());
        app.db.set_setting("romm_url", &base);
        app.db.set_setting("downloads_playing", setting);
        app.db.add_profile("p1", "Light").unwrap();
        app.db.set_paired("p1", "light", 1, "d");
        app.db.set_setting("active_profile", "p1");
        crate::secrets::store(&app.paths, "p1", "rmm_test").unwrap();
        let game = crate::db::GameUpsert {
            rom_id: 1,
            platform_id: 1,
            platform_slug: "ps2".into(),
            platform_name: "PS2".into(),
            name: "Game".into(),
            sort_key: "game".into(),
            fs_name: "Game.iso".into(),
            fs_size: size as i64,
            ..Default::default()
        };
        app.db.upsert_games(&[game], 1);
        let id = app.db.enqueue_download(1).unwrap();
        crate::emulators::PRETEND.with(|p| *p.borrow_mut() = Some(playing.clone()));
        std::thread::spawn(move || {
            while !playing.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(20));
            }
            std::thread::sleep(play);
            playing.store(false, Ordering::SeqCst);
        });
        let t = Instant::now();
        let done = download(&app, id, 1, &AtomicBool::new(false));
        let took = t.elapsed();
        crate::emulators::PRETEND.with(|p| *p.borrow_mut() = None);
        let whole = matches!(done, Ok(Outcome::Done)) && std::fs::read(app.paths.library().join("ps2/1/Game.iso")).unwrap() == *body;
        let starts = starts.lock().unwrap().clone();
        (took, starts, whole)
    }

    /// The connection cut (closed, or silent) three times: the download goes on by itself, from where
    /// it stopped, and a cancel is heard while the server says nothing.
    #[test]
    fn a_cut_download_goes_on_by_itself() {
        for silent in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let app = crate::state::test_app(root.path(), Default::default());
            app.paths.ensure().unwrap();
            let body: Vec<u8> = (0..400_000).map(|i| (i / 1000) as u8).collect();
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            app.db.set_setting("romm_url", &format!("http://{}", l.local_addr().unwrap()));
            let (starts, sent) = (Arc::new(std::sync::Mutex::new(vec![])), body.clone());
            let seen = starts.clone();
            std::thread::spawn(move || {
                for mut c in l.incoming().flatten() {
                    let mut b = [0u8; 4096];
                    let n = c.read(&mut b).unwrap_or(0);
                    let head = String::from_utf8_lossy(&b[..n]).to_ascii_lowercase();
                    if !head.contains("/files/content/") {
                        let v = format!(
                            r#"{{"id":1,"fs_name":"Game.iso","fs_path":"roms/ps2","files":[{{"id":1,"file_name":"Game.iso","file_size_bytes":{}}}]}}"#,
                            sent.len()
                        );
                        let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{v}", v.len());
                        continue;
                    }
                    let from = head.split("bytes=").nth(1).and_then(|r| r.split('-').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
                    let turn = seen.lock().unwrap().len();
                    seen.lock().unwrap().push(from);
                    let rest = sent[from..].to_vec();
                    std::thread::spawn(move || {
                        let _ = write!(c, "HTTP/1.1 206 X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", rest.len());
                        let _ = c.write_all(if turn < 3 { &rest[..100_000] } else { &rest });
                        if silent && turn < 3 {
                            std::thread::sleep(Duration::from_secs(20));
                        }
                    });
                }
            });
            app.db.add_profile("p1", "Light").unwrap();
            app.db.set_paired("p1", "light", 1, "d");
            app.db.set_setting("active_profile", "p1");
            crate::secrets::store(&app.paths, "p1", "rmm_test").unwrap();
            let game = crate::db::GameUpsert {
                rom_id: 1,
                platform_slug: "ps2".into(),
                name: "Game".into(),
                fs_name: "Game.iso".into(),
                ..Default::default()
            };
            app.db.upsert_games(&[game], 1);
            let id = app.db.enqueue_download(1).unwrap();
            if silent {
                let flag = Arc::new(AtomicBool::new(false));
                let f = flag.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(700));
                    f.store(true, Ordering::SeqCst);
                });
                let t = Instant::now();
                assert!(matches!(download(&app, id, 1, &flag), Ok(Outcome::Cancelled)));
                assert!(t.elapsed() < Duration::from_millis(1800), "heard at once: {:?}", t.elapsed());
                starts.lock().unwrap().clear();
                let _ = std::fs::remove_dir_all(app.paths.library().join(".staging"));
            }
            assert!(matches!(download(&app, id, 1, &AtomicBool::new(false)), Ok(Outcome::Done)), "silent: {silent}");
            assert_eq!(std::fs::read(app.paths.library().join("ps2/1/Game.iso")).unwrap(), body);
            assert_eq!(*starts.lock().unwrap(), [0, 100_000, 200_000, 300_000]);
        }
    }

    #[test]
    fn a_download_waits_for_the_end_of_the_game() {
        let (took, starts, whole) = download_beside_a_game("pause", 16 << 20, Duration::from_secs(3));
        assert!(whole);
        assert!(took >= Duration::from_secs(3), "{took:?}");
        assert!(starts.len() == 2 && starts[1] >= 1 << 20, "asked again from where it stopped: {starts:?}");
    }

    #[test]
    fn a_download_slows_down_beside_a_game_and_goes_on() {
        // Three seconds of play at 2 MB/s, then the rest at once. The server's own pace (3.9 s for
        // the whole) and the play only set a least time, which holds however slow the machine is:
        // a download never slowed is the only one that can be shorter.
        let (took, starts, whole) = download_beside_a_game("slow", 24 << 20, Duration::from_secs(3));
        assert!(whole);
        assert_eq!(starts, vec![0], "never cut");
        assert!(took > Duration::from_millis(4300), "slowed: {took:?}");
    }

    #[test]
    fn main_file_prefers_playlists_and_cues() {
        let dir = tempfile::tempdir().unwrap();
        for f in ["track01.bin", "track02.bin", "game.cue"] {
            std::fs::write(dir.path().join(f), b"x").unwrap();
        }
        assert_eq!(pick_main(dir.path()).unwrap().file_name().unwrap(), "game.cue");
    }
}
