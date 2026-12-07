use crate::state::Shared;
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::choice::{crash_message, failed_key, failed_on, partners, RUNS_AFTER};
use super::{flatpak_kill, flatpak_running, log_tail, play, signal_session, stop, SAVING, SESSION};

/// How long after the start the emulator's output is watched for a game that did not start.
const WATCH_START: Duration = Duration::from_secs(90);

/// The first line of `text` that contains one of `fails` (lowercase).
pub(crate) fn failure_line(text: &str, fails: &[String]) -> Option<String> {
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
fn explain(line: &str) -> String {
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
fn current_log(path: &Path, since: std::time::SystemTime) -> Option<PathBuf> {
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let file = if path.is_dir() {
        std::fs::read_dir(path).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_file()).max_by_key(|p| modified(p))?
    } else {
        path.to_path_buf()
    };
    (modified(&file)? >= since).then_some(file)
}

pub(crate) fn follow(app: Shared, log: PathBuf, own: Vec<PathBuf>, fails: Vec<String>) {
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
                    let files = std::iter::once(Some(log.clone())).chain(own.iter().map(|p| current_log(p, since))).flatten();
                    for file in files {
                        let bytes = std::fs::read(&file).unwrap_or_default();
                        let done = read.entry(file).or_insert(0);
                        if bytes.len() < *done {
                            *done = 0; // started again by the emulator
                        }
                        if bytes.len() > *done {
                            let start = done.saturating_sub(256);
                            *done = bytes.len();
                            if let Some(line) = failure_line(&String::from_utf8_lossy(&bytes[start..]), &fails) {
                                s.failure = Some(line);
                                break;
                            }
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
                #[cfg(unix)]
                {
                    // Started by `open`: the emulator is gone with it, or made to go.
                    if s.via_open && s.stopping {
                        signal_session(s, libc::SIGKILL);
                    }
                    let pgid = s.child.id() as i32;
                    if unsafe { libc::kill(-pgid, 0) } == 0 {
                        if s.stopping {
                            unsafe { libc::kill(-pgid, libc::SIGKILL) };
                        }
                        continue;
                    }
                    // A Flatpak's sandbox outlives its `flatpak run`: the game runs as long as it.
                    if let Some(id) = s.flatpak.clone() {
                        if flatpak_running(&id) {
                            if s.stopping {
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
                let crashed = {
                    use std::os::unix::process::ExitStatusExt;
                    status.signal().filter(|n| {
                        !s.stopping && [libc::SIGABRT, libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGFPE, libc::SIGTRAP].contains(n)
                    })
                };
                let program_id = s.program.clone();
                let error = failure
                    .map(|l| format!("{} could not start the game: {}", s.emulator, explain(&l)))
                    .or_else(|| crashed.map(|n| crash_message(&s.emulator, &program_id, n)))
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
                // Recently played and time played, for the library's "Recent" tab and sorting.
                if error.is_none() {
                    if let (Some(p), Some(g)) = (app.active_profile(), app.db.game(rom_id)) {
                        app.db.record_play(&p.id, &g.group_key, played as i64);
                    }
                }
                app.emit(json!({ "type": "session", "session": { "running": false, "rom_id": rom_id, "seconds": played, "error": error, "saving": sync.is_some() } }));
                let saved = sync.map(|(profile, system, program, rom, emu)| {
                    crate::savesync::push(&app, &profile, rom_id, &system, &program, &rom, &emu)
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
                app.emit(json!({ "type": "saves", "rom_id": rom_id, "note": save_note }));
                return;
            }
            Err(e) => {
                *g = None;
                drop(g);
                app.emit(json!({ "type": "session", "session": { "running": false, "error": e.to_string() } }));
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emulators::{log_tail, program};

    #[test]
    fn harmless_warnings_never_stop_a_game() {
        // Azahar loads its own replacements for these: the game goes on (stopping it there
        // killed Pokémon X a few seconds in).
        let fails: Vec<String> = program("azahar").unwrap().fails.iter().map(|f| f.to_lowercase()).collect();
        for line in [
            "[   2.700898] Service.FS <Warning> core/file_sys/archive_ncch.cpp:OpenFile:187: Shared Font file missing. Loading open source replacement from memory",
            "[   3.219994] Service.FS <Warning> core/file_sys/archive_ncch.cpp:OpenFile:200: Bad Word List file missing. Loading open source replacement from memory",
            "[   4.221461] Service.FS <Warning> core/file_sys/archive_ncch.cpp:OpenFile:181: Country list file missing. Loading open source replacement from memory",
        ] {
            assert_eq!(failure_line(line, &fails), None, "{line}");
        }
    }

    #[test]
    fn failure_lines_read_plainly() {
        let fails = vec!["failed to load rom".to_string()];
        let l = failure_line("[   0.679377] Core <Critical> core/core.cpp:308:Load: Failed to load ROM (Error 52)!\n", &fails);
        assert_eq!(l.as_deref(), Some("Failed to load ROM (Error 52)!"));
        let d = std::env::temp_dir().join(format!("borne-tail-{}", std::process::id()));
        std::fs::write(&d, "[INFO] =====\n[libretro ERROR] [BOOT] Unknown game\n[ERROR] [Content] Failed to load content.\n").unwrap();
        assert_eq!(log_tail(&d), "Unknown game · Failed to load content.");
        let _ = std::fs::remove_file(&d);
    }
}
