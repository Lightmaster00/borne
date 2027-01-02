//! Consoles and what plays them: controls, display, emulators, system files, developer mode.

use super::*;

pub(super) fn route(mut req: Request, app: &Shared, roots: &[PathBuf], method: &Method, parts: &[&str], q: &str) -> Option<Request> {
    match (method, parts) {
        (Method::Get, ["api", "v1", "system-files"]) => ok(req, crate::systemfiles::status(app)),
        (Method::Post, ["api", "v1", "system-files", console, item]) => {
            let b = body_json(&mut req);
            let r = if let Some(id) = b["romm"].as_i64() {
                crate::systemfiles::add_romm(app, console, item, id)
            } else if let Some(u) = b["url"].as_str() {
                crate::systemfiles::add_url(app, console, item, u)
            } else if let Some(p) = b["path"].as_str() {
                crate::systemfiles::add_path(app, console, item, p)
            } else if b["pick"].as_bool().unwrap_or(false) {
                crate::systemfiles::pick_file(b["title"].as_str().unwrap_or("Borne"))
                    .and_then(|p| crate::systemfiles::add_path(app, console, item, &p))
            } else {
                Err("a path, a link or pick expected".into())
            };
            match r {
                Ok(()) => ok(req, crate::systemfiles::status(app)),
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Get, ["api", "v1", "system-files", console, "romm"]) => match crate::systemfiles::romm_candidates(app, console) {
            Ok(v) => ok(req, v),
            Err(e) => err(req, 502, &e),
        },
        (Method::Post, ["api", "v1", "system-files", "from-romm"]) => {
            let n = crate::systemfiles::fill_from_romm(app);
            ok(req, json!({ "added": n, "status": crate::systemfiles::status(app) }))
        }
        (Method::Delete, ["api", "v1", "system-files", console, item]) => match crate::systemfiles::remove(app, console, item) {
            Ok(()) => ok(req, crate::systemfiles::status(app)),
            Err(e) => err(req, 400, &e),
        },
        (Method::Get, ["api", "v1", "display"]) => {
            let console = query(q, "console").unwrap_or_default();
            let scope = if console.is_empty() { crate::gamesettings::Scope::All } else { crate::gamesettings::Scope::Console(&console) };
            ok(req, crate::gamesettings::view(app, scope, &console))
        }
        (Method::Post, ["api", "v1", "display"]) => {
            let b = body_json(&mut req);
            let console = b["console"].as_str().unwrap_or("").to_string();
            let scope = || if console.is_empty() { crate::gamesettings::Scope::All } else { crate::gamesettings::Scope::Console(&console) };
            match crate::gamesettings::set(app, scope(), b["key"].as_str().unwrap_or(""), b["value"].as_str().unwrap_or("")) {
                Ok(()) => ok(req, crate::gamesettings::view(app, scope(), &console)),
                Err(e) => err(req, 400, &e),
            }
        }
        // An emulator's options for every game it runs (a game can still have its own).
        (Method::Get, ["api", "v1", "emulators", program, "options"]) => {
            ok(req, crate::gamesettings::emu_view(app, program, crate::gamesettings::ALL_GAMES))
        }
        (Method::Post, ["api", "v1", "emulators", program, "options"]) => {
            let b = body_json(&mut req);
            let all = crate::gamesettings::ALL_GAMES;
            match crate::gamesettings::emu_set(app, program, all, b["key"].as_str().unwrap_or(""), b["value"].as_str().unwrap_or("")) {
                Ok(()) => ok(req, crate::gamesettings::emu_view(app, program, all)),
                Err(x) => err(req, 400, &x),
            }
        }
        // A line of one's own in an emulator's settings, for every game it runs ({was, line}).
        (Method::Post, ["api", "v1", "emulators", program, "lines"]) => {
            let b = body_json(&mut req);
            let all = crate::gamesettings::ALL_GAMES;
            match crate::gamesettings::own_set(app, program, all, b["was"].as_str().unwrap_or(""), b["line"].as_str().unwrap_or("")) {
                Ok(()) => ok(req, crate::gamesettings::emu_view(app, program, all)),
                Err(x) => err(req, 400, &x),
            }
        }
        // The controls for every game (a game can still have its own).
        (Method::Get, ["api", "v1", "controls"]) => ok(req, crate::controls::view(app, crate::controls::ALL_GAMES, "")),
        (Method::Post, ["api", "v1", "controls"]) => {
            let b = body_json(&mut req);
            let all = crate::controls::ALL_GAMES;
            match controls_change(app, all, &b) {
                Ok(()) => ok(req, crate::controls::view(app, all, "")),
                Err(x) => err(req, 400, &x),
            }
        }
        // A console's controls (between every game's and a game's own).
        (Method::Get, ["api", "v1", "consoles", slug, "controls"]) => {
            ok(req, crate::controls::view(app, &crate::controls::console_group(slug), &console_program(app, slug)))
        }
        (Method::Post, ["api", "v1", "consoles", slug, "controls"]) => {
            let b = body_json(&mut req);
            let group = crate::controls::console_group(slug);
            match controls_change(app, &group, &b) {
                Ok(()) => ok(req, crate::controls::view(app, &group, &console_program(app, slug))),
                Err(x) => err(req, 400, &x),
            }
        }
        // Waiting for a pad button ({on: true}): the next one pressed comes as a "capture" event.
        (Method::Post, ["api", "v1", "controls", "capture"]) => {
            let on = body_json(&mut req)["on"].as_bool().unwrap_or(false);
            crate::pad::capture(on);
            ok(req, json!({ "on": on }))
        }
        // The button chosen for the PlayStation's cross ({button: a, b or later}).
        (Method::Post, ["api", "v1", "controls", "cross"]) => {
            match crate::controls::choose_cross(app, body_json(&mut req)["button"].as_str().unwrap_or("")) {
                Ok(()) => ok(req, crate::controls::view(app, crate::controls::ALL_GAMES, "")),
                Err(e) => err(req, 400, &e),
            }
        }
        // The consoles shown in Borne, and what their games need of this machine (consoles.rs).
        (Method::Get, ["api", "v1", "consoles"]) => ok(req, crate::consoles::list(app)),
        (Method::Post, ["api", "v1", "consoles", "chosen"]) => {
            // The whole choice at once: {shown: [slugs]} (first start), or just "done".
            let b = body_json(&mut req);
            if let Some(shown) = b["shown"].as_array() {
                let shown: Vec<&str> = shown.iter().filter_map(|v| v.as_str()).collect();
                for p in app.db.platforms() {
                    crate::consoles::set_shown(app, &p.slug, shown.contains(&p.slug.as_str()));
                }
            }
            crate::consoles::mark_chosen(app);
            app.emit(json!({ "type": "platforms" }));
            crate::emuinstall::install_for_library(app);
            ok(req, crate::consoles::list(app))
        }
        (Method::Post, ["api", "v1", "consoles", slug, "shown"]) => {
            let b = body_json(&mut req);
            crate::consoles::set_shown(app, slug, b["shown"].as_bool().unwrap_or(true));
            app.emit(json!({ "type": "platforms" }));
            crate::emuinstall::install_for_library(app);
            ok(req, crate::consoles::list(app))
        }
        (Method::Get, ["api", "v1", "emulators"]) => ok(req, crate::emulators::list(app)),
        (Method::Post, ["api", "v1", "emulators", id, "path"]) => {
            let b = body_json(&mut req);
            if !crate::kids::admin_allowed(app, b["code"].as_str()) {
                return err(req, 403, "parent code needed");
            }
            match crate::emulators::set_path(app, id, b["path"].as_str().unwrap_or_default()) {
                Ok(()) => ok(req, crate::emulators::list(app)),
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Post, ["api", "v1", "emulators", "task", "dismiss"]) => {
            crate::emuinstall::dismiss(app);
            ok(req, crate::emulators::list(app))
        }
        (Method::Post, ["api", "v1", "emulators", id, "install"]) => match crate::emuinstall::start(app, id, vec![]) {
            Ok(()) => ok(req, json!({ "started": true })),
            Err(e) => err(req, 400, &e),
        },
        (Method::Post, ["api", "v1", "consoles", slug, "emulator"]) => {
            let b = body_json(&mut req);
            match crate::emulators::choose(app, slug, b["engine"].as_str().unwrap_or_default()) {
                Ok(()) => ok(req, crate::emulators::list(app)),
                Err(e) => err(req, 400, &e),
            }
        }
        // Developer mode (devmode.rs).
        (Method::Post, ["api", "v1", "dev"]) => {
            let b = body_json(&mut req);
            if !crate::kids::admin_allowed(app, b["code"].as_str()) {
                return err(req, 403, "parent code needed");
            }
            let on = b["on"] == true;
            crate::devmode::set_on(app, on);
            app.db.log("developer", if on { "developer mode on" } else { "developer mode off" });
            app.emit(json!({ "type": "emulators" }));
            ok(req, settings(app))
        }
        (Method::Post, ["api", "v1", "dev", "pick"]) => {
            let b = body_json(&mut req);
            if !crate::kids::admin_allowed(app, b["code"].as_str()) {
                return err(req, 403, "parent code needed");
            }
            match crate::systemfiles::pick_file("Choose the emulator program") {
                Ok(path) => ok(req, json!({ "path": path })),
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Post, ["api", "v1", "dev", "open", id]) => {
            let b = body_json(&mut req);
            if !crate::kids::admin_allowed(app, b["code"].as_str()) {
                return err(req, 403, "parent code needed");
            }
            match crate::emulators::open_ui(app, id) {
                Ok(s) => ok(req, s),
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Post, ["api", "v1", "dev", "args", id]) => {
            let b = body_json(&mut req);
            if !crate::kids::admin_allowed(app, b["code"].as_str()) {
                return err(req, 403, "parent code needed");
            }
            match crate::devmode::set_args(app, id, b["args"].as_str().unwrap_or("")) {
                Ok(()) => ok(req, settings(app)),
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Post, ["api", "v1", "dev", "undo", id]) => {
            let b = body_json(&mut req);
            if !crate::kids::admin_allowed(app, b["code"].as_str()) {
                return err(req, 403, "parent code needed");
            }
            match crate::devmode::undo(app, id) {
                Ok(n) => ok(req, json!({ "restored": n, "settings": settings(app) })),
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Post, ["api", "v1", "dev", "own"]) => {
            let b = body_json(&mut req);
            if !crate::kids::admin_allowed(app, b["code"].as_str()) {
                return err(req, 403, "parent code needed");
            }
            match crate::devmode::put_own(app, &b) {
                Ok(o) => {
                    app.emit(json!({ "type": "emulators" }));
                    ok(req, json!({ "own": o, "settings": settings(app) }))
                }
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Delete, ["api", "v1", "dev", "own", id]) => {
            let b = body_json(&mut req);
            if !crate::kids::admin_allowed(app, b["code"].as_str()) {
                return err(req, 403, "parent code needed");
            }
            crate::devmode::remove_own(app, id);
            app.emit(json!({ "type": "emulators" }));
            ok(req, settings(app))
        }
        (Method::Post, ["api", "v1", "emulators", "auto-update"]) => {
            let b = body_json(&mut req);
            app.db.set_setting("emu_auto_update", if b["on"].as_bool().unwrap_or(true) { "on" } else { "off" });
            ok(req, crate::emulators::list(app))
        }
        // One of a console's pictures, small (its settings show the choices as pictures).
        (Method::Get, ["api", "v1", "consoles", slug, "pic-preview", n]) => match crate::screenscraper::system_pic_preview(app, slug, n) {
            Ok(path) => serve_file(req, &path.to_string_lossy(), roots),
            Err(e) => err(req, 404, &e),
        },
        _ => Some(req),
    }
}

/// The program that runs a console's games ("" when none is known).
fn console_program(app: &Shared, slug: &str) -> String {
    crate::emulators::chosen(app, slug).map(|e| e.program).unwrap_or_default()
}
