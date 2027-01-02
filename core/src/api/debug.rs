//! Files served to the interface, and the automated tests' routes (BORNE_DEBUG_INPUT=1).

use super::*;

pub(super) fn route(mut req: Request, app: &Shared, roots: &[PathBuf], method: &Method, parts: &[&str], q: &str) -> Option<Request> {
    match (method, parts) {
        // Automated tests: the interface saves a picture of its window (reports/shots/<name>.png).
        (Method::Post, ["api", "v1", "debug", "shot"]) if app.debug_input => {
            let name = query(q, "name").unwrap_or_default();
            if name.is_empty() || name.len() > 40 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                return err(req, 400, "a name of letters, digits and dashes");
            }
            let dir = app.paths.reports().join("shots");
            if let Err(e) = std::fs::create_dir_all(&dir) {
                return err(req, 500, &e.to_string());
            }
            let path = dir.join(format!("{name}.png"));
            let _ = std::fs::remove_file(&path);
            app.emit(json!({ "type": "shot", "path": path }));
            ok(req, json!({ "path": path }))
        }
        // Automated tests: a game's saves pulled from RomM or pushed to it as before and after a
        // game (?action=pull|push, or start|end for all of it; body {rom_id, system, program, rom, emulator, choices}).
        (Method::Post, ["api", "v1", "debug", "savesync"]) if app.debug_input => {
            let b = body_json(&mut req);
            let Some(p) = app.active_profile() else { return err(req, 400, "no profile") };
            let (rom_id, system, program, emulator) = (
                b["rom_id"].as_i64().unwrap_or(0),
                b["system"].as_str().unwrap_or(""),
                b["program"].as_str().unwrap_or(""),
                b["emulator"].as_str().unwrap_or(""),
            );
            let rom = PathBuf::from(b["rom"].as_str().unwrap_or(""));
            match query(q, "action").as_deref() {
                Some("pull") => match crate::savesync::pull(app, &p.id, rom_id, system, program, &rom, emulator, &b["choices"]) {
                    Ok(r) => ok(req, json!({ "notes": r.notes, "conflicts": r.conflicts })),
                    Err(e) => err(req, 503, &e),
                },
                Some("push") => {
                    let r = crate::savesync::push(app, &p.id, rom_id, system, program, &rom, emulator);
                    let conflicts = crate::savesync::conflicts(app, &p.id, Some(rom_id));
                    // As after a game: the interface asks which copy to keep.
                    if !conflicts.is_empty() {
                        app.emit(json!({ "type": "saves", "rom_id": rom_id, "note": null, "conflicts": conflicts }));
                    }
                    ok(req, json!({ "sent": r.as_ref().ok(), "error": r.err(), "conflicts": conflicts }))
                }
                // All that is done of a save before a game starts, then once it has ended.
                Some("start") => {
                    crate::savesync::retry_pending(app);
                    let pulled = crate::savesync::pull(app, &p.id, rom_id, system, program, &rom, emulator, &b["choices"]);
                    let online = pulled.is_ok();
                    let conflicts = pulled.map(|r| r.conflicts).unwrap_or_default();
                    if !conflicts.is_empty() {
                        return ok(req, json!({ "conflicts": conflicts }));
                    }
                    crate::savecopies::mend(app, &p.id, rom_id, system, program, &rom);
                    match crate::editions::before(app, &p.id, rom_id, system, program, &rom, emulator, None, online, &b["choices"]) {
                        Ok(given) => {
                            let kept = crate::savecopies::keep(app, &p.id, rom_id, system, program, &rom, emulator);
                            ok(req, json!({ "conflicts": [], "given": given, "error": kept.err() }))
                        }
                        Err(conflicts) => ok(req, json!({ "conflicts": conflicts })),
                    }
                }
                Some("end") => {
                    crate::savecopies::mend(app, &p.id, rom_id, system, program, &rom);
                    let edition = crate::editions::after(app, &p.id, rom_id, system, program, &rom);
                    let kept = crate::savecopies::keep(app, &p.id, rom_id, system, program, &rom, emulator);
                    let r = crate::savesync::push(app, &p.id, rom_id, system, program, &rom, emulator);
                    ok(req, json!({ "sent": r.as_ref().ok(), "error": r.err().or(kept.err()), "edition": edition }))
                }
                _ => err(req, 400, "action: pull, push, start or end"),
            }
        }
        // Automated tests: a session of `seconds` on `program` that just ended, as after a game
        // (body {rom_id, program, seconds}): its play time and new screenshots go to RomM.
        (Method::Post, ["api", "v1", "debug", "playlog"]) if app.debug_input => {
            let b = body_json(&mut req);
            let Some(p) = app.active_profile() else { return err(req, 400, "no profile") };
            let (rom_id, program, seconds) =
                (b["rom_id"].as_i64().unwrap_or(0), b["program"].as_str().unwrap_or(""), b["seconds"].as_u64().unwrap_or(0));
            crate::playlog::record(app, &p.id, rom_id, program, seconds);
            let dirs = crate::emulators::screenshot_dirs(app, &p.id, program);
            ok(req, json!({ "screenshot_dirs": dirs }))
        }
        (Method::Post, ["api", "v1", "debug", "stick"]) if app.debug_input => {
            let f = |k: &str| query(q, k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0).clamp(-1.0, 1.0);
            app.emit(json!({ "type": "stick", "x": f("x"), "y": f("y") }));
            ok(req, json!({ "ok": true }))
        }
        // Automated tests: pads as connected, by their names (?names=A,B,C); the real pads come
        // back when one connects or goes.
        (Method::Post, ["api", "v1", "debug", "pads"]) if app.debug_input => {
            let names: Vec<String> = query(q, "names").unwrap_or_default().split(',').filter(|n| !n.is_empty()).map(String::from).collect();
            let mut s = app.pads.lock().unwrap_or_else(|e| e.into_inner());
            s.guids = vec!["030000005e0400008e02000014010000".into(); names.len()];
            // "Steam…" and "Nintendo…": Steam's virtual pad, a Switch Pro Controller.
            s.ids = names
                .iter()
                .map(|n| match n {
                    n if n.starts_with("Steam") => (0x28de, 0x11ff),
                    n if n.starts_with("Nintendo") => (0x057e, 0x2009),
                    _ => (0x045e, 0x028e),
                })
                .collect();
            s.os_names = names.clone();
            s.pads = names;
            s.last = Some(0);
            ok(req, json!({ "ok": true }))
        }
        (Method::Post, ["api", "v1", "debug", "pad"]) if app.debug_input => {
            const OK: [&str; 16] =
                ["up", "down", "left", "right", "a", "b", "x", "y", "start", "select", "lb", "rb", "lt", "rt", "r3", "l3"];
            match query(q, "action") {
                Some(a) if OK.contains(&a.as_str()) => {
                    // &place=N: as pressed on the pad at that place (debug/pads declares them).
                    let place = query(q, "place").and_then(|p| p.parse::<usize>().ok());
                    // &repeat=1: as a held button repeats.
                    let repeat = query(q, "repeat").as_deref() == Some("1");
                    app.emit(json!({ "type": "pad", "action": a, "pad": "test", "place": place, "repeat": repeat }));
                    ok(req, json!({ "ok": true }))
                }
                // A pad button pressed while the controls wait for one ("capture:x").
                Some(a) if a.starts_with("capture:") => {
                    app.emit(json!({ "type": "capture", "button": a.trim_start_matches("capture:"), "pad": "test", "vendor": 0 }));
                    ok(req, json!({ "ok": true }))
                }
                _ => err(req, 400, "unknown action"),
            }
        }
        (Method::Get, ["file"]) => match query(q, "path") {
            Some(p) => serve_file(req, &p, app, roots),
            None => {
                let _ = req.respond(Response::empty(StatusCode(400)));
                None
            }
        },
        _ => Some(req),
    }
}
