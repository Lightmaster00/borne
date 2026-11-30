//! Core local HTTP API, version 1.
//!
//! Listens on 127.0.0.1 (random port); every route is prefixed with a random token
//! handed to the UI by the supervisor. JSON bodies and responses.
//! Events (gamepads, pairing, sync, downloads) go through the WebSocket.
//!
//! System
//!   GET    /api/v1/hello                         versions (negotiation)
//!   GET    /api/v1/status                        server, active profile, pairing, sync, disk space
//!   GET    /api/v1/diagnostics                   session, GPU, VRAM, VA-API, memory
//!   POST   /api/v1/server        {url}           sets the RomM server (checked before saving)
//! Profiles
//!   GET    /api/v1/profiles
//!   POST   /api/v1/profiles      {name}
//!   PUT    /api/v1/profiles/<id> {name}
//!   DELETE /api/v1/profiles/<id>
//!   POST   /api/v1/profiles/<id>/activate
//!   POST   /api/v1/profiles/<id>/pair            starts RomM pairing (code approved from the phone)
//!   POST   /api/v1/games/<id>/cheats/file        PS2: the game's .pnach {path} | {url} | {pick}
//!   GET    /api/v1/screenscraper/report          per console: found, not found (names), not looked up
//!   GET    /api/v1/games/<id>/emuoptions                  the emulator's own options for this game
//!   GET    /api/v1/emulators/<program>/options            the same for every game it runs
//!   POST   /api/v1/emulators/<program>/options            { key, value | "default" }
//!   GET    /api/v1/controls  ·  POST {key, value|"default"} | {button, pad}   controls for every game
//!   GET    /api/v1/consoles/<slug>/controls  ·  POST (same)   a console's controls
//!   POST   /api/v1/controls/capture {on}     next pad button pressed sent as a "capture" event
//!   GET    /api/v1/consoles  ·  POST /consoles/chosen {shown?}  ·  POST /consoles/<slug>/shown {shown}
//!   GET    /api/v1/server/discover                       RomM servers on the local network
//!   GET    /api/v1/steam  ·  POST (adds Borne to Steam)  ·  DELETE (ChimeraOS: removes it)
//!   POST   /api/v1/games/<id>/emuoptions                  { key, value | "default" }
//!   GET    /api/v1/screenscraper/search?q=&platform=   ScreenScraper games by name, to correct a match
//!   GET|POST /api/v1/games/<id>/screenscraper     box regions available / correct {ss_id} or {region}
//!   POST   /api/v1/games/<id>/favourite             {on}: in or out of the profile's favourites
//!   POST   /api/v1/profiles/login                adds or signs in a profile: {username, password}
//!   GET    /api/v1/romm/accounts                 the server's accounts (needs an administrator's profile)
//!   GET    /api/v1/pairing  ·  DELETE /api/v1/pairing  ·  GET /api/v1/pairing/qr.svg
//! Library
//!   POST   /api/v1/sync                          syncs the catalog
//!   GET    /api/v1/platforms
//!   GET    /api/v1/library?platform=&q=&local=1&ready=1&fav=1&recent=1&genre=&sort=name|played|added|time&lang=fr
//!                                                 one entry per game, versions grouped
//!   GET    /api/v1/games/<rom_id>?lang=fr        game page: shown version, all versions, choices
//!   GET    /api/v1/games/<rom_id>/facts?lang=fr  studios, series, modes, age ratings, rating, screenshots (RomM)
//!   GET    /api/v1/games/<rom_id>/screenshots/<n>  a screenshot: RomM's (fetched and cached), then ScreenScraper's
//!   POST   /api/v1/games/<rom_id>/download
//!   DELETE /api/v1/games/<rom_id>/local          deletes the local copy (never on RomM)
//!   POST   /api/v1/games/<rom_id>/link           exposes the game in the virtual mount (no download)
//!   DELETE /api/v1/games/<rom_id>/link           removes it from the virtual mount
//!   POST   /api/v1/games/<rom_id>/prefs  {version?, emu_language?}   active profile's choices
//!   GET    /api/v1/games/<rom_id>/controls        the game's controls (controls.rs)
//!   POST   /api/v1/games/<rom_id>/controls        {key, value|"default"} → the same
//!   POST   /api/v1/games/<rom_id>/trailer         fetches the RomM trailer once (token, cache) → {path}
//!   POST   /api/v1/games/<rom_id>/play            starts the game with its emulator → session
//!   GET    /api/v1/games/<rom_id>/cheats          cheats of this exact version, and which are on
//!   POST   /api/v1/games/<rom_id>/cheats {on}     the cheats turned on (per profile)
//!   GET    /api/v1/system-files                   BIOS, keys, firmware per console, and which are here
//!   POST   /api/v1/system-files/<console>/<item> {path | url | pick | romm}   adds one (checked, in the background)
//!   GET    /api/v1/system-files/<console>/romm    RomM's files that fit each item
//!   POST   /api/v1/system-files/from-romm         takes every missing file RomM has without doubt
//!   DELETE /api/v1/system-files/<console>/<item>  removes it
//!   GET    /api/v1/display[?console=]  POST {console?, key, value | "default"}   for all games or a console
//!   GET    /api/v1/games/<rom_id>/display  POST {key, value | "default"}   this game's own
//!   POST   /api/v1/systems/<slug>/picture {n | path | auto}  the console's picture in the Store
//!   POST   /api/v1/systems/pick-picture            the system's file chooser, for a picture
//!   GET    /api/v1/systems/<slug>/art/<kind>      a console's logo, logo-mono, photo or frame (ScreenScraper)
//!   GET    /api/v1/session                        the running game, if any
//!   POST   /api/v1/session/ask                   pauses the game and asks whether to quit (as the chord)
//!   POST   /api/v1/session/resume                the game goes on after the quit question
//!   POST   /api/v1/session/stop                   ends the running game
//!   GET    /api/v1/emulators                      emulators: where found, systems, cores
//!   POST   /api/v1/emulators/<id>/path {path}     the user's own program for an emulator ("" to forget)
//!   POST   /api/v1/emulators/<id>/install         installs or updates it (Borne's own copy)
//!   POST   /api/v1/dev {on}                        developer mode on or off (devmode.rs)
//!   POST   /api/v1/dev/pick                        the system's file chooser, for a program
//!   POST   /api/v1/dev/open/<program>              opens an emulator on its own interface, no game
//!   POST   /api/v1/dev/args/<program> {args}       its extra command-line arguments
//!   POST   /api/v1/dev/undo/<program>              puts back its settings as before it was last opened
//!   POST   /api/v1/dev/own {id?, name, exe, args, consoles}   adds or changes an emulator of one's own
//!   DELETE /api/v1/dev/own/<id>                    removes it
//!   POST   /api/v1/needs/forget               asks again before games made for an accessory and consoles' first games
//!   POST   /api/v1/emulators/task/dismiss         puts away a failed installation's notice
//!   POST   /api/v1/consoles/<slug>/emulator {engine}  the emulator chosen for a console
//!   POST   /api/v1/emulators/auto-update {on}     updates installed by themselves (default on)
//!   POST   /api/v1/games/<rom_id>/gameplay        gameplay video: ScreenScraper's, else the trailer → {path}
//!   GET    /api/v1/settings                      install mode, virtual mount state
//!   POST   /api/v1/settings  {install_mode?, stream_cache_mb?, update_channel?, update_auto?, save_sync?}
//! Updates
//!   GET    /api/v1/update                        current build, channel, state of the update
//!   GET    /api/v1/media/report                  per console: games with case scans, cartridge, logo
//!   POST   /api/v1/media/refresh                 forgets the media files and fetches them again
//!   GET    /api/v1/screenscraper                 Borne's ScreenScraper account and fetch progress
//!   POST   /api/v1/screenscraper                 {user,password}: checks, saves, fetches
//!   DELETE /api/v1/screenscraper                 forgets the account
//!   POST   /api/v1/screenscraper/fetch           {"again": bool}: asks ScreenScraper for the games
//!   POST   /api/v1/update/check                  looks for a newer build (event "update");
//!                                                 {"force": true} offers the latest even if not newer
//!   POST   /api/v1/update/download               downloads and verifies it
//!   POST   /api/v1/update/apply                  installs it; Borne restarts when the UI quits
//!   GET    /api/v1/downloads  ·  DELETE /api/v1/downloads/<id> (cancel)  ·  DELETE /api/v1/downloads (clear finished)
//!   POST   /api/v1/downloads/<id>/pause  ·  POST /api/v1/downloads/<id>/resume
//! Misc
//!   POST   /api/v1/report  ·  GET /file?path=…
//!   POST   /api/v1/diagnostic-report             writes a shareable report (logs, no secrets)
//!   GET    /api/v1/collections                   the profile's RomM collections: [{key, name, groups}]
//!   GET    /api/v1/games/{id}/manual             its manual (fetched once): {kind: pdf, path} | {kind: markdown|text, text}
//!   GET    /api/v1/games/{id}/states             its save states here: [{name, slot, modified, picture}]
//!   GET    /api/v1/games/{id}/states/{name}/picture  a save state's picture
//!   POST   /api/v1/games/{id}/play               {state?: a save state's name, anyway?: bool}
//!   GET    /api/v1/device-check                  the last guided device check (null: never done)
//!   POST   /api/v1/device-check                  {steps: [{id, result: ok|problem|skipped, note}]}
//!   POST   /api/v1/ui/ready?stage=frame|library  the interface's first frame / library shown (startup time)
//!   POST   /api/v1/debug/pad?action=…[&place=N]  automated tests (BORNE_DEBUG_INPUT=1)
//!   POST   /api/v1/debug/pads?names=A,B,C         automated tests: pads as connected
//!   POST   /api/v1/debug/shot?name=…             automated tests: a picture of the window (reports/shots/)
//!   POST   /api/v1/debug/stick?x=…&y=…           automated tests: the right stick

use crate::state::Shared;
use crate::{catalog, diag, downloads, library, pairing, romm, secrets, stream, update};
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

pub const API_VERSION: u32 = 1;

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).expect("valid header")
}

fn reply(req: Request, status: u16, body: Value) {
    let r = Response::from_string(body.to_string())
        .with_status_code(StatusCode(status))
        .with_header(header("Content-Type", "application/json; charset=utf-8"))
        .with_header(header("Cache-Control", "no-store"));
    let _ = req.respond(r);
}

fn ok(req: Request, body: Value) {
    reply(req, 200, body)
}

/// A large answer asked again and again (the library, during a sync): with its fingerprint
/// (ETag). The interface sends back the one it has; unchanged, the answer is "304, nothing new",
/// with no body to send, parse and compare.
fn ok_tagged(req: Request, body: Value) {
    let text = body.to_string();
    let tag = format!("\"{}\"", sha1_smol::Sha1::from(text.as_bytes()).digest());
    let has = req.headers().iter().find(|h| h.field.equiv("If-None-Match")).map(|h| h.value.as_str() == tag).unwrap_or(false);
    let r = if has {
        Response::from_string(String::new()).with_status_code(StatusCode(304))
    } else {
        Response::from_string(text).with_status_code(StatusCode(200)).with_header(header("Content-Type", "application/json; charset=utf-8"))
    };
    let _ = req.respond(r.with_header(header("ETag", &tag)).with_header(header("Cache-Control", "no-store")));
}

/// Only statuses Qt's XMLHttpRequest passes through (400, 401, 403, 404, 405, 5xx): it turns
/// others, 409 and 410 among them, into a network error with no text ("core unreachable").
fn err(req: Request, status: u16, message: &str) {
    debug_assert!(![409, 410].contains(&status));
    reply(req, status, json!({ "error": message }))
}

fn percent_decode(s: &str) -> String {
    fn hex(c: u8) -> Option<u8> {
        (c as char).to_digit(16).map(|d| d as u8)
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query(q: &str, key: &str) -> Option<String> {
    q.split('&').find_map(|kv| kv.strip_prefix(key).and_then(|r| r.strip_prefix('=')).map(percent_decode))
}

/// A change of controls: {key, value} (a setting), or {button, pad} (the pad button pressed for
/// one of the console's buttons).
fn controls_change(app: &Shared, group: &str, b: &Value) -> Result<(), String> {
    match (b["button"].as_str(), b["pad"].as_str()) {
        (Some(button), Some(pad)) => crate::controls::assign(app, group, button, pad),
        _ => crate::controls::set(app, group, b["key"].as_str().unwrap_or(""), b["value"].as_str().unwrap_or("")),
    }
}

fn body_json(req: &mut Request) -> Value {
    let mut s = String::new();
    let _ = req.as_reader().take(1024 * 1024).read_to_string(&mut s);
    serde_json::from_str(&s).unwrap_or(Value::Null)
}

fn mime(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("mp4") | Some("m4v") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mkv") => "video/x-matroska",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn parse_range(v: &str, size: u64) -> Option<(u64, u64)> {
    if size == 0 {
        return None;
    }
    let spec = v.strip_prefix("bytes=")?.split(',').next()?.trim();
    let (a, b) = spec.split_once('-')?;
    let (start, end) = if a.is_empty() {
        let n: u64 = b.parse().ok().filter(|n| *n > 0)?;
        (size.saturating_sub(n), size - 1)
    } else {
        let s: u64 = a.parse().ok()?;
        let e = if b.is_empty() { size - 1 } else { b.parse::<u64>().ok()?.min(size - 1) };
        (s, e)
    };
    (start <= end && start < size).then_some((start, end))
}

fn serve_file(req: Request, raw: &str, roots: &[PathBuf]) {
    let Ok(path) = PathBuf::from(raw).canonicalize() else {
        let _ = req.respond(Response::empty(StatusCode(404)));
        return;
    };
    if !roots.iter().any(|r| path.starts_with(r)) {
        let _ = req.respond(Response::empty(StatusCode(403)));
        return;
    }
    let Ok(mut file) = File::open(&path) else {
        let _ = req.respond(Response::empty(StatusCode(404)));
        return;
    };
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let range = req.headers().iter().find(|h| h.field.equiv("Range")).and_then(|h| parse_range(h.value.as_str(), size));
    let mut headers = vec![header("Content-Type", mime(&path)), header("Accept-Ranges", "bytes")];
    match range {
        Some((start, end)) => {
            let len = end - start + 1;
            if file.seek(SeekFrom::Start(start)).is_err() {
                let _ = req.respond(Response::empty(StatusCode(416)));
                return;
            }
            headers.push(header("Content-Range", &format!("bytes {start}-{end}/{size}")));
            let _ = req.respond(Response::new(StatusCode(206), headers, file.take(len), Some(len as usize), None));
        }
        None => {
            let _ = req.respond(Response::new(StatusCode(200), headers, file, Some(size as usize), None));
        }
    }
}

/// "download" (copy to disk) or "stream" (Borne virtual mount): what A does on a game page.
fn install_mode(app: &Shared) -> String {
    // A saved "stream" choice falls back to downloads where the mount cannot work.
    match app.db.setting("install_mode").as_deref() {
        Some("stream") if stream::available() => "stream".into(),
        _ => "download".into(),
    }
}

fn settings(app: &Shared) -> Value {
    json!({ "install_mode": install_mode(app), "stream": stream::status(app), "update": update::status(app),
            "media": crate::media::report(app), "screenscraper": crate::screenscraper::status(app),
            "emulators": crate::emulators::list(app),
            "system_files": crate::systemfiles::status(app),
            "display": crate::gamesettings::view(app, crate::gamesettings::Scope::All, ""),
            "save_sync": crate::savesync::enabled(app),
            "dev": crate::devmode::view(app),
            "system_pics": crate::screenscraper::system_pics(app) })
}

/// The games' language (Settings → Language, the interface's by default), as the library is
/// asked with it: the language games are played in when they have it (emulators/launch.rs).
fn remember_ui_lang(app: &Shared, lang: &str) {
    if crate::library::EMU_LANGUAGES.contains(&lang) && app.db.setting("ui.lang").as_deref() != Some(lang) {
        app.db.set_setting("ui.lang", lang);
    }
}

/// Installing or linking a version makes it the one the active profile sees for that game.
fn choose_version(app: &Shared, rom_id: i64) {
    if let (Some(p), Some(g)) = (app.active_profile(), app.db.game(rom_id)) {
        app.db.set_game_pref(&p.id, &g.group_key, Some(Some(rom_id)), None);
    }
}

/// ScreenScraper's screenshots of a game (in game, then its title screen), as stored.
fn ss_shots(app: &Shared, rom_id: i64) -> Vec<String> {
    let Some(g) = app.db.game(rom_id) else { return vec![] };
    ["shot", "shot-title"]
        .iter()
        .filter_map(|k| app.db.media(&g.group_key, k))
        .map(|m| m.path)
        .filter(|p| !p.is_empty() && std::path::Path::new(p).is_file())
        .collect()
}

/// RomM's screenshots of a game (their addresses).
fn romm_shots(app: &Shared, rom_id: i64) -> Vec<String> {
    let extra: Value = app.db.game_extra(rom_id).and_then(|e| serde_json::from_str(&e).ok()).unwrap_or(Value::Null);
    extra["screenshots"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// A game's n-th screenshot: RomM's first (from the cache, or fetched with the profile's token),
/// then ScreenScraper's.
fn screenshot(app: &Shared, rom_id: i64, n: usize) -> Result<PathBuf, String> {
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

/// Width / height of a cover file on disk (header only, remembered).
fn cover_ratio(path: &str) -> Option<f64> {
    static CACHE: std::sync::Mutex<Option<std::collections::HashMap<String, (std::time::SystemTime, f64)>>> = std::sync::Mutex::new(None);
    let mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(std::collections::HashMap::new);
    if let Some((t, r)) = map.get(path) {
        if *t == mtime {
            return Some(*r);
        }
    }
    let (w, h) = image::image_dimensions(path).ok()?;
    let r = w as f64 / h.max(1) as f64;
    map.insert(path.to_string(), (mtime, r));
    Some(r)
}

/// The art kinds RomM has for these versions of a game.
fn art_kinds(app: &Shared, ids: &[i64]) -> Vec<String> {
    let extras: Vec<Value> = ids.iter().filter_map(|id| app.db.game_extra(*id)).filter_map(|e| serde_json::from_str(&e).ok()).collect();
    art_kinds_of(&extras)
}

/// The same from the versions' metadata already read (the library has them all).
fn art_kinds_of(extras: &[Value]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for extra in extras {
        if let Some(o) = extra["art"].as_object() {
            // Case faces, cartridge and logo are listed once on disk (media::summary).
            out.extend(o.keys().filter(|k| !crate::media::KINDS.contains(&k.as_str())).cloned());
        }
        if extra["art"]["fanart"].is_string() || extra["screenshots"][0].is_string() {
            out.push("backdrop".into());
        }
    }
    out.sort();
    out.dedup();
    out
}

pub const ART_KINDS: [&str; 10] = ["front", "side", "back", "fanart", "logo", "physical", "title", "backdrop", "steamgrid", "marquee"];

/// A box scan or artwork of the game (any version of it), fetched once from RomM with the
/// profile's token and kept on disk. "backdrop": the fanart, else the first screenshot.
fn art(app: &Shared, rom_id: i64, kind: &str) -> Result<PathBuf, String> {
    if crate::media::KINDS.contains(&kind) {
        let g = app.db.game(rom_id).ok_or("unknown game")?;
        if let Some(m) = app.db.media(&g.group_key, kind).filter(|m| std::path::Path::new(&m.path).is_file()) {
            return Ok(PathBuf::from(m.path));
        }
        let src = crate::media::sources(app, &g.group_key).remove(kind).ok_or("not in RomM")?;
        let client = app.client().ok_or("offline")?;
        crate::media::ensure(app, &client, &g.group_key, kind, &src)?;
        return app.db.media(&g.group_key, kind).map(|m| PathBuf::from(m.path)).ok_or("not stored".into());
    }
    // ScreenScraper's art without text, kept only in the media table.
    if kind == "steamgrid" || kind == "marquee" {
        let g = app.db.game(rom_id).ok_or("unknown game")?;
        return app
            .db
            .media(&g.group_key, kind)
            .filter(|m| std::path::Path::new(&m.path).is_file())
            .map(|m| PathBuf::from(m.path))
            .ok_or_else(|| "not fetched".into());
    }
    if kind == "fanart" || kind == "backdrop" {
        if let Some(m) = app.db.game(rom_id).and_then(|g| app.db.media(&g.group_key, "fanart")) {
            if std::path::Path::new(&m.path).is_file() {
                return Ok(PathBuf::from(m.path));
            }
        }
    }
    let dir = app.paths.art();
    let path = dir.join(format!("{rom_id}-{kind}.img"));
    if path.is_file() {
        return Ok(path);
    }
    let g = app.db.game(rom_id).ok_or("unknown game")?;
    let extras: Vec<Value> = std::iter::once(g.rom_id)
        .chain(app.db.group(&g.group_key).iter().map(|v| v.rom_id))
        .filter_map(|id| app.db.game_extra(id))
        .filter_map(|e| serde_json::from_str(&e).ok())
        .collect();
    let find = |k: &str| extras.iter().find_map(|e| e["art"][k].as_str().map(String::from));
    let remote = match kind {
        "backdrop" => find("fanart").or_else(|| extras.iter().find_map(|e| e["screenshots"][0].as_str().map(String::from))),
        k => find(k),
    }
    .ok_or("not in RomM")?;
    let client = app.client().ok_or("offline")?;
    let bytes = client.fetch_bytes(&remote, 25 * 1024 * 1024).map_err(|e| e.to_string())?;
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
fn trailer(app: &Shared, rom_id: i64) -> Result<PathBuf, String> {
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
    prune_videos(&dir, 2 * 1024 * 1024 * 1024);
    Ok(path)
}

/// The game's manual, fetched once from RomM (any version's) and kept on disk: a PDF is read by
/// the interface from its file; Markdown and text are given as they are. Capped at 100 MB.
fn manual(app: &Shared, rom_id: i64) -> Result<Value, String> {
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
fn gameplay(app: &Shared, rom_id: i64) -> Result<PathBuf, String> {
    let g = app.db.game(rom_id).ok_or("unknown game")?;
    let dir = app.paths.videos();
    match crate::screenscraper::video(app, &g.group_key, &dir) {
        Ok(p) => {
            prune_videos(&dir, 2 * 1024 * 1024 * 1024);
            Ok(p)
        }
        Err(ss) => trailer(app, rom_id).map_err(|t| format!("{ss}; {t}")),
    }
}

fn prune_videos(dir: &std::path::Path, max: u64) {
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort();
    for (_, len, p) in files {
        if total <= max {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total -= len;
        }
    }
}

/// A profile's name as shown: trimmed, its first letter a capital ("léa" → "Léa").
pub fn capitalized(name: &str) -> String {
    let name = name.trim();
    let mut c = name.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

fn new_profile_id() -> String {
    use rand::RngExt;
    let mut rng = rand::rng();
    (0..12).map(|_| format!("{:x}", rng.random_range(0..16u8))).collect()
}

fn handle(mut req: Request, app: &Shared, token: &str, roots: &[PathBuf]) {
    let url = req.url().to_string();
    let Some(rest) = url.strip_prefix(&format!("/{token}/")) else {
        let _ = req.respond(Response::empty(StatusCode(404)));
        return;
    };
    let (route, q) = rest.split_once('?').unwrap_or((rest, ""));
    let route = route.to_string();
    let q = q.to_string();
    let parts: Vec<&str> = route.split('/').collect();
    let method = req.method().clone();

    match (&method, parts.as_slice()) {
        // ---------- system ----------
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
            // The profile's saves (profiles/<id> directory) are kept on disk.
            secrets::delete(&app.paths, id);
            if app.db.delete_profile(id) {
                if app.db.setting("active_profile").as_deref() == Some(*id) {
                    app.db.delete_setting("active_profile");
                }
                app.emit(json!({ "type": "profiles", "profiles": app.db.profiles() }));
                ok(req, json!({ "deleted": id }))
            } else {
                err(req, 404, "unknown profile")
            }
        }
        (Method::Post, ["api", "v1", "profiles", id, "activate"]) => match app.db.profile(id) {
            Some(p) => {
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
            // The profile: the one given, else the one already bound to this account, else a new one.
            let existing = body["profile_id"]
                .as_str()
                .and_then(|id| app.db.profile(id))
                .or_else(|| app.db.profiles().into_iter().find(|p| p.romm_user.as_deref() == Some(username.as_str())));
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
                }
                None => err(req, 404, "no pairing in progress"),
            }
        }

        // ---------- library ----------
        (Method::Post, ["api", "v1", "sync"]) => {
            if app.client().is_none() {
                return err(req, 400, "no paired profile");
            }
            if !too_soon("sync", 3) {
                catalog::sync_everything(app);
            }
            ok(req, json!(*app.sync.lock().unwrap_or_else(|e| e.into_inner())))
        }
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
                    // Which picture of the console it is, so a new choice is not taken from a cache.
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
        (Method::Get, ["api", "v1", "systems", slug, "art", kind]) => {
            match app.db.media(&format!("system:{slug}"), kind).filter(|m| std::path::Path::new(&m.path).is_file()) {
                Some(m) => serve_file(req, &m.path, roots),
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
            let platform = query(&q, "platform");
            let search = query(&q, "q");
            let local = query(&q, "local").as_deref() == Some("1");
            let lang = query(&q, "lang").unwrap_or_else(|| "en".into());
            // The games' language: the version shown and launched, the language set in the
            // emulator. Titles and summaries stay in the interface's (lang).
            let glang = query(&q, "glang").filter(|l| !l.is_empty() && l != "auto").unwrap_or_else(|| lang.clone());
            remember_ui_lang(app, &glang);
            let rows = match platform.as_deref().and_then(library::joined_parts) {
                Some(parts) => parts.iter().flat_map(|p| app.db.games(Some(p), search.as_deref(), local)).collect(),
                None => app.db.games(platform.as_deref(), search.as_deref(), local),
            };
            let hidden = crate::consoles::hidden(app);
            // "Installed" mode: only the versions ready to play here (downloaded, or played from
            // RomM through the mount).
            let ready = query(&q, "ready").as_deref() == Some("1");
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
            // The profile's record: favourites, recently played; then the tab, filter and order asked.
            let stats = app.active_profile().map(|p| app.db.play_stats(&p.id)).unwrap_or_default();
            for v in list.iter_mut() {
                let (last, secs, fav) = v["group_key"].as_str().and_then(|k| stats.get(k)).cloned().unwrap_or((None, 0, false));
                v["last_played"] = json!(last);
                v["play_seconds"] = json!(secs);
                v["favourite"] = json!(fav);
            }
            if query(&q, "fav").as_deref() == Some("1") {
                list.retain(|v| v["favourite"].as_bool() == Some(true));
            }
            if query(&q, "recent").as_deref() == Some("1") {
                list.retain(|v| !v["last_played"].is_null());
            }
            if let Some(genre) = query(&q, "genre").filter(|g| !g.is_empty()) {
                list.retain(|v| v["genres"].as_str().map(|g| g.split(", ").any(|x| x == genre)).unwrap_or(false));
            }
            match query(&q, "sort").as_deref() {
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
                v["criteria"] = json!(codes);
                v["themes"] = json!(themes.join(", "));
                if let Some(r) = v["cover_local"].as_str().and_then(cover_ratio) {
                    v["cover_ar"] = json!(r);
                }
            }
            ok_tagged(req, json!(list))
        }
        // A game group in or out of the active profile's favourites: {on}.
        (Method::Post, ["api", "v1", "games", id, "favourite"]) => {
            let body = body_json(&mut req);
            let on = body["on"].as_bool().unwrap_or(true);
            match (id.parse::<i64>().ok().and_then(|i| app.db.game(i)), app.active_profile()) {
                (Some(g), Some(p)) => {
                    app.db.set_favourite(&p.id, &g.group_key, on);
                    ok(req, json!({ "favourite": on }))
                }
                _ => err(req, 404, "unknown game or no profile"),
            }
        }
        (Method::Get, ["api", "v1", "games", id]) => match id.parse::<i64>().ok().and_then(|i| app.db.game(i)) {
            Some(g) => {
                let versions = app.db.group(&g.group_key);
                let prefs = app.active_profile().and_then(|p| app.db.game_prefs(&p.id).remove(&g.group_key)).unwrap_or((None, None));
                let mut game = library::version_json(&g);
                // The profile's record of the game: favourite, last played, time played.
                let (last, secs, fav) =
                    app.active_profile().and_then(|p| app.db.play_stats(&p.id).get(&g.group_key).cloned()).unwrap_or((None, 0, false));
                game["favourite"] = json!(fav);
                game["last_played"] = json!(last);
                game["play_seconds"] = json!(secs);
                let lang = query(&q, "lang").unwrap_or_else(|| "en".into());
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
                // The controller the console sees for this game ("" when it has no choice), and
                // the one the game is known to want.
                let device = crate::controls::device(app, &g.group_key);
                let device_wanted = crate::controls::wanted_device(&g.platform_slug, &g.name);
                // What this console's games need that this machine lacks, the accessory the game
                // is made for first; and that accessory, found here or not.
                let hw = crate::consoles::hardware(app);
                let equipment = crate::equipment::view(&g.platform_slug, &g.name, &hw);
                let warnings: Vec<Value> = equipment
                    .clone()
                    .into_iter()
                    .chain(crate::consoles::warnings(&g.platform_slug, &hw))
                    .filter(|w| w["missing"] == true)
                    .collect();
                // Whether this machine runs the console's games well (perf.rs), with what it has;
                // and, for a game not here yet, whether the disk has room for it.
                let performance = crate::perf::verdict(&g.platform_slug, &hw).map(|mut v| {
                    v["machine"] = json!({ "cpu": crate::perf::tidy(&hw.cpu), "gpu": crate::perf::tidy(&hw.gpu), "threads": hw.threads, "ram_gb": hw.ram_gb });
                    v
                });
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
                        "space": space,
                        "equipment": equipment,
                        "emu_languages": library::EMU_LANGUAGES,
                        "languages": library::game_languages(&all),
                        "install_mode": install_mode(app),
                        "stream": stream::status(app),
                        // What the downloaded files say about themselves (a 3DS dump encrypted or
                        // not), per version: known before pressing Play.
                        "file_notes": all.iter().filter_map(|v| crate::emulators::file_note(v).map(|n| (v.rom_id.to_string(), n))).collect::<serde_json::Map<_, _>>(),
                        "emulator": emulator,
                        "device": device,
                        "device_wanted": device_wanted,
                    }),
                )
            }
            None => err(req, 404, "unknown game"),
        },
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
                            "screenshots": shots,
                            // A manual on RomM, this version's or another's (GET …/manual).
                            "manual": std::iter::once(rom_id)
                                .chain(app.db.game(rom_id).map(|g| app.db.group(&g.group_key).into_iter().map(|v| v.rom_id).collect::<Vec<_>>()).unwrap_or_default())
                                .any(|i| app.db.game_extra(i).and_then(|e| serde_json::from_str::<Value>(&e).ok()).map(|x| x["manual"].is_string()).unwrap_or(false)),
                        }),
                    )
                }
                None => err(req, 404, "unknown game"),
            }
        }
        (Method::Post, ["api", "v1", "games", id, "trailer"]) => match id.parse::<i64>() {
            Ok(rom_id) => match trailer(app, rom_id) {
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
                // {players}: the pads' places chosen on the "Who's playing?" screen, player 1 first.
                if let Some(g) = app.db.game(rom_id) {
                    let places = body["players"].as_array().map(|a| a.iter().filter_map(|p| p.as_u64().map(|p| p as usize)).collect());
                    crate::controls::choose_players(&g.group_key, places);
                }
                match crate::consoles::before_play(app, rom_id, anyway) {
                    Some(ask) => ok(req, ask),
                    None => match crate::emulators::play_from(app, rom_id, state.as_deref()) {
                        Ok(s) => ok(req, s),
                        Err(e) => err(req, 400, &e),
                    },
                }
            }
            Err(_) => err(req, 400, "invalid identifier"),
        },
        (Method::Get, ["api", "v1", "games", id, "manual"]) => match id.parse::<i64>() {
            Ok(rom_id) => match manual(app, rom_id) {
                Ok(m) => ok(req, m),
                Err(e) => err(req, 404, &e),
            },
            Err(_) => err(req, 400, "invalid identifier"),
        },
        (Method::Get, ["api", "v1", "games", id, "states"]) => match id.parse::<i64>() {
            Ok(rom_id) => ok(req, json!(crate::emulators::states(app, rom_id))),
            Err(_) => err(req, 400, "invalid identifier"),
        },
        (Method::Get, ["api", "v1", "games", id, "states", name, "picture"]) => {
            match id.parse::<i64>().ok().and_then(|i| crate::emulators::state_picture(app, i, &percent_decode(name))) {
                Some(p) => serve_file(req, &p.to_string_lossy(), &[p.parent().map(Path::to_path_buf).unwrap_or_default()]),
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
            let console = query(&q, "console").unwrap_or_default();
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
                        ok(req, v)
                    }
                    Err(x) => err(req, 400, &x),
                }
            }
            None => err(req, 404, "unknown game"),
        },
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
            ok(req, crate::controls::view(app, &crate::controls::console_group(slug), ""))
        }
        (Method::Post, ["api", "v1", "consoles", slug, "controls"]) => {
            let b = body_json(&mut req);
            let group = crate::controls::console_group(slug);
            match controls_change(app, &group, &b) {
                Ok(()) => ok(req, crate::controls::view(app, &group, "")),
                Err(x) => err(req, 400, &x),
            }
        }
        // Waiting for a pad button ({on: true}): the next one pressed comes as a "capture" event.
        (Method::Post, ["api", "v1", "controls", "capture"]) => {
            let on = body_json(&mut req)["on"].as_bool().unwrap_or(false);
            crate::pad::capture(on);
            ok(req, json!({ "on": on }))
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
        // RomM servers on the local network (first start: no address to type).
        (Method::Get, ["api", "v1", "server", "discover"]) => ok(req, crate::discover::scan()),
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
        (Method::Post, ["api", "v1", "session", "resume"]) => {
            crate::emulators::resume(app);
            ok(req, crate::emulators::session())
        }
        (Method::Get, ["api", "v1", "emulators"]) => ok(req, crate::emulators::list(app)),
        (Method::Post, ["api", "v1", "emulators", id, "path"]) => {
            let b = body_json(&mut req);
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
            let on = body_json(&mut req)["on"] == true;
            crate::devmode::set_on(app, on);
            app.db.log("developer", if on { "developer mode on" } else { "developer mode off" });
            app.emit(json!({ "type": "emulators" }));
            ok(req, settings(app))
        }
        (Method::Post, ["api", "v1", "dev", "pick"]) => match crate::systemfiles::pick_file("Choose the emulator program") {
            Ok(path) => ok(req, json!({ "path": path })),
            Err(e) => err(req, 400, &e),
        },
        (Method::Post, ["api", "v1", "dev", "open", id]) => match crate::emulators::open_ui(app, id) {
            Ok(s) => ok(req, s),
            Err(e) => err(req, 400, &e),
        },
        (Method::Post, ["api", "v1", "dev", "args", id]) => {
            let b = body_json(&mut req);
            match crate::devmode::set_args(app, id, b["args"].as_str().unwrap_or("")) {
                Ok(()) => ok(req, settings(app)),
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Post, ["api", "v1", "dev", "undo", id]) => match crate::devmode::undo(app, id) {
            Ok(n) => ok(req, json!({ "restored": n, "settings": settings(app) })),
            Err(e) => err(req, 400, &e),
        },
        (Method::Post, ["api", "v1", "dev", "own"]) => {
            let b = body_json(&mut req);
            match crate::devmode::put_own(app, &b) {
                Ok(o) => {
                    app.emit(json!({ "type": "emulators" }));
                    ok(req, json!({ "own": o, "settings": settings(app) }))
                }
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Delete, ["api", "v1", "dev", "own", id]) => {
            crate::devmode::remove_own(app, id);
            app.emit(json!({ "type": "emulators" }));
            ok(req, settings(app))
        }
        (Method::Post, ["api", "v1", "needs", "forget"]) => {
            crate::equipment::forget(app);
            crate::consoles::forget_seen(app);
            ok(req, json!({ "ok": true }))
        }
        (Method::Post, ["api", "v1", "emulators", "auto-update"]) => {
            let b = body_json(&mut req);
            app.db.set_setting("emu_auto_update", if b["on"].as_bool().unwrap_or(true) { "on" } else { "off" });
            ok(req, crate::emulators::list(app))
        }
        (Method::Post, ["api", "v1", "games", id, "gameplay"]) => match id.parse::<i64>() {
            Ok(rom_id) => match gameplay(app, rom_id) {
                Ok(path) => ok(req, json!({ "path": path })),
                Err(e) => err(req, 404, &e),
            },
            Err(_) => err(req, 400, "invalid identifier"),
        },
        (Method::Get, ["api", "v1", "media", "report"]) => ok(req, crate::media::report(app)),
        (Method::Get, ["api", "v1", "screenscraper", "report"]) => ok(req, crate::screenscraper::report(app)),
        (Method::Get, ["api", "v1", "screenscraper", "search"]) => {
            let name = query(&q, "q").unwrap_or_default();
            match crate::screenscraper::search(app, &name, &query(&q, "platform").unwrap_or_default()) {
                Ok(v) => ok(req, v),
                Err(e) => err(req, 502, &e),
            }
        }
        (Method::Get, ["api", "v1", "games", id, "screenscraper"]) => match id.parse::<i64>().ok().and_then(|i| app.db.game(i)) {
            Some(g) => ok(req, crate::screenscraper::regions(app, &g.group_key)),
            None => err(req, 404, "unknown game"),
        },
        // One of a console's pictures, small (its settings show the choices as pictures).
        (Method::Get, ["api", "v1", "consoles", slug, "pic-preview", n]) => match crate::screenscraper::system_pic_preview(app, slug, n) {
            Ok(path) => serve_file(req, &path.to_string_lossy(), roots),
            Err(e) => err(req, 404, &e),
        },
        // The game's box for one region, small (the cover settings show the choices as pictures).
        (Method::Get, ["api", "v1", "games", id, "box-preview", region]) => match id.parse::<i64>().ok().and_then(|i| app.db.game(i)) {
            Some(g) => match crate::screenscraper::box_preview(app, &g.group_key, region) {
                Ok(path) => serve_file(req, &path.to_string_lossy(), roots),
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
        (Method::Post, ["api", "v1", "screenscraper", "pause"]) => {
            let b = body_json(&mut req);
            crate::screenscraper::pause(app, b["paused"].as_bool().unwrap_or(true));
            ok(req, crate::screenscraper::status(app))
        }
        (Method::Post, ["api", "v1", "screenscraper", "stop"]) => {
            crate::screenscraper::stop(app);
            ok(req, crate::screenscraper::status(app))
        }
        (Method::Get, ["api", "v1", "screenscraper"]) => ok(req, crate::screenscraper::status(app)),
        (Method::Post, ["api", "v1", "screenscraper"]) => {
            let b = body_json(&mut req);
            let c = crate::screenscraper::Credentials {
                user: b["user"].as_str().unwrap_or_default().trim().to_string(),
                password: b["password"].as_str().unwrap_or_default().to_string(),
            };
            if c.user.is_empty() || c.password.is_empty() {
                return err(req, 400, "user and password are required");
            }
            match crate::screenscraper::save(app, &c) {
                Ok(info) => {
                    crate::screenscraper::start(app, false);
                    ok(req, json!({ "account": info, "status": crate::screenscraper::status(app) }))
                }
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Delete, ["api", "v1", "screenscraper"]) => {
            crate::screenscraper::forget(app);
            ok(req, crate::screenscraper::status(app))
        }
        (Method::Post, ["api", "v1", "screenscraper", "fetch"]) => {
            let again = body_json(&mut req)["again"].as_bool().unwrap_or(false);
            if !too_soon("screenscraper", 3) {
                crate::screenscraper::start(app, again);
            }
            ok(req, crate::screenscraper::status(app))
        }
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
        // With a revision segment (ignored) so the interface can ask again after a correction.
        (Method::Get, ["api", "v1", "games", id, "art", _, kind]) | (Method::Get, ["api", "v1", "games", id, "art", kind]) => {
            match id.parse::<i64>() {
                Ok(rom_id) if ART_KINDS.contains(kind) => match art(app, rom_id, kind) {
                    Ok(path) => serve_file(req, &path.to_string_lossy(), roots),
                    Err(e) => err(req, 404, &e),
                },
                _ => err(req, 400, "invalid identifier"),
            }
        }
        (Method::Get, ["api", "v1", "games", id, "screenshots", n]) => match (id.parse::<i64>(), n.parse::<usize>()) {
            (Ok(rom_id), Ok(n)) if n < 8 => match screenshot(app, rom_id, n) {
                Ok(path) => serve_file(req, &path.to_string_lossy(), roots),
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
                Err(e) if e == stream::TEMPORARY => match downloads::enqueue(app, rom_id) {
                    Ok(id) => {
                        stream::mark_temporary(app, rom_id);
                        ok(req, json!({ "downloading": id, "temporary": true }))
                    }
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
        (Method::Get, ["api", "v1", "downloads"]) => ok(req, json!(app.db.downloads())),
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
        (Method::Delete, ["api", "v1", "downloads", id]) => match id.parse::<i64>() {
            Ok(dl) if downloads::cancel(app, dl) => ok(req, json!({ "cancelled": dl })),
            _ => err(req, 404, "unknown or finished download"),
        },

        // ---------- misc ----------
        (Method::Post, ["api", "v1", "diagnostic-report"]) => match diag::export_report(app) {
            Ok(paths) => ok(req, json!({ "paths": paths })),
            Err(e) => err(req, 500, &e),
        },
        (Method::Post, ["api", "v1", "report"]) => {
            let mut body = String::new();
            let _ = req.as_reader().take(4 * 1024 * 1024).read_to_string(&mut body);
            let path = app.paths.reports().join(format!("bench-{}.json", crate::db::now()));
            match std::fs::write(&path, body) {
                Ok(()) => ok(req, json!({ "path": path })),
                Err(e) => err(req, 500, &e.to_string()),
            }
        }
        // The profile's RomM collections, as Borne's games (groups): shown on the home.
        (Method::Get, ["api", "v1", "collections"]) => {
            let list = app
                .active_profile()
                .and_then(|p| app.db.setting(&format!("romm_collections.{}", p.id)))
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .unwrap_or_else(|| json!([]));
            ok(req, list)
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
            let stage = query(&q, "stage").unwrap_or_default();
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
        // Automated tests: the interface saves a picture of its window (reports/shots/<name>.png).
        (Method::Post, ["api", "v1", "debug", "shot"]) if app.debug_input => {
            let name = query(&q, "name").unwrap_or_default();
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
        (Method::Post, ["api", "v1", "debug", "stick"]) if app.debug_input => {
            let f = |k: &str| query(&q, k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0).clamp(-1.0, 1.0);
            app.emit(json!({ "type": "stick", "x": f("x"), "y": f("y") }));
            ok(req, json!({ "ok": true }))
        }
        // Automated tests: pads as connected, by their names (?names=A,B,C); the real pads come
        // back when one connects or goes.
        (Method::Post, ["api", "v1", "debug", "pads"]) if app.debug_input => {
            let names: Vec<String> =
                query(&q, "names").unwrap_or_default().split(',').filter(|n| !n.is_empty()).map(String::from).collect();
            let mut s = app.pads.lock().unwrap_or_else(|e| e.into_inner());
            s.guids = vec!["030000005e0400008e02000014010000".into(); names.len()];
            s.ids = vec![(0x045e, 0x028e); names.len()];
            s.os_names = names.clone();
            s.pads = names;
            s.last = Some(0);
            ok(req, json!({ "ok": true }))
        }
        (Method::Post, ["api", "v1", "debug", "pad"]) if app.debug_input => {
            const OK: [&str; 16] =
                ["up", "down", "left", "right", "a", "b", "x", "y", "start", "select", "lb", "rb", "lt", "rt", "r3", "l3"];
            match query(&q, "action") {
                Some(a) if OK.contains(&a.as_str()) => {
                    // &place=N: as pressed on the pad at that place (debug/pads declares them).
                    let place = query(&q, "place").and_then(|p| p.parse::<usize>().ok());
                    app.emit(json!({ "type": "pad", "action": a, "pad": "test", "place": place, "repeat": false }));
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
        (Method::Get, ["file"]) => match query(&q, "path") {
            Some(p) => serve_file(req, &p, roots),
            None => {
                let _ = req.respond(Response::empty(StatusCode(400)));
            }
        },
        _ => err(req, 404, "unknown route"),
    }
}

/// Starts the server and returns its port.
pub fn start(app: Shared, token: String) -> std::io::Result<u16> {
    let server = Server::http("127.0.0.1:0").map_err(|e| std::io::Error::other(e.to_string()))?;
    let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(0);
    // Only covers and bundled resources are served: nothing else from the disk.
    let roots: Vec<PathBuf> =
        [app.paths.covers(), app.paths.screenshots(), app.paths.videos(), app.paths.art(), app.paths.manuals(), app.resources.clone()]
            .into_iter()
            .filter_map(|r| r.canonicalize().ok())
            .collect();
    let server = std::sync::Arc::new(server);
    // Files (covers, art, videos read from the disk) come by the hundred when the home opens:
    // a fixed set of workers serves them. Anything else (a sync started, a video fetched from
    // RomM, a search on ScreenScraper) can take long: it gets its own thread, so it never holds
    // the covers back.
    const FILE_WORKERS: usize = 12;
    let (tx, rx) = std::sync::mpsc::channel::<Request>();
    let rx = std::sync::Arc::new(std::sync::Mutex::new(rx));
    for n in 0..FILE_WORKERS {
        let (rx, app, token, roots) = (rx.clone(), app.clone(), token.clone(), roots.clone());
        std::thread::Builder::new().name(format!("borne-files-{n}")).spawn(move || loop {
            let req = match rx.lock().unwrap_or_else(|e| e.into_inner()).recv() {
                Ok(r) => r,
                Err(_) => return,
            };
            serve(req, &app, &token, &roots);
        })?;
    }
    let file_prefix = format!("/{token}/file?");
    std::thread::Builder::new().name("borne-http".into()).spawn(move || {
        for req in server.incoming_requests() {
            if req.url().starts_with(&file_prefix) {
                let _ = tx.send(req);
                continue;
            }
            let (app, token, roots) = (app.clone(), token.clone(), roots.clone());
            std::thread::spawn(move || serve(req, &app, &token, &roots));
        }
    })?;
    Ok(port)
}

/// One request, a panic in it kept to it: the request is dropped (the interface sees it fail)
/// and its worker serves the next one. Without this a panicking request (a database read
/// failing on a damaged disk) ended one of the file workers for good, until none were left.
fn serve(req: Request, app: &Shared, token: &str, roots: &[PathBuf]) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handle(req, app, token, roots))).is_err() {
        app.db.log("api", "a request failed unexpectedly (its panic is in the log file)");
    }
}

/// Expensive actions asked again and again (a stuck key, a script) run once per short period.
fn too_soon(what: &'static str, seconds: u64) -> bool {
    use std::collections::HashMap;
    use std::time::{Duration, Instant};
    static LAST: std::sync::Mutex<Option<HashMap<&'static str, Instant>>> = std::sync::Mutex::new(None);
    let mut g = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    let now = Instant::now();
    if map.get(what).map(|t| now.duration_since(*t) < Duration::from_secs(seconds)).unwrap_or(false) {
        return true;
    }
    map.insert(what, now);
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_queries_without_panicking() {
        assert_eq!(percent_decode("a%20b+c"), "a b c");
        assert_eq!(percent_decode("%C3%A9"), "é");
        assert_eq!(percent_decode("%é%"), "%é%");
        assert_eq!(percent_decode("%4"), "%4");
        assert_eq!(query("q=a%26b&x=1", "q").as_deref(), Some("a&b"));
    }

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-9", 100), Some((0, 9)));
        assert_eq!(parse_range("bytes=90-", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=-0", 100), None);
        assert_eq!(parse_range("bytes=0-", 0), None);
        assert_eq!(parse_range("bytes=200-", 100), None);
    }
}
