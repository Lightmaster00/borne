//! Emulators: the choice per console, finding the program, starting a game, following the session.
//!
//! `emulators.json` lists the programs (where they come from, how they start) and, per console, the
//! choices offered in Settings → Consoles: a RetroArch core by name, or `!program` for a
//! standalone emulator. The user picks one per console; Borne installs it (emuinstall.rs),
//! configures it and starts it. A program is used, in this order: as installed by Borne, at the
//! path the user chose, on the PATH, as a Flatpak (Linux) or in /Applications (macOS).
//!
//! RetroArch runs with Borne's own configuration (`--config`), written from Borne's settings
//! before each game: fullscreen, no menu, no on-screen messages, no hotkeys, the profile's saves
//! and states. The user's own RetroArch settings are never read nor changed, and the user never
//! has to open RetroArch. Dolphin gets its own user folder per profile.
//!
//! One game runs at a time, as a child process of the core in its own process group. The session's
//! output goes to `reports/emulator.log`; an emulator that quits with an error within seconds is
//! reported with the end of that log.

// The catalog of programs and the choice per console live in their own files; what stays here is
// the session (one game at a time), starting it, watching its start, and the settings' surface.

mod catalog;
mod choice;
mod content;
mod discovery;
mod launch;
mod retroarch;
mod watch;

pub use catalog::{program, programs};
pub use choice::{choose, choose_for_game, chosen, chosen_for_game, engines, known_consoles, migrate, partners, Engine};
pub use content::file_note;
pub use discovery::{data_dir, find, is_program, which};
pub use launch::open_ui;
pub use retroarch::extra_retroarch;

use crate::state::Shared;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use catalog::manifest;
use choice::{failed_key, failed_on};
use content::{
    cemu_disc_keys, cia_installed, n3ds_encrypted, switch_base, switch_base_version, switch_content_dirs_raw, switch_needs_unpack,
    switch_unpack, switch_unpacked, vita_extract, vita_pkg_installed, vita_zip_to_extract,
};
use discovery::{home, is_executable, user_path_key, Found};
use launch::{command, game_file};
use watch::follow;

/// Sets keys in an INI file, keeping everything else (created when missing).
pub fn ini_set(path: &Path, values: &[(&str, &str, &str)]) -> Result<(), String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    for (section, key, value) in values {
        let header = format!("[{section}]");
        let start = lines.iter().position(|l| l.trim() == header);
        let start = match start {
            Some(i) => i,
            None => {
                if !lines.is_empty() && !lines.last().map(|l| l.is_empty()).unwrap_or(true) {
                    lines.push(String::new());
                }
                lines.push(header.clone());
                lines.len() - 1
            }
        };
        let end = lines[start + 1..].iter().position(|l| l.trim_start().starts_with('[')).map(|i| start + 1 + i).unwrap_or(lines.len());
        let line = format!("{key} = {value}");
        match lines[start + 1..end].iter().position(|l| l.split('=').next().map(|k| k.trim() == *key).unwrap_or(false)) {
            Some(i) => lines[start + 1 + i] = line,
            None => lines.insert(end, line),
        }
    }
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, lines.join("\n") + "\n").map_err(|e| e.to_string())
}

/// Dolphin's GameCube language numbers.
pub(crate) fn dolphin_language(code: &str) -> Option<&'static str> {
    Some(match code {
        "en" => "0",
        "de" => "1",
        "fr" => "2",
        "es" => "3",
        "it" => "4",
        "nl" => "5",
        _ => return None,
    })
}

/// Settings view: per console of the library, the choices and the one chosen; per program, what
/// is installed.
pub fn list(app: &Shared) -> Value {
    let hw = crate::consoles::hardware(app);
    let systems: Vec<(String, String)> = app
        .db
        .platforms()
        .into_iter()
        .filter(|p| !crate::consoles::is_hidden(app, &p.slug))
        .map(|p| (p.slug.clone(), p.name.clone()))
        .collect();
    let consoles: Vec<Value> = systems
        .iter()
        .map(|(slug, name)| {
            let choices: Vec<Value> = engines(slug)
                .iter()
                .map(|e| {
                    let core_ok = e.core.as_ref().map(|c| crate::emuinstall::core_path(app, c).is_file()).unwrap_or(true);
                    json!({ "id": e.id, "name": e.name, "program": e.program, "ready": core_ok && find(app, &e.program).is_some() })
                })
                .collect();
            let available = !choices.is_empty() && engines(slug).iter().any(|e| program(&e.program).map(|p| p.install_spec().is_some() || find(app, &p.id).is_some()).unwrap_or(false));
            json!({ "slug": slug, "name": name, "choices": choices, "chosen": chosen(app, slug).map(|e| e.id), "known": manifest().consoles.contains_key(slug), "available": available,
                    "warnings": crate::consoles::warnings(slug, &hw) })
        })
        .collect();
    let programs: Vec<Value> = programs()
        .iter()
        .map(|p| {
            let found = find(app, &p.id);
            let inst = crate::emuinstall::installed(app, &p.id);
            json!({
                "id": p.id,
                "name": p.name,
                "found": found.as_ref().map(|f| f.describe()),
                "managed": inst.is_some(),
                "version": inst.as_ref().and_then(|v| v["version"].as_str().map(String::from)),
                "installable": p.install_spec().is_some(),
                "user_provided": p.user_provided,
                "user_path": app.db.setting(&user_path_key(&p.id)).filter(|s| !s.is_empty()),
            })
        })
        .collect();
    json!({
        "consoles": consoles,
        "programs": programs,
        "task": crate::emuinstall::task(),
        "auto_update": app.db.setting("emu_auto_update").as_deref() != Some("off"),
        "session": session(),
    })
}

pub fn set_path(app: &Shared, id: &str, path: &str) -> Result<(), String> {
    let p = program(id).ok_or("unknown emulator")?;
    let path = path.trim();
    if path.is_empty() {
        app.db.set_setting(&user_path_key(&p.id), "");
        return Ok(());
    }
    let f = Path::new(path);
    if !f.is_absolute() || !(is_executable(f) || (f.extension().map(|x| x == "app").unwrap_or(false) && f.is_dir())) {
        return Err("this path is not a program".into());
    }
    app.db.set_setting(&user_path_key(&p.id), path);
    Ok(())
}

// ---------- sessions ----------

pub(crate) struct Session {
    rom_id: i64,
    name: String,
    emulator: String,
    /// Its program's id (eden, cemu…).
    program: String,
    /// The game's group (its versions together) and console, for the emulator stand-in.
    group_key: String,
    system: String,
    /// What to send to RomM afterwards: (profile, console, program, game file, emulator name).
    sync: Option<(String, String, String, PathBuf, String)>,
    started: Instant,
    child: Child,
    stopping: bool,
    /// The line of the emulator's output that showed the game did not start, if any.
    failure: Option<String>,
    /// Paused while the player is asked whether to quit (the process group stopped).
    paused: bool,
    /// The emulator's .app on macOS, brought back to the front after that question.
    bundle: Option<PathBuf>,
    /// The Flatpak the emulator runs in: its sandbox lives apart from the process group.
    flatpak: Option<String>,
    /// Started by `open` (macOS): the emulator's processes are found by their bundle.
    via_open: bool,
    /// The emulator opened on its own interface (developer mode), no game.
    tool: bool,
}

/// Sends a signal to the game: its process group, and with `open`, the emulator's own processes.
pub(crate) fn signal_session(s: &Session, sig: i32) {
    unsafe {
        libc::kill(-(s.child.id() as i32), sig);
    }
    if s.via_open {
        if let Some(b) = &s.bundle {
            let exe_dir = b.join("Contents/MacOS");
            let out = Command::new("pgrep").arg("-f").arg(exe_dir.as_os_str()).output();
            for pid in out.map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default().split_whitespace() {
                if let Ok(pid) = pid.parse::<i32>() {
                    unsafe {
                        libc::kill(pid, sig);
                    }
                }
            }
        }
    }
}

/// Ends every sandbox of this Flatpak application.
pub(crate) fn flatpak_kill(id: &str) {
    let _ = Command::new("flatpak").args(["kill", id]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// Whether a sandbox of this Flatpak application runs.
pub(crate) fn flatpak_running(id: &str) -> bool {
    Command::new("flatpak")
        .args(["ps", "--columns=application"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.trim() == id))
        .unwrap_or(false)
}

pub(crate) static SESSION: Mutex<Option<Session>> = Mutex::new(None);

pub fn playing() -> bool {
    SESSION.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Whether the game is paused by the quit question (read by the Linux Escape grab, `quitkey.rs`).
#[cfg(target_os = "linux")]
pub fn paused() -> bool {
    SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.paused).unwrap_or(false)
}

/// The game being played, if any.
pub fn playing_rom() -> Option<i64> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.rom_id)
}

pub fn session() -> Value {
    match SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        Some(s) => {
            json!({ "running": true, "rom_id": s.rom_id, "name": s.name, "emulator": s.emulator, "seconds": s.started.elapsed().as_secs(), "paused": s.paused, "tool": s.tool })
        }
        None => json!({ "running": false }),
    }
}

pub(crate) fn emulator_log(app: &Shared) -> PathBuf {
    app.paths.reports().join("emulator.log")
}

/// The last lines that say something: the error lines when there are some (in any language
/// RetroArch writes, they are tagged ERROR), without RetroArch's tags and banners.
pub(crate) fn log_tail(p: &Path) -> String {
    let t = std::fs::read_to_string(p).unwrap_or_default();
    let clean = |l: &str| {
        let mut l = l.trim();
        while let Some(rest) = l.strip_prefix('[').and_then(|r| r.split_once(']')).map(|(_, r)| r.trim_start()) {
            l = rest;
        }
        l.to_string()
    };
    let lines: Vec<&str> = t.lines().filter(|l| l.chars().any(|c| c.is_alphanumeric())).collect();
    let errors: Vec<&str> =
        lines.iter().copied().filter(|l| l.contains("ERROR") || l.contains("<Critical>") || l.contains("<Error>")).collect();
    let pick = if errors.is_empty() { &lines } else { &errors };
    let mut out: Vec<String> = pick[pick.len().saturating_sub(2)..].iter().map(|l| clean(l)).filter(|l| !l.is_empty()).collect();
    out.dedup();
    out.join(" · ").chars().take(300).collect()
}

/// The one game waiting to start once its file is downloaded or its emulator installed: the last
/// game the player pressed Play on. Any other Play, a game starting, or three hours, forget it, so
/// that a game never starts by itself long after it was asked, or instead of another.
static WAITING: Mutex<Option<(i64, Instant)>> = Mutex::new(None);
const WAIT_FOR: Duration = Duration::from_secs(3 * 3600);

fn wait_for(rom_id: i64) {
    *WAITING.lock().unwrap_or_else(|e| e.into_inner()) = Some((rom_id, Instant::now()));
}

/// The game waiting to start, when it is `rom_id` (or any, with None) and still wanted: taken.
pub fn take_waiting(rom_id: Option<i64>) -> Option<i64> {
    let mut w = WAITING.lock().unwrap_or_else(|e| e.into_inner());
    match *w {
        Some((id, at)) if rom_id.map(|r| r == id).unwrap_or(true) => {
            *w = None;
            (at.elapsed() < WAIT_FOR && !playing()).then_some(id)
        }
        _ => None,
    }
}

/// Forgets the game waiting to start (the player changed their mind: B on the launch screen).
pub fn forget_waiting() {
    *WAITING.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The emulator the waiting game needed could not be installed: a console with a stand-in
/// (Switch: Eden ↔ Ryubing) starts it there instead; true when it did.
pub fn install_failed(app: &Shared, program_id: &str) -> bool {
    let Some((id, _)) = *WAITING.lock().unwrap_or_else(|e| e.into_inner()) else { return false };
    let Some(g) = app.db.game(id) else { return false };
    let others = partners(&g.platform_slug, program_id);
    if others.iter().all(|o| failed_on(app, &g.group_key, &o.program)) {
        return false;
    }
    app.db.set_setting(&failed_key(&g.group_key, program_id), "1");
    app.db.log("play", &format!("{}: {program_id} could not be installed; started on {} instead", g.name, others[0].name));
    play_waiting(app, Some(id));
    true
}

/// Starts the game that was waiting (its download or its emulator's installation over). Its
/// failure is told as a notice, never as the end of a session: a game may be running.
pub fn play_waiting(app: &Shared, rom_id: Option<i64>) {
    let Some(id) = take_waiting(rom_id) else { return };
    if let Err(e) = play(app, id) {
        app.emit(json!({ "type": "play_failed", "rom_id": id, "error": e }));
    }
}

/// Held while a finished game's save is sent to RomM.
pub(crate) static SAVING: Mutex<()> = Mutex::new(());

/// A game is being started (saves pulled, emulator spawned): a second A press must not start
/// another one before the session exists.
static STARTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Starts the game. Returns when the emulator is running; the session is then followed in the
/// background and its end announced with a "session" event.
pub fn play(app: &Shared, rom_id: i64) -> Result<Value, String> {
    if SESSION.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return Err("a game is already running".into());
    }
    if STARTING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err("a game is already running".into());
    }
    struct Started;
    impl Drop for Started {
        fn drop(&mut self) {
            STARTING.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let _started = Started;
    forget_waiting();
    let rom_id = switch_base_version(app, rom_id);
    let g = app.db.game(rom_id).ok_or("unknown game")?;
    let system = g.platform_slug.clone();
    let e = chosen_for_game(app, &system, &g.group_key).ok_or_else(|| {
        if manifest().consoles.contains_key(&system) {
            format!("no emulator can run {} games yet", g.platform_name)
        } else {
            format!("Borne cannot run {} games yet", g.platform_name)
        }
    })?;
    let p = program(&e.program).ok_or("unknown emulator")?;
    crate::systemfiles::check(app, &system)?;
    // The game's file first. A game being downloaded, or compressed on RomM (downloaded and
    // extracted first), starts by itself once it is ready.
    let downloading = || {
        app.db
            .downloads()
            .iter()
            .any(|d| d.rom_id == rom_id && ["queued", "downloading", "verifying", "extracting"].contains(&d.state.as_str()))
    };
    let rom = match game_file(app, &g) {
        Err(e) if e == crate::stream::COMPRESSED || (g.local_state != "local" && downloading()) => {
            wait_for(rom_id);
            if !downloading() {
                crate::downloads::enqueue(app, rom_id)?;
            }
            return Ok(json!({ "running": false, "downloading": g.name }));
        }
        r => r,
    };
    if crate::stream::is_temporary(app, rom_id) {
        crate::stream::mark_temporary(app, rom_id); // used now: kept longest
    }
    let found = find(app, &p.id);
    let core_missing = e.core.as_ref().map(|c| !crate::emuinstall::core_path(app, c).is_file()).unwrap_or(false);
    if found.is_none() || core_missing {
        if found.is_none() && p.install_spec().is_none() {
            return Err(format!("{} is not available for this computer: choose its program in Settings → Updates", p.name));
        }
        // Installed first; the game starts by itself once it is ready.
        rom?;
        wait_for(rom_id);
        crate::emuinstall::want(Some(&p.id));
        if !crate::emuinstall::busy() {
            crate::emuinstall::start(app, &p.id, e.core.clone().into_iter().collect())?;
        }
        // Another emulator being installed (for the library) goes first: said, so the player
        // knows why nothing seems to happen.
        let task = crate::emuinstall::task();
        let after = task["id"].as_str().filter(|id| task["running"] == true && *id != p.id).and_then(program).map(|o| o.name);
        return Ok(json!({ "running": false, "installing": p.name, "after": after }));
    }
    let found = found.unwrap();
    let mut rom = rom?;
    if system == "switch" {
        // Packages compressed with nsz are unpacked to .nsp first (once, in the background):
        // no emulator reads an .nsz's NCZ files.
        let dirs = switch_content_dirs_raw(app, rom_id, &rom);
        if switch_needs_unpack(app, &rom, &dirs) {
            wait_for(rom_id);
            let (app2, rom2) = (app.clone(), rom.clone());
            std::thread::spawn(move || match switch_unpack(&app2, &rom2, &dirs) {
                Ok(()) => play_waiting(&app2, Some(rom_id)),
                Err(e) => {
                    let _ = take_waiting(Some(rom_id));
                    app2.db.log("play", &format!("game {rom_id}: {e}"));
                    app2.emit(json!({ "type": "play_failed", "rom_id": rom_id, "error": e }));
                }
            });
            return Ok(json!({ "running": false, "preparing": g.name }));
        }
        rom = switch_unpacked(app, &rom);
        rom = switch_base(&rom)?;
        // The package read with the player's keys first: what the emulator would only call
        // "missing a Program-type NCA" is said here by its cause.
        if let Some(keys) = crate::systemfiles::first_file(app, "switch", "prod-keys").and_then(|k| std::fs::read_to_string(k).ok()) {
            app.db.log("play", &format!("{}: {}", g.name, crate::switchcheck::describe(&rom, &keys)));
            if let Some(problem) = crate::switchcheck::problem(&rom, &keys) {
                return Err(problem);
            }
        }
    }
    // Ryujinx writes its Config.json at its first start only: until then Borne has nowhere to
    // put the pad, fullscreen and the game folders, and the pad would do nothing. Started once
    // without a game, for that file, then closed.
    if p.id == "ryubing" {
        if let Found::Program(exe) = &found {
            let profile = app.active_profile().map(|p| p.id).unwrap_or_else(|| "default".into());
            let config = data_dir(app, &profile, "ryubing").join("Config.json");
            if !config.is_file() {
                app.db.log("play", "Ryujinx: first start, for its Config.json");
                if let Ok(mut child) = Command::new(exe).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
                    let t = Instant::now();
                    while !config.is_file() && t.elapsed() < Duration::from_secs(30) {
                        std::thread::sleep(Duration::from_millis(300));
                    }
                    std::thread::sleep(Duration::from_millis(800));
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
    }
    // A PS Vita game sold on the store comes as a .pkg (in a zip): Vita3K installs it only with
    // its license (zRIF), then it starts as an installed game.
    if p.id == "vita3k" {
        // Vita3K's Discord presence crashes it on quitting (macOS shows "quit unexpectedly"):
        // turned off in its config.yml once it has one.
        let profile = app.active_profile().map(|p| p.id).unwrap_or_else(|| "default".into());
        let data = data_dir(app, &profile, "vita3k");
        for cfg in [data.join("config.yml"), data.parent().map(|d| d.join("config.yml")).unwrap_or_default()] {
            if let Ok(text) = std::fs::read_to_string(&cfg) {
                if text.contains("discord-rich-presence: true") {
                    let _ = std::fs::write(&cfg, text.replace("discord-rich-presence: true", "discord-rich-presence: false"));
                }
            }
        }
        if let Some(dir) = vita_pkg_installed(app, &found, &rom)? {
            rom = dir;
        } else if vita_zip_to_extract(&rom) && g.local_state == "local" {
            // A zip of the dumped game: Vita3K's own zip reader fails on large ones ("failed
            // finding central directory" past 4 GB): extracted once, in the background, and
            // the folder given from then on.
            wait_for(rom_id);
            let (app2, rom2) = (app.clone(), rom.clone());
            std::thread::spawn(move || match vita_extract(&app2, rom_id, &rom2) {
                Ok(()) => play_waiting(&app2, Some(rom_id)),
                Err(e) => {
                    let _ = take_waiting(Some(rom_id));
                    app2.db.log("play", &format!("game {rom_id}: {e}"));
                    app2.emit(json!({ "type": "play_failed", "rom_id": rom_id, "error": e }));
                }
            });
            return Ok(json!({ "running": false, "preparing": g.name }));
        }
    }
    if p.id == "cemu" {
        cemu_disc_keys(&data_dir(app, &app.active_profile().map(|p| p.id).unwrap_or_else(|| "default".into()), "cemu"), &rom);
    }
    // An encrypted 3DS dump stops Azahar at once on a "3DS error": said before, by its cause.
    if p.id == "azahar" && n3ds_encrypted(&rom) {
        return Err(
            "this 3DS game file is encrypted: Azahar plays decrypted game files only. Put a decrypted copy of the game on RomM".into()
        );
    }
    // A .cia is installed into Azahar once, then its installed program is what starts.
    if p.id == "azahar" && rom.extension().map(|x| x.eq_ignore_ascii_case("cia")).unwrap_or(false) {
        let profile = app.active_profile().map(|p| p.id).unwrap_or_else(|| "default".into());
        rom = cia_installed(app, &profile, &found, &rom)?;
    }
    let lang = app
        .active_profile()
        .and_then(|p| app.db.game_prefs(&p.id).get(&g.group_key).and_then(|(_, l)| l.clone()))
        .unwrap_or_else(|| "auto".into());
    // Saves and states from RomM when they are newer, and what is still waiting to go.
    let profile = app.active_profile().map(|p| p.id).unwrap_or_else(|| "default".into());
    let emu_name = e.core.clone().unwrap_or_else(|| p.id.clone());
    let sync = Some((profile.clone(), system.clone(), p.id.clone(), rom.clone(), emu_name));
    // The previous game's save on its way to RomM first (the same game may be played again).
    drop(SAVING.lock().unwrap_or_else(|e| e.into_inner()));
    crate::savesync::claim(app, &profile, &p.id);
    crate::savesync::retry_pending(app);
    match crate::savesync::pull(app, &profile, rom_id, &system, &p.id, &rom) {
        Ok(notes) => {
            for n in notes {
                app.db.log("saves", &format!("{}: {n}", g.name));
            }
        }
        Err(err) => app.db.log("saves", &format!("{}: no sync before playing ({err})", g.name)),
    }
    let mut cmd = command(app, &p, &e, &found, &system, &rom, &lang, rom_id)?;
    // Azahar on macOS warns with a window to close by hand (a mouse, no pad) when its parent is
    // not launchd: started through `open -W`, which waits for it to end. Its own processes are
    // then outside the group, so they are signalled by their bundle (`via_open`).
    let mut via_open = false;
    if cfg!(target_os = "macos") && p.id == "azahar" {
        if let Some(app_dir) = Path::new(cmd.get_program()).ancestors().find(|a| a.extension().map(|e| e == "app").unwrap_or(false)) {
            let mut o = Command::new("/usr/bin/open");
            o.args(["-W", "-n", "-a"]).arg(app_dir);
            for (k, v) in cmd.get_envs() {
                if let Some(v) = v {
                    o.arg("--env").arg(format!("{}={}", k.to_string_lossy(), v.to_string_lossy()));
                }
            }
            o.arg("--args").args(cmd.get_args());
            cmd = o;
            via_open = true;
        }
    }
    let log = emulator_log(app);
    let _ = std::fs::create_dir_all(log.parent().unwrap());
    let out = std::fs::File::create(&log).map_err(|e| e.to_string())?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    cmd.stdin(Stdio::null()).stdout(out).stderr(err);
    // Its own process group, so that stopping the game also stops what the emulator started
    // (Flatpak's sandbox, helper processes).
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let bundle = if via_open {
        cmd.get_args().nth(3).map(PathBuf::from)
    } else {
        Path::new(cmd.get_program()).ancestors().find(|a| a.extension().map(|e| e == "app").unwrap_or(false)).map(Path::to_path_buf)
    };
    let child = cmd.spawn().map_err(|err| format!("{} could not start: {err}", p.name))?;
    app.db.log("play", &format!("{} with {} ({})", g.name, e.name, found.describe()));
    *SESSION.lock().unwrap_or_else(|e| e.into_inner()) = Some(Session {
        rom_id,
        name: g.name.clone(),
        emulator: e.name.clone(),
        program: p.id.clone(),
        group_key: g.group_key.clone(),
        system: system.clone(),
        started: Instant::now(),
        child,
        stopping: false,
        sync,
        failure: None,
        paused: false,
        bundle,
        via_open,
        flatpak: match &found {
            Found::Flatpak(id) => Some(id.clone()),
            _ => None,
        },
        tool: false,
    });
    let s = session();
    app.emit(json!({ "type": "session", "session": s }));
    let fails: Vec<String> = p.fails.iter().map(|f| f.to_lowercase()).collect();
    // Its log where Borne points it, and where it may write anyway: the usual folders of the
    // user, and a Flatpak's own (Flatpak sets the XDG variables itself).
    let data = data_dir(app, &profile, &p.id);
    let base = app.paths.profiles().join(&profile).join(&p.id);
    let mut dirs = vec![data.clone()];
    for (from, to) in [("data", ".local/share"), ("config", ".config")] {
        if let Ok(rel) = data.strip_prefix(base.join(from)) {
            dirs.push(home().join(to).join(rel));
            if let Found::Flatpak(id) = &found {
                dirs.push(home().join(".var/app").join(id).join(from).join(rel));
            }
        }
    }
    let own: Vec<PathBuf> = dirs.iter().flat_map(|d| p.logs.iter().map(move |l| d.join(l))).collect();
    let app = app.clone();
    std::thread::spawn(move || follow(app, log, own, fails));
    Ok(s)
}

/// How long the quit question waits before the game goes on by itself (the question may be hidden
/// behind the emulator on some desktops).
const ASK_QUIT_FOR: Duration = Duration::from_secs(30);

/// The quit chord during a game: the game pauses (its processes stopped) and Borne asks whether
/// to quit; the chord again quits at once.
pub fn ask_quit(app: &Shared) {
    let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = g.as_mut() else { return };
    if s.stopping {
        return;
    }
    if s.paused {
        drop(g);
        stop();
        return;
    }
    let pid = s.child.id() as i32;
    signal_session(s, libc::SIGSTOP);
    s.paused = true;
    drop(g);
    crate::quitkey::hide_game(pid);
    app.emit(json!({ "type": "session", "session": session() }));
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(ASK_QUIT_FOR);
        let still =
            SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.paused && s.child.id() as i32 == pid).unwrap_or(false);
        if still {
            resume(&app);
        }
    });
}

/// The game goes on after the quit question: its processes run again, and on macOS the emulator
/// comes back to the front.
pub fn resume(app: &Shared) {
    let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = g.as_mut() else { return };
    if !s.paused {
        return;
    }
    signal_session(s, libc::SIGCONT);
    s.paused = false;
    let bundle = s.bundle.clone();
    drop(g);
    crate::quitkey::show_game();
    if let Some(b) = bundle {
        let _ = Command::new("open").arg("-a").arg(b).status();
    }
    app.emit(json!({ "type": "session", "session": session() }));
}

/// Ends the running game (the emulator is asked to quit, then stopped).
pub fn stop() -> bool {
    let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = g.as_mut() else { return false };
    s.stopping = true;
    let pid = s.child.id() as i32;
    if let Some(id) = s.flatpak.clone() {
        std::thread::spawn(move || flatpak_kill(&id));
    }
    signal_session(s, libc::SIGTERM);
    // A game paused by the quit question runs again to receive it.
    if s.paused {
        signal_session(s, libc::SIGCONT);
    }
    drop(g);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        if let Some(s) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            if s.child.id() as i32 == pid {
                signal_session(s, libc::SIGKILL);
            }
        }
    });
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_waiting_game_starts_once_and_only_itself() {
        super::wait_for(5);
        assert_eq!(super::take_waiting(Some(6)), None, "another game's download does not start it");
        assert_eq!(super::take_waiting(Some(5)), Some(5));
        assert_eq!(super::take_waiting(Some(5)), None, "started once");
        super::wait_for(7);
        super::forget_waiting();
        assert_eq!(super::take_waiting(None), None, "forgotten by another Play");
    }

    use super::*;

    #[test]
    fn a_program_is_never_taken_for_a_retroarch_core() {
        // "vita3k" without its "!" made PS Vita games wait for a RetroArch core that does not
        // exist (404) instead of starting Vita3K.
        let programs: Vec<String> = programs().into_iter().map(|p| p.id).collect();
        for (console, list) in manifest().consoles {
            for (id, _) in list {
                assert!(!programs.contains(&id), "{console}: {id} is a program, written without its '!'");
            }
        }
    }

    #[test]
    fn switch_emulators_stand_in_for_each_other() {
        let names = |v: Vec<Engine>| v.into_iter().map(|e| e.program).collect::<Vec<_>>();
        assert_eq!(names(partners("switch", "eden")), ["ryubing"]);
        assert_eq!(names(partners("switch", "ryubing")), ["eden"]);
        assert!(partners("switch", "citron").is_empty());
        assert!(partners("gc", "dolphin").is_empty());
    }

    #[test]
    fn manifest_reads_and_offers_choices_for_the_v1_consoles() {
        for sys in ["nes", "genesis", "ngc", "ps2", "switch", "nds", "ps3", "ps4", "xbox360"] {
            let e = engines(sys);
            assert!(!e.is_empty(), "{sys}");
            for x in &e {
                assert!(program(&x.program).is_some(), "{sys}: {}", x.program);
            }
        }
        assert_eq!(engines("nes")[0].core.as_deref(), Some("mesen"));
        assert_eq!(engines("ps2")[0].program, "pcsx2");
        assert!(engines("xboxone").is_empty());
        assert!(program("eden").unwrap().install_spec().is_some());
        for p in programs() {
            assert!(p.args.iter().any(|a| a.contains("{rom}")), "{}", p.id);
        }
    }

    #[test]
    fn ini_values_are_set_in_place() {
        let p = std::env::temp_dir().join(format!("borne-ini-{}.ini", std::process::id()));
        std::fs::write(&p, "[UI]\nTheme = dark\nSetupWizardIncomplete = true\n\n[Other]\nA = 1\n").unwrap();
        ini_set(&p, &[("UI", "SetupWizardIncomplete", "false"), ("Folders", "Bios", "/x")]).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(
            t.contains("Theme = dark")
                && t.contains("SetupWizardIncomplete = false")
                && t.contains("[Folders]\nBios = /x")
                && t.contains("A = 1")
        );
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn dolphin_language_numbers() {
        assert_eq!(dolphin_language("fr"), Some("2"));
        assert_eq!(dolphin_language("ja"), None);
    }
}
