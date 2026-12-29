//! Syncs the RomM catalog into the local database, and caches covers.
//!
//! The local catalog lets the library be browsed offline. A sync runs
//! at startup (if the active profile is paired), after pairing, and on demand.

use crate::db::GameUpsert;
use crate::romm::RommError;
use crate::state::Shared;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

/// Games per catalog page. Kept modest: RomM serializes a lot per game and slow servers
/// (NAS, Raspberry Pi) can take minutes for large pages.
const PAGE: usize = 100;

/// Year from a Unix timestamp (seconds or milliseconds).
pub fn year_from_timestamp(ts: i64) -> Option<i64> {
    if ts == 0 {
        return None; // RomM returns 0 when the date is unknown
    }
    let secs = if ts.abs() > 100_000_000_000 { ts / 1000 } else { ts };
    let days = secs.div_euclid(86_400);
    // "Civil from days" algorithm (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    (1950..2100).contains(&year).then_some(year)
}

fn join_strings(v: &Value) -> Option<String> {
    let parts: Vec<String> = v
        .as_array()?
        .iter()
        .filter_map(|x| x.as_str().map(String::from).or_else(|| x.get("name").and_then(|n| n.as_str()).map(String::from)))
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

fn non_empty(v: &Value) -> Option<String> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

/// Platform slugs become directory names (library, virtual mount): only `[a-z0-9_-]` is kept,
/// so a server can never make Borne write outside its folders.
pub fn safe_slug(s: &str) -> String {
    let out: String = s
        .chars()
        .map(|c| c.to_ascii_lowercase())
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "unknown".into()
    } else {
        out
    }
}

/// RomM gives some media (trailers) relative to its resources folder ("roms/12/34/video/…");
/// they are served under /assets/romm/resources/.
pub fn resource_path(p: &str) -> String {
    if p.starts_with('/') || p.starts_with("http://") || p.starts_with("https://") {
        p.to_string()
    } else {
        format!("/assets/romm/resources/{}", p.trim_start_matches("./"))
    }
}

pub fn map_rom(v: &Value) -> Option<GameUpsert> {
    let name = non_empty(&v["name"]).or_else(|| non_empty(&v["fs_name_no_tags"])).or_else(|| non_empty(&v["fs_name"]))?;
    // A hack: its own title; and when RomM matched it to the official game, not that game's
    // description and date (hacks.rs).
    let hack = crate::hacks::title_of(v);
    let borrowed = hack.as_deref().is_some_and(|t| crate::hacks::made_from(v, t).is_some());
    let name = hack.clone().unwrap_or(name);
    Some(GameUpsert {
        rom_id: v["id"].as_i64()?,
        platform_id: v["platform_id"].as_i64().unwrap_or(0),
        platform_slug: safe_slug(&non_empty(&v["platform_slug"]).unwrap_or_default()),
        platform_name: non_empty(&v["platform_custom_name"]).or_else(|| non_empty(&v["platform_display_name"])).unwrap_or_default(),
        sort_key: non_empty(&v["name_sort_key"]).filter(|_| hack.is_none()).unwrap_or_else(|| name.to_lowercase()),
        name,
        fs_name: non_empty(&v["fs_name"]).unwrap_or_default(),
        fs_size: v["fs_size_bytes"].as_i64().unwrap_or(0),
        multi_file: v["has_multiple_files"].as_bool().unwrap_or(false),
        summary: non_empty(&v["summary"]).filter(|_| !borrowed),
        year: v["metadatum"]["first_release_date"].as_i64().filter(|_| !borrowed).and_then(year_from_timestamp),
        genres: join_strings(&v["metadatum"]["genres"]),
        regions: join_strings(&v["regions"]),
        languages: join_strings(&v["languages"]),
        revision: non_empty(&v["revision"]),
        group_key: crate::library::group_key(v),
        players: non_empty(&v["metadatum"]["player_count"]),
        sha1: non_empty(&v["sha1_hash"]),
        cover_remote: non_empty(&v["path_cover_large"]).or_else(|| non_empty(&v["url_cover"])),
        video_remote: non_empty(&v["path_video"]).map(|p| resource_path(&p)),
        updated_at: non_empty(&v["updated_at"]),
        extra: Some(extra_of(v).to_string()),
    })
}

/// The version of what Borne reads of a game (`extra_of`…): raised with each field added, so the
/// library is read again once (see the fingerprint in `sync`).
const FIELDS: u32 = 6;

/// What the catalog was listed from: the fields read, RomM's number of games, its consoles.
fn listing_fingerprint(total: usize, consoles: &[(i64, String, String, String, i64)]) -> String {
    let consoles: Vec<String> = consoles.iter().map(|(id, slug, _, name, count)| format!("{id}:{slug}:{name}:{count}")).collect();
    format!("fields {FIELDS}|{total}|{}", consoles.join(","))
}

/// What the game page shows beyond the library row: studios, series, modes, age ratings, rating,
/// screenshots, ids.
pub fn extra_of(v: &Value) -> Value {
    let strings = |x: &Value| -> Vec<String> {
        x.as_array()
            .map(|a| a.iter().filter_map(|s| s.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from)).collect())
            .unwrap_or_default()
    };
    let shots: Vec<String> = strings(&v["merged_screenshots"]).into_iter().take(8).collect();
    // A hack RomM matched to the official game: the game it is made from (hacks.rs).
    let hack_of = crate::hacks::title_of(v).and_then(|t| crate::hacks::made_from(v, &t));
    serde_json::json!({
        "companies": strings(&v["metadatum"]["companies"]),
        "franchises": strings(&v["metadatum"]["franchises"]),
        "collections": strings(&v["metadatum"]["collections"]),
        "game_modes": strings(&v["metadatum"]["game_modes"]),
        // For the search's criteria (criteria.rs): IGDB's themes and keywords (RomM's own when it
        // lists them), and its multiplayer modes.
        "themes": if strings(&v["metadatum"]["themes"]).is_empty() { strings(&v["igdb_metadata"]["themes"]) } else { strings(&v["metadatum"]["themes"]) },
        "keywords": if strings(&v["metadatum"]["keywords"]).is_empty() { strings(&v["igdb_metadata"]["keywords"]) } else { strings(&v["metadatum"]["keywords"]) }
            .into_iter().take(40).collect::<Vec<_>>(),
        "multiplayer": crate::criteria::multiplayer(v),
        "age_ratings": strings(&v["metadatum"]["age_ratings"]),
        // RetroAchievements, as RomM knows them (achievements.rs).
        "ra_id": v["ra_id"],
        "achievements": crate::achievements::of_rom(v),
        // RomM's average of the sources' ratings, out of 100 (null when none rated it).
        "rating": v["metadatum"]["average_rating"].as_f64().filter(|r| *r > 0.0).map(|r| r.round()),
        "screenshots": shots,
        "art": art_of(v),
        "igdb_id": v["igdb_id"].as_i64(),
        // Its trailer on YouTube (hdvideo.rs).
        "youtube": non_empty(&v["youtube_video_id"]),
        // Its file was not found on RomM's disk by the last scan.
        "missing": v["missing_from_fs"] == true,
        // Its manual on RomM (PDF, Markdown or text), fetched when opened (api::games::manual).
        "manual": non_empty(&v["path_manual"]),
        // To ask ScreenScraper directly (Borne's own ScreenScraper account, Settings).
        "ss": {
            "id": v["ss_id"].as_i64(),
            "crc": non_empty(&v["crc_hash"]),
            "md5": non_empty(&v["md5_hash"]),
        },
        "release": v["metadatum"]["first_release_date"].as_i64().filter(|_| hack_of.is_none()),
        "hack_of": hack_of,
    })
}

/// ScreenScraper scans stored by RomM (when enabled in its scan.media): front, spine, back cover,
/// fanart, transparent logo, cartridge or disc. Paths under /assets/romm/resources/.
pub fn art_of(v: &Value) -> Value {
    let ss = &v["ss_metadata"];
    let mut out = serde_json::Map::new();
    for (kind, field) in [
        ("front", "box2d_path"),
        ("side", "box2d_side_path"),
        ("back", "box2d_back_path"),
        ("fanart", "fanart_path"),
        ("logo", "logo_path"),
        ("physical", "physical_path"),
        ("title", "title_screen_path"),
    ] {
        if let Some(p) = ss[field].as_str().map(str::trim).filter(|p| !p.is_empty()) {
            out.insert(kind.into(), Value::String(resource_path(p)));
        }
    }
    Value::Object(out)
}

/// Starts a background sync (no effect if one is already running).
/// The next sync reads every game again (asked for by the player: "Sync now", images refreshed).
pub fn sync_everything(app: &Shared) {
    app.db.set_setting(&format!("sync.fingerprint.{}", app.server_url().unwrap_or_default()), "");
    start_sync(app);
}

pub fn start_sync(app: &Shared) {
    // LaunchBox's index from an earlier version (that source was removed).
    let _ = std::fs::remove_file(app.paths.art().join("launchbox-metadata.zip"));
    {
        let mut s = app.sync.lock().unwrap_or_else(|e| e.into_inner());
        if s.running {
            return;
        }
        s.running = true;
        s.done = 0;
        s.total = 0;
        s.error = None;
    }
    let app = app.clone();
    std::thread::Builder::new()
        .name("borne-sync".into())
        .spawn(move || {
            // The profile it is for: another may be chosen before it ends.
            let who = app.active_profile().map(|p| p.id);
            // A panic (a picture no reader expects…) must not leave it "running": there would be no
            // other sync until Borne is started again.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sync(&app)))
                .unwrap_or_else(|_| Err(RommError::Parse("the sync stopped on an internal error".into())));
            let mut s = app.sync.lock().unwrap_or_else(|e| e.into_inner());
            s.running = false;
            match result {
                Ok(()) => {
                    s.last_sync = Some(crate::db::now());
                    // RomM answers again: play time and screenshots still waiting go now.
                    let app = app.clone();
                    std::thread::spawn(move || crate::playlog::flush(&app));
                }
                Err(e) => {
                    if matches!(e, RommError::Offline(_)) {
                        app.set_online(false);
                    }
                    if matches!(e, RommError::Unauthorized) {
                        if let Some(p) = &who {
                            app.db.set_unpaired(p);
                            app.emit(serde_json::json!({ "type": "profiles", "profiles": app.db.profiles() }));
                        }
                    }
                    app.db.log("sync", &e.to_string());
                    s.error = Some(e.to_string());
                }
            }
            app.emit(serde_json::json!({ "type": "sync", "sync": s.clone() }));
            drop(s);
            // Another profile opened meanwhile, whose own sync was refused: now.
            if who.is_some() && app.active_profile().is_some_and(|p| p.paired && Some(p.id) != who) {
                start_sync(&app);
            }
        })
        .expect("sync thread");
}

fn emit_progress(app: &Shared) {
    let s = app.sync.lock().unwrap_or_else(|e| e.into_inner()).clone();
    app.emit(serde_json::json!({ "type": "sync", "sync": s }));
}

fn sync(app: &Shared) -> Result<(), RommError> {
    let client = app.client().ok_or_else(|| RommError::Http(0, "no paired profile".into()))?;
    let platforms = client.platforms()?;
    app.set_online(true);
    let list: Vec<(i64, String, String, String, i64)> = platforms
        .iter()
        .filter_map(|p| {
            Some((
                p["id"].as_i64()?,
                safe_slug(p["slug"].as_str()?),
                p["fs_slug"].as_str().unwrap_or_default().to_string(),
                p["custom_name"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| p["display_name"].as_str())
                    .or_else(|| p["name"].as_str())
                    .unwrap_or_default()
                    .to_string(),
                p["rom_count"].as_i64().unwrap_or(0),
            ))
        })
        .collect();
    app.db.replace_platforms(&list);
    // ScreenScraper's system id of each console, for Borne's own ScreenScraper lookups.
    let ss_systems: serde_json::Map<String, Value> =
        platforms.iter().filter_map(|p| Some((safe_slug(p["slug"].as_str()?), json!(p["ss_id"].as_i64()?)))).collect();
    app.db.set_setting("ss_systems", &Value::Object(ss_systems).to_string());

    // Nothing changed on RomM since the last full listing (same consoles, same number of games,
    // none updated since): the catalog Borne has is kept as it is, without reading every game
    // again. The fields Borne reads count too: a Borne that reads one more reads it all once.
    // Ten minutes back from the last listing, for a RomM whose clock is ahead.
    let server = app.server_url().unwrap_or_default();
    let key = format!("sync.fingerprint.{server}");
    let listed_key = format!("sync.listed_at.{server}");
    let listing_started = crate::db::now();
    let since = app.db.setting(&listed_key).and_then(|t| t.parse::<i64>().ok());
    let counted = since.and_then(|t| client.roms_changed(&crate::db::iso_utc(t - 600)).ok());
    let fingerprint = counted.map(|(total, _)| listing_fingerprint(total, &list));
    let unchanged = counted.is_some_and(|(_, changed)| changed == 0);
    if unchanged && fingerprint == app.db.setting(&key) && app.db.game_count() > 0 {
        app.db.log("sync", "nothing changed on RomM: the library is kept");
        {
            let mut s = app.sync.lock().unwrap_or_else(|e| e.into_inner());
            s.total = app.db.game_count() as usize;
            s.done = s.total;
        }
        // The rest of a sync still runs: covers and media missing, system files, emulators.
        let a = app.clone();
        std::thread::spawn(move || {
            crate::systemfiles::fill_from_romm(&a);
            crate::emuinstall::install_for_library(&a);
        });
        // The collections change on RomM without the games changing.
        fetch_collections(app, &client);
        crate::mine::sync(app, &client);
        crate::elsewhere::refresh(app);
        fetch_covers(app, &client, app.db.covers_missing());
        crate::media::prefetch(app, &client);
        crate::screenscraper::start(app, false);
        crate::hygiene::after_sync(app);
        return Ok(());
    }
    let sync_id = crate::db::now();
    let before = app.db.groups_of_games();
    let mut offset = 0;
    let mut covers = vec![];
    loop {
        // One retry with a smaller page if the server times out or drops the connection.
        let (items, total) = match client.roms_page(offset, PAGE) {
            Err(RommError::Offline(e)) => {
                app.db.log("sync", &format!("page at {offset} failed ({e}); retrying with a smaller page"));
                client.roms_page(offset, PAGE / 4)?
            }
            other => other?,
        };
        let read = items.len();
        let games: Vec<GameUpsert> = crate::hacks::marked(app, items).iter().filter_map(map_rom).collect();
        covers.extend(app.db.upsert_games(&games, sync_id));
        offset += read;
        {
            let mut s = app.sync.lock().unwrap_or_else(|e| e.into_inner());
            s.done = offset.min(total);
            s.total = total;
        }
        emit_progress(app);
        if read == 0 || offset >= total {
            break;
        }
    }
    // RomM's count can be ahead of its listing (a stale cache after a console is removed): the
    // listing is what was synced, so the progress ends complete rather than stuck at 84 / 1633.
    {
        let mut s = app.sync.lock().unwrap_or_else(|e| e.into_inner());
        s.done = offset;
        s.total = offset;
    }
    let removed = app.db.prune_games(sync_id);
    // The next sync asks RomM what changed since this listing began.
    app.db.set_setting(&key, &listing_fingerprint(offset, &list));
    app.db.set_setting(&listed_key, &listing_started.to_string());
    merge_groups(app);
    follow_groups(app, &before);
    fetch_collections(app, &client);
    crate::mine::sync(app, &client);
    crate::elsewhere::refresh(app);
    app.db.log("sync", &format!("{offset} games synced, {removed} removed"));
    app.emit(serde_json::json!({ "type": "library" }));
    fetch_covers(app, &client, covers);
    crate::media::prefetch(app, &client);
    crate::screenscraper::start(app, false);
    crate::hygiene::after_sync(app);
    // BIOS, keys and firmware RomM keeps, for the consoles that need them.
    let a = app.clone();
    std::thread::spawn(move || {
        crate::systemfiles::fill_from_romm(&a);
        // A console new to the library gets its emulator now, not at its first game.
        crate::emuinstall::install_for_library(&a);
    });
    Ok(())
}

/// The profile's RomM collections, as Borne's games (their groups): kept for the home
/// (`GET /api/v1/collections`). Not reachable: the last ones known stay.
pub fn fetch_collections(app: &Shared, client: &crate::romm::Client) {
    let Some(profile) = app.active_profile() else { return };
    let Ok(list) = client.collections() else { return };
    let group_of: std::collections::HashMap<i64, String> = app
        .db
        .games(None, None, false)
        .into_iter()
        .map(|g| {
            let key = if g.group_key.is_empty() { format!("rom:{}", g.rom_id) } else { g.group_key };
            (g.rom_id, key)
        })
        .collect();
    let out: Vec<serde_json::Value> = list
        .into_iter()
        .filter_map(|(key, name, roms)| {
            let mut groups: Vec<&String> = roms.iter().filter_map(|r| group_of.get(r)).collect();
            groups.sort();
            groups.dedup();
            (!groups.is_empty()).then(|| serde_json::json!({ "key": key, "name": name, "groups": groups }))
        })
        .collect();
    app.db.set_setting(&format!("romm_collections.{}", profile.id), &serde_json::Value::Array(out).to_string());
}

/// Reads games again from what RomM says of them now (one put on the other side by the player).
pub fn read_again(app: &Shared, roms: Vec<Value>) {
    let before = app.db.groups_of_games();
    for v in crate::hacks::marked(app, roms) {
        if let Some(g) = map_rom(&v) {
            app.db.upsert_games(&[g], app.db.seen_sync(v["id"].as_i64().unwrap_or(0)));
        }
    }
    merge_groups(app);
    follow_groups(app, &before);
    app.emit(serde_json::json!({ "type": "library" }));
}

/// RomM lists the game without its file any more (its `extra`, as kept by the sync).
pub fn is_missing(extra: &str) -> bool {
    serde_json::from_str::<Value>(extra).is_ok_and(|e| e["missing"] == true)
}

/// A game whose group changed name as a whole (a hack recognised, a game RomM matched since) keeps
/// what the player has on it: favourite, play time, version, settings, pictures.
fn follow_groups(app: &Shared, before: &std::collections::HashMap<i64, String>) {
    let moved = moved_groups(before, &app.db.groups_of_games());
    for (old, new) in &moved {
        app.db.move_group(old, new);
    }
    if !moved.is_empty() {
        app.db.log("sync", &format!("{} game(s) under a new name: what the player had on them kept", moved.len()));
    }
}

/// The groups that no longer exist and whose games are all in one other group: (old, new).
fn moved_groups(before: &std::collections::HashMap<i64, String>, after: &std::collections::HashMap<i64, String>) -> Vec<(String, String)> {
    use std::collections::{BTreeMap, BTreeSet, HashSet};
    let live: HashSet<&String> = after.values().collect();
    let mut to: BTreeMap<&String, BTreeSet<&String>> = BTreeMap::new();
    for (id, old) in before.iter().filter(|(_, k)| !k.is_empty() && !live.contains(k)) {
        if let Some(new) = after.get(id) {
            to.entry(old).or_default().insert(new);
        }
    }
    to.into_iter().filter(|(_, n)| n.len() == 1).filter_map(|(o, n)| Some((o.clone(), n.into_iter().next()?.clone()))).collect()
}

/// The versions joined again outside a sync (ScreenScraper found some to be one game), with what the
/// player has on them.
pub fn join_versions(app: &Shared) {
    let before = app.db.groups_of_games();
    merge_groups(app);
    follow_groups(app, &before);
}

/// Joins the versions of one game that RomM's ids left apart (see library::merge_groups).
pub fn merge_groups(app: &Shared) {
    let rows: Vec<(i64, String, String, String, Option<String>)> = app
        .db
        .games(None, None, false)
        .into_iter()
        .map(|g| {
            let ss = app.db.media(&g.group_key, "ss").and_then(|m| m.stamp.strip_prefix("found|").map(String::from));
            (g.rom_id, g.platform_slug, g.group_key, g.fs_name, ss)
        })
        .collect();
    let changes = crate::library::merge_groups(&rows);
    if !changes.is_empty() {
        app.db.set_group_keys(&changes);
        app.db.log("sync", &format!("{} version(s) joined to the game they belong to", changes.len()));
    }
}

/// Downloads missing or changed covers with 4 threads.
fn fetch_covers(app: &Shared, client: &crate::romm::Client, covers: Vec<(i64, String, String)>) {
    if covers.is_empty() {
        return;
    }
    app.sync.lock().unwrap_or_else(|e| e.into_inner()).covers_pending = covers.len();
    emit_progress(app);
    let queue = Arc::new(Mutex::new(covers));
    let failed = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let dir = app.paths.covers();
    let mut handles = vec![];
    for _ in 0..4 {
        let (queue, app, client, dir, failed) = (queue.clone(), app.clone(), client.clone(), dir.clone(), failed.clone());
        handles.push(std::thread::spawn(move || loop {
            let Some((rom_id, remote, stamp)) = queue.lock().unwrap_or_else(|e| e.into_inner()).pop() else {
                break;
            };
            let ext = remote
                .split('?')
                .next()
                .and_then(|p| p.rsplit('/').next())
                .and_then(|name| name.rsplit_once('.').map(|(_, e)| e))
                .filter(|e| !e.is_empty() && e.len() <= 4 && e.chars().all(|c| c.is_ascii_alphanumeric()))
                .unwrap_or("img");
            let path = dir.join(format!("{rom_id}.{ext}"));
            if let Ok(bytes) = client.fetch_bytes(&remote, 20 * 1024 * 1024) {
                // RomM may answer an HTML page (proxy login, error page) with 200: keep images
                // only.
                if !looks_like_image(&bytes) {
                    failed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let mut s = app.sync.lock().unwrap_or_else(|e| e.into_inner());
                    s.covers_pending = s.covers_pending.saturating_sub(1);
                    continue;
                }
                let tmp = path.with_extension("tmp");
                if std::fs::write(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, &path).is_ok() {
                    app.db.set_cover(rom_id, &path.to_string_lossy(), &stamp);
                }
            }
            let left = {
                let mut s = app.sync.lock().unwrap_or_else(|e| e.into_inner());
                s.covers_pending = s.covers_pending.saturating_sub(1);
                s.covers_pending
            };
            if left % 20 == 0 {
                app.emit(serde_json::json!({ "type": "library" }));
                emit_progress(&app);
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    let failed = failed.load(std::sync::atomic::Ordering::Relaxed);
    if failed > 0 {
        app.db.log("sync", &format!("{failed} cover(s) were not images and were skipped"));
    }
    app.emit(serde_json::json!({ "type": "library" }));
}

pub fn looks_like_image(b: &[u8]) -> bool {
    b.starts_with(&[0x89, b'P', b'N', b'G'])
        || b.starts_with(&[0xFF, 0xD8, 0xFF])
        || (b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP")
        || b.starts_with(b"GIF8")
        || (b.len() > 12 && &b[4..8] == b"ftyp") // AVIF
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_paths_point_at_resources() {
        assert_eq!(resource_path("roms/3/12/video/video.mp4"), "/assets/romm/resources/roms/3/12/video/video.mp4");
        assert_eq!(resource_path("/assets/romm/resources/x.mp4"), "/assets/romm/resources/x.mp4");
        assert_eq!(resource_path("https://cdn/x.mp4"), "https://cdn/x.mp4");
    }

    #[test]
    fn slugs_are_safe_directory_names() {
        assert_eq!(safe_slug("snes"), "snes");
        assert_eq!(safe_slug("../../etc"), "etc");
        assert_eq!(safe_slug("Genesis/MegaDrive"), "genesis-megadrive");
        assert_eq!(safe_slug(".."), "unknown");
    }

    #[test]
    fn years() {
        assert_eq!(year_from_timestamp(946_684_800), Some(2000));
        assert_eq!(year_from_timestamp(946_684_800_000), Some(2000));
        assert_eq!(year_from_timestamp(509_587_200), Some(1986));
        assert_eq!(year_from_timestamp(0), None);
    }

    #[test]
    fn a_game_under_a_new_name_is_followed_a_split_one_is_not() {
        let m = |l: &[(i64, &str)]| l.iter().map(|(i, k)| (*i, k.to_string())).collect::<std::collections::HashMap<_, _>>();
        let before = m(&[(1, "gba:name:red"), (2, "gba:igdb_id:5"), (3, "gba:igdb_id:5"), (4, "x:a"), (5, "x:a"), (6, "gone")]);
        // 1 recognised as a hack; 3 taken out of the official game, which stays; 4 and 5 apart.
        let after = m(&[(1, "gba:hack:red"), (2, "gba:igdb_id:5"), (3, "gba:hack:blue"), (4, "x:b"), (5, "x:c")]);
        assert_eq!(super::moved_groups(&before, &after), vec![("gba:name:red".to_string(), "gba:hack:red".to_string())]);
    }

    /// A hack RomM matched to the official game stays a game of its own, with its own title.
    #[test]
    fn a_hack_matched_to_the_official_game() {
        let rom = |id: i64, fs: &str| {
            map_rom(&serde_json::json!({
                "id": id, "platform_slug": "gba", "name": "Pokémon FireRed Version", "igdb_id": 1514, "fs_name": fs,
                "name_sort_key": "pokemon firered version", "summary": "The official story.",
                "metadatum": { "first_release_date": 1075334400000i64 }
            }))
            .unwrap()
        };
        let official = rom(1, "Pokemon FireRed (USA).gba");
        let hack = rom(2, "Pokemon Radical Red v4.1 (Hack).gba");
        assert_ne!(official.group_key, hack.group_key);
        assert_eq!(hack.name, "Pokemon Radical Red v4.1");
        assert_eq!((hack.summary, hack.year), (None, None));
        let extra: Value = serde_json::from_str(&hack.extra.unwrap()).unwrap();
        assert_eq!(extra["hack_of"], "Pokémon FireRed Version");
        assert!(extra["release"].is_null());
        assert_eq!(official.name, "Pokémon FireRed Version");
        // Nor joined afterwards by a shared title or ScreenScraper id.
        let rows = vec![
            (1, "gba".to_string(), official.group_key, "Pokemon FireRed (USA).gba".to_string(), Some("7".to_string())),
            (
                3,
                "gba".to_string(),
                crate::hacks::key("gba", "Pokemon FireRed"),
                "Pokemon FireRed (Hack).gba".to_string(),
                Some("7".to_string()),
            ),
        ];
        assert!(crate::library::merge_groups(&rows).is_empty());
    }

    #[test]
    fn maps_romm_item() {
        let v = serde_json::json!({
            "id": 7, "platform_id": 2, "platform_slug": "nes", "platform_display_name": "NES",
            "name": "Pixel Quest", "name_sort_key": "pixel quest", "fs_name": "Pixel Quest (Europe).nes",
            "fs_size_bytes": 40976, "has_multiple_files": false, "summary": "",
            "metadatum": { "first_release_date": 509587200000i64, "genres": ["Action", "Platform"], "player_count": "1-2" },
            "regions": ["Europe"], "sha1_hash": "abc", "path_cover_large": "/assets/x.png?ts=1", "path_video": null,
            "updated_at": "2026-11-08T16:15:31+00:00"
        });
        let g = map_rom(&v).unwrap();
        assert_eq!(g.rom_id, 7);
        assert_eq!(g.year, Some(1986));
        assert_eq!(g.genres.as_deref(), Some("Action, Platform"));
        assert_eq!(g.summary, None, "empty summary ignored");
        assert_eq!(g.cover_remote.as_deref(), Some("/assets/x.png?ts=1"));
    }

    #[test]
    fn versions_joined_by_screenscraper_keep_what_the_player_has() {
        let root = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(root.path(), Default::default());
        let rom = |id: i64, name: &str, igdb: Option<i64>| {
            map_rom(&json!({ "id": id, "platform_slug": "gba", "fs_name": name, "name": name, "igdb_id": igdb })).unwrap()
        };
        app.db.upsert_games(&[rom(1, "Golden Sun (Europe).gba", Some(5)), rom(2, "Ougon no Taiyou (Japan).gba", None)], 1);
        let (one, other) = ("gba:igdb_id:5", app.db.game(2).unwrap().group_key);
        app.db.set_favourite("p", &other, true);
        for k in [one, &other] {
            app.db.set_media(k, "ss", "", 0, 0, "found|77");
        }
        join_versions(&app);
        assert_eq!(app.db.game(2).unwrap().group_key, one);
        assert!(app.db.play_stats("p")[one].2, "still a favourite");
    }
}
