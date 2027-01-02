//! The library: consoles, systems, games' list, collections, media, downloads.

use super::*;

pub(super) fn route(mut req: Request, app: &Shared, roots: &[PathBuf], method: &Method, parts: &[&str], q: &str) -> Option<Request> {
    match (method, parts) {
        (Method::Get, ["api", "v1", "platforms"]) => {
            // With the console images ScreenScraper gave (logo, monochrome logo, photo, frame).
            // Consoles that are one in practice share a tab (library::JOINED): their games are
            // counted under the first.
            // The consoles the player chose (Settings → Consoles) only.
            let mut platforms = app.db.platforms();
            platforms.retain(|p| !crate::consoles::is_hidden(app, &p.slug));
            for (main, parts) in library::JOINED {
                let into = platforms.iter().position(|p| p.slug == *main || parts.contains(&p.slug.as_str()));
                if let Some(i) = into {
                    let (mut roms, mut local) = (0, 0);
                    for p in platforms.iter().filter(|p| parts.contains(&p.slug.as_str())) {
                        roms += p.rom_count;
                        local += p.local_count;
                    }
                    platforms[i].rom_count = roms;
                    platforms[i].local_count = local;
                    platforms[i].name = library::joined_name(main).to_string();
                    let keep = platforms[i].slug.clone();
                    platforms.retain(|p| p.slug == keep || !parts.contains(&p.slug.as_str()));
                }
            }
            let ratios = crate::media::case_ratios(app);
            // Games ready to play here (downloaded, or played from RomM through the mount), per
            // console tab: the library's "Installed" mode shows only the consoles that have some.
            let mut ready: std::collections::HashMap<String, std::collections::HashSet<String>> = Default::default();
            for g in app.db.games(None, None, false).into_iter().filter(|g| g.local_state == "local" || g.linked) {
                let tab = library::JOINED
                    .iter()
                    .find(|(_, parts)| parts.contains(&g.platform_slug.as_str()))
                    .map(|(main, _)| main.to_string())
                    .unwrap_or_else(|| g.platform_slug.clone());
                ready.entry(tab).or_default().insert(g.group_key.clone());
            }
            let list: Vec<Value> = platforms
                .into_iter()
                .map(|p| {
                    let mut v = json!(p);
                    v["case_ar"] = json!(ratios.get(&p.slug));
                    let joined = library::JOINED.iter().find(|(main, parts)| *main == p.slug || parts.contains(&p.slug.as_str()));
                    let tab = joined.map(|(main, _)| main.to_string()).unwrap_or_else(|| p.slug.clone());
                    v["ready_count"] = json!(ready.get(&tab).map(|s| s.len()).unwrap_or(0));
                    let media: Vec<_> = app
                        .db
                        .media_of(&format!("system:{}", p.slug))
                        .into_iter()
                        .filter(|m| std::path::Path::new(&m.path).is_file())
                        .collect();
                    // Which picture of the console it is, so a new choice is not taken from a
                    // cache.
                    v["photo_rev"] = json!(media
                        .iter()
                        .find(|m| m.kind == "photo")
                        .map(|m| format!("{:08x}", crc32fast::hash(m.stamp.as_bytes())))
                        .unwrap_or_default());
                    let kinds: Vec<String> = media.into_iter().map(|m| m.kind).collect();
                    v["art_kinds"] = json!(kinds);
                    v
                })
                .collect();
            ok(req, json!(list))
        }
        // The picture of a console in the Store: another of ScreenScraper's, one's own, or back to
        // Borne's choice ({n} | {path} | {auto: true}).
        (Method::Post, ["api", "v1", "systems", slug, "picture"]) => {
            let b = body_json(&mut req);
            match crate::screenscraper::choose_system_pic(app, slug, &b) {
                Ok(()) => {
                    app.emit(json!({ "type": "platforms" }));
                    ok(req, json!({ "system_pics": crate::screenscraper::system_pics(app) }))
                }
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Post, ["api", "v1", "systems", "pick-picture"]) => {
            match crate::systemfiles::pick_file("Choose a picture of the console") {
                Ok(path) => ok(req, json!({ "path": path })),
                Err(e) => err(req, 400, &e),
            }
        }
        // A 3D model of the console of one's own ({path}: copied into the data folder's consoles/
        // as <slug>.<ext>; {remove: true}: back to Borne's).
        (Method::Post, ["api", "v1", "systems", "pick-model"]) => match crate::systemfiles::pick_file("Choose a 3D model of the console") {
            Ok(path) => ok(req, json!({ "path": path })),
            Err(e) => err(req, 400, &e),
        },
        (Method::Post, ["api", "v1", "systems", slug, "model"]) => {
            let b = body_json(&mut req);
            match super::set_console_model(app, slug, &b) {
                Ok(()) => {
                    app.emit(json!({ "type": "platforms" }));
                    ok(req, json!({ "console_models": super::console_models(app) }))
                }
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Get, ["api", "v1", "systems", slug, "art", kind]) => {
            match app.db.media(&format!("system:{slug}"), kind).filter(|m| std::path::Path::new(&m.path).is_file()) {
                Some(m) => serve_file(req, &m.path, app, roots),
                None => err(req, 404, "no such image for this console"),
            }
        }
        // How many games each personal tab holds (Installed, Favourites, Recent), so the UI
        // shows only the tabs that have something.
        (Method::Get, ["api", "v1", "library", "tabs"]) => {
            use std::collections::HashSet;
            let all: HashSet<String> = app.db.games(None, None, false).into_iter().map(|g| g.group_key).collect();
            let local: HashSet<String> = app.db.games(None, None, true).into_iter().map(|g| g.group_key).collect();
            let stats = app.active_profile().map(|p| app.db.play_stats(&p.id)).unwrap_or_default();
            let fav = stats.iter().filter(|(k, v)| v.2 && all.contains(*k)).count();
            let recent = stats.iter().filter(|(k, v)| v.0.is_some() && all.contains(*k)).count();
            ok(req, json!({ "local": local.len(), "fav": fav, "recent": recent }))
        }
        (Method::Get, ["api", "v1", "library"]) => {
            let platform = query(q, "platform");
            let search = query(q, "q");
            let local = query(q, "local").as_deref() == Some("1");
            let lang = query(q, "lang").unwrap_or_else(|| "en".into());
            // The games' language: the version shown and launched, the language set in the
            // emulator. Titles and summaries stay in the interface's (lang).
            let glang = query(q, "glang").filter(|l| !l.is_empty() && l != "auto").unwrap_or_else(|| lang.clone());
            remember_ui_lang(app, &glang);
            let rows = match platform.as_deref().and_then(library::joined_parts) {
                Some(parts) => parts.iter().flat_map(|p| app.db.games(Some(p), search.as_deref(), local)).collect(),
                None => app.db.games(platform.as_deref(), search.as_deref(), local),
            };
            let hidden = crate::consoles::hidden(app);
            // "Installed" mode: only the versions ready to play here (downloaded, or played from
            // RomM through the mount).
            let ready = query(q, "ready").as_deref() == Some("1");
            let rows: Vec<_> = rows
                .into_iter()
                .filter(|g| !hidden.contains(&g.platform_slug) && (!ready || g.local_state == "local" || g.linked))
                .collect();
            let prefs = app.active_profile().map(|p| app.db.game_prefs(&p.id)).unwrap_or_default();
            crate::screenscraper::set_ui_lang(app, &lang);
            let mut list = library::groups(rows, &prefs, &glang);
            // Titles in the interface language (ScreenScraper), the list ordered on them: by their
            // first three letters, then by release date (library::shelf_order).
            for v in list.iter_mut() {
                crate::screenscraper::localize_listing(app, v, &lang);
            }
            library::shelf_order(&mut list);
            // The profile's record: favourites, recently played; then the tab, filter and order
            // asked.
            let stats = app.active_profile().map(|p| app.db.play_stats(&p.id)).unwrap_or_default();
            let statuses = app.active_profile().map(|p| app.db.statuses(&p.id)).unwrap_or_default();
            for v in list.iter_mut() {
                let (last, secs, fav) = v["group_key"].as_str().and_then(|k| stats.get(k)).cloned().unwrap_or((None, 0, false));
                v["last_played"] = json!(last);
                v["play_seconds"] = json!(secs);
                v["favourite"] = json!(fav);
                v["status"] = json!(v["group_key"].as_str().and_then(|k| statuses.get(k)).map(String::as_str).unwrap_or(""));
            }
            if query(q, "fav").as_deref() == Some("1") {
                list.retain(|v| v["favourite"].as_bool() == Some(true));
            }
            if query(q, "recent").as_deref() == Some("1") {
                list.retain(|v| !v["last_played"].is_null());
            }
            if let Some(genre) = query(q, "genre").filter(|g| !g.is_empty()) {
                list.retain(|v| v["genres"].as_str().map(|g| g.split(", ").any(|x| x == genre)).unwrap_or(false));
            }
            match query(q, "sort").as_deref() {
                Some("played") => list.sort_by_key(|v| std::cmp::Reverse(v["last_played"].as_i64().unwrap_or(0))),
                Some("added") => list.sort_by_key(|v| std::cmp::Reverse(v["rom_id"].as_i64().unwrap_or(0))),
                Some("time") => list.sort_by_key(|v| std::cmp::Reverse(v["play_seconds"].as_i64().unwrap_or(0))),
                _ => {}
            }
            // Which scans exist (spine, backdrop…), so the UI asks only for those. Every game's
            // versions and media read in two queries, not a few per game.
            let mut all_groups = app.db.groups_all();
            let mut all_media = app.db.media_all();
            let mut all_extras = app.db.extras_all();
            for v in list.iter_mut() {
                // Every version of the game counts, even those filtered out (Installed, search).
                let mut kinds = vec![];
                let mut extras: Vec<String> = vec![];
                if let Some(k) = v["group_key"].as_str().map(String::from) {
                    let group = all_groups.remove(&k).unwrap_or_default();
                    let own = v["rom_id"].as_i64().and_then(|id| all_extras.get(&id));
                    // RomM lists it without its file any more: nothing to download.
                    v["missing"] = json!(own.is_some_and(|e| catalog::is_missing(e)));
                    extras.extend(group.iter().filter_map(|g| all_extras.remove(&g.rom_id)));
                    library::fill_media(v, &group);
                    let m = crate::media::summary_of(all_media.remove(&k).unwrap_or_default());
                    kinds.extend(m["kinds"].as_array().cloned().unwrap_or_default());
                    v["media_sizes"] = m["sizes"].clone();
                    v["spine_color"] = m["spine_color"].clone();
                }
                // Its versions' metadata, read once: art kinds and criteria.
                let parsed: Vec<Value> = extras.iter().filter_map(|e| serde_json::from_str(e).ok()).collect();
                kinds.extend(art_kinds_of(&parsed).into_iter().map(Value::String));
                v["art_kinds"] = json!(kinds);
                // What the game is like, for the search's criteria (criteria.rs).
                let (most, codes, themes) =
                    crate::criteria::of(&parsed, v["players"].as_str().unwrap_or(""), v["genres"].as_str().unwrap_or(""));
                v["players_max"] = json!(most);
                v["min_age"] = json!(crate::kids::min_age(&parsed));
                v["criteria"] = json!(codes);
                v["themes"] = json!(themes.join(", "));
                if let Some(r) = v["cover_local"].as_str().and_then(cover_ratio) {
                    v["cover_ar"] = json!(r);
                }
            }
            // A child profile: only the games its age allows (kids.rs).
            if let Some(l) = crate::kids::active(app) {
                list.retain(|v| crate::kids::allows(&l, v["min_age"].as_u64().map(|a| a as u8)));
            }
            ok_tagged(req, json!(list))
        }
        (Method::Get, ["api", "v1", "media", "report"]) => ok(req, crate::media::report(app)),
        (Method::Post, ["api", "v1", "media", "refresh"]) => {
            if too_soon("media-refresh", 30) {
                return ok(req, json!({ "refreshing": true }));
            }
            for p in app.db.clear_media() {
                let _ = std::fs::remove_file(p);
            }
            catalog::sync_everything(app);
            ok(req, json!({ "refreshing": true }))
        }
        (Method::Get, ["api", "v1", "downloads"]) => ok(req, json!(app.db.downloads())),
        // Several games at once: {roms: [ids]}.
        (Method::Post, ["api", "v1", "downloads"]) => {
            let roms: Vec<i64> = body_json(&mut req)["roms"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
            match downloads::enqueue_all(app, &roms) {
                Ok(queued) => {
                    queued.iter().for_each(|id| super::games::choose_version(app, *id));
                    ok(req, json!({ "queued": queued }))
                }
                Err(e) => err(req, 400, &e),
            }
        }
        // Before the others in the queue.
        (Method::Post, ["api", "v1", "downloads", id, "first"]) => {
            let _ = body_json(&mut req);
            if id.parse::<i64>().is_ok_and(|dl| app.db.download_first(dl)) {
                ok(req, json!({ "downloads": app.db.downloads() }))
            } else {
                err(req, 400, "this download cannot do that now")
            }
        }
        // What the installed games take; {roms} deleted from this device.
        (Method::Get, ["api", "v1", "storage"]) => ok(req, downloads::storage(app)),
        (Method::Post, ["api", "v1", "storage", "delete"]) => {
            let roms: Vec<i64> = body_json(&mut req)["roms"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
            let (mut deleted, mut error) = (vec![], Value::Null);
            for id in roms {
                match downloads::delete_local(app, id) {
                    Ok(()) => deleted.push(id),
                    Err(e) => error = json!(e),
                }
            }
            ok(req, json!({ "deleted": deleted, "error": error }))
        }
        // Finished and cancelled downloads leave the list.
        (Method::Delete, ["api", "v1", "downloads"]) => {
            let n = app.db.clear_finished_downloads();
            ok(req, json!({ "cleared": n, "downloads": app.db.downloads() }))
        }
        (Method::Post, ["api", "v1", "downloads", id, action @ ("pause" | "resume")]) => match id.parse::<i64>() {
            Ok(dl) if (if *action == "pause" { downloads::pause(app, dl) } else { downloads::resume(app, dl) }) => {
                ok(req, json!({ "id": dl, "action": action }))
            }
            _ => err(req, 400, "this download cannot do that now"),
        },
        // A failed download starts over from zero: its partial files go (damaged file).
        (Method::Post, ["api", "v1", "downloads", id, "restart"]) => match id.parse::<i64>() {
            Ok(dl) if downloads::restart(app, dl) => ok(req, json!({ "id": dl, "action": "restart" })),
            _ => err(req, 400, "this download cannot do that now"),
        },
        // A shareable text about a download: no token, no personal path.
        (Method::Get, ["api", "v1", "downloads", id, "report"]) => match id.parse::<i64>() {
            Ok(dl) => match downloads::report(app, dl) {
                Ok(text) => ok(req, json!({ "text": text })),
                Err(e) => err(req, 404, &e),
            },
            _ => err(req, 404, "unknown download"),
        },
        (Method::Delete, ["api", "v1", "downloads", id]) => match id.parse::<i64>() {
            Ok(dl) if downloads::cancel(app, dl) => ok(req, json!({ "cancelled": dl })),
            _ => err(req, 404, "unknown or finished download"),
        },

        // ---------- misc ----------
        // The profile's RomM collections, as Borne's games (groups): shown on the home.
        (Method::Get, ["api", "v1", "collections"]) => {
            let list = app
                .active_profile()
                .and_then(|p| app.db.setting(&format!("romm_collections.{}", p.id)))
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .unwrap_or_else(|| json!([]));
            ok(req, list)
        }
        _ => Some(req),
    }
}

/// The games' language (Settings → Language, the interface's by default), as the library is
/// asked with it: the language games are played in when they have it (emulators/launch.rs).
pub(super) fn remember_ui_lang(app: &Shared, lang: &str) {
    if crate::library::EMU_LANGUAGES.contains(&lang) && app.db.setting("ui.lang").as_deref() != Some(lang) {
        app.db.set_setting("ui.lang", lang);
    }
}
