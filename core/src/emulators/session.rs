//! The game being played: its processes, its log followed for a failure, the quit question
//! (paused, hidden, asked), its end.

use super::*;

/// What is said when an emulator crashed (killed by a signal it raised).
pub(super) fn crash_message(emulator: &str, program: &str, cause: &str) -> String {
    let hint = match program {
        "eden" | "citron" if cfg!(target_os = "macos") => {
            ": a known problem of this emulator on Mac. Choose Ryubing for this game or for the Switch (Game settings → Emulator)"
        }
        "cemu" => ": its log is in the diagnostic report (Settings → Help)",
        _ => "",
    };
    format!("{emulator} crashed ({cause}){hint}")
}

pub(super) struct Session {
    pub(super) rom_id: i64,
    pub(super) name: String,
    pub(super) emulator: String,
    /// Its program's id (eden, cemu…).
    pub(super) program: String,
    /// The game's group (its versions together) and console, for the emulator stand-in.
    pub(super) group_key: String,
    pub(super) system: String,
    /// What to send to RomM afterwards: (profile, console, program, game file, emulator name).
    pub(super) sync: Option<(String, String, String, PathBuf, String)>,
    pub(super) started: Instant,
    pub(super) child: Child,
    /// Its processes (Unix: the process group; Windows: a job).
    pub(super) group: crate::sys::Group,
    pub(super) stopping: bool,
    /// When it was asked to close: it has `GRACE` to do so (a save state to write) before it is
    /// ended, whatever of it is left.
    pub(super) asked: Option<Instant>,
    /// The line of the emulator's output that showed the game did not start, if any.
    pub(super) failure: Option<String>,
    /// Paused while the Guide menu is shown (the process group stopped).
    pub(super) paused: bool,
    /// The last sign of the player in the Guide menu: it goes back to the game after a while
    /// without one (the menu may be hidden behind the emulator on some desktops).
    pub(super) held: Instant,
    /// RetroArch's standard input, where it reads Borne's commands (save, load a state; Unix).
    pub(super) commands: Option<std::process::ChildStdin>,
    /// A manual of the game on RomM, readable from the Guide menu.
    pub(super) manual: bool,
    /// How many discs the emulator was given (its playlist's, `discs.rs`), and the one in it now
    /// (from 0): the Guide menu offers the others, through RetroArch's commands.
    pub(super) discs: usize,
    pub(super) disc: usize,
    /// A child profile's play time left today when the game started (`kids.rs`), and what the
    /// Guide menu says about it: "warning" five minutes before the end, "up" once it is used.
    pub(super) budget: Option<Duration>,
    pub(super) time_notice: Option<&'static str>,
    /// The pads connected when the game started (their GUIDs), and whether that changed when the
    /// Guide menu opened: an emulator of its own reads its controllers at its start only, so the
    /// menu then offers to start the game again with them (RetroArch takes them as they come).
    pub(super) pads: Vec<String>,
    pub(super) pads_changed: bool,
    /// The emulator's .app on macOS, brought back to the front after that question.
    pub(super) bundle: Option<PathBuf>,
    /// The Flatpak the emulator runs in: its sandbox lives apart from the process group.
    pub(super) flatpak: Option<String>,
    /// Started by `open` (macOS): the emulator's processes are found by their bundle.
    pub(super) via_open: bool,
    /// The emulator opened on its own interface (developer mode), no game.
    pub(super) tool: bool,
    pub(super) app: Shared,
}

/// How long an emulator has to close by itself.
pub(super) const GRACE: Duration = Duration::from_secs(5);

/// Its time to close by itself is over.
fn overdue(s: &Session) -> bool {
    s.stopping && s.asked.is_some_and(|t| t.elapsed() >= GRACE)
}

/// Sends a signal to the game: its processes, and with `open`, the emulator's own processes.
pub(super) fn signal_session(s: &Session, sig: crate::sys::Signal) {
    s.group.signal(sig);
    // From Borne's own Flatpak, a Flatpak emulator runs on the host, out of reach of the group:
    // every process of its sandbox (its PID namespace) paused or resumed there.
    if let (true, Some(id)) = (in_sandbox(), s.flatpak.as_deref()) {
        let name = match sig {
            crate::sys::Signal::Pause => "STOP",
            crate::sys::Signal::Resume => "CONT",
            _ => return,
        };
        for pid in host_sandbox_pids(id) {
            let _ = Command::new("flatpak-spawn")
                .args(["--host", "pkill", "--signal", name, "--ns", &pid.to_string(), "--nslist", "pid"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    if s.via_open {
        if let Some(b) = &s.bundle {
            let exe_dir = b.join("Contents/MacOS");
            let out = Command::new("pgrep").arg("-f").arg(exe_dir.as_os_str()).output();
            for pid in out.map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default().split_whitespace() {
                if let Ok(pid) = pid.parse::<u32>() {
                    crate::sys::signal_pid(pid, sig);
                }
            }
        }
    }
}

/// The host's process ids of the first process in each sandbox of this Flatpak application.
fn host_sandbox_pids(id: &str) -> Vec<u32> {
    let out = flatpak_command().args(["ps", "--columns=application,child-pid"]).output();
    parse_flatpak_ps(&out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default(), id)
}

fn parse_flatpak_ps(text: &str, id: &str) -> Vec<u32> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            (f.next()? == id).then(|| f.next()?.parse().ok()).flatten()
        })
        .collect()
}

/// Asks what runs in this Flatpak application's sandboxes to close. False: nothing could be asked.
fn flatpak_close(id: &str) -> bool {
    let pids = host_sandbox_pids(id);
    let ask = |pid: &u32| {
        let args = ["--signal", "TERM", "--ns", &pid.to_string(), "--nslist", "pid"].map(String::from);
        let mut c = if in_sandbox() { Command::new("flatpak-spawn") } else { Command::new("pkill") };
        if in_sandbox() {
            c.args(["--host", "pkill"]);
        }
        c.args(args).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
    };
    // Every sandbox, not up to the first that answers.
    pids.iter().map(ask).filter(|x| *x).count() > 0
}

/// Ends every sandbox of this Flatpak application.
pub(super) fn flatpak_kill(id: &str) {
    let _ = flatpak_command().args(["kill", id]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// Whether a sandbox of this Flatpak application runs.
pub(super) fn flatpak_running(id: &str) -> bool {
    flatpak_command()
        .args(["ps", "--columns=application"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.trim() == id))
        .unwrap_or(false)
}

pub(super) static SESSION: Mutex<Option<Session>> = Mutex::new(None);

// Tests: a game played, as this thread sees it.
#[cfg(test)]
thread_local! {
    pub static PRETEND: std::cell::RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>> = const { std::cell::RefCell::new(None) };
}

pub fn playing() -> bool {
    #[cfg(test)]
    if PRETEND.with(|p| p.borrow().as_ref().is_some_and(|f| f.load(std::sync::atomic::Ordering::SeqCst))) {
        return true;
    }
    SESSION.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// The process of the game played, telling one session from the next.
pub(super) fn session_pid() -> Option<u32> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.child.id())
}

/// A game is played, or about to be: its emulator's files are in use.
pub fn starting_or_playing() -> bool {
    playing() || STARTING.load(std::sync::atomic::Ordering::SeqCst)
}

/// Whether the game is paused by the quit question (read by the Escape catcher, `quitkey.rs`, on Linux and Windows).
#[cfg(any(target_os = "linux", windows))]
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
            json!({ "running": true, "rom_id": s.rom_id, "name": s.name, "emulator": s.emulator, "seconds": s.started.elapsed().as_secs(), "paused": s.paused, "tool": s.tool,
                    "states": s.commands.is_some() || (cfg!(windows) && s.program == "retroarch"), "manual": s.manual,
                    "pads_changed": s.pads_changed && s.program != "retroarch",
                    "discs": if s.commands.is_some() { s.discs } else { 1 }, "disc": s.disc + 1,
                    "time_left": s.budget.map(|b| b.saturating_sub(s.started.elapsed()).as_secs()),
                    "time_notice": s.time_notice })
        }
        None => json!({ "running": false }),
    }
}

pub(super) fn emulator_log(app: &Shared) -> PathBuf {
    app.paths.reports().join("emulator.log")
}

/// The last lines that say something: the error lines when there are some (in any language
/// RetroArch writes, they are tagged ERROR), without RetroArch's tags and banners.
pub(super) fn log_tail(p: &Path) -> String {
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

/// How long after the start the emulator's output is watched for a game that did not start.
pub(super) const WATCH_START: Duration = Duration::from_secs(90);

/// The first line of `text` that contains one of `fails` (lowercase).
pub(super) fn failure_line(text: &str, fails: &[String]) -> Option<String> {
    text.lines()
        .find(|l| {
            let l = l.to_lowercase();
            fails.iter().any(|f| l.contains(f.as_str()))
        })
        .map(|l| {
            // Without the time stamp and tags ("[  0.67] Core <Critical> core/core.cpp:308:Load:").
            let l = l.trim();
            let l = match l.find('>') {
                Some(i) if l[..i].contains('<') => l[i..].split_once(": ").map(|(_, t)| t).unwrap_or(l),
                _ => l,
            };
            l.chars().take(200).collect()
        })
}

/// What an emulator's error line means for the player, when it is a known one.
pub(super) fn explain(line: &str) -> String {
    let l = line.to_lowercase();
    let known = if l.contains("(error 52)") || l.contains("missing a program-type nca") {
        "the game cannot be read: the Switch keys (prod.keys) and firmware are older than the game; take them again from an up-to-date Switch"
    } else if l.contains("(error 13)") || l.contains("missing production key") {
        "the Switch keys (prod.keys) are missing"
    } else if l.contains("fatal error type") || l.contains("system archive not found") || l.contains("shared font") {
        "the game stopped on a 3DS error: it needs the 3DS system files (in Azahar: File → Set Up System Files, from a 3DS), or the game file is damaged or still encrypted"
    } else if l.contains("firmware is missing") {
        "the Switch firmware is missing: add it in Settings → Consoles → Switch"
    } else if l.contains("failed to obtain loader") {
        "the emulator does not take this file (a .cia must be installed first: a .3ds or .cci copy starts directly)"
    } else if (l.contains("crc") || l.contains("rom")) && (l.contains("required") || l.contains("missing") || l.contains("not found")) {
        "this arcade game is not in the version the emulator expects (a ROM is missing or different): use a set made for FinalBurn Neo"
    } else if l.contains("needs an installed app to run") {
        "Vita3K could not install the game from this file (its log is in the diagnostic report). A PS Vita game must be a .vpk, a zip of the dumped game, or a .pkg with its license"
    } else if l.contains("encrypted") {
        "the game file is encrypted: the emulator needs a decrypted copy"
    } else {
        return line.to_string();
    };
    known.to_string()
}

/// A log file as it is now; a folder stands for its newest file. Only what was written since
/// `since` counts (the emulator's log from an earlier game is not this game's).
pub(super) fn current_log(path: &Path, since: std::time::SystemTime) -> Option<PathBuf> {
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let file = if path.is_dir() {
        std::fs::read_dir(path).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_file()).max_by_key(|p| modified(p))?
    } else {
        path.to_path_buf()
    };
    (modified(&file)? >= since).then_some(file)
}

/// The emulator's own log of the last three games, beside its output: it writes it anew each time,
/// and starting the game again to look at a crash erased what the crash said.
fn keep_own_logs(log: &Path, program: &str, own: impl Iterator<Item = PathBuf>) {
    let name = |n: usize| log.with_file_name(format!("emulator-{program}-own-{n}.log"));
    let Some(newest) = own.max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok()) else { return };
    if std::fs::metadata(&newest).map_or(true, |m| m.len() > 8 << 20) {
        return;
    }
    let _ = std::fs::rename(name(2), name(3));
    let _ = std::fs::rename(name(1), name(2));
    let _ = std::fs::copy(newest, name(1));
}

pub(super) fn follow(app: Shared, log: PathBuf, own: Vec<PathBuf>, kept: Vec<PathBuf>, fails: Vec<String>) {
    let since = std::time::SystemTime::now() - Duration::from_secs(2);
    // Bytes already read, per file: the emulator's output, then its own logs.
    let mut read: HashMap<PathBuf, usize> = HashMap::new();
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        let Some(s) = g.as_mut() else { return };
        match s.child.try_wait() {
            Ok(None) => {
                // A game that did not start leaves the emulator on its own screen (an error
                // window waiting for a mouse): closed at once, the error shown by Borne.
                if !fails.is_empty() && !s.stopping && s.failure.is_none() && s.started.elapsed() < WATCH_START {
                    use std::io::{Read, Seek, SeekFrom};
                    let files = std::iter::once(Some(log.clone())).chain(own.iter().map(|p| current_log(p, since))).flatten();
                    for file in files {
                        let mut done = *read.entry(file.clone()).or_insert(0);
                        let Some(len) = std::fs::metadata(&file).map(|m| m.len() as usize).ok() else { continue };
                        if len < done {
                            done = 0; // started again by the emulator
                            read.insert(file.clone(), 0);
                        }
                        if len <= done {
                            continue;
                        }
                        // Only what was written since the last look (a line may straddle the
                        // boundary, hence the 256 back), and never the whole file: an emulator
                        // that writes fast must not be read in full four times a second.
                        let mut start = done.saturating_sub(256);
                        if len - start > 8 << 20 {
                            start = len - (8 << 20);
                        }
                        read.insert(file.clone(), len);
                        let Ok(mut f) = std::fs::File::open(&file) else { continue };
                        if f.seek(SeekFrom::Start(start as u64)).is_err() {
                            continue;
                        }
                        let mut bytes = Vec::new();
                        if f.read_to_end(&mut bytes).is_err() {
                            continue;
                        }
                        if let Some(line) = failure_line(&String::from_utf8_lossy(&bytes), &fails) {
                            s.failure = Some(line);
                            break;
                        }
                    }
                    if s.failure.is_some() {
                        drop(g);
                        stop();
                    }
                }
                continue;
            }
            Ok(Some(status)) => {
                // The program started may hand the game to another process and leave (a launcher
                // script, an AppImage runtime): the game runs as long as its process group does.
                // Only then is the session over, so that a second game cannot start beside it.
                {
                    // Started by `open`: the emulator is gone with it, or made to go.
                    if s.via_open && s.stopping {
                        signal_session(s, crate::sys::Signal::Kill);
                    }
                    if s.group.alive() {
                        // The first process gone (a launcher script), the emulator may still be
                        // writing its save state: ended only once its time is over.
                        if overdue(s) {
                            s.group.signal(crate::sys::Signal::Kill);
                        }
                        continue;
                    }
                    // A Flatpak's sandbox outlives its `flatpak run`: the game runs as long as it.
                    if let Some(id) = s.flatpak.clone() {
                        if flatpak_running(&id) {
                            if overdue(s) {
                                flatpak_kill(&id);
                            }
                            drop(g);
                            std::thread::sleep(Duration::from_millis(700));
                            continue;
                        }
                    }
                }
                // An emulator opened on its own interface: nothing to save, time or stand in for.
                if s.tool {
                    let (program_id, played) = (s.program.clone(), s.started.elapsed().as_secs());
                    let _ = std::fs::copy(&log, log.with_file_name(format!("emulator-{}.log", s.program)));
                    *g = None;
                    drop(g);
                    let kept = if program_id == "retroarch" { crate::devmode::retroarch_collect(&app) } else { 0 };
                    app.db.log("developer", &format!("{program_id} closed after {played} s"));
                    app.emit(json!({ "type": "session", "session": { "running": false, "rom_id": 0, "tool": true, "seconds": played, "error": null, "kept": kept } }));
                    app.emit(json!({ "type": "emulators" }));
                    return;
                }
                let quick = s.started.elapsed() < Duration::from_secs(8) && !s.stopping;
                let failure = s.failure.take().or_else(|| {
                    // A last look, for an emulator that wrote its error and quit at once.
                    let text = std::fs::read_to_string(&log).unwrap_or_default();
                    (!s.stopping && s.started.elapsed() < WATCH_START).then(|| failure_line(&text, &fails)).flatten()
                });
                // Killed by a signal it raised itself (abort, segmentation fault): a crash of the
                // emulator, at any time, said as such rather than by its last log line.
                let crashed = crate::sys::crash(&status).filter(|_| !s.stopping);
                let program_id = s.program.clone();
                let error = failure
                    .map(|l| format!("{} could not start the game: {}", s.emulator, explain(&l)))
                    .or_else(|| crashed.map(|c| crash_message(&s.emulator, &program_id, &c)))
                    .or_else(|| {
                        (!status.success() && quick).then(|| {
                            let t = log_tail(&log);
                            if t.is_empty() {
                                format!("{} stopped at once ({status})", s.emulator)
                            } else {
                                format!("{} stopped at once: {}", s.emulator, explain(&t))
                            }
                        })
                    });
                keep_own_logs(&log, &s.program, kept.iter().filter_map(|p| current_log(p, since)));
                // This emulator's output kept apart (the diagnostic report shows each emulator's
                // last run, not only the last game's).
                let _ = std::fs::copy(&log, log.with_file_name(format!("emulator-{}.log", s.program)));
                let played = s.started.elapsed().as_secs();
                let (rom_id, name, sync) = (s.rom_id, s.name.clone(), s.sync.clone());
                let (group_key, system) = (s.group_key.clone(), s.system.clone());
                // A game that does not run on this emulator (it crashed or refused it early)
                // goes on its partner at once, the player seeing only the game start; noted per
                // game, so the next time starts there directly. One that ran is noted as running.
                if error.is_some() && s.started.elapsed() < RUNS_AFTER {
                    app.db.set_setting(&failed_key(&group_key, &program_id), "1");
                } else if error.is_none() && s.started.elapsed() >= RUNS_AFTER {
                    app.db.delete_setting(&failed_key(&group_key, &program_id));
                }
                let switch_to = error
                    .as_ref()
                    .filter(|_| s.started.elapsed() < RUNS_AFTER)
                    .and_then(|_| partners(&system, &program_id).into_iter().find(|o| !failed_on(&app, &group_key, &o.program)));
                if let Some(other) = switch_to {
                    let _ = std::fs::copy(&log, log.with_file_name(format!("emulator-{}.log", s.program)));
                    let saving = SAVING.lock().unwrap_or_else(|e| e.into_inner());
                    *g = None;
                    drop(g);
                    app.db.log(
                        "play",
                        &format!(
                            "{name}: {} did not run it ({}); started on {} instead",
                            program_id,
                            error.as_deref().unwrap_or(""),
                            other.name
                        ),
                    );
                    drop(saving);
                    let app = app.clone();
                    std::thread::spawn(move || match play(&app, rom_id) {
                        Ok(r) if r["running"] == true => {}
                        Ok(r) => {
                            // Installing or preparing first: it starts by itself once ready.
                            app.emit(json!({ "type": "session", "session": { "running": false, "rom_id": rom_id, "seconds": played, "error": null, "waiting": r } }));
                        }
                        Err(e) => {
                            app.emit(json!({ "type": "session", "session": { "running": false, "rom_id": rom_id, "seconds": played, "error": e } }));
                        }
                    });
                    return;
                }
                // The save is sent while the player already moves on: held by SAVING until done,
                // so that a game started meanwhile waits for it before taking its saves.
                let saving = SAVING.lock().unwrap_or_else(|e| e.into_inner());
                *g = None;
                drop(g);
                app.db.log("play", &format!("{name}: session ended after {played} s ({status})"));
                // A netplay session goes with the game: the friend is told, both sides close.
                crate::netplay::session_ended(rom_id);
                // Recently played and time played, for the library's "Recent" tab and sorting.
                // One that crashed once it ran was played all the same (a child's daily time too).
                if error.is_none() || played >= RUNS_AFTER.as_secs() {
                    if let (Some(p), Some(g)) = (app.active_profile(), app.db.game(rom_id)) {
                        app.db.record_play(&p.id, &g.group_key, played as i64);
                        app.db.record_session(&p.id, &g.group_key, &g.platform_slug, played as i64);
                    }
                }
                // The play time and the screenshots taken, for RomM (sent on their own thread).
                if let Some(p) = app.active_profile() {
                    crate::playlog::record(&app, &p.id, rom_id, &program_id, played);
                }
                app.emit(json!({ "type": "session", "session": { "running": false, "rom_id": rom_id, "seconds": played, "error": error, "saving": sync.is_some() } }));
                let (mut mended, mut edition) = (None, Value::Null);
                let saved = sync.map(|(profile, system, program, rom, emu)| {
                    // Cut off by a crash: the last whole one is back before anything goes to RomM.
                    mended = crate::savecopies::mend(&app, &profile, rom_id, &system, &program, &rom);
                    // Another edition's save: the game went on with it, or would not have it.
                    edition = crate::editions::after(&app, &profile, rom_id, &system, &program, &rom);
                    // As the game leaves it: some emulators write the end of a save as they close.
                    if let Err(e) = crate::savecopies::keep(&app, &profile, rom_id, &system, &program, &rom, &emu) {
                        app.db.log("saves", &format!("game {rom_id}: no copy kept after playing ({e})"));
                    }
                    let sent = crate::savesync::push(&app, &profile, rom_id, &system, &program, &rom, &emu);
                    crate::savesync::played(&app, &profile);
                    sent
                });
                drop(saving);
                let save_note = match &saved {
                    Some(Ok(n)) if *n > 0 => Some("save sent to RomM".to_string()),
                    Some(Err(e)) => Some(e.clone()),
                    _ => None,
                };
                if let Some(n) = &save_note {
                    app.db.log("saves", &format!("{name}: {n}"));
                }
                // A save RomM refused (changed on another device meanwhile): the player chooses.
                let conflicts = app.active_profile().map(|p| crate::savesync::conflicts(&app, &p.id, Some(rom_id))).unwrap_or_default();
                app.emit(json!({ "type": "saves", "rom_id": rom_id, "note": save_note, "conflicts": conflicts, "mended": mended, "edition": edition }));
                return;
            }
            Err(e) => {
                let ended = g.as_ref().map(|s| s.rom_id);
                *g = None;
                drop(g);
                if let Some(rom_id) = ended {
                    crate::netplay::session_ended(rom_id);
                }
                app.emit(json!({ "type": "session", "session": { "running": false, "error": e.to_string() } }));
                return;
            }
        }
    }
}

/// How long the quit question waits before the game goes on by itself (the question may be hidden
/// behind the emulator on some desktops).
pub(super) const ASK_QUIT_FOR: Duration = Duration::from_secs(30);

/// Before the end of a child's time: five minutes, to save in the game.
const TIME_WARNING: Duration = Duration::from_secs(300);
/// Once the time is used: how long the news stays before the game is closed.
const TIME_UP_CLOSE: Duration = Duration::from_secs(60);

/// Pauses the game (its processes stopped) and brings Borne's Guide menu in front with `notice`.
/// Returns false if the game is no longer the one watched or already paused (the notice is then
/// only set).
fn pause_with(app: &Shared, pid: i32, notice: &'static str) -> bool {
    let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = g.as_mut().filter(|s| s.child.id() as i32 == pid && !s.stopping) else { return false };
    s.time_notice = Some(notice);
    let was = s.paused;
    if !was {
        signal_session(s, crate::sys::Signal::Pause);
        s.paused = true;
        s.held = Instant::now();
    }
    drop(g);
    if !was {
        crate::quitkey::hide_game(pid);
    }
    app.emit(json!({ "type": "session", "session": session() }));
    !was
}

/// A child profile's day, watched while its game runs: five minutes before the end the game pauses
/// with the news (to save in the game, then back to it); at the end a RetroArch game is saved where
/// it is (a state, as the Guide menu's "Save here"), paused with the news, and closed a minute
/// later.
pub(super) fn watch_time(app: &Shared, pid: i32, budget: Duration) {
    let app = app.clone();
    std::thread::spawn(move || {
        // Less than the warning's time left at the start: the game page said so already.
        let mut warned = budget <= TIME_WARNING;
        loop {
            std::thread::sleep(Duration::from_secs(5));
            let elapsed = {
                let g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
                match g.as_ref().filter(|s| s.child.id() as i32 == pid && !s.stopping) {
                    Some(s) => s.started.elapsed(),
                    None => return,
                }
            };
            if !warned && elapsed + TIME_WARNING >= budget {
                warned = true;
                if pause_with(&app, pid, "warning") {
                    app.db.log("play", "a child profile's time: five minutes left");
                    let app = app.clone();
                    // Back to the game by itself if the menu stays unanswered (it may be hidden).
                    std::thread::spawn(move || {
                        std::thread::sleep(ASK_QUIT_FOR);
                        let still = SESSION
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .as_ref()
                            .is_some_and(|s| s.child.id() as i32 == pid && s.paused && s.time_notice == Some("warning"));
                        if still {
                            resume(&app);
                        }
                    });
                }
            }
            if elapsed >= budget {
                // Saved where it is first, the game still running (RetroArch's command input).
                let saving = {
                    let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
                    match g.as_mut().filter(|s| s.child.id() as i32 == pid && !s.paused) {
                        Some(s) => s.commands.as_mut().is_some_and(|pipe| {
                            use std::io::Write;
                            pipe.write_all(b"SAVE_STATE\n").and_then(|_| pipe.flush()).is_ok()
                        }),
                        None => false,
                    }
                };
                if saving {
                    std::thread::sleep(Duration::from_secs(2));
                }
                pause_with(&app, pid, "up");
                app.db.log("play", &format!("a child profile's time is used up{}", if saving { " (saved where it was)" } else { "" }));
                std::thread::sleep(TIME_UP_CLOSE);
                let still = SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.child.id() as i32 == pid);
                if still {
                    stop();
                }
                return;
            }
        }
    });
}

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
    signal_session(s, crate::sys::Signal::Pause);
    s.paused = true;
    s.held = Instant::now();
    s.pads_changed = app.pads.lock().unwrap_or_else(|e| e.into_inner()).guids != s.pads;
    drop(g);
    crate::quitkey::hide_game(pid);
    app.emit(json!({ "type": "session", "session": session() }));
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(2));
        let (still, idle) = SESSION
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| (s.paused && s.child.id() as i32 == pid, s.held.elapsed()))
            .unwrap_or((false, Duration::ZERO));
        if !still {
            return;
        }
        if idle >= ASK_QUIT_FOR {
            resume(&app);
            return;
        }
    });
}

/// The game goes on after the quit question: its processes run again, and on macOS the emulator
/// comes back to the front.
pub fn resume(app: &Shared) {
    let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = g.as_mut() else { return };
    // A child's time used up: the game stays paused until it is closed.
    if !s.paused || s.time_notice == Some("up") {
        return;
    }
    s.time_notice = None;
    signal_session(s, crate::sys::Signal::Resume);
    s.paused = false;
    let bundle = s.bundle.clone();
    drop(g);
    crate::quitkey::show_game();
    if let Some(b) = bundle {
        let _ = Command::new("open").arg("-a").arg(b).status();
    }
    app.emit(json!({ "type": "session", "session": session() }));
}

/// The player is in the Guide menu (or reading the manual from it): the game stays paused.
pub fn hold() {
    if let Some(s) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_mut().filter(|s| s.paused) {
        s.held = Instant::now();
    }
}

/// A command of the Guide menu to RetroArch, the game going on: "save_state" or "load_state"
/// (its first slot, as the game page's Continue reads it), or "screenshot" (sent to RomM after
/// the game, `playlog`).
pub fn send_command(app: &Shared, what: &str) -> Result<(), String> {
    if let Some(n) = what.strip_prefix("disc:") {
        return change_disc(app, n.parse::<usize>().map_err(|_| "unknown command")?);
    }
    let line = match what {
        "save_state" => "SAVE_STATE\n",
        "load_state" => "LOAD_STATE\n",
        "screenshot" => "SCREENSHOT\n",
        _ => return Err("unknown command".into()),
    };
    resume(app);
    let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    // Windows: RetroArch's own keys (F2 saves, F4 loads), once its window is back in front.
    if cfg!(windows) && g.as_ref().map(|s| s.program == "retroarch").unwrap_or(false) {
        let key = match what {
            "save_state" => "F2",
            "load_state" => "F4",
            _ => "F8",
        };
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(600));
            crate::sys::press_key(key);
        });
        return Ok(());
    }
    let pipe = g.as_mut().and_then(|s| s.commands.as_mut()).ok_or("this emulator takes no command from Borne")?;
    use std::io::Write;
    pipe.write_all(line.as_bytes()).and_then(|_| pipe.flush()).map_err(|e| e.to_string())
}

/// The lines that take RetroArch from disc `from` to disc `to` (from 0): the tray opened, the next or
/// previous disc as many times as needed, the tray closed — each step its own moment.
fn disc_steps(from: usize, to: usize) -> Vec<&'static str> {
    let mut out = vec!["DISK_EJECT_TOGGLE\n"];
    let step = if to > from { "DISK_NEXT\n" } else { "DISK_PREV\n" };
    out.extend(std::iter::repeat_n(step, from.abs_diff(to)));
    out.push("DISK_EJECT_TOGGLE\n");
    out
}

/// Puts disc `n` (from 1) in, the game going on: RetroArch opens its tray, changes discs and
/// closes it, a moment apart — a game notices an open tray only after a few frames.
fn change_disc(app: &Shared, n: usize) -> Result<(), String> {
    let (from, to) = {
        let g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        let s = g.as_ref().ok_or("no game running")?;
        if s.commands.is_none() || n == 0 || n > s.discs {
            return Err("this game has no such disc".into());
        }
        (s.disc, n - 1)
    };
    if from == to {
        return Ok(());
    }
    resume(app);
    let steps = disc_steps(from, to);
    let last = steps.len() - 1;
    std::thread::spawn(move || {
        for (i, line) in steps.into_iter().enumerate() {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(if i == last { 1500 } else { 400 }));
            }
            let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
            let Some(pipe) = g.as_mut().and_then(|s| s.commands.as_mut()) else { return };
            use std::io::Write;
            if pipe.write_all(line.as_bytes()).and_then(|_| pipe.flush()).is_err() {
                return;
            }
        }
    });
    if let Some(s) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        s.disc = to;
    }
    app.emit(json!({ "type": "session", "session": session() }));
    Ok(())
}

/// Ends the running game (the emulator is asked to quit, then stopped).
/// Borne is quitting: the game closed, its save sent, within `max` (the background process or the
/// next start sends it otherwise).
pub fn stop_and_save(max: Duration) {
    if !stop() {
        return;
    }
    let start = Instant::now();
    while start.elapsed() < max {
        // The save is sent under SAVING, taken before the session is let go.
        let over = SESSION.lock().unwrap_or_else(|e| e.into_inner()).is_none();
        if over && !matches!(SAVING.try_lock(), Err(std::sync::TryLockError::WouldBlock)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn stop() -> bool {
    let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = g.as_mut() else { return false };
    s.stopping = true;
    let pid = s.child.id() as i32;
    let flatpak = s.flatpak.clone();
    // A game paused by the quit question runs again to receive the request (Windows: a frozen
    // window would not read it).
    let was_paused = s.paused;
    if s.paused {
        signal_session(s, crate::sys::Signal::Resume);
        s.paused = false;
    }
    let (app, saving) = (s.app.clone(), s.sync.clone());
    drop(g);
    std::thread::spawn(move || {
        // In the middle of a save: the emulator is closed once it is written.
        if let Some((profile, system, program, rom, _)) = saving {
            // (Paused in the middle of one, the game goes on writing first.)
            if was_paused {
                std::thread::sleep(Duration::from_millis(400));
            }
            crate::savecopies::settled(&app, &profile, &system, &program, &rom, Duration::from_secs(6));
        }
        if let Some(s) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            if s.child.id() as i32 == pid {
                s.asked.get_or_insert_with(Instant::now);
                // In a Flatpak, the emulator itself: `flatpak run` closed instead takes the sandbox
                // down with it, and a save state is never written.
                match flatpak.as_deref().map(flatpak_close) {
                    Some(true) => {}
                    _ => signal_session(s, crate::sys::Signal::Close),
                }
            }
        }
        std::thread::sleep(GRACE);
        if let Some(id) = flatpak.filter(|_| session_pid().map(|p| p as i32) == Some(pid)) {
            flatpak_kill(&id);
        }
        if let Some(s) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            if s.child.id() as i32 == pid {
                signal_session(s, crate::sys::Signal::Kill);
            }
        }
    });
    true
}

#[cfg(test)]
mod disc_tests {
    #[test]
    fn a_disc_change_opens_moves_and_closes() {
        assert_eq!(super::disc_steps(0, 2), vec!["DISK_EJECT_TOGGLE\n", "DISK_NEXT\n", "DISK_NEXT\n", "DISK_EJECT_TOGGLE\n"]);
        assert_eq!(super::disc_steps(2, 1), vec!["DISK_EJECT_TOGGLE\n", "DISK_PREV\n", "DISK_EJECT_TOGGLE\n"]);
    }
}

#[cfg(test)]
mod flatpak_ps_tests {
    #[test]
    fn sandboxes_found_by_application() {
        let text = "org.DolphinEmu.dolphin-emu\t4242\nio.github.lightmaster00.Borne\t17\norg.DolphinEmu.dolphin-emu\t5000\n";
        assert_eq!(super::parse_flatpak_ps(text, "org.DolphinEmu.dolphin-emu"), vec![4242, 5000]);
        assert!(super::parse_flatpak_ps(text, "net.pcsx2.PCSX2").is_empty());
    }
}
