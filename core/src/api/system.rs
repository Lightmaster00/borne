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
            let url = match romm::normalize_url(body["url"].as_str().unwrap_or("")) {
                Ok(u) => u,
                Err(e) => return err(req, 400, &e),
            };
            match romm::Client::new(&url, None).heartbeat() {
                Ok(version) => {
                    if app.server_url().as_deref() != Some(url.as_str()) {
                        // Tokens belong to one server: switching servers requires pairing again.
                        for p in app.db.profiles() {
                            secrets::delete(&app.paths, &p.id);
                            app.db.set_unpaired(&p.id);
                        }
                        app.db.set_setting("romm_url", &url);
                        app.db.log("server", &format!("RomM server set: {} (version {version})", diag::redact_url(&url)));
                    }
                    app.set_online(true);
                    ok(req, json!({ "url": url, "version": version }))
                }
                Err(e) => err(req, 502, &e.to_string()),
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
                Some(p) => std::path::PathBuf::from(p),
                None => app.paths.root.join(crate::backup::file_name(crate::db::now())),
            };
            match crate::backup::export_to(&app.db, &dest) {
                Ok(path) => ok(req, json!({ "path": path.to_string_lossy() })),
                Err(e) => err(req, 500, &e),
            }
        }
        (Method::Post, ["api", "v1", "backup", "import"]) => {
            let body = body_json(&mut req);
            let path = std::path::PathBuf::from(body["path"].as_str().unwrap_or(""));
            match std::fs::read(&path) {
                Err(_) => err(req, 400, "this file cannot be found"),
                Ok(bytes) => match crate::backup::import_bytes(&app.db, &bytes) {
                    Ok(()) => ok(req, json!({ "ok": true })),
                    Err(e) => err(req, 400, &e),
                },
            }
        // The screen's shape as the interface sees it: the console frames need to know when there
        // are bars to fill (a 4:3 screen has none).
        (Method::Post, ["api", "v1", "display"]) => {
            let body = body_json(&mut req);
            if let (Some(w), Some(h)) = (body["width"].as_u64(), body["height"].as_u64()) {
                if (256..=7680).contains(&w) && (256..=4320).contains(&h) {
                    app.db.set_setting("screen.w", &w.to_string());
                    app.db.set_setting("screen.h", &h.to_string());
                }
            }
            ok(req, json!({ "ok": true }))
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
