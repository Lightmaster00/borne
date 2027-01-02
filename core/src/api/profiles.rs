//! Profiles and their pairing with RomM.

use super::*;

pub(super) fn route(mut req: Request, app: &Shared, _roots: &[PathBuf], method: &Method, parts: &[&str], q: &str) -> Option<Request> {
    match (method, parts) {
        (Method::Get, ["api", "v1", "profiles"]) => ok(req, json!(app.db.profiles())),
        (Method::Post, ["api", "v1", "profiles"]) => {
            let body = body_json(&mut req);
            let name = capitalized(body["name"].as_str().unwrap_or(""));
            if name.is_empty() || name.chars().count() > 40 {
                return err(req, 400, "invalid profile name (1 to 40 characters)");
            }
            let id = new_profile_id();
            match app.db.add_profile(&id, &name) {
                Ok(()) => {
                    let _ = std::fs::create_dir_all(app.paths.profiles().join(&id));
                    app.emit(json!({ "type": "profiles", "profiles": app.db.profiles() }));
                    ok(req, json!(app.db.profile(&id)))
                }
                Err(e) => err(req, 500, &e.to_string()),
            }
        }
        (Method::Put, ["api", "v1", "profiles", id]) => {
            let body = body_json(&mut req);
            let name = capitalized(body["name"].as_str().unwrap_or(""));
            if name.is_empty() || name.chars().count() > 40 {
                return err(req, 400, "invalid profile name");
            }
            if app.db.rename_profile(id, &name) {
                app.emit(json!({ "type": "profiles", "profiles": app.db.profiles() }));
                ok(req, json!(app.db.profile(id)))
            } else {
                err(req, 404, "unknown profile")
            }
        }
        (Method::Delete, ["api", "v1", "profiles", id]) => {
            // From a child's profile, or a child's own: the parent code (in the body, {code}), or
            // deleting it would be the way out of it. A code in a query would end up in server
            // logs and browser history; in the body it stays out of sight.
            let body = body_json(&mut req);
            let child = |p: &str| crate::kids::limits(app, p).is_some();
            if (child(id) || app.active_profile().is_some_and(|a| child(&a.id)))
                && !crate::kids::unlocked(app, body["code"].as_str())
            {
                return err(req, 403, "parent code needed");
            }
            // The profile's saves (profiles/<id> directory) are kept on disk; its token and its
            // netplay key go with it.
            secrets::delete(&app.paths, id);
            secrets::delete_as(&app.paths, id, "friend-key");
            if app.db.delete_profile(id) {
                if app.db.setting("active_profile").as_deref() == Some(*id) {
                    app.db.delete_setting("active_profile");
                }
                crate::kids::set(app, id, None);
                app.emit(json!({ "type": "profiles", "profiles": app.db.profiles() }));
                ok(req, json!({ "deleted": id }))
            } else {
                err(req, 404, "unknown profile")
            }
        }
        (Method::Post, ["api", "v1", "profiles", id, "activate"]) => match app.db.profile(id) {
            Some(p) => {
                // Leaving a child profile: the parent code ({code}).
                let leaving = app.active_profile().filter(|a| a.id != p.id && crate::kids::limits(app, &a.id).is_some()).is_some();
                if leaving && !crate::kids::unlocked(app, body_json(&mut req)["code"].as_str()) {
                    return err(req, 403, "parent code needed");
                }
                app.db.set_setting("active_profile", &p.id);
                app.db.touch_profile(&p.id);
                app.emit(json!({ "type": "profiles", "profiles": app.db.profiles() }));
                if p.paired {
                    catalog::start_sync(app);
                }
                ok(req, json!(p))
            }
            None => err(req, 404, "unknown profile"),
        },
        // A child profile ({max_age, unrated}, or {max_age: null} for none), with the parent code.
        (Method::Put, ["api", "v1", "profiles", id, "kid"]) => {
            let body = body_json(&mut req);
            if app.db.profile(id).is_none() {
                return err(req, 404, "unknown profile");
            }
            if !crate::kids::unlocked(app, body["code"].as_str()) {
                return err(req, 403, "parent code needed");
            }
            let limits = match body["max_age"].as_u64() {
                Some(a) if crate::kids::AGES.contains(&(a as u8)) => {
                    if !crate::kids::has_code(app) {
                        return err(req, 400, "set a parent code first");
                    }
                    let minutes = match body["minutes"].as_u64() {
                        None => None,
                        Some(m) if crate::kids::MINUTES.contains(&(m as u16)) => Some(m as u16),
                        Some(_) => return err(req, 400, "minutes: 30, 60, 90, 120 or 180"),
                    };
                    Some(crate::kids::Limits { max_age: a as u8, unrated: body["unrated"].as_bool().unwrap_or(true), minutes })
                }
                Some(_) => return err(req, 400, "max_age: 3, 7, 12 or 16"),
                None => None,
            };
            crate::kids::set(app, id, limits);
            app.emit(json!({ "type": "profiles", "profiles": app.db.profiles() }));
            ok(req, json!(app.db.profile(id)))
        }
        // The active profile's play: a year's time, games and consoles (`?year=2026`, else the
        // latest played).
        (Method::Get, ["api", "v1", "stats"]) => match app.active_profile() {
            Some(p) => ok(req, crate::stats::report(app, &p.id, super::query(q, "year").as_deref())),
            None => err(req, 400, "no active profile"),
        },
        // The parent code: whether one is set; set or changed ({code, old}); checked ({code}).
        (Method::Get, ["api", "v1", "parent-code"]) => ok(req, json!({ "set": crate::kids::has_code(app) })),
        (Method::Post, ["api", "v1", "parent-code"]) => {
            let body = body_json(&mut req);
            if !crate::kids::unlocked(app, body["old"].as_str()) {
                return err(req, 403, "parent code needed");
            }
            match crate::kids::set_code(app, body["code"].as_str().unwrap_or("")) {
                Ok(()) => ok(req, json!({ "set": true })),
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Post, ["api", "v1", "parent-code", "check"]) => {
            let body = body_json(&mut req);
            ok(req, json!({ "ok": crate::kids::unlocked(app, body["code"].as_str()) }))
        }
        // The server's accounts, to add one as a profile (null when no profile may list them).
        (Method::Get, ["api", "v1", "romm", "accounts"]) => ok(req, json!({ "accounts": pairing::accounts(app) })),
        // Adds (or signs in again) a profile with a RomM account's name and password.
        (Method::Post, ["api", "v1", "profiles", "login"]) => {
            let body = body_json(&mut req);
            let username = body["username"].as_str().unwrap_or("").trim().to_string();
            let password = body["password"].as_str().unwrap_or("").to_string();
            if username.is_empty() || password.is_empty() {
                return err(req, 400, "user name and password needed");
            }
            // The profile: the one given, else the one already bound to this account, else a new
            // one.
            let existing = body["profile_id"].as_str().and_then(|id| app.db.profile(id)).or_else(|| {
                app.db.profiles().into_iter().find(|p| p.romm_user.as_deref().is_some_and(|u| u.to_lowercase() == username.to_lowercase()))
            });
            let (id, created) = match existing {
                Some(p) => (p.id, false),
                None => {
                    let id = new_profile_id();
                    let name: String = username.chars().take(40).collect();
                    if let Err(e) = app.db.add_profile(&id, &name) {
                        return err(req, 500, &e.to_string());
                    }
                    let _ = std::fs::create_dir_all(app.paths.profiles().join(&id));
                    (id, true)
                }
            };
            match pairing::login(app, &id, &username, &password) {
                Ok(()) => ok(req, json!(app.db.profile(&id))),
                Err(e) => {
                    if created {
                        app.db.delete_profile(&id);
                    }
                    err(req, 401, &e)
                }
            }
        }
        (Method::Post, ["api", "v1", "profiles", id, "pair"]) => match pairing::start(app, id) {
            Ok(state) => ok(req, json!(state)),
            Err(e) => err(req, 502, &e),
        },
        (Method::Get, ["api", "v1", "pairing"]) => ok(req, json!(*app.pairing.lock().unwrap_or_else(|e| e.into_inner()))),
        (Method::Delete, ["api", "v1", "pairing"]) => {
            pairing::cancel(app);
            ok(req, json!({ "cancelled": true }))
        }
        (Method::Get, ["api", "v1", "pairing", "qr.svg"]) => {
            let url = app.pairing.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|p| p.verification_url.clone());
            match url.and_then(|u| pairing::qr_svg(&u)) {
                Some(svg) => {
                    let r = Response::from_string(svg)
                        .with_header(header("Content-Type", "image/svg+xml"))
                        .with_header(header("Cache-Control", "no-store"));
                    let _ = req.respond(r);
                    None
                }
                None => err(req, 404, "no pairing in progress"),
            }
        }

        // ---------- library ----------
        _ => Some(req),
    }
}

/// A profile's name as shown: trimmed, its first letter a capital ("léa" → "Léa").
pub(crate) fn capitalized(name: &str) -> String {
    let name = name.trim();
    let mut c = name.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

pub(super) fn new_profile_id() -> String {
    use rand::RngExt;
    let mut rng = rand::rng();
    (0..12).map(|_| format!("{:x}", rng.random_range(0..16u8))).collect()
}
