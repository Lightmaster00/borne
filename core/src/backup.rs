//! Configuration backup: one zip with everything Borne is set to, and nothing that must not leave
//! the machine.
//!
//!   borne-config-<date>.zip
//!     manifest.json    Borne's version, the format's version, when it was made
//!     settings.json    every setting: general, per console, per game, the controllers' bindings
//!     profiles.json    the profiles and their RomM account — never their tokens
//!     game_prefs.json  each profile's version and language choices
//!
//! Games, saves, BIOS and keys are not here (they live on RomM or in Borne's folders), and no token
//! ever is: after a restore, every profile pairs again. An older backup is migrated; a newer one is
//! refused with a message. A weekly copy is kept in the data folder's `backups/`, the four last ones.

use crate::db::{now, Db};
use serde_json::{json, Map, Value};
use std::io::{Read, Write};
use std::path::Path;

/// The format's version: 1 to start. An older backup is migrated (`migrate`); a newer one refused.
pub const FORMAT: u32 = 1;

/// A setting whose key says a secret could hide in it. None today carries one — tokens, the
/// RetroAchievements password and the ScreenScraper credentials live in `secrets/`, apart from
/// SQLite — but the check stays, so a future secret can never leave by accident. The parent code's
/// hash (`parent_code`) is here for real: it must not be exported.
fn secret_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    ["token", "password", "secret", "parent_code"].iter().any(|w| k.contains(w))
}

/// What belongs to this machine alone, or to this moment: when its weekly copy was made, its screen's
/// shape, the emulators installed, and above all where each save stands with RomM. Those of an
/// older day, or of another machine, would be a lie: a save thought already here, or already sent.
const OF_THIS_MACHINE: &[&str] = &[
    "backup_at",
    "hygiene_at",
    "screen.",
    "savesync.",
    "saveowner.",
    "edition.",
    "elsewhere.",
    "playing.",
    "playq.",
    "sync.",
    "netcache.",
    "redownloaded.",
    "emu_install.",
    "emu_failed.",
    "romm_collections.",
    "favourites_joined.",
    "favourites_denied.",
    "steam_shortcut",
    "migrated.",
];

fn machine_key(key: &str) -> bool {
    OF_THIS_MACHINE.iter().any(|k| key.starts_with(k))
}

/// A setting a backup may only make stricter: a child's limits come back where the profile has
/// none (a new machine), never over the limits its parent set here; a child's remote play
/// (`netplay.<profile>`) never comes back at all — its parent turns it on again with the code.
/// A backup is a file anyone can edit: restoring one must never loosen what a parent decided.
fn import_allowed(db: &Db, key: &str) -> bool {
    if secret_key(key) || machine_key(key) || key.starts_with("netplay.") {
        return false;
    }
    // Developer mode, custom emulator arguments and emulator paths are executable authority: a
    // backup is a file anyone can edit, so restoring one must never smuggle a program to run
    // (`dev.on`, `dev.custom`, `dev.args.*`) or a path to launch (`emu_path.*`) in. They live in
    // `secrets/`'s neighborhood at most, and never come back from a file.
    if key.starts_with("dev.") || key.starts_with("emu_path.") {
        return false;
    }
    // Whose Borne it is now stays: a child's profile is left with the code only.
    if key.starts_with("kid.") || key == "active_profile" {
        return db.setting(key).is_none();
    }
    true
}

/// The largest entry read from a backup: real ones weigh a few kilobytes, so anything bigger is
/// not one (and a compressed bomb never fills the memory).
const MAX_ENTRY: u64 = 8 << 20;

/// The archive's files, in order: the manifest, then one JSON per domain.
fn domains(db: &Db) -> Vec<(String, Vec<u8>)> {
    let settings: Map<String, Value> = db
        .settings_with_prefix("")
        .into_iter()
        .filter(|(k, _)| !secret_key(k) && !machine_key(k))
        .map(|(k, v)| (k, Value::String(v)))
        .collect();
    let profiles: Vec<Value> = db
        .profiles()
        .iter()
        .map(|p| {
            json!({ "id": p.id, "name": p.name, "romm_user": p.romm_user, "kid": if p.kid.is_null() { Value::Null } else { p.kid.clone() } })
        })
        .collect();
    let prefs: Vec<Value> = db
        .all_game_prefs()
        .into_iter()
        .map(|(profile, group, rom, lang)| json!({ "profile": profile, "group": group, "rom_id": rom, "language": lang }))
        .collect();
    let manifest = json!({ "borne": crate::update::VERSION, "format": FORMAT, "created": now() });
    let file = |v: &Value| serde_json::to_vec_pretty(v).unwrap_or_else(|_| b"{}".to_vec());
    vec![
        ("manifest.json".into(), file(&manifest)),
        ("settings.json".into(), file(&Value::Object(settings))),
        ("profiles.json".into(), file(&Value::Array(profiles))),
        ("game_prefs.json".into(), file(&Value::Array(prefs))),
    ]
}

/// The backup as bytes, ready to be written anywhere.
pub fn export_bytes(db: &Db) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in domains(db) {
            w.start_file(name, opts).map_err(|e| e.to_string())?;
            w.write_all(&data).map_err(|e| e.to_string())?;
        }
        w.finish().map_err(|e| e.to_string())?;
    }
    Ok(buf)
}

/// Writes the backup to `dest` (a whole file, never half one) and returns its path.
pub fn export_to(db: &Db, dest: &Path) -> Result<std::path::PathBuf, String> {
    let bytes = export_bytes(db)?;
    crate::paths::write_atomic(dest, &bytes).map_err(|_| format!("{} is not writable", dest.display()))?;
    Ok(dest.to_path_buf())
}

/// The name a backup gets: `borne-config-<date>.zip` (the day, in UTC; no colon, for Windows).
pub fn file_name(day: i64) -> String {
    let iso = crate::db::iso_utc(day);
    format!("borne-config-{}.zip", &iso[..iso.len().min(10)])
}

fn read_entry(archive: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>, name: &str) -> Option<Vec<u8>> {
    let f = archive.by_name(name).ok()?;
    let mut buf = Vec::new();
    f.take(MAX_ENTRY + 1).read_to_end(&mut buf).ok()?;
    if buf.len() as u64 > MAX_ENTRY {
        return None;
    }
    Some(buf)
}

/// Brings an older backup up to the format this Borne reads. Only v1 exists: anything older than
/// that is refused rather than guessed at.
fn migrate(format: u32, domains: Map<String, Value>) -> Result<Map<String, Value>, String> {
    match format {
        1 => Ok(domains),
        _ => Err("this backup is too old for this Borne".into()),
    }
}

/// Puts a backup's settings, profiles and choices back. The profiles come back to pair again: their
/// tokens never left their machine. A newer format is refused; an older one is migrated.
pub fn import_bytes(db: &Db, data: &[u8]) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|_| "this file is not a Borne backup")?;
    let manifest: Value = serde_json::from_slice(&read_entry(&mut archive, "manifest.json").ok_or("no configuration in this file")?)
        .map_err(|_| "this backup is damaged")?;
    let format = manifest.get("format").and_then(Value::as_u64).unwrap_or(0) as u32;
    if format > FORMAT {
        return Err("this backup was made by a newer Borne: update Borne first".into());
    }
    let mut domains: Map<String, Value> = Map::new();
    for name in ["settings.json", "profiles.json", "game_prefs.json"] {
        if let Some(bytes) = read_entry(&mut archive, name) {
            let v: Value = serde_json::from_slice(&bytes).map_err(|_| "this backup is damaged")?;
            domains.insert(name.to_string(), v);
        }
    }
    if domains.is_empty() {
        return Err("no configuration in this file".into());
    }
    let domains = migrate(format, domains)?;

    // Settings: every key but a secret's (a backup made by a careless version could carry one),
    // this machine's own, and those that would loosen a child's limits (`import_allowed`).
    if let Some(Value::Object(settings)) = domains.get("settings.json") {
        for (k, v) in settings {
            if import_allowed(db, k) {
                if let Some(typed) = v.as_str() {
                    // `romm_url` decides where every request goes: a backup that changes it must
                    // carry a sane address (same normalization as when it was typed), never a
                    // scheme-less trick or something ureq would read another way.
                    let s = if k == "romm_url" {
                        match crate::romm::normalize_url(typed) {
                            Ok(norm) => norm,
                            Err(_) => continue,
                        }
                    } else {
                        typed.to_string()
                    };
                    // A profile's token belongs to its server: another one asks to pair again, those
                    // the backup does not know too.
                    if k == "romm_url" && db.setting(k).is_some_and(|now| now != s) {
                        db.profiles().iter().for_each(|p| db.set_unpaired(&p.id));
                    }
                    db.set_setting(k, &s);
                }
            }
        }
    }
    // Profiles: known, to pair again.
    if let Some(Value::Array(profiles)) = domains.get("profiles.json") {
        for p in profiles {
            let id = p["id"].as_str().unwrap_or("");
            let name = p["name"].as_str().unwrap_or("");
            if id.is_empty() || name.is_empty() {
                continue;
            }
            let user = p["romm_user"].as_str();
            let _ = db.restore_profile(id, name, user);
        }
    }
    // Each profile's version and language choices.
    if let Some(Value::Array(prefs)) = domains.get("game_prefs.json") {
        for p in prefs {
            let profile = p["profile"].as_str().unwrap_or("");
            let group = p["group"].as_str().unwrap_or("");
            if profile.is_empty() || group.is_empty() {
                continue;
            }
            let rom = match p.get("rom_id") {
                Some(Value::Null) | None => None,
                Some(v) => v.as_i64(),
            };
            let lang = match p.get("language") {
                Some(Value::Null) | None => None,
                Some(v) => v.as_str(),
            };
            // set_game_pref takes Option<Option<..>>: absent means "leave as it is".
            db.set_game_pref(profile, group, rom.map(Some), lang.map(Some));
        }
    }
    Ok(())
}

/// The weekly automatic copy in the data folder's `backups/`: a week since the last one (the
/// setting says when) and at most the four last ones kept. Called at startup; never blocks long.
pub fn weekly(app: &crate::state::Shared) {
    let last: i64 = app.db.setting("backup_at").and_then(|s| s.parse().ok()).unwrap_or(0);
    if now() - last < 7 * 86400 {
        return;
    }
    let dir = app.paths.backups();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    match export_bytes(&app.db) {
        Ok(bytes) => {
            let path = dir.join(file_name(now()));
            if crate::paths::write_atomic(&path, &bytes).is_ok() {
                app.db.set_setting("backup_at", &now().to_string());
                prune_backups(&dir);
            }
        }
        Err(e) => app.db.log("backup", &format!("the weekly copy could not be made: {e}")),
    }
}

/// Keeps the four last backups of a folder; the older copies go.
pub fn prune_backups(dir: &Path) {
    let mut copies: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().map(|n| n.to_string_lossy().starts_with("borne-config-")).unwrap_or(false))
        .collect();
    copies.sort();
    for old in copies.iter().take(copies.len().saturating_sub(4)) {
        let _ = std::fs::remove_file(old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_db() -> Db {
        let db = Db::memory();
        db.set_setting("romm_url", "https://romm.example");
        db.set_setting("ui_lang", "fr");
        db.set_setting("emu_for.switch", "ryubing");
        db.set_setting("controls.abc.pad", "1");
        // A secret's key, whatever ends up in it: never exported.
        db.set_setting("parent_code", "salt$hash");
        db.set_setting("some_token", "rmm_secret_value");
        db
    }

    #[test]
    fn export_then_import_puts_everything_back() {
        let src = sample_db();
        src.add_profile("p1", "Light").unwrap();
        // The profile's RomM account and its child limits (a setting of its own).
        src.set_paired("p1", "light", 42, "dev1");
        src.set_setting("kid.p1", r#"{"max_age":7,"unrated":false}"#);
        src.set_game_pref("p1", "abc", Some(Some(9)), Some(Some("fr")));

        let bytes = export_bytes(&src).unwrap();
        // No secret in the archive, whatever its key or value: every entry is read back and
        // searched (the archive is compressed, so the raw bytes prove nothing).
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
        let mut text = String::new();
        for i in 0..archive.len() {
            let mut f = archive.by_index(i).unwrap();
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).unwrap();
            text.push_str(&String::from_utf8_lossy(&buf));
        }
        assert!(!text.contains("rmm_secret_value"), "a token-like value left by its key");
        assert!(!text.contains("salt$hash"), "the parent code left");

        let dst = Db::memory();
        import_bytes(&dst, &bytes).unwrap();
        assert_eq!(dst.setting("romm_url").as_deref(), Some("https://romm.example"));
        assert_eq!(dst.setting("ui_lang").as_deref(), Some("fr"));
        assert_eq!(dst.setting("emu_for.switch").as_deref(), Some("ryubing"));
        assert_eq!(dst.setting("controls.abc.pad").as_deref(), Some("1"));
        // The child's limits came back; the parent code did not.
        assert_eq!(dst.setting("kid.p1").as_deref(), Some(r#"{"max_age":7,"unrated":false}"#));
        assert_eq!(dst.setting("parent_code"), None);
        assert_eq!(dst.setting("some_token"), None);
        // The profile is known, to pair again.
        let p = dst.profile("p1").expect("profile back");
        assert_eq!(p.name, "Light");
        assert_eq!(p.romm_user.as_deref(), Some("light"));
        assert!(!p.paired, "a restored profile pairs again");
        // The version and language choice came back.
        let prefs = dst.game_prefs("p1");
        assert_eq!(prefs.get("abc").map(|(r, l)| (r.as_ref().copied(), l.clone())), Some((Some(9), Some("fr".into()))));
    }

    /// A backup is a file anyone can edit: it never loosens a child's limits nor turns its remote
    /// play on, and this machine's own settings stay.
    #[test]
    fn a_backup_never_loosens_what_a_parent_set() {
        let src = Db::memory();
        src.set_setting("kid.p1", r#"{"max_age":18,"unrated":true}"#);
        src.set_setting("netplay.p1", "on");
        src.set_setting("screen.w", "640");
        src.set_setting("ui_lang", "fr");
        let bytes = export_bytes(&src).unwrap();

        let dst = Db::memory();
        dst.set_setting("kid.p1", r#"{"max_age":7,"unrated":false}"#);
        dst.set_setting("screen.w", "1920");
        import_bytes(&dst, &bytes).unwrap();
        assert_eq!(dst.setting("kid.p1").as_deref(), Some(r#"{"max_age":7,"unrated":false}"#));
        assert_eq!(dst.setting("netplay.p1"), None);
        assert_eq!(dst.setting("screen.w").as_deref(), Some("1920"));
        assert_eq!(dst.setting("ui_lang").as_deref(), Some("fr"));
    }

    /// Last month's backup restored today, or here one of another machine: where each save stands with
    /// RomM is not in it, nor taken from one made by an earlier Borne; nobody's token goes to
    /// another server; and a child stays in its profile.
    #[test]
    fn a_backup_says_nothing_of_where_the_saves_stand() {
        let state = ["savesync.p1.4.saves.G.srm", "edition.p1.4", "playing.p1", "saveowner.pcsx2", "emu_install.pcsx2", "playq.p1"];
        let db = Db::memory();
        state.iter().for_each(|k| db.set_setting(k, "then"));
        db.set_setting("romm_url", "https://other.example");
        db.set_setting("active_profile", "parent");
        let settings: Map<String, Value> = db.settings_with_prefix("").into_iter().map(|(k, v)| (k, Value::String(v))).collect();
        let kept: Value = serde_json::from_slice(&domains(&db)[1].1).unwrap();
        assert!(state.iter().all(|k| kept[*k].is_null()), "{kept}");

        // One an earlier Borne made, with everything in it.
        let mut buf = Vec::new();
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        for (name, v) in [("manifest.json", json!({ "format": 1 })), ("settings.json", Value::Object(settings))] {
            w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(v.to_string().as_bytes()).unwrap();
        }
        w.finish().unwrap();
        let here = Db::memory();
        state.iter().for_each(|k| here.set_setting(k, "now"));
        here.set_setting("romm_url", "https://romm.example");
        here.set_setting("active_profile", "child");
        here.add_profile("child", "Zoé").unwrap();
        here.set_paired("child", "zoe", 2, "d");
        import_bytes(&here, &buf).unwrap();
        assert!(state.iter().all(|k| here.setting(k).as_deref() == Some("now")));
        assert_eq!(here.setting("active_profile").as_deref(), Some("child"));
        assert_eq!(here.setting("romm_url").as_deref(), Some("https://other.example"));
        assert!(!here.profile("child").unwrap().paired);
    }

    /// An entry far larger than any backup's is refused, not read into memory.
    #[test]
    fn an_oversized_entry_is_refused() {
        let mut buf = Vec::new();
        {
            let mut w = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            w.start_file("manifest.json", opts).unwrap();
            w.write_all(&vec![b' '; (MAX_ENTRY + 10) as usize]).unwrap();
            w.finish().unwrap();
        }
        assert!(import_bytes(&Db::memory(), &buf).is_err());
    }

    #[test]
    fn a_newer_backup_is_refused_and_a_foreign_file_too() {
        let db = Db::memory();
        // A zip that is not a backup.
        assert!(import_bytes(&db, b"not a zip").is_err());
        // A backup of a newer format: refused with its message.
        let mut buf = Vec::new();
        {
            let mut w = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            w.start_file("manifest.json", opts).unwrap();
            w.write_all(br#"{"borne":"9.9","format":99,"created":0}"#).unwrap();
            w.finish().unwrap();
        }
        let err = import_bytes(&db, &buf).unwrap_err();
        assert_eq!(err, "this backup was made by a newer Borne: update Borne first");
    }

    #[test]
    fn the_weekly_copy_keeps_the_four_last() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::memory();
        // Four copies already there, one older: after a new one, only the four last remain. Names
        // as `file_name` writes them: the day alone — a colon is no file name on Windows.
        for name in
            ["borne-config-2026-11-01.zip", "borne-config-2026-11-08.zip", "borne-config-2026-11-15.zip", "borne-config-2026-11-22.zip"]
        {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        let bytes = export_bytes(&db).unwrap();
        let path = dir.path().join(file_name(1_798_573_205));
        crate::paths::write_atomic(&path, &bytes).unwrap();
        prune_backups(dir.path());
        // The oldest copy went; the four last remain.
        assert!(!dir.path().join("borne-config-2026-11-01.zip").exists());
        let left = std::fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(left, 4);
    }
}
