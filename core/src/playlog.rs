//! What a game session leaves on RomM: its play time (RomM's play sessions, for this profile's
//! device) and the screenshots taken during it (the account's gallery for the game, private
//! until shared from RomM). Both wait on disk until RomM has them: a session in the setting
//! `playq.<profile>`, a screenshot as a file in `profiles/<profile>/screenshots/pending/<rom id>/`.
//! Sent right after the game, then again before the next game and after each sync while any wait.
//! Settings › Saves › Play time and screenshots on RomM turns it off (`share_play` = off).

use crate::state::Shared;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Sessions shorter than this are not sent (a game that did not start, a quick look).
const MIN_SECONDS: u64 = 30;
/// At most this many screenshots per session, and per file (RomM's own limit is larger).
const MAX_SHOTS: usize = 30;
const MAX_SHOT_BYTES: u64 = 25 << 20;
/// Sessions kept while RomM is out of reach, the oldest dropped first.
const MAX_QUEUED: usize = 500;

pub fn enabled(app: &Shared) -> bool {
    app.db.setting("share_play").as_deref() != Some("off")
}

fn queue_key(profile: &str) -> String {
    format!("playq.{profile}")
}

fn pending_dir(app: &Shared, profile: &str) -> PathBuf {
    app.paths.profiles().join(profile).join("screenshots").join("pending")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A session that just ended: `seconds` long, ended now, on `program`. Queues it and the
/// screenshots made since it started, then sends what waits (on its own thread).
pub fn record(app: &Shared, profile: &str, rom_id: i64, program: &str, seconds: u64) {
    if !enabled(app) || rom_id <= 0 {
        return;
    }
    let end = now();
    let start = end.saturating_sub(seconds);
    if seconds >= MIN_SECONDS {
        let key = queue_key(profile);
        let mut q: Vec<Value> = app.db.setting(&key).and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
        q.push(json!({
            "rom_id": rom_id,
            "start_time": crate::db::iso_utc(start as i64),
            "end_time": crate::db::iso_utc(end as i64),
            "duration_ms": seconds * 1000,
        }));
        if q.len() > MAX_QUEUED {
            q.drain(..q.len() - MAX_QUEUED);
        }
        app.db.set_setting(&key, &Value::Array(q).to_string());
    }
    // Pictures written during the session (two seconds of slack for the clocks of file systems).
    let since = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(start.saturating_sub(2));
    let dirs = crate::emulators::screenshot_dirs(app, profile, program);
    let shots = new_pictures(&dirs, since);
    if !shots.is_empty() {
        let dest = pending_dir(app, profile).join(rom_id.to_string());
        if std::fs::create_dir_all(&dest).is_ok() {
            for (i, shot) in shots.iter().take(MAX_SHOTS).enumerate() {
                let name = shot.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                // Unique in RomM's gallery (it replaces a file of the same name): the session's
                // end, the picture's rank and its own name.
                let _ = std::fs::copy(shot, dest.join(format!("borne-{end}-{i:02}-{name}")));
            }
            app.db.log("play", &format!("game {rom_id}: {} screenshot(s) to send to RomM", shots.len().min(MAX_SHOTS)));
        }
    }
    let app = app.clone();
    std::thread::spawn(move || flush(&app));
}

fn is_picture(p: &Path) -> bool {
    let ext = p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp")
}

/// Pictures in these folders (and three levels below: Dolphin sorts them by game) changed since
/// `since`, oldest first.
pub fn new_pictures(dirs: &[PathBuf], since: SystemTime) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: u32, since: SystemTime, out: &mut Vec<(SystemTime, PathBuf)>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                if depth < 3 {
                    walk(&p, depth + 1, since, out);
                }
            } else if meta.is_file() && is_picture(&p) && meta.len() > 0 && meta.len() <= MAX_SHOT_BYTES {
                if let Ok(t) = meta.modified() {
                    if t >= since {
                        out.push((t, p));
                    }
                }
            }
        }
    }
    let mut found = vec![];
    for d in dirs {
        walk(d, 0, since, &mut found);
    }
    found.sort();
    found.into_iter().map(|(_, p)| p).collect()
}

/// Sends every profile's waiting sessions and screenshots, each under its own token: what a
/// profile played goes to its own account, whichever profile is shown on screen. One at a time.
pub fn flush(app: &Shared) {
    static BUSY: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let Ok(_busy) = BUSY.try_lock() else { return };
    let profiles: Vec<String> = app.db.profiles().into_iter().map(|p| p.id).collect();
    for id in profiles {
        flush_profile(app, &id);
    }
}

fn flush_profile(app: &Shared, id: &str) {
    let Some(p) = app.db.profiles().into_iter().find(|p| &p.id == id) else { return };
    let Some(client) = app.client_for(id) else { return };
    let device = p.device_id.clone().filter(|d| !d.is_empty());

    // Play sessions, by batches of 100 (RomM's limit). Sent or refused as invalid: dropped;
    // RomM out of reach: kept for next time. RomM skips one it already has (same start).
    let key = queue_key(id);
    let mut q: Vec<Value> = app.db.setting(&key).and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
    let read = q.clone();
    while !q.is_empty() {
        let n = q.len().min(100);
        match client.play_sessions(device.as_deref(), &q[..n]) {
            Ok(r) => {
                app.db.log(
                    "play",
                    &format!("play time sent to RomM: {} session(s), {} already there", r["created_count"], r["skipped_count"]),
                );
                q.drain(..n);
            }
            Err(crate::romm::RommError::Http(code, e)) if (400..500).contains(&code) && code != 408 && code != 429 => {
                app.db.log("play", &format!("RomM refused {n} play session(s): {e}"));
                q.drain(..n);
            }
            Err(e) => {
                app.db.log("play", &format!("play time kept for later: {e}"));
                break;
            }
        }
    }
    // A game may have ended while these were sent: its session, queued meanwhile, stays.
    let mut kept: Vec<Value> = app.db.setting(&key).and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
    kept.retain(|s| !read.contains(s) || q.contains(s));
    if kept.is_empty() {
        app.db.delete_setting(&key);
    } else {
        app.db.set_setting(&key, &Value::Array(kept).to_string());
    }

    // Screenshots, folder by game.
    let root = pending_dir(app, &p.id);
    for game in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        let Some(rom_id) = game.file_name().to_str().and_then(|n| n.parse::<i64>().ok()) else { continue };
        let mut files: Vec<PathBuf> = std::fs::read_dir(game.path()).into_iter().flatten().flatten().map(|e| e.path()).collect();
        files.sort();
        let mut sent = 0;
        for f in files {
            let Ok(data) = std::fs::read(&f) else { continue };
            let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            match client.upload_screenshot(rom_id, &name, &data) {
                Ok(_) => {
                    sent += 1;
                    let _ = std::fs::remove_file(&f);
                }
                // The game is gone from RomM, or the file is not a picture it takes: dropped.
                Err(crate::romm::RommError::Http(code, e)) if (400..500).contains(&code) && code != 408 && code != 429 => {
                    app.db.log("play", &format!("game {rom_id}: RomM refused a screenshot ({e})"));
                    let _ = std::fs::remove_file(&f);
                }
                Err(e) => {
                    app.db.log("play", &format!("game {rom_id}: screenshots kept for later: {e}"));
                    return;
                }
            }
        }
        if sent > 0 {
            app.db.log("play", &format!("game {rom_id}: {sent} screenshot(s) sent to RomM"));
        }
        let _ = std::fs::remove_dir(game.path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pictures_made_since_the_start_are_taken() {
        let d = tempfile::tempdir().unwrap();
        let sub = d.path().join("GALE01");
        std::fs::create_dir_all(&sub).unwrap();
        let old = d.path().join("old.png");
        std::fs::write(&old, b"x").unwrap();
        let t0 = SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(t0).unwrap();
        std::fs::write(sub.join("new.png"), b"x").unwrap();
        std::fs::write(sub.join("notes.txt"), b"x").unwrap();
        std::fs::write(d.path().join("empty.jpg"), b"").unwrap();
        let since = SystemTime::now() - std::time::Duration::from_secs(60);
        let found = new_pictures(&[d.path().to_path_buf(), d.path().join("missing")], since);
        assert_eq!(found, vec![sub.join("new.png")]);
    }

    #[test]
    fn a_session_ended_while_others_are_sent_is_not_lost() {
        let root = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(root.path(), Default::default());
        app.paths.ensure().unwrap();
        let (a, first) = (std::sync::Arc::new(std::sync::Mutex::new(None::<Shared>)), json!({ "rom_id": 1, "start_time": "a" }));
        let (later, seen) = (json!({ "rom_id": 2, "start_time": "b" }), a.clone());
        let both = json!([first, later]).to_string();
        let base = crate::romm::fake(move |_, _, _| {
            // The game ends now, the first session on its way.
            seen.lock().unwrap().as_ref().unwrap().db.set_setting("playq.p", &both);
            (200, json!({ "created_count": 1, "skipped_count": 0 }).to_string().into_bytes())
        });
        *a.lock().unwrap() = Some(app.clone());
        app.db.set_setting("romm_url", &base);
        app.db.add_profile("p", "Light").unwrap();
        app.db.set_paired("p", "light", 1, "");
        app.db.set_setting("active_profile", "p");
        crate::secrets::store(&app.paths, "p", "t").unwrap();
        app.db.set_setting("playq.p", &json!([first]).to_string());
        // (One sends at a time, another test's included: asked again until it is this one's turn.)
        let start = std::time::Instant::now();
        while app.db.setting("playq.p") == Some(json!([first]).to_string()) && start.elapsed().as_secs() < 30 {
            flush(&app);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(app.db.setting("playq.p"), Some(json!([later]).to_string()));
    }
}
