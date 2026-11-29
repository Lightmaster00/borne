//! Disk hygiene: what Borne keeps on disk stays what it uses.
//!
//! After a sync (at most once a day, never during a game): the pictures of games RomM no longer
//! has (covers, scans, art, screenshots) go, with their database rows; the small previews of the
//! cover and console-picture settings are kept under a size; and the database is tidied
//! (`PRAGMA optimize`, and a `VACUUM` once a fifth of it is free pages, after a big clean-up on
//! RomM).
//!
//! Nothing is removed unless the library is there: an empty or failed sync removes nothing.

use crate::state::Shared;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The previews (`media/art/previews`) kept under this size; the oldest go first.
const PREVIEWS_MAX: u64 = 64 * 1024 * 1024;
/// Not more than once in this many seconds.
const EVERY: i64 = 24 * 3600;
/// Files younger than this are left alone: the pictures being fetched right after a sync are
/// written before their database row.
const YOUNG: std::time::Duration = std::time::Duration::from_secs(6 * 3600);

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Runs the clean-up when it is due (a day after the last), in the background.
pub fn after_sync(app: &Shared) {
    let last = app.db.setting("hygiene_at").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    if now() - last < EVERY {
        return;
    }
    let app = app.clone();
    let _ = std::thread::Builder::new().name("borne-hygiene".into()).spawn(move || {
        // Waits for a game to end: the disk and the database are the game's while it runs.
        while crate::emulators::playing() {
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
        let report = run(&app);
        app.db.set_setting("hygiene_at", &now().to_string());
        if report.files > 0 || report.vacuumed {
            app.db.log(
                "hygiene",
                &format!(
                    "{} unused pictures removed ({} MB){}",
                    report.files,
                    report.bytes / (1024 * 1024),
                    if report.vacuumed { ", database compacted" } else { "" }
                ),
            );
        }
    });
}

#[derive(Default, Debug)]
pub struct Report {
    pub files: usize,
    pub bytes: u64,
    pub vacuumed: bool,
}

pub fn run(app: &Shared) -> Report {
    let mut r = Report::default();
    let roms: HashSet<i64> = app.db.rom_ids();
    // No library (a first start, a sync that failed, RomM emptied by mistake): nothing is touched.
    if roms.is_empty() {
        return r;
    }
    // Pictures of game groups that no longer exist: their rows, then their files.
    let groups: HashSet<String> = app.db.group_keys().into_iter().collect();
    let mut kept: HashSet<PathBuf> = HashSet::new();
    for (key, kind, path) in app.db.media_rows() {
        if key.starts_with("system:") || groups.contains(&key) {
            kept.insert(PathBuf::from(&path));
            continue;
        }
        app.db.delete_media(&key, &kind);
        remove(Path::new(&path), &mut r);
    }
    app.db.prune_ss_records();
    for c in app.db.cover_paths() {
        kept.insert(PathBuf::from(c));
    }
    // Covers (`<rom_id>.<ext>`), RomM's art, screenshots (`<rom_id>-…`) and manuals: of games gone.
    for dir in [app.paths.covers(), app.paths.art(), app.paths.screenshots(), app.paths.manuals()] {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            if !p.is_file() || kept.contains(&p) || young(&p) {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if let Some(id) = rom_of(&name) {
                if !roms.contains(&id) {
                    remove(&p, &mut r);
                }
            }
        }
    }
    // The scans of game groups (`art/sets`), kept by the media rows above.
    if let Ok(entries) = std::fs::read_dir(app.paths.art().join("sets")) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() && !kept.contains(&p) && !young(&p) {
                remove(&p, &mut r);
            }
        }
    }
    trim_previews(&app.paths.art().join("previews"), PREVIEWS_MAX, &mut r);
    r.vacuumed = app.db.tidy();
    r
}

/// The game a cached file belongs to, by its name: `12.png`, `12-front.img`, `12-3.img`.
fn rom_of(name: &str) -> Option<i64> {
    let stem = name.split('.').next()?;
    let id = stem.split('-').next()?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    id.parse().ok()
}

fn young(p: &Path) -> bool {
    std::fs::metadata(p).and_then(|m| m.modified()).map(|t| t.elapsed().map(|e| e < YOUNG).unwrap_or(true)).unwrap_or(true)
}

fn remove(p: &Path, r: &mut Report) {
    let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    if std::fs::remove_file(p).is_ok() {
        r.files += 1;
        r.bytes += size;
    }
}

/// The previews over `max` bytes: the least recently made go first.
fn trim_previews(dir: &Path, max: u64, r: &mut Report) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| (m.modified().unwrap_or(std::time::UNIX_EPOCH), m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort_by_key(|f| f.0);
    for (_, size, p) in files {
        if total <= max {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total -= size;
            r.files += 1;
            r.bytes += size;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_game_from_a_file_name() {
        assert_eq!(rom_of("12.png"), Some(12));
        assert_eq!(rom_of("12-front.img"), Some(12));
        assert_eq!(rom_of("7-3.img"), Some(7));
        assert_eq!(rom_of("sys-photo.img"), None);
        assert_eq!(rom_of("06df3897309fdba5-back.jpg"), None);
        assert_eq!(rom_of("previews"), None);
    }

    #[test]
    fn keeps_previews_under_their_size() {
        let d = tempfile::tempdir().unwrap();
        for (i, name) in ["a.png", "b.png", "c.png"].iter().enumerate() {
            let p = d.path().join(name);
            std::fs::write(&p, vec![0u8; 1000]).unwrap();
            let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000 + i as u64);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
        }
        let mut r = Report::default();
        trim_previews(d.path(), 2000, &mut r);
        assert_eq!(r.files, 1);
        assert!(!d.path().join("a.png").exists(), "the oldest goes first");
        assert!(d.path().join("c.png").exists());
    }

    #[test]
    fn tidies_the_database() {
        let d = tempfile::tempdir().unwrap();
        let db = crate::db::Db::open(&d.path().join("t.db")).unwrap();
        db.set_ss_record("gone", "{}");
        db.set_ss_record("system:snes", "{}");
        assert_eq!(db.prune_ss_records(), 1);
        assert!(db.ss_record("system:snes").is_some());
        assert!(db.rom_ids().is_empty());
        // A small database is never compacted.
        assert!(!db.tidy());
    }
}
