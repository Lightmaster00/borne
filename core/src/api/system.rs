//! The core itself: hello, status, diagnostics and reports, the RomM server, sync, settings,
//! updates, the game session, Steam, the interface's own reports.

use super::*;

pub(super) fn route(mut req: Request, app: &Shared, _roots: &[PathBuf], method: &Method, parts: &[&str], q: &str) -> Option<Request> {
    match (method, parts) {
        (Method::Get, ["api", "v1", "hello"]) => ok(req, json!({ "api": API_VERSION, "core": update::VERSION, "build": update::build() })),
        (Method::Get, ["api", "v1", "status"]) => ok(req, app.status()),
        (Method::Get, ["api", "v1", "diagnostics"]) => ok(req, json!(diag::diagnostics())),
        (Method::Get, ["api", "v1", "pads"]) => {
            let s = app.pads.lock().unwrap_or_else(|e| e.into_inner()).clone();
            ok(req, json!(s))
        }
        (Method::Post, ["api", "v1", "server"]) => {
            let body = body_json(&mut req);
            if !crate::kids::admin_allowed(app, body["code"].as_str()) {
                return err(req, 403, "parent code needed");
            }
            let typed = body["url"].as_str().unwrap_or("");
            if let Err(e) = romm::normalize_url(typed) {
                return err(req, 400, &e);
            }
            // {url, certificate?: the file of the authority that signed the server's}.
            let certificate = body["certificate"].as_str().map(str::trim).filter(|c| !c.is_empty()).map(std::path::Path::new);
            match romm::connect(&app.paths, typed, certificate) {
                Ok((url, version)) => {
                    if app.server_url().as_deref() != Some(url.as_str()) {
                        // Tokens and numeric rom_ids belong to one server: switching servers
                        // requires pairing again and clears the previous server's catalog/state
                        // so numeric IDs never collide with a new or reinstalled RomM instance.
                        for p in app.db.profiles() {
                            secrets::delete(&app.paths, &p.id);
                            app.db.set_unpaired(&p.id);
                        }
                        app.db.reset_for_new_server();
                        app.db.set_setting("romm_url", &url);
                        app.db.log("server", &format!("RomM server set: {} (version {version})", diag::redact_url(&url)));
                    }
                    app.set_online(true);
                    ok(req, json!({ "url": url, "version": version }))
                }
                Err(e) => err(req, 502, &e),
            }
        }

        // ---------- profiles ----------
        (Method::Post, ["api", "v1", "sync"]) => {
            if app.client().is_none() {
                return err(req, 400, "no paired profile");
            }
            if !too_soon("sync", 3) {
                catalog::sync_everything(app);
            }
            ok(req, json!(*app.sync.lock().unwrap_or_else(|e| e.into_inner())))
        }
        // RomM servers on the local network (first start: no address to type).
        (Method::Get, ["api", "v1", "server", "discover"]) => ok(req, crate::discover::scan()),
        // The certificate files found on this computer, for a server it does not trust.
        (Method::Get, ["api", "v1", "server", "certificates"]) => {
            let home = crate::sys::home();
            let list: Vec<Value> = romm::certificate_files(&home)
                .iter()
                .map(|p| {
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
                    json!({ "path": p, "name": name, "folder": p.parent() })
                })
                .collect();
            ok(req, json!({ "certificates": list }))
        }
        // The server asked again from where a download failed: does it answer now?
        (Method::Post, ["api", "v1", "romm", "test"]) => match app.client() {
            None => err(req, 400, "no paired profile"),
            Some(client) => match client.heartbeat() {
                Ok(version) => {
                    app.set_online(true);
                    ok(req, json!({ "ok": true, "version": version }))
                }
                Err(e) => ok(req, json!({ "ok": false, "error": e.to_string() })),
            },
        },
        // Borne in Steam (steam.rs).
        (Method::Get, ["api", "v1", "steam"]) => ok(req, crate::steam::status()),
        (Method::Post, ["api", "v1", "steam"]) => match crate::steam::add(&app.resources) {
            Ok(_) => {
                app.db.set_setting("steam_shortcut", "");
                ok(req, crate::steam::status())
            }
            Err(e) => err(req, 400, &e),
        },
        (Method::Delete, ["api", "v1", "steam"]) => {
            crate::steam::remove_chimera(app);
            ok(req, crate::steam::status())
        }
        (Method::Get, ["api", "v1", "session"]) => ok(req, crate::emulators::session()),
        (Method::Post, ["api", "v1", "session", "stop"]) => ok(req, json!({ "stopped": crate::emulators::stop() })),
        (Method::Post, ["api", "v1", "session", "ask"]) => {
            crate::emulators::ask_quit(app);
            ok(req, crate::emulators::session())
        }
        // The Guide menu: the player is there (the game stays paused); a command to the game.
        (Method::Post, ["api", "v1", "session", "hold"]) => {
            crate::emulators::hold();
            ok(req, json!({ "ok": true }))
        }
        (Method::Post, ["api", "v1", "session", "command"]) => {
            let body = body_json(&mut req);
            match crate::emulators::send_command(app, body["command"].as_str().unwrap_or("")) {
                Ok(()) => ok(req, crate::emulators::session()),
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Post, ["api", "v1", "session", "resume"]) => {
            crate::emulators::resume(app);
            ok(req, crate::emulators::session())
        }
        (Method::Post, ["api", "v1", "needs", "forget"]) => {
            crate::equipment::forget(app);
            crate::consoles::forget_seen(app);
            ok(req, json!({ "ok": true }))
        }
        // Sleep, turn off, turn off after the downloads (power.rs).
        (Method::Get, ["api", "v1", "power"]) => ok(req, crate::power::view()),
        (Method::Post, ["api", "v1", "power"]) => {
            let body = body_json(&mut req);
            if !crate::kids::admin_allowed(app, body["code"].as_str()) {
                return err(req, 403, "parent code needed");
            }
            match crate::power::ask(app, body["action"].as_str().unwrap_or("")) {
                Ok(()) => ok(req, crate::power::view()),
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Get, ["api", "v1", "settings"]) => ok(req, settings(app)),
        (Method::Get, ["api", "v1", "update"]) => ok(req, update::status(app)),
        (Method::Post, ["api", "v1", "update", "check"]) => {
            let force = body_json(&mut req)["force"].as_bool().unwrap_or(false);
            update::check(app, force);
            ok(req, update::status(app))
        }
        (Method::Post, ["api", "v1", "update", "download"]) => match update::download(app) {
            Ok(()) => ok(req, update::status(app)),
            Err(e) => err(req, 400, &e),
        },
        (Method::Post, ["api", "v1", "update", "apply"]) => match update::apply(app) {
            Ok(()) => ok(req, json!({ "restart": true })),
            Err(e) => err(req, 400, &e),
        },
        (Method::Post, ["api", "v1", "settings"]) => {
            let body = body_json(&mut req);
            if let Some(m) = body["install_mode"].as_str() {
                if !["download", "stream"].contains(&m) {
                    return err(req, 400, "install_mode: download or stream");
                }
                if m == "stream" && !stream::available() {
                    return err(req, 400, "the virtual mount is not available on this system");
                }
                app.db.set_setting("install_mode", m);
            }
            if let Some(c) = body["update_channel"].as_str() {
                if !["stable", "dev"].contains(&c) {
                    return err(req, 400, "update_channel: stable or dev");
                }
                app.db.set_setting("update_channel", c);
            }
            if let Some(a) = body["share_play"].as_bool() {
                app.db.set_setting("share_play", if a { "on" } else { "off" });
            }
            if let Some(m) = body["downloads_playing"].as_str() {
                if !["slow", "pause", "full"].contains(&m) {
                    return err(req, 400, "downloads_playing: slow, pause or full");
                }
                app.db.set_setting("downloads_playing", m);
            }
            if let Some(a) = body["background"].as_bool() {
                app.db.set_setting("background", if a { "on" } else { "off" });
                let app = app.clone();
                std::thread::spawn(move || crate::background::apply(&app));
            }
            if let Some(a) = body["hd_videos"].as_bool() {
                crate::hdvideo::set(app, a);
            }
            if let Some(a) = body["save_sync"].as_bool() {
                app.db.set_setting("save_sync", if a { "on" } else { "off" });
            }
            if let Some(a) = body["update_auto"].as_bool() {
                app.db.set_setting("update_auto", if a { "1" } else { "0" });
            }
            if let Some(mb) = body["stream_cache_mb"].as_u64() {
                if !(1024..=1_048_576).contains(&mb) {
                    return err(req, 400, "stream_cache_mb: 1024 to 1048576");
                }
                app.db.set_setting("stream_cache_mb", &mb.to_string());
            }
            ok(req, settings(app))
        }
        (Method::Post, ["api", "v1", "diagnostic-report"]) => match diag::export_report(app) {
            Ok(paths) => ok(req, json!({ "paths": paths })),
            Err(e) => err(req, 500, &e),
        },
        // The configuration backup: one zip with every setting, the profiles (to pair again) and
        // each game's choices — never a token. Export writes where asked, else in the data folder.
        (Method::Post, ["api", "v1", "backup", "export"]) => {
            let body = body_json(&mut req);
            let dest = match body["path"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                Some(p) => {
                    let candidate = std::path::PathBuf::from(p);
                    let parent_ok = candidate
                        .parent()
                        .and_then(|par| par.canonicalize().ok())
                        .is_some_and(|par| {
                            [app.paths.root.canonicalize().ok(), crate::sys::home().canonicalize().ok()]
                                .into_iter()
                                .flatten()
                                .any(|allowed| par.starts_with(&allowed))
                        });
                    if !candidate.is_absolute()
                        || !parent_ok
                        || candidate.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("zip")) != Some(true)
                    {
                        return err(req, 400, "backup destination must be a .zip file inside the home or Borne folder");
                    }
                    candidate
                }
                None => app.paths.root.join(crate::backup::file_name(crate::db::now())),
            };
            match crate::backup::export_to(&app.db, &dest) {
                Ok(path) => ok(req, json!({ "path": path.to_string_lossy() })),
                Err(e) => err(req, 500, &e),
            }
        }
        (Method::Post, ["api", "v1", "backup", "import"]) => {
            let body = body_json(&mut req);
            if !crate::kids::admin_allowed(app, body["code"].as_str()) {
                return err(req, 403, "parent code needed");
            }
            let path = std::path::PathBuf::from(body["path"].as_str().unwrap_or(""));
            const MAX_BACKUP_FILE: u64 = 32 << 20;
            match std::fs::metadata(&path) {
                Ok(m) if m.is_file() && m.len() <= MAX_BACKUP_FILE => match std::fs::read(&path) {
                    Err(_) => err(req, 400, "this file cannot be found"),
                    Ok(bytes) => match crate::backup::import_bytes(&app.db, &bytes) {
                        Ok(()) => ok(req, json!({ "ok": true })),
                        Err(e) => err(req, 400, &e),
                    },
                },
                Ok(m) if m.len() > MAX_BACKUP_FILE => err(req, 400, "this backup file is too large"),
                _ => err(req, 400, "this file cannot be found"),
            }
        }
        // The screen's shape as the interface sees it: the console frames need to know when there
        // are bars to fill (a 4:3 screen has none). Its own path: /display is the games' display
        // settings (consoles.rs), which this route, tried first, would swallow.
        (Method::Post, ["api", "v1", "screen"]) => {
            let body = body_json(&mut req);
            if let (Some(w), Some(h)) = (body["width"].as_u64(), body["height"].as_u64()) {
                if (256..=7680).contains(&w) && (256..=4320).contains(&h) {
                    app.db.set_setting("screen.w", &w.to_string());
                    app.db.set_setting("screen.h", &h.to_string());
                }
            }
            ok(req, json!({ "ok": true }))
        }
        // Friends for playing together (friends.rs): the profile's identity — its public key as a
        // link and a short code to compare — and its list. The connection comes with netplay.
        (Method::Get, ["api", "v1", "friends"]) => match app.active_profile() {
            None => err(req, 400, "no paired profile"),
            Some(p) => {
                // Opening the friends page starts listening for invitations: a friend may ask to
                // play at any time. A machine without network simply does not listen. Requests
                // still waiting are sent again — their Borne may have been off when we asked.
                let _ = crate::netplay::serve(app, &p.id);
                crate::netplay::resend_requests(app, &p.id);
                match crate::friends::identity(app, &p.id).and_then(|me| crate::friends::link(app, &p.id).map(|link| (me, link))) {
                    Ok((me, link)) => ok(
                        req,
                        json!({
                            "me": me,
                            "code": crate::friends::verify_code(&me),
                            "link": link,
                            "friends": crate::friends::list(app, &p.id)
                                .into_iter()
                                .map(|(peer, state)| json!({ "peer": peer, "state": state, "code": crate::friends::verify_code(&peer) }))
                                .collect::<Vec<_>>(),
                        }),
                    ),
                    Err(e) => err(req, 500, &e),
                }
            }
        },
        // The profile's friend link as a QR code, drawn like the pairing's one: shown over the
        // interface so a friend can be added by scanning it.
        (Method::Get, ["api", "v1", "friends", "qr.svg"]) => {
            let link = query(q, "link").unwrap_or_default();
            match crate::pairing::qr_svg(&link).filter(|_| !link.is_empty() && link.len() <= 200) {
                Some(svg) => {
                    let r = Response::from_string(svg)
                        .with_header(header("Content-Type", "image/svg+xml"))
                        .with_header(header("Cache-Control", "no-store"));
                    let _ = req.respond(r);
                    None
                }
                None => err(req, 404, "no link"),
            }
        }
        // Playing together (netplay.rs): an invitation to a friend — their Borne shows it over its
        // interface and answers by event (`netplay` / `answer`) — the answer to one they sent us,
        // and remote play for this profile. Accepted, both sides start the game behind the tunnel.
        (Method::Post, ["api", "v1", "netplay", "invite"]) => {
            let body = body_json(&mut req);
            let code = body["friend"].as_str().unwrap_or("");
            let game_id = body["game"].as_i64().unwrap_or(0);
            match app.active_profile() {
                None => err(req, 400, "no paired profile"),
                Some(p) => match crate::friends::parse(code) {
                    None => err(req, 400, "invalid friend code"),
                    Some(peer) => {
                        if app.db.friend_state(&p.id, &peer).as_deref() != Some("friend") {
                            return err(req, 403, "this friend is not accepted yet");
                        }
                        // A child's profile plays together only once its parent allows it.
                        if !crate::netplay::remote_play(app, &p.id) {
                            return err(req, 403, "remote play is off for this profile");
                        }
                        let game = match app.db.game(game_id) {
                            Some(g) => g,
                            None => return err(req, 404, "no such game"),
                        };
                        if !crate::kids::may_play(app, game_id) {
                            return err(req, 403, "this game is not for this profile");
                        }
                        // The invitation carries the game's file (its SHA-1), the emulator's
                        // version and its core: both sides check them before anything starts.
                        let Some(core) = crate::netplay::core_for(app, &game) else {
                            return err(req, 400, "this game cannot be played online with its emulator");
                        };
                        match crate::netplay::invite(
                            app,
                            &p.id,
                            &peer,
                            game_id,
                            game.name.clone(),
                            game.sha1.clone(),
                            crate::netplay::emulator(app, &core),
                        ) {
                            Ok(()) => ok(req, json!({ "sent": true, "game": game_id })),
                            Err(e) => err(req, 502, &e),
                        }
                    }
                },
            }
        }
        (Method::Post, ["api", "v1", "netplay", "respond"]) => {
            let body = body_json(&mut req);
            let game = body["game"].as_i64().unwrap_or(0);
            let accept = body["accept"].as_bool().unwrap_or(false);
            let invite = body["invite"].as_u64();
            ok(req, json!({ "answered": crate::netplay::respond(invite, game, accept) }))
        }
        // Remote play for the active profile: always on outside a child profile; a child's parent
        // turns it on or off with the parent code ({on, code}).
        (Method::Post, ["api", "v1", "netplay", "allow"]) => {
            let body = body_json(&mut req);
            let on = body["on"].as_bool().unwrap_or(false);
            let code = body["code"].as_str();
            match app.active_profile() {
                None => err(req, 400, "no paired profile"),
                Some(p) => match crate::netplay::set_remote_play(app, &p.id, on, code) {
                    Ok(()) => ok(req, json!({ "remote_play": crate::netplay::remote_play(app, &p.id) })),
                    Err(e) => err(req, 403, &e),
                },
            }
        }
        (Method::Post, ["api", "v1", "friends", action @ ("add" | "accept" | "remove" | "block")]) => {
            let body = body_json(&mut req);
            let code = body["code"].as_str().unwrap_or("");
            match app.active_profile() {
                None => err(req, 400, "no paired profile"),
                Some(p) => {
                    // Adding one who already asked us is accepting them: both want it.
                    let asked_us = crate::friends::parse(code).and_then(|peer| app.db.friend_state(&p.id, &peer)).as_deref() == Some("in");
                    let action = if *action == "add" && asked_us { &"accept" } else { action };
                    let r = match *action {
                        "add" => crate::friends::add(app, &p.id, code),
                        "accept" => crate::friends::accept(app, &p.id, code),
                        "remove" => crate::friends::remove(app, &p.id, code),
                        _ => crate::friends::block(app, &p.id, code),
                    };
                    match r {
                        Ok(()) => {
                            // The word to the friend's own Borne: "I added you" or "they accepted"
                            // — adding is reciprocal without any server.
                            if let Some(peer) = crate::friends::parse(code) {
                                match *action {
                                    "add" => crate::netplay::friend_added(app, &p.id, &peer),
                                    "accept" => crate::netplay::friend_accepted(app, &p.id, &peer),
                                    _ => {}
                                }
                            }
                            ok(req, json!({ "ok": true, "action": action, "friends": crate::friends::list(app, &p.id) }))
                        }
                        Err(e) => err(req, 400, &e),
                    }
                }
            }
        }
        (Method::Post, ["api", "v1", "report"]) => {
            let mut body = String::new();
            let _ = req.as_reader().take(4 * 1024 * 1024).read_to_string(&mut body);
            let path = app.paths.reports().join(format!("bench-{}.json", crate::db::now()));
            match std::fs::write(&path, body) {
                Ok(()) => ok(req, json!({ "path": path })),
                Err(e) => err(req, 500, &e.to_string()),
            }
        }
        // The guided device check (Settings → Help): what the player saw, heard and pressed.
        // Kept for the diagnostic report: its steps, each ok, a problem (with a note) or skipped.
        (Method::Get, ["api", "v1", "device-check"]) => {
            ok(req, app.db.setting("device_check").and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or(Value::Null))
        }
        (Method::Post, ["api", "v1", "device-check"]) => {
            let body = body_json(&mut req);
            let Some(steps) = body["steps"].as_array() else { return err(req, 400, "steps expected") };
            let steps: Vec<Value> = steps
                .iter()
                .take(20)
                .filter_map(|s| {
                    let id = s["id"].as_str().filter(|i| i.len() <= 20 && i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))?;
                    let result = s["result"].as_str().filter(|r| ["ok", "problem", "skipped"].contains(r))?;
                    let note: String = s["note"].as_str().unwrap_or("").chars().take(200).collect();
                    Some(json!({ "id": id, "result": result, "note": note }))
                })
                .collect();
            let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let check = json!({ "at": at, "steps": steps });
            app.db.set_setting("device_check", &check.to_string());
            app.db.log("device-check", &crate::diag::device_check_line(&check));
            ok(req, check)
        }
        // The interface's first frame, then its library shown: timed from the core's start.
        (Method::Post, ["api", "v1", "ui", "ready"]) => {
            let stage = query(q, "stage").unwrap_or_default();
            let slot = match stage.as_str() {
                "frame" => &crate::state::UI_FRAME_MS,
                "library" => &crate::state::UI_LIBRARY_MS,
                _ => return err(req, 400, "unknown stage"),
            };
            let ms = crate::state::since_start_ms().max(1);
            // A restarted interface keeps the first launch's times (the ones a start costs).
            if slot.compare_exchange(0, ms, std::sync::atomic::Ordering::Relaxed, std::sync::atomic::Ordering::Relaxed).is_ok() {
                crate::logfile::write("startup", &format!("{stage} shown {ms} ms after the core started"));
            }
            ok(req, json!({ "ms": ms }))
        }
        _ => Some(req),
    }
}
