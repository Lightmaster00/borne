//! RetroAchievements. Borne never talks to RetroAchievements itself: RetroArch does, with the
//! profile's account (its name and password, the password kept with the profile's secrets), and
//! RomM tells what a game offers (`merged_ra_metadata`, read with the catalog) and what the
//! account earned (`ra_progression` of the RomM account, refreshed by RomM).

use crate::state::Shared;
use serde_json::{json, Value};
use std::path::PathBuf;

/// A game's achievements as the catalog keeps them: id, title, description, points, badges.
pub fn of_rom(v: &Value) -> Value {
    let list: Vec<Value> = v["merged_ra_metadata"]["achievements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let id = a["badge_id"].as_str().map(String::from).or_else(|| a["ra_id"].as_i64().map(|i| i.to_string()))?;
            Some(json!({
                "id": a["ra_id"],
                "title": a["title"],
                "description": a["description"],
                "points": a["points"],
                "order": a["display_order"],
                "badge": a["badge_path"].as_str().or_else(|| a["badge_url"].as_str()),
                "badge_lock": a["badge_path_lock"].as_str().or_else(|| a["badge_url_lock"].as_str()),
                "key": id,
            }))
        })
        .collect();
    json!(list)
}

// ---------- the profile's account ----------

fn user_key(profile: &str) -> String {
    format!("ra.{profile}")
}
fn secret_id(profile: &str) -> String {
    format!("{profile}ra")
}

/// The profile's RetroAchievements account: {user, hardcore} (the password is never answered).
pub fn account(app: &Shared, profile: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(&app.db.setting(&user_key(profile))?).ok()?;
    v["user"].as_str().filter(|u| !u.is_empty())?;
    Some(json!({ "user": v["user"], "hardcore": v["hardcore"].as_bool().unwrap_or(false) }))
}

/// Sets the account (a password given replaces the kept one), or forgets it (user "").
pub fn set_account(app: &Shared, profile: &str, user: &str, password: Option<&str>, hardcore: bool) -> Result<(), String> {
    let user = user.trim();
    if user.is_empty() {
        app.db.delete_setting(&user_key(profile));
        crate::secrets::delete(&app.paths, &secret_id(profile));
        return Ok(());
    }
    if user.len() > 64 || user.chars().any(|c| c.is_control() || c == '"') {
        return Err("invalid RetroAchievements user name".into());
    }
    match password.filter(|p| !p.is_empty()) {
        Some(p) => {
            if p.chars().any(|c| c.is_control() || c == '"') {
                return Err("this password cannot be given to RetroArch".into());
            }
            crate::secrets::store(&app.paths, &secret_id(profile), p).map_err(|e| e.to_string())?
        }
        None if crate::secrets::load(&app.paths, &secret_id(profile)).is_none() => return Err("the account's password is needed".into()),
        None => {}
    }
    app.db.set_setting(&user_key(profile), &json!({ "user": user, "hardcore": hardcore }).to_string());
    Ok(())
}

/// RetroArch's settings for the profile: its achievements on with the account, off without.
pub fn retroarch_lines(app: &Shared, profile: &str) -> Vec<(String, String)> {
    let acc = account(app, profile);
    let pass = acc.as_ref().and_then(|_| crate::secrets::load(&app.paths, &secret_id(profile)));
    match (acc, pass) {
        (Some(a), Some(p)) => vec![
            ("cheevos_enable".into(), "true".into()),
            ("cheevos_username".into(), a["user"].as_str().unwrap_or("").to_string()),
            ("cheevos_password".into(), p),
            ("cheevos_token".into(), String::new()),
            ("cheevos_hardcore_mode_enable".into(), a["hardcore"].as_bool().unwrap_or(false).to_string()),
            ("cheevos_badges_enable".into(), "true".into()),
            ("cheevos_unlock_sound_enable".into(), "true".into()),
            ("cheevos_verbose_enable".into(), "true".into()),
            ("cheevos_auto_screenshot".into(), "false".into()),
        ],
        _ => vec![("cheevos_enable".into(), "false".into())],
    }
}

// ---------- a game's achievements ----------

/// The game's achievements (the version shown, else another of the game with some), with what
/// the RomM account earned.
pub fn list(app: &Shared, rom_id: i64) -> Result<Value, String> {
    let g = app.db.game(rom_id).ok_or("unknown game")?;
    let extra_of = |id: i64| app.db.game_extra(id).and_then(|e| serde_json::from_str::<Value>(&e).ok());
    let (owner, extra) = std::iter::once(rom_id)
        .chain(app.db.group(&g.group_key).iter().map(|v| v.rom_id))
        .filter_map(|id| extra_of(id).map(|e| (id, e)))
        .find(|(_, e)| e["achievements"].as_array().map(|a| !a.is_empty()).unwrap_or(false))
        .ok_or("RomM lists no achievements for this game")?;
    let ra_id = extra["ra_id"].as_i64();
    // What the account earned: RomM's copy of its RetroAchievements progression.
    let progress = app
        .client()
        .and_then(|c| c.me_json().ok())
        .and_then(|me| {
            me["ra_progression"]["results"]
                .as_array()
                .and_then(|r| r.iter().find(|x| x["rom_ra_id"].as_i64() == ra_id && ra_id.is_some()).cloned())
        })
        .unwrap_or(Value::Null);
    let earned: std::collections::HashMap<String, bool> = progress["earned_achievements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e["id"].as_str().map(|id| (id.to_string(), e["date_hardcore"].is_string())))
        .collect();
    let mut items: Vec<Value> = extra["achievements"].as_array().cloned().unwrap_or_default();
    items.sort_by_key(|a| a["order"].as_i64().unwrap_or(0));
    let mut points = (0, 0);
    for a in items.iter_mut() {
        let key = a["id"].as_i64().map(|i| i.to_string()).unwrap_or_default();
        let got = earned.get(&key);
        let p = a["points"].as_i64().unwrap_or(0);
        points.1 += p;
        if got.is_some() {
            points.0 += p;
        }
        a["earned"] = json!(got.is_some());
        a["hardcore"] = json!(got.copied().unwrap_or(false));
        a["badge_url"] = json!(format!("/api/v1/games/{owner}/achievements/{}/badge", a["key"].as_str().unwrap_or("")));
    }
    let profile = app.active_profile().map(|p| p.id).unwrap_or_default();
    Ok(json!({
        "total": items.len(),
        "earned": earned.len().min(items.len()),
        "points": points.0,
        "points_total": points.1,
        "account": account(app, &profile).map(|a| a["user"].clone()),
        "achievements": items,
    }))
}

/// A badge's picture, fetched once from RomM (`locked`: its grey one).
pub fn badge(app: &Shared, rom_id: i64, key: &str, locked: bool) -> Result<PathBuf, String> {
    if key.is_empty() || key.len() > 40 || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err("invalid badge".into());
    }
    let extra: Value = app.db.game_extra(rom_id).and_then(|e| serde_json::from_str(&e).ok()).ok_or("unknown game")?;
    let a =
        extra["achievements"].as_array().and_then(|l| l.iter().find(|a| a["key"].as_str() == Some(key)).cloned()).ok_or("unknown badge")?;
    let remote = a[if locked { "badge_lock" } else { "badge" }].as_str().or_else(|| a["badge"].as_str()).ok_or("no badge")?.to_string();
    let dir = app.paths.root.join("media").join("badges").join(rom_id.to_string());
    let path = dir.join(format!("{key}{}.png", if locked { "_lock" } else { "" }));
    if path.is_file() {
        return Ok(path);
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let client = app.client().ok_or("RomM unreachable")?;
    // Only RomM's own resources: a badge given as another site's address is not fetched.
    let rel = crate::catalog::resource_path(&remote);
    if !rel.starts_with('/') {
        return Err("no badge on RomM".into());
    }
    client.fetch_to_file(&rel, &path, 2 << 20).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_account_goes_to_retroarch() {
        let root = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(root.path(), Default::default());
        app.paths.ensure().unwrap();
        assert_eq!(retroarch_lines(&app, "p1"), vec![("cheevos_enable".to_string(), "false".to_string())]);
        assert!(set_account(&app, "p1", "player", None, false).is_err(), "a first account needs its password");
        set_account(&app, "p1", "player", Some("secret"), true).unwrap();
        let lines = retroarch_lines(&app, "p1");
        let get = |k: &str| lines.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
        assert_eq!(get("cheevos_enable").as_deref(), Some("true"));
        assert_eq!(get("cheevos_username").as_deref(), Some("player"));
        assert_eq!(get("cheevos_password").as_deref(), Some("secret"));
        assert_eq!(get("cheevos_hardcore_mode_enable").as_deref(), Some("true"));
        assert_eq!(account(&app, "p1").unwrap(), json!({ "user": "player", "hardcore": true }));
        // Hardcore changed without the password: the kept one stays.
        set_account(&app, "p1", "player", None, false).unwrap();
        assert_eq!(account(&app, "p1").unwrap()["hardcore"], false);
        set_account(&app, "p1", "", None, false).unwrap();
        assert!(account(&app, "p1").is_none());
        assert_eq!(retroarch_lines(&app, "p1")[0].1, "false");
    }

    #[test]
    fn achievements_read_from_romm() {
        let v = json!({ "merged_ra_metadata": { "achievements": [
            { "ra_id": 12, "badge_id": "4567", "title": "First", "description": "Start", "points": 5, "display_order": 1,
              "badge_path": "roms/3/9/badges/4567.png", "badge_path_lock": "roms/3/9/badges/4567_lock.png" },
            { "ra_id": null, "badge_id": null, "title": "Broken" }
        ] } });
        let a = of_rom(&v);
        assert_eq!(a.as_array().unwrap().len(), 1);
        assert_eq!(a[0]["key"], "4567");
        assert_eq!(a[0]["badge_lock"], "roms/3/9/badges/4567_lock.png");
        assert_eq!(of_rom(&json!({})), json!([]));
    }
}
