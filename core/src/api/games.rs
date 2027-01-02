//! A game: its page, facts, pictures, videos, manual, save states, settings, versions, play.

use super::*;

pub(super) fn route(mut req: Request, app: &Shared, roots: &[PathBuf], method: &Method, parts: &[&str], q: &str) -> Option<Request> {
    // A child's profile sees only the games its age allows: every route of a game (page, facts,
    // pictures, download, play, cheats, save states, …) asks first, so no corner of a game's page
    // is left open to a child. An unknown id falls through to the routes' own 404.
    if parts.len() > 3 && parts[..3] == ["api", "v1", "games"] {
        if let Ok(rom_id) = parts[3].parse::<i64>() {
            if let Some(g) = app.db.game(rom_id) {
                if !crate::kids::may_play(app, g.rom_id) {
                    return err(req, 403, "this game is not for this profile");
                }
            }
        }
    }
    match (method, parts) {
        // A game group in or out of the active profile's favourites: {on}.
        (Method::Post, ["api", "v1", "games", id, "favourite"]) => {
            let body = body_json(&mut req);
            let on = body["on"].as_bool().unwrap_or(true);
            match crate::mine::set_favourite(app, id.parse().unwrap_or(0), on) {
                Ok(()) => ok(req, json!({ "favourite": on })),
                Err(e) => err(req, 404, &e),
            }
        }
        // Where the player is with it: {status: "todo" | "playing" | "finished" | "dropped" | ""}.
        (Method::Post, ["api", "v1", "games", id, "status"]) => {
            let status = body_json(&mut req)["status"].as_str().unwrap_or("").to_string();
            match crate::mine::set_status(app, id.parse().unwrap_or(0), &status) {
                Ok(()) => ok(req, json!({ "status": status })),
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Get, ["api", "v1", "games", id]) => {
            match id.parse::<i64>().ok().and_then(|i| app.db.game(i)).filter(|g| crate::kids::may_play(app, g.rom_id)) {
                Some(g) => {
                    let versions = app.db.group(&g.group_key);
                    crate::screenscraper::sharpen(app, &g.group_key);
                    let prefs = app.active_profile().and_then(|p| app.db.game_prefs(&p.id).remove(&g.group_key)).unwrap_or((None, None));
                    let mut game = library::version_json(&g);
                    // The profile's record of the game: favourite, last played, time played.
                    let (last, secs, fav) =
                        app.active_profile().and_then(|p| app.db.play_stats(&p.id).get(&g.group_key).cloned()).unwrap_or((None, 0, false));
                    game["favourite"] = json!(fav);
                    game["status"] =
                        json!(app.active_profile().and_then(|p| app.db.statuses(&p.id).remove(&g.group_key)).unwrap_or_default());
                    game["last_played"] = json!(last);
                    game["play_seconds"] = json!(secs);
                    game["missing"] = json!(app.db.game_extra(g.rom_id).is_some_and(|e| catalog::is_missing(&e)));
                    let lang = query(q, "lang").unwrap_or_else(|| "en".into());
                    game["group_key"] = json!(g.group_key);
                    crate::screenscraper::localize(app, &mut game, &lang);
                    let all = if versions.is_empty() { vec![g.clone()] } else { versions.clone() };
                    library::fill_media(&mut game, &versions);
                    let ids: Vec<i64> = std::iter::once(g.rom_id).chain(versions.iter().map(|v| v.rom_id)).collect();
                    let m = crate::media::summary(app, &g.group_key);
                    let mut kinds = m["kinds"].as_array().cloned().unwrap_or_default();
                    kinds.extend(art_kinds(app, &ids).into_iter().map(Value::String));
                    game["art_kinds"] = json!(kinds);
                    game["media_sizes"] = m["sizes"].clone();
                    game["spine_color"] = m["spine_color"].clone();
                    if let Some(r) = game["cover_local"].as_str().and_then(cover_ratio) {
                        game["cover_ar"] = json!(r);
                    }
                    // The emulator the game opens in (its own choice, else the console's).
                    let emulator = crate::emulators::chosen_for_game(app, &g.platform_slug, &g.group_key).map(|e| e.name);
                    let online = crate::netplay::core_for(app, &g).is_some();
                    // The controller the console sees for this game ("" when it has no choice), and
                    // the one the game is known to want.
                    let device = crate::controls::device(app, &g.group_key);
                    let device_wanted = crate::controls::wanted_device(&g.platform_slug, &g.name);
                    // What this console's games need that this machine lacks, the accessory the
                    // game is made for first; and that accessory, found here or not.
                    let hw = crate::consoles::hardware(app);
                    let equipment = crate::equipment::view(&g.platform_slug, &g.name, &hw);
                    let warnings: Vec<Value> = equipment
                        .clone()
                        .into_iter()
                        .chain(crate::consoles::warnings(&g.platform_slug, &hw))
                        .filter(|w| w["missing"] == true)
                        .collect();
                    // Whether this machine runs the console's games well (perf.rs), with what it
                    // has; and, for a game not here yet, whether the disk has room for it.
                    let performance = crate::perf::verdict(&g.platform_slug, &hw).map(|mut v| {
                v["machine"] = json!({ "cpu": crate::perf::tidy(&hw.cpu), "gpu": crate::perf::tidy(&hw.gpu), "threads": hw.threads, "ram_gb": hw.ram_gb });
                v
            });
                    let compat = crate::compat::status(app, g.rom_id);
                    let space = (g.local_state != "local" && !g.linked)
                        .then(|| {
                            crate::perf::space(
                                g.fs_size.max(0) as u64,
                                crate::sys::free_space(&app.paths.library()).or_else(|| crate::sys::free_space(&app.paths.root)),
                            )
                        })
                        .flatten();
                    ok(
                        req,
                        json!({
                            "game": game,
                            "chosen_version": prefs.0,
                            "versions": if versions.is_empty() { vec![g] } else { versions }
                                .iter()
                                .map(library::version_json)
                                .collect::<Vec<_>>(),
                            "emu_language": prefs.1.unwrap_or_else(|| "auto".into()),
                            "warnings": warnings,
                            "performance": performance,
                            // Its compatibility here, with the reasons (compat.rs).
                            "compat": compat,
                            "space": space,
                            "equipment": equipment,
                            "emu_languages": library::EMU_LANGUAGES,
                            "languages": library::game_languages(&all),
                            "install_mode": install_mode(app),
                            "stream": stream::status(app),
                            // What the downloaded files say about themselves (a 3DS dump encrypted
                            // or not), per version: known before pressing Play.
                            "file_notes": all.iter().filter_map(|v| crate::emulators::file_note(v).map(|n| (v.rom_id.to_string(), n))).collect::<serde_json::Map<_, _>>(),
                            "emulator": emulator,
                            // Whether it can be played with a friend over the network.
                            "online": online,
                            "device": device,
                            "device_wanted": device_wanted,
                        }),
                    )
                }
                None => err(req, 404, "unknown game"),
            }
        }
        // The player says it is a hack-ROM, or is not one: {on} (hacks.rs).
        (Method::Post, ["api", "v1", "games", id, "hack"]) => {
            let on = body_json(&mut req)["on"] == true;
            match id.parse::<i64>().map_err(|_| "invalid identifier".to_string()).and_then(|i| crate::hacks::set(app, i, on)) {
                Ok(()) => ok(req, json!({ "hack": on })),
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Get, ["api", "v1", "games", id, "facts"]) => {
            match id.parse::<i64>().ok().filter(|i| app.db.game(*i).is_some()) {
                Some(rom_id) => {
                    let extra: Value = app.db.game_extra(rom_id).and_then(|e| serde_json::from_str(&e).ok()).unwrap_or(Value::Null);
                    let shots = romm_shots(app, rom_id).len() + ss_shots(app, rom_id).len();
                    ok(
                        req,
                        json!({
                            // Credits come from RomM only (no third-party lookups).
                            "facts": Value::Null,
                            "companies": extra["companies"],
                            "franchises": extra["franchises"],
                            "collections": extra["collections"],
                            "game_modes": extra["game_modes"],
                            "age_ratings": extra["age_ratings"],
                            "rating": extra["rating"],
                            "release": extra["release"],
                            // A hack: the official game it is made from, when RomM knows it.
                            "hack_of": extra["hack_of"],
                            "screenshots": shots,
                            // A manual on RomM, this version's or another's (GET …/manual).
                            "manual": std::iter::once(rom_id)
                                .chain(app.db.game(rom_id).map(|g| app.db.group(&g.group_key).into_iter().map(|v| v.rom_id).collect::<Vec<_>>()).unwrap_or_default())
                                .any(|i| app.db.game_extra(i).and_then(|e| serde_json::from_str::<Value>(&e).ok()).map(|x| x["manual"].is_string()).unwrap_or(false)),
                            // RetroAchievements RomM lists for it (GET …/achievements).
                            "achievements": std::iter::once(rom_id)
                                .chain(app.db.game(rom_id).map(|g| app.db.group(&g.group_key).into_iter().map(|v| v.rom_id).collect::<Vec<_>>()).unwrap_or_default())
                                .filter_map(|i| app.db.game_extra(i).and_then(|e| serde_json::from_str::<Value>(&e).ok()))
                                .map(|x| x["achievements"].as_array().map(|a| a.len()).unwrap_or(0))
                                .max()
                                .unwrap_or(0),
                        }),
                    )
                }
                None => err(req, 404, "unknown game"),
            }
        }
        (Method::Post, ["api", "v1", "games", id, "trailer"]) => match id.parse::<i64>() {
            // Asked by the game's page only: a better one may be fetched behind (hdvideo.rs).
            Ok(rom_id) => match crate::hdvideo::best(app, rom_id, trailer(app, rom_id), true) {
                Ok(path) => ok(req, json!({ "path": path })),
                Err(e) => err(req, 404, &e),
            },
            Err(_) => err(req, 400, "invalid identifier"),
        },
        (Method::Post, ["api", "v1", "games", id, "play"]) => match id.parse::<i64>() {
            Ok(rom_id) => {
                // What this console's games need that this machine lacks is asked about before the
                // first game of the console ({anyway: true} once the player has seen it).
                let body = body_json(&mut req);
                let anyway = body["anyway"] == true;
                // {state}: from one of its save states (GET …/states).
                let state = body["state"].as_str().map(String::from);
                // {saves}: the player's choice for saves changed here and on RomM.
                let saves = body["saves"].clone();
                // {players}: the pads' places chosen on the "Who's playing?" screen, player 1
                // first.
                if let Some(g) = app.db.game(rom_id) {
                    let places = body["players"].as_array().map(|a| a.iter().filter_map(|p| p.as_u64().map(|p| p as usize)).collect());
                    crate::controls::choose_players(&g.group_key, places);
                }
                if !crate::kids::may_play(app, rom_id) {
                    return err(req, 403, "this game is not for this profile");
                }
                crate::controls::forget_old_cross(app);
                // Which button is the PlayStation's cross, on a Nintendo pad behind Steam: asked once.
                if app.db.game(rom_id).is_some_and(|g| crate::controls::asks_cross(app, &g.group_key)) && !crate::emulators::playing() {
                    return ok(req, json!({ "ask_cross": true }));
                }
                match crate::consoles::before_play(app, rom_id, anyway) {
                    Some(ask) => ok(req, ask),
                    None => match crate::emulators::play_from(app, rom_id, state.as_deref(), &saves) {
                        Ok(s) => ok(req, s),
                        Err(e) => err(req, 400, &e),
                    },
                }
            }
            Err(_) => err(req, 400, "invalid identifier"),
        },
        // Saves changed here and on RomM since they were last in step, waiting for the player.
        (Method::Get, ["api", "v1", "saves", "conflicts"]) => match app.active_profile() {
            Some(p) => ok(req, json!(crate::savesync::conflicts(app, &p.id, None))),
            None => ok(req, json!([])),
        },
        // The game's saves kept while it was played, whichever version wrote them; {time, rom_id}:
        // back to that one; {apart}: whether this version has a save of its own.
        (Method::Get, ["api", "v1", "games", id, "savecopies"]) => match (id.parse::<i64>(), app.active_profile()) {
            (Ok(rom_id), Some(p)) => ok(req, crate::editions::history(app, &p.id, rom_id)),
            _ => ok(req, json!({ "copies": [] })),
        },
        (Method::Post, ["api", "v1", "games", id, "savecopies"]) => {
            let game = id.parse::<i64>().ok().and_then(|i| app.db.game(i));
            let (Some(g), Some(p)) = (game, app.active_profile()) else { return err(req, 400, "no profile") };
            let Some(e) = crate::emulators::chosen_for_game(app, &g.platform_slug, &g.group_key) else {
                return err(req, 400, "no emulator for this console");
            };
            let b = body_json(&mut req);
            if crate::emulators::starting_or_playing() {
                return err(req, 409, "a game is running: quit it first");
            }
            let rom = std::path::PathBuf::from(g.local_main.as_deref().unwrap_or(&g.fs_name));
            let done = match b["apart"].as_bool() {
                Some(on) => crate::editions::set_apart(app, &p.id, g.rom_id, &g.platform_slug, &e.program, &rom, on),
                None => {
                    let here = (g.platform_slug.as_str(), e.program.as_str(), rom.as_path(), e.core.as_deref().unwrap_or(&e.program));
                    let from = b["rom_id"].as_i64().unwrap_or(g.rom_id);
                    crate::editions::go_back(app, &p.id, g.rom_id, from, b["time"].as_i64().unwrap_or(0), here)
                }
            };
            match done {
                Ok(()) => ok(req, crate::editions::history(app, &p.id, g.rom_id)),
                Err(e) => err(req, 400, &e),
            }
        }
        // The player's choice after a game: {choices: {name: "here" or "there"}}.
        (Method::Post, ["api", "v1", "games", id, "saves"]) => match (id.parse::<i64>(), app.active_profile()) {
            (Ok(rom_id), Some(p)) => {
                let body = body_json(&mut req);
                match crate::savesync::resolve(app, &p.id, rom_id, &body["choices"]) {
                    Ok(left) => ok(req, json!({ "conflicts": left })),
                    Err(e) => err(req, 503, &e),
                }
            }
            (Err(_), _) => err(req, 400, "invalid identifier"),
            (_, None) => err(req, 400, "no profile"),
        },
        // What the player says of the game on this machine: {outcome: works, problem or null}.
        (Method::Post, ["api", "v1", "games", id, "report"]) => match id.parse::<i64>() {
            Ok(rom_id) => {
                let b = body_json(&mut req);
                match crate::compat::set_report(app, rom_id, b["outcome"].as_str().unwrap_or("")) {
                    Ok(_) => ok(req, json!({ "compat": crate::compat::status(app, rom_id) })),
                    Err(e) => err(req, 404, &e),
                }
            }
            Err(_) => err(req, 400, "invalid identifier"),
        },
        (Method::Get, ["api", "v1", "games", id, "achievements"]) => match id.parse::<i64>() {
            Ok(rom_id) => match crate::achievements::list(app, rom_id) {
                Ok(v) => ok(req, v),
                Err(e) => err(req, 404, &e),
            },
            Err(_) => err(req, 400, "invalid identifier"),
        },
        (Method::Get, ["api", "v1", "games", id, "achievements", key, "badge"]) => {
            let locked = query(q, "locked").as_deref() == Some("1");
            match id.parse::<i64>().ok().map(|i| crate::achievements::badge(app, i, key, locked)) {
                // The badge lives in the badges folder, made by Borne: that folder is what
                // serves, never the file's own parent (which would serve any path badge() returned).
                Some(Ok(p)) => serve_file(req, &p.to_string_lossy(), app, &[app.paths.root.join("media").join("badges")]),
                Some(Err(e)) => err(req, 404, &e),
                None => err(req, 400, "invalid identifier"),
            }
        }
        // The active profile's RetroAchievements account: {user, hardcore} (never its password);
        // set with {user, password, hardcore}, forgotten with {user: ""}.
        (Method::Get, ["api", "v1", "retroachievements"]) => {
            let p = app.active_profile().map(|p| p.id).unwrap_or_default();
            ok(req, json!({ "account": crate::achievements::account(app, &p) }))
        }
        (Method::Post, ["api", "v1", "retroachievements"]) => match app.active_profile() {
            Some(p) => {
                let b = body_json(&mut req);
                match crate::achievements::set_account(
                    app,
                    &p.id,
                    b["user"].as_str().unwrap_or(""),
                    b["password"].as_str(),
                    b["hardcore"] == true,
                ) {
                    Ok(()) => ok(req, json!({ "account": crate::achievements::account(app, &p.id) })),
                    Err(e) => err(req, 400, &e),
                }
            }
            None => err(req, 400, "no profile"),
        },
        (Method::Get, ["api", "v1", "games", id, "manual"]) => match id.parse::<i64>() {
            Ok(rom_id) => match manual(app, rom_id) {
                Ok(m) => ok(req, m),
                Err(e) => err(req, 404, &e),
            },
            Err(_) => err(req, 400, "invalid identifier"),
        },
        (Method::Get, ["api", "v1", "games", id, "states"]) => match id.parse::<i64>() {
            Ok(rom_id) => {
                // Those another device left since come behind (event "states").
                crate::elsewhere::look(app, rom_id);
                ok(req, json!(crate::emulators::states(app, rom_id)))
            }
            Err(_) => err(req, 400, "invalid identifier"),
        },
        (Method::Get, ["api", "v1", "games", id, "states", name, "picture"]) => {
            match id.parse::<i64>().ok().and_then(|i| crate::emulators::state_picture(app, i, &percent_decode(name))) {
                // A state's picture: the profile's states folder serves it, never the file's own
                // parent.
                Some(p) => {
                    let profile = app.active_profile().map(|p| p.id).unwrap_or_default();
                    serve_file(req, &p.to_string_lossy(), app, &[app.paths.profiles().join(profile).join("states")])
                }
                None => err(req, 404, "no picture"),
            }
        }
        (Method::Get, ["api", "v1", "games", id, "cheats"]) => match id.parse::<i64>() {
            Ok(rom_id) => ok(req, crate::cheats::list(app, rom_id)),
            Err(_) => err(req, 400, "invalid identifier"),
        },
        (Method::Post, ["api", "v1", "games", id, "cheats"]) => match id.parse::<i64>() {
            Ok(rom_id) => {
                let b = body_json(&mut req);
                let on: Vec<String> =
                    b["on"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).take(500).collect();
                ok(req, crate::cheats::set(app, rom_id, &on))
            }
            Err(_) => err(req, 400, "invalid identifier"),
        },
        // PS2: the .pnach giving the game's cheats {path} | {url} | {pick}.
        (Method::Post, ["api", "v1", "games", id, "cheats", "file"]) => {
            let b = body_json(&mut req);
            let Some(g) = id.parse::<i64>().ok().and_then(|i| app.db.game(i)) else { return err(req, 404, "unknown game") };
            let picked = if b["pick"].as_bool().unwrap_or(false) { crate::systemfiles::pick_file("Borne – .pnach").ok() } else { None };
            match crate::cheats::add_ps2_file(app, &g.group_key, picked.as_deref().or(b["path"].as_str()), b["url"].as_str()) {
                Ok(n) => ok(req, json!({ "cheats": n })),
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Get, ["api", "v1", "games", id, "display"]) => match id.parse::<i64>().ok().and_then(|i| app.db.game(i)) {
            Some(g) => ok(req, crate::gamesettings::view(app, crate::gamesettings::Scope::Game(&g.group_key), &g.platform_slug)),
            None => err(req, 404, "unknown game"),
        },
        (Method::Post, ["api", "v1", "games", id, "display"]) => match id.parse::<i64>().ok().and_then(|i| app.db.game(i)) {
            Some(g) => {
                let b = body_json(&mut req);
                match crate::gamesettings::set(
                    app,
                    crate::gamesettings::Scope::Game(&g.group_key),
                    b["key"].as_str().unwrap_or(""),
                    b["value"].as_str().unwrap_or(""),
                ) {
                    Ok(()) => ok(req, crate::gamesettings::view(app, crate::gamesettings::Scope::Game(&g.group_key), &g.platform_slug)),
                    Err(e) => err(req, 400, &e),
                }
            }
            None => err(req, 404, "unknown game"),
        },
        // The emulator's own options for one game (its program's: gamesettings::EMU_OPTIONS).
        (Method::Get, ["api", "v1", "games", id, "emuoptions"]) => match id.parse::<i64>().ok().and_then(|i| app.db.game(i)) {
            Some(g) => match crate::emulators::chosen_for_game(app, &g.platform_slug, &g.group_key) {
                Some(e) => {
                    let mut v = crate::gamesettings::emu_view(app, &e.program, &g.group_key);
                    v["engine"] = json!(e.name);
                    v["speed"] = json!(crate::gamesettings::speed(app, &e.program, &g.platform_slug, &g.group_key));
                    ok(req, v)
                }
                None => ok(req, json!({ "program": "", "engine": "", "options": [] })),
            },
            None => err(req, 404, "unknown game"),
        },
        (Method::Get, ["api", "v1", "games", id, "controls"]) => match id.parse::<i64>().ok().and_then(|i| app.db.game(i)) {
            Some(g) => {
                let program = crate::emulators::chosen_for_game(app, &g.platform_slug, &g.group_key).map(|e| e.program).unwrap_or_default();
                ok(req, crate::controls::view(app, &g.group_key, &program))
            }
            None => err(req, 404, "unknown game"),
        },
        (Method::Post, ["api", "v1", "games", id, "controls"]) => match id.parse::<i64>().ok().and_then(|i| app.db.game(i)) {
            Some(g) => {
                let b = body_json(&mut req);
                let program = crate::emulators::chosen_for_game(app, &g.platform_slug, &g.group_key).map(|e| e.program).unwrap_or_default();
                match controls_change(app, &g.group_key, &b) {
                    Ok(()) => ok(req, crate::controls::view(app, &g.group_key, &program)),
                    Err(x) => err(req, 400, &x),
                }
            }
            None => err(req, 404, "unknown game"),
        },
        (Method::Post, ["api", "v1", "games", id, "emuoptions"]) => match id.parse::<i64>().ok().and_then(|i| app.db.game(i)) {
            Some(g) => {
                let b = body_json(&mut req);
                let Some(e) = crate::emulators::chosen_for_game(app, &g.platform_slug, &g.group_key) else {
                    return err(req, 400, "no emulator for this console");
                };
                match crate::gamesettings::emu_set(
                    app,
                    &e.program,
                    &g.group_key,
                    b["key"].as_str().unwrap_or(""),
                    b["value"].as_str().unwrap_or(""),
                ) {
                    Ok(()) => {
                        let mut v = crate::gamesettings::emu_view(app, &e.program, &g.group_key);
                        v["engine"] = json!(e.name);
                        v["speed"] = json!(crate::gamesettings::speed(app, &e.program, &g.platform_slug, &g.group_key));
                        ok(req, v)
                    }
                    Err(x) => err(req, 400, &x),
                }
            }
            None => err(req, 404, "unknown game"),
        },
        // Speed first, for a game that slows down here: {on} (speed.rs).
        (Method::Post, ["api", "v1", "games", id, "speed"]) => match id.parse::<i64>().ok().and_then(|i| app.db.game(i)) {
            Some(g) => {
                let on = body_json(&mut req)["on"] == true;
                let Some(e) = crate::emulators::chosen_for_game(app, &g.platform_slug, &g.group_key) else {
                    return err(req, 400, "no emulator for this console");
                };
                match crate::gamesettings::speed_set(app, &e.program, &g.platform_slug, &g.group_key, on) {
                    Ok(()) => ok(req, json!({ "speed": crate::gamesettings::speed(app, &e.program, &g.platform_slug, &g.group_key) })),
                    Err(x) => err(req, 400, &x),
                }
            }
            None => err(req, 404, "unknown game"),
        },
        // A line of one's own in the emulator's settings, for this game ({was, line}: ownlines.rs).
        (Method::Post, ["api", "v1", "games", id, "emulines"]) => match id.parse::<i64>().ok().and_then(|i| app.db.game(i)) {
            Some(g) => {
                let b = body_json(&mut req);
                let Some(e) = crate::emulators::chosen_for_game(app, &g.platform_slug, &g.group_key) else {
                    return err(req, 400, "no emulator for this console");
                };
                let (was, line) = (b["was"].as_str().unwrap_or(""), b["line"].as_str().unwrap_or(""));
                match crate::gamesettings::own_set(app, &e.program, &g.group_key, was, line) {
                    Ok(()) => {
                        let mut v = crate::gamesettings::emu_view(app, &e.program, &g.group_key);
                        v["engine"] = json!(e.name);
                        v["speed"] = json!(crate::gamesettings::speed(app, &e.program, &g.platform_slug, &g.group_key));
                        ok(req, v)
                    }
                    Err(x) => err(req, 400, &x),
                }
            }
            None => err(req, 404, "unknown game"),
        },
        // ({page: true} from the game's page: a better video may be fetched behind, hdvideo.rs.)
        (Method::Post, ["api", "v1", "games", id, "gameplay"]) => match id.parse::<i64>() {
            Ok(rom_id) => {
                let page = body_json(&mut req)["page"] == true;
                match crate::hdvideo::best(app, rom_id, gameplay(app, rom_id), page) {
                    Ok(path) => ok(req, json!({ "path": path })),
                    Err(e) => err(req, 404, &e),
                }
            }
            Err(_) => err(req, 400, "invalid identifier"),
        },
        (Method::Get, ["api", "v1", "games", id, "screenscraper"]) => match id.parse::<i64>().ok().and_then(|i| app.db.game(i)) {
            Some(g) => ok(req, crate::screenscraper::regions(app, &g.group_key)),
            None => err(req, 404, "unknown game"),
        },
        // The game's box for one region, small (the cover settings show the choices as pictures).
        (Method::Get, ["api", "v1", "games", id, "box-preview", region]) => match id.parse::<i64>().ok().and_then(|i| app.db.game(i)) {
            Some(g) => match crate::screenscraper::box_preview(app, &g.group_key, region) {
                Ok(path) => serve_file(req, &path.to_string_lossy(), app, roots),
                Err(e) => err(req, 404, &e),
            },
            None => err(req, 404, "unknown game"),
        },
        // Corrects the game's ScreenScraper match {ss_id} or box region {region} ("" = automatic).
        (Method::Post, ["api", "v1", "games", id, "screenscraper"]) => {
            let body = body_json(&mut req);
            match id.parse::<i64>().ok().and_then(|i| app.db.game(i)) {
                Some(g) => match crate::screenscraper::correct(app, &g.group_key, body["ss_id"].as_i64(), body["region"].as_str()) {
                    Ok(()) => ok(req, json!({ "ok": true })),
                    Err(e) => err(req, 400, &e),
                },
                None => err(req, 404, "unknown game"),
            }
        }
        // With a revision segment (ignored) so the interface can ask again after a correction.
        (Method::Get, ["api", "v1", "games", id, "art", _, kind]) | (Method::Get, ["api", "v1", "games", id, "art", kind]) => {
            match id.parse::<i64>() {
                Ok(rom_id) if ART_KINDS.contains(kind) => match art(app, rom_id, kind) {
                    Ok(path) => serve_file(req, &path.to_string_lossy(), app, roots),
                    Err(e) => err(req, 404, &e),
                },
                _ => err(req, 400, "invalid identifier"),
            }
        }
        (Method::Get, ["api", "v1", "games", id, "screenshots", n]) => match (id.parse::<i64>(), n.parse::<usize>()) {
            (Ok(rom_id), Ok(n)) if n < 8 => match screenshot(app, rom_id, n) {
                Ok(path) => serve_file(req, &path.to_string_lossy(), app, roots),
                Err(e) => err(req, 404, &e),
            },
            _ => err(req, 400, "invalid identifier"),
        },
        // The emulator of one game: its own choice (null: its console's), and the choices.
        (Method::Get, ["api", "v1", "games", id, "emulator"]) => {
            let Some(g) = id.parse::<i64>().ok().and_then(|i| app.db.game(i)) else {
                return err(req, 404, "unknown game");
            };
            let choices: Vec<Value> =
                crate::emulators::engines(&g.platform_slug).iter().map(|e| json!({ "id": e.id, "name": e.name })).collect();
            let own = app.db.setting(&format!("emu_for_game.{}", g.group_key)).filter(|o| choices.iter().any(|c| c["id"] == *o));
            let console = crate::emulators::chosen(app, &g.platform_slug).map(|e| e.id);
            ok(req, json!({ "choices": choices, "own": own, "console": console }))
        }
        (Method::Post, ["api", "v1", "games", id, "emulator"]) => {
            let body = body_json(&mut req);
            let Some(g) = id.parse::<i64>().ok().and_then(|i| app.db.game(i)) else {
                return err(req, 404, "unknown game");
            };
            match crate::emulators::choose_for_game(app, &g.platform_slug, &g.group_key, body["engine"].as_str()) {
                Ok(()) => ok(req, json!({ "ok": true })),
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Post, ["api", "v1", "games", id, "prefs"]) => {
            let body = body_json(&mut req);
            let (Some(g), Some(p)) = (id.parse::<i64>().ok().and_then(|i| app.db.game(i)), app.active_profile()) else {
                return err(req, 404, "unknown game or no active profile");
            };
            let version = body.get("version").map(|v| v.as_i64());
            if let Some(Some(v)) = version {
                if app.db.game(v).map(|x| x.group_key != g.group_key).unwrap_or(true) {
                    return err(req, 400, "this version belongs to another game");
                }
            }
            let lang = body.get("emu_language").map(|v| v.as_str().filter(|l| *l != "auto"));
            if let Some(Some(l)) = lang {
                if !library::EMU_LANGUAGES.contains(&l) {
                    return err(req, 400, "unknown language");
                }
            }
            app.db.set_game_pref(&p.id, &g.group_key, version, lang);
            ok(req, json!({ "ok": true }))
        }
        (Method::Post, ["api", "v1", "games", id, "link"]) => match id.parse::<i64>() {
            Ok(rom_id) => match stream::link(app, rom_id) {
                Ok(path) => {
                    choose_version(app, rom_id);
                    ok(req, json!({ "linked": rom_id, "path": path }))
                }
                // Compressed on RomM: downloaded (and extracted) instead of linked.
                Err(e) if e == stream::COMPRESSED => match downloads::enqueue(app, rom_id) {
                    Ok(id) => ok(req, json!({ "downloading": id })),
                    Err(e) => err(req, 400, &e),
                },
                // No virtual mount here: a temporary copy, downloaded now.
                Err(e) if e == stream::TEMPORARY => match downloads::enqueue_temporary(app, rom_id) {
                    Ok(id) => ok(req, json!({ "downloading": id, "temporary": stream::is_temporary(app, rom_id) })),
                    Err(e) => err(req, 400, &e),
                },
                Err(e) => err(req, 400, &e),
            },
            Err(_) => err(req, 400, "invalid identifier"),
        },
        (Method::Delete, ["api", "v1", "games", id, "link"]) => match id.parse::<i64>() {
            Ok(rom_id) if crate::emulators::playing_rom() == Some(rom_id) => err(req, 400, "a game is running: quit it first"),
            Ok(rom_id) => match stream::unlink(app, rom_id) {
                Ok(()) => ok(req, json!({ "unlinked": rom_id })),
                Err(e) => err(req, 400, &e),
            },
            Err(_) => err(req, 400, "invalid identifier"),
        },
        (Method::Post, ["api", "v1", "games", id, "download"]) => match id.parse::<i64>() {
            Ok(rom_id) => match downloads::enqueue(app, rom_id) {
                Ok(dl) => {
                    choose_version(app, rom_id);
                    ok(req, json!({ "download_id": dl }))
                }
                Err(e) => err(req, 400, &e),
            },
            Err(_) => err(req, 400, "invalid identifier"),
        },
        (Method::Delete, ["api", "v1", "games", id, "local"]) => match id.parse::<i64>() {
            Ok(rom_id) => match downloads::delete_local(app, rom_id) {
                Ok(()) => ok(req, json!({ "deleted": rom_id })),
                Err(e) => err(req, 400, &e),
            },
            Err(_) => err(req, 400, "invalid identifier"),
        },
        _ => Some(req),
    }
}

/// Installing or linking a version makes it the one the active profile sees for that game.
pub(super) fn choose_version(app: &Shared, rom_id: i64) {
    if let (Some(p), Some(g)) = (app.active_profile(), app.db.game(rom_id)) {
        app.db.set_game_pref(&p.id, &g.group_key, Some(Some(rom_id)), None);
    }
}

/// ScreenScraper's screenshots of a game (in game, then its title screen), as stored.
pub(super) fn ss_shots(app: &Shared, rom_id: i64) -> Vec<String> {
    let Some(g) = app.db.game(rom_id) else { return vec![] };
    ["shot", "shot-title"]
        .iter()
        .filter_map(|k| app.db.media(&g.group_key, k))
        .map(|m| m.path)
        .filter(|p| !p.is_empty() && std::path::Path::new(p).is_file())
        .collect()
}

/// RomM's screenshots of a game (their addresses).
pub(super) fn romm_shots(app: &Shared, rom_id: i64) -> Vec<String> {
    let extra: Value = app.db.game_extra(rom_id).and_then(|e| serde_json::from_str(&e).ok()).unwrap_or(Value::Null);
    extra["screenshots"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// A game's n-th screenshot: RomM's first (from the cache, or fetched with the profile's token),
/// then ScreenScraper's.
pub(super) fn screenshot(app: &Shared, rom_id: i64, n: usize) -> Result<PathBuf, String> {
    let shots = romm_shots(app, rom_id);
    if n >= shots.len() {
        return ss_shots(app, rom_id).get(n - shots.len()).map(PathBuf::from).ok_or_else(|| "no such screenshot".to_string());
    }
    let dir = app.paths.screenshots();
    let path = dir.join(format!("{rom_id}-{n}.img"));
    if path.is_file() {
        return Ok(path);
    }
    let remote = &shots[n];
    let client = app.client().ok_or("offline")?;
    let bytes = client.fetch_bytes(remote, 20 * 1024 * 1024).map_err(|e| e.to_string())?;
    if !catalog::looks_like_image(&bytes) {
        return Err("not an image".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, &bytes).and_then(|_| std::fs::rename(&tmp, &path)).map_err(|e| e.to_string())?;
    Ok(path)
}

/// The game's trailer, fetched once from RomM with the profile's token and kept on disk, so
/// the player reads a local file (seeking works, no credentials in a URL). Capped at 300 MB;
/// the oldest trailers are removed past 2 GB.
pub(super) fn trailer(app: &Shared, rom_id: i64) -> Result<PathBuf, String> {
    let g = app.db.game(rom_id).ok_or("unknown game")?;
    // A version without its own trailer uses another version's (same game).
    let (rom_id, remote) = std::iter::once(g.clone())
        .chain(app.db.group(&g.group_key))
        .find_map(|v| v.video_remote.clone().map(|r| (v.rom_id, r)))
        .ok_or("no trailer in RomM for this game")?;
    let remote = catalog::resource_path(&remote);
    let ext = remote
        .split('?')
        .next()
        .and_then(|p| p.rsplit('/').next())
        .and_then(|n| n.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()))
        .filter(|e| ["mp4", "m4v", "webm", "mkv"].contains(&e.as_str()))
        .unwrap_or_else(|| "mp4".into());
    let dir = app.paths.videos();
    let path = dir.join(format!("{rom_id}.{ext}"));
    if path.is_file() {
        return Ok(path);
    }
    let client = app.client().ok_or("offline")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{rom_id}.part"));
    client.fetch_to_file(&remote, &tmp, 300 * 1024 * 1024).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        app.db.log("trailer", &format!("game {rom_id}: {e}"));
        e.to_string()
    })?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    crate::hdvideo::prune(&dir, crate::hdvideo::keep(app));
    Ok(path)
}

/// The game's manual, fetched once from RomM (any version's) and kept on disk: a PDF is read by
/// the interface from its file; Markdown and text are given as they are. Capped at 100 MB.
pub(super) fn manual(app: &Shared, rom_id: i64) -> Result<Value, String> {
    let g = app.db.game(rom_id).ok_or("unknown game")?;
    let (rom_id, remote) = std::iter::once(g.clone())
        .chain(app.db.group(&g.group_key))
        .find_map(|v| {
            let extra: Value = app.db.game_extra(v.rom_id).and_then(|e| serde_json::from_str(&e).ok())?;
            extra["manual"].as_str().map(|m| (v.rom_id, m.to_string()))
        })
        .ok_or("no manual in RomM for this game")?;
    let ext = remote.split('?').next().and_then(|p| p.rsplit_once('.')).map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let kind = match ext.as_str() {
        "pdf" => "pdf",
        "md" => "markdown",
        "txt" => "text",
        _ => return Err("this manual's format cannot be shown".into()),
    };
    let dir = app.paths.manuals();
    let path = dir.join(format!("{rom_id}.{ext}"));
    if !path.is_file() {
        let client = app.client().ok_or("offline")?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let tmp = dir.join(format!("{rom_id}.part"));
        client.fetch_to_file(&catalog::resource_path(&remote), &tmp, 100 * 1024 * 1024).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            app.db.log("manual", &format!("game {rom_id}: {e}"));
            e.to_string()
        })?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    }
    if kind == "pdf" {
        return Ok(json!({ "kind": kind, "path": path }));
    }
    let text = std::fs::read(&path).map_err(|e| e.to_string())?;
    Ok(json!({ "kind": kind, "text": String::from_utf8_lossy(&text).chars().take(400_000).collect::<String>() }))
}

/// A video of the game being played, for the library's video background: ScreenScraper's
/// gameplay capture when there is one, else RomM's trailer. Kept on disk like the trailers.
pub(super) fn gameplay(app: &Shared, rom_id: i64) -> Result<PathBuf, String> {
    let g = app.db.game(rom_id).ok_or("unknown game")?;
    let dir = app.paths.videos();
    match crate::screenscraper::video(app, &g.group_key, &dir) {
        Ok(p) => {
            crate::hdvideo::prune(&dir, crate::hdvideo::keep(app));
            Ok(p)
        }
        Err(ss) => trailer(app, rom_id).map_err(|t| format!("{ss}; {t}")),
    }
}

pub(super) const ART_KINDS: [&str; 10] =
    ["front", "side", "back", "fanart", "logo", "physical", "title", "backdrop", "steamgrid", "marquee"];
