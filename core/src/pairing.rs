//! Pairing a profile with RomM (RomM's "device" flow, in the style of RFC 8628).
//!
//! 1. Borne asks RomM for a code and shows it on screen (text + QR code).
//! 2. The user approves it from their phone in RomM's web interface.
//! 3. Borne polls RomM until it receives the token, bound to a RomM "device".

use crate::paths::machine_id;
use crate::romm::TokenPoll;
use crate::state::{PairingState, Shared};
use crate::sys::hostname;
use crate::{db, secrets};
use std::sync::atomic::Ordering;
use std::time::Duration;

pub fn start(app: &Shared, profile_id: &str) -> Result<PairingState, String> {
    let profile = app.db.profile(profile_id).ok_or("unknown profile")?;
    let client = app.anonymous_client().ok_or("no RomM server configured")?;
    let identifier = format!("borne:{}:{}", machine_id(&app.paths), profile.id);
    let name = format!("Borne – {} ({})", hostname(), profile.name);
    let init = client.device_init(&identifier, &name).map_err(|e| e.to_string())?;

    // The path comes from the server and is shown for the user to open: one starting with `//`
    // (or carrying a scheme) would send the browser to another host, so only a plain path is
    // joined, and anything else leaves the address alone.
    let vpath = init.verification_path_complete.trim();
    let vpath = if vpath.starts_with('/') && !vpath.starts_with("//") && !vpath.contains(':') { vpath } else { "" };
    let state = PairingState {
        profile_id: profile.id.clone(),
        state: "waiting".into(),
        user_code: init.user_code.clone(),
        verification_url: format!("{}{vpath}", client.base),
        expires_at: db::now() + init.expires_in as i64,
        error: None,
    };
    *app.pairing.lock().unwrap_or_else(|e| e.into_inner()) = Some(state.clone());
    let generation = app.pairing_gen.fetch_add(1, Ordering::SeqCst) + 1;
    app.emit(serde_json::json!({ "type": "pairing", "pairing": state }));
    app.db.log("pairing", &format!("code shown for profile \"{}\"", profile.name));

    let app2 = app.clone();
    std::thread::Builder::new()
        .name("borne-pairing".into())
        .spawn(move || poll(app2, client, init.device_code, init.interval.max(2), generation))
        .map_err(|e| e.to_string())?;
    Ok(state)
}

pub fn cancel(app: &Shared) {
    app.pairing_gen.fetch_add(1, Ordering::SeqCst);
    *app.pairing.lock().unwrap_or_else(|e| e.into_inner()) = None;
    app.emit(serde_json::json!({ "type": "pairing", "pairing": null }));
}

fn finish(app: &Shared, generation: u64, state: &str, error: Option<String>) {
    if app.pairing_gen.load(Ordering::SeqCst) != generation {
        return;
    }
    let mut guard = app.pairing.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = guard.as_mut() {
        p.state = state.into();
        p.error = error;
        app.emit(serde_json::json!({ "type": "pairing", "pairing": p.clone() }));
    }
}

fn poll(app: Shared, client: crate::romm::Client, device_code: String, interval: u64, generation: u64) {
    let mut wait = interval;
    loop {
        std::thread::sleep(Duration::from_secs(wait));
        if app.pairing_gen.load(Ordering::SeqCst) != generation {
            return; // cancelled or replaced
        }
        let profile_id = match app.pairing.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            Some(p) => p.profile_id.clone(),
            None => return,
        };
        match client.device_poll(&device_code) {
            Ok(TokenPoll::Pending) => {}
            Ok(TokenPoll::SlowDown) => wait += 2,
            Ok(TokenPoll::Denied) => return finish(&app, generation, "denied", None),
            Ok(TokenPoll::Expired) => return finish(&app, generation, "expired", None),
            Ok(TokenPoll::Approved { token, device_id }) => {
                return match complete(&app, &client, &profile_id, &token, &device_id) {
                    Ok(()) => finish(&app, generation, "approved", None),
                    Err(e) => finish(&app, generation, "error", Some(e)),
                };
            }
            Err(crate::romm::RommError::Offline(e)) => {
                // Transient outage: keep polling until the code expires.
                crate::logfile::write("pairing", &format!("pairing: {e}"));
            }
            Err(e) => return finish(&app, generation, "error", Some(e.to_string())),
        }
        let expired = app.pairing.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|p| db::now() > p.expires_at).unwrap_or(true);
        if expired {
            return finish(&app, generation, "expired", None);
        }
    }
}

/// Stores the token RomM gave for this profile and makes it usable: account name, active profile
/// if none is paired yet, library sync.
fn complete(app: &Shared, client: &crate::romm::Client, profile_id: &str, token: &str, device_id: &str) -> Result<(), String> {
    let authed = crate::romm::Client::new(&client.base, Some(token.to_string()));
    let (user_id, username) = authed.me().map_err(|e| e.to_string())?;
    secrets::store(&app.paths, profile_id, token).map_err(|e| format!("token not saved: {e}"))?;
    app.db.set_paired(profile_id, &username, user_id, device_id);
    app.db.log("pairing", &format!("profile paired with RomM account \"{username}\""));
    // First paired profile: it becomes the active profile and the library fills up.
    if app.active_profile().map(|p| !p.paired).unwrap_or(true) {
        app.db.set_setting("active_profile", profile_id);
    }
    app.set_online(true);
    app.emit(serde_json::json!({ "type": "profiles", "profiles": app.db.profiles() }));
    crate::catalog::start_sync(app);
    Ok(())
}

/// Pairs a profile with the RomM account's own name and password, without the phone: Borne asks
/// for a pairing code and approves it itself with the account's credentials (which are not kept).
/// On a RomM older than 5.5, an administrator's profile also gets the right to list the server's
/// accounts, for the next "Add a profile"; RomM 5.5 gives it to no device, and refuses a request
/// that asks for it: Borne then asks again without it (the account's name is typed).
pub fn login(app: &Shared, profile_id: &str, username: &str, password: &str) -> Result<(), String> {
    use crate::romm::{RommError, SCOPES};
    let profile = app.db.profile(profile_id).ok_or("unknown profile")?;
    let client = app.anonymous_client().ok_or("no RomM server configured")?;
    let identifier = format!("borne:{}:{}", machine_id(&app.paths), profile.id);
    let name = format!("Borne – {} ({})", hostname(), profile.name);
    let mut wide: Vec<&str> = SCOPES.to_vec();
    wide.push("users.read");
    let init = match client.device_init_with(&identifier, &name, &wide) {
        Err(RommError::Http(400 | 422, _)) => {
            wide.truncate(SCOPES.len());
            client.device_init_with(&identifier, &name, SCOPES)
        }
        other => other,
    }
    .map_err(|e| e.to_string())?;
    // The account's name as typed, then in small letters, then with a capital: RomM shows its names
    // in small letters, and a console reported being let in with a capital only.
    let small = username.to_lowercase();
    let mut capital: Vec<char> = small.chars().collect();
    if let Some(c) = capital.first_mut() {
        *c = c.to_uppercase().next().unwrap_or(*c);
    }
    let mut names = vec![username.to_string(), small, capital.into_iter().collect()];
    names.dedup();
    let approve = |scopes: &[&str]| {
        let mut last = Err(RommError::Unauthorized);
        for n in &names {
            last = client.device_approve(&init.user_code, n, password, scopes, &name);
            if !matches!(last, Err(RommError::Unauthorized)) {
                break;
            }
        }
        last
    };
    let wrong = |e: RommError| match e {
        RommError::Unauthorized => "wrong user name or password".to_string(),
        e => e.to_string(),
    };
    if !approve(&wide).map_err(wrong)? && !approve(SCOPES).map_err(wrong)? {
        return Err("this RomM account cannot give Borne the access it needs".into());
    }
    for _ in 0..20 {
        match client.device_poll(&init.device_code).map_err(|e| e.to_string())? {
            TokenPoll::Approved { token, device_id } => {
                complete(app, &client, profile_id, &token, &device_id)?;
                app.db.log("pairing", &format!("profile \"{}\" signed in with its password", profile.name));
                return Ok(());
            }
            TokenPoll::Pending | TokenPoll::SlowDown => std::thread::sleep(Duration::from_millis(500)),
            TokenPoll::Denied => return Err("RomM refused the pairing".into()),
            TokenPoll::Expired => return Err("the pairing code expired".into()),
        }
    }
    Err("RomM did not give the token in time".into())
}

/// The RomM server's accounts, when one of the paired profiles may list them (an administrator
/// who signed in with a password). None: no profile may.
pub fn accounts(app: &Shared) -> Option<Vec<serde_json::Value>> {
    let base = app.anonymous_client()?.base;
    let profiles = app.db.profiles();
    for p in profiles.iter().filter(|p| p.paired) {
        let Some(token) = secrets::load(&app.paths, &p.id) else { continue };
        let Ok(users) = crate::romm::Client::new(&base, Some(token)).users() else { continue };
        return Some(
            users
                .into_iter()
                .filter(|u| u["enabled"].as_bool().unwrap_or(true))
                .map(|u| {
                    let name = u["username"].as_str().unwrap_or("").to_string();
                    let added = profiles.iter().find(|q| q.paired && q.romm_user.as_deref() == Some(name.as_str()));
                    serde_json::json!({ "id": u["id"], "username": name, "role": u["role"], "profile": added.map(|q| q.id.clone()) })
                })
                .collect(),
        );
    }
    None
}

/// SVG QR code of the approval address (scanned with the phone).
pub fn qr_svg(url: &str) -> Option<String> {
    use qrcode::render::svg;
    let code = qrcode::QrCode::new(url.as_bytes()).ok()?;
    Some(
        code.render::<svg::Color>()
            .min_dimensions(320, 320)
            .quiet_zone(true)
            .dark_color(svg::Color("#000000"))
            .light_color(svg::Color("#ffffff"))
            .build(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// A RomM that answers the sign-in, and refuses `users.read` to devices as 5.5 does when
    /// `strict`. Returns its address and the scopes each request asked for.
    fn romm(strict: bool) -> (String, Arc<Mutex<Vec<String>>>) {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.server_addr().to_ip().unwrap());
        let asked = Arc::new(Mutex::new(vec![]));
        let seen = asked.clone();
        std::thread::spawn(move || {
            for mut req in server.incoming_requests() {
                let mut body = String::new();
                let _ = req.as_reader().read_to_string(&mut body);
                let path = req.url().split('?').next().unwrap_or("").to_string();
                let (code, answer) = match path.as_str() {
                    "/api/auth/device/init" => {
                        seen.lock().unwrap().push(body.clone());
                        if strict && body.contains("users.read") {
                            (422, r#"{"detail":[{"msg":"Value error, A device can't hold these scopes: users.read"}]}"#)
                        } else {
                            (201, r#"{"device_code":"d","user_code":"U","verification_path_complete":"/p","expires_in":600,"interval":5}"#)
                        }
                    }
                    // (This one knows its account with a capital only.)
                    "/api/auth/device/approve" => {
                        let known = format!("Basic {}", crate::romm::base64("Light:pw"));
                        let sent = req.headers().iter().any(|h| h.field.equiv("Authorization") && h.value.as_str() == known);
                        if sent {
                            (200, "{}")
                        } else {
                            (401, "{}")
                        }
                    }
                    "/api/auth/device/token" => (200, r#"{"access_token":"rmm_t","device_id":"dev"}"#),
                    "/api/users/me" => (200, r#"{"id":7,"username":"light"}"#),
                    _ => (200, "[]"),
                };
                let _ = req.respond(tiny_http::Response::from_string(answer).with_status_code(code));
            }
        });
        (url, asked)
    }

    #[test]
    fn signs_in_whether_or_not_romm_lets_devices_list_accounts() {
        for (strict, requests) in [(false, 1), (true, 2)] {
            let dir = tempfile::tempdir().unwrap();
            let app = crate::state::test_app(dir.path(), Default::default());
            app.paths.ensure().unwrap();
            let (url, asked) = romm(strict);
            app.db.set_setting("romm_url", &url);
            app.db.add_profile("p1", "Light").unwrap();
            login(&app, "p1", "light", "pw").unwrap();
            assert!(app.db.profile("p1").unwrap().paired);
            assert_eq!(login(&app, "p1", "light", "no"), Err("wrong user name or password".into()));
            let asked = asked.lock().unwrap();
            assert_eq!(asked.len(), requests * 2);
            assert_eq!(asked.last().unwrap().contains("users.read"), !strict);
        }
    }
}
