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
//!   POST   /api/v1/server        {url, certificate?}  sets the RomM server (checked before saving), trusted with
//!                                                 this certificate's file when the computer does not trust it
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
//!   POST   /api/v1/games/<id>/speed                       { on }: speed first, for a game that slows down here
//!   POST   /api/v1/games/<id>/emulines                    { was, line }: a line of one's own in the emulator's settings
//!   POST   /api/v1/emulators/<program>/lines              the same for every game it runs
//!   GET    /api/v1/emulators/<program>/options            the same for every game it runs
//!   POST   /api/v1/emulators/<program>/options            { key, value | "default" }
//!   GET    /api/v1/controls  ·  POST {key, value|"default"} | {button, pad}   controls for every game
//!   GET    /api/v1/consoles/<slug>/controls  ·  POST (same)   a console's controls
//!   POST   /api/v1/controls/cross {button}   the PlayStation cross on a Nintendo pad behind Steam
//!   POST   /api/v1/controls/capture {on}     next pad button pressed sent as a "capture" event
//!   GET    /api/v1/consoles  ·  POST /consoles/chosen {shown?}  ·  POST /consoles/<slug>/shown {shown}
//!   GET    /api/v1/server/discover                       RomM servers on the local network
//!   GET    /api/v1/server/certificates                   the certificate files found in the home folder
//!   GET    /api/v1/steam  ·  POST (adds Borne to Steam)  ·  DELETE (ChimeraOS: removes it)
//!   POST   /api/v1/games/<id>/emuoptions                  { key, value | "default" }
//!   GET    /api/v1/screenscraper/search?q=&platform=   ScreenScraper games by name, to correct a match
//!   GET|POST /api/v1/games/<id>/screenscraper     box regions available / correct {ss_id} or {region}
//!   POST   /api/v1/games/<id>/favourite             {on}: in or out of the profile's favourites
//!   POST   /api/v1/games/<id>/status                {status}: todo, playing, finished, dropped, or "" (shared with RomM)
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
//!   POST   /api/v1/settings  {install_mode?, stream_cache_mb?, update_channel?, update_auto?, save_sync?, hd_videos?, share_play?, background?,
//!                                                 downloads_playing? (slow, pause, full)}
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
//!   POST   /api/v1/downloads {roms}             several games at once
//!   POST   /api/v1/downloads/<id>/first         before the others in the queue
//!   GET    /api/v1/storage  ·  POST /api/v1/storage/delete {roms}   what the installed games take; removes several
//!   GET|POST /api/v1/power {action: sleep | off | off_after_downloads | cancel}
//!   POST   /api/v1/downloads/<id>/pause  ·  POST /api/v1/downloads/<id>/resume
//!   POST   /api/v1/downloads/<id>/restart (from zero)  ·  GET /api/v1/downloads/<id>/report
//!   POST   /api/v1/romm/test                   asks the RomM server again (connection test)
//! Misc
//!   POST   /api/v1/display {width,height}       the screen's shape, for the console frames
//!   POST   /api/v1/report  ·  GET /file?path=…
//!   POST   /api/v1/diagnostic-report             writes a shareable report (logs, no secrets)
//!   POST   /api/v1/backup/export {path?}         the configuration backup (no token), written where asked
//!   POST   /api/v1/backup/import {path}          puts its settings back; profiles pair again
//!   GET    /api/v1/friends                      the profile's identity (link, code) and its list
//!   POST   /api/v1/friends/{add|accept|remove|block} {code}
//!   GET    /api/v1/collections                   the profile's RomM collections: [{key, name, groups}]
//!   GET    /api/v1/games/{id}/manual             its manual (fetched once): {kind: pdf, path} | {kind: markdown|text, text}
//!   GET    /api/v1/games/{id}/states             its save states here: [{name, slot, modified, picture, device}] (device: the other one it was left off on, null: here)
//!   GET    /api/v1/games/{id}/states/{name}/picture  a save state's picture
//!   POST   /api/v1/games/{id}/play               {state?: a save state's name, anyway?: bool}
//!   GET    /api/v1/device-check                  the last guided device check (null: never done)
//!   POST   /api/v1/device-check                  {steps: [{id, result: ok|problem|skipped, note}]}
//!   POST   /api/v1/ui/ready?stage=frame|library  the interface's first frame / library shown (startup time)
//!   POST   /api/v1/debug/pad?action=…[&place=N][&repeat=1]  automated tests (BORNE_DEBUG_INPUT=1)
//!   POST   /api/v1/debug/pads?names=A,B,C         automated tests: pads as connected
//!   POST   /api/v1/debug/shot?name=…             automated tests: a picture of the window (reports/shots/)
//!   GET    /api/v1/games/<id>/savecopies                  the copies of its save kept before each game; POST { time }: back to one
//!   POST   /api/v1/debug/stick?x=…&y=…           automated tests: the right stick

use crate::state::Shared;
use crate::{catalog, diag, downloads, library, pairing, romm, secrets, stream, update};
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

mod browse;
mod consoles;
mod debug;
mod games;
mod profiles;
mod screenscraper;
mod system;

pub(crate) use profiles::capitalized;

pub const API_VERSION: u32 = 1;

/// A domain's routes (see `handle`): None when it answered, the request back when the route is
/// not one of its own.
type Route = fn(Request, &Shared, &[PathBuf], &Method, &[&str], &str) -> Option<Request>;

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).expect("valid header")
}

fn reply(req: Request, status: u16, body: Value) -> Option<Request> {
    let r = Response::from_string(body.to_string())
        .with_status_code(StatusCode(status))
        .with_header(header("Content-Type", "application/json; charset=utf-8"))
        .with_header(header("Cache-Control", "no-store"));
    let _ = req.respond(r);
    None
}

fn ok(req: Request, body: Value) -> Option<Request> {
    reply(req, 200, body)
}

/// A large answer asked again and again (the library, during a sync): with its fingerprint
/// (ETag). The interface sends back the one it has; unchanged, the answer is "304, nothing new",
/// with no body to send, parse and compare.
fn ok_tagged(req: Request, body: Value) -> Option<Request> {
    let text = body.to_string();
    let tag = format!("\"{}\"", sha1_smol::Sha1::from(text.as_bytes()).digest());
    let has = req.headers().iter().find(|h| h.field.equiv("If-None-Match")).map(|h| h.value.as_str() == tag).unwrap_or(false);
    let r = if has {
        Response::from_string(String::new()).with_status_code(StatusCode(304))
    } else {
        Response::from_string(text).with_status_code(StatusCode(200)).with_header(header("Content-Type", "application/json; charset=utf-8"))
    };
    let _ = req.respond(r.with_header(header("ETag", &tag)).with_header(header("Cache-Control", "no-store")));
    None
}

/// Only statuses Qt's XMLHttpRequest passes through (400, 401, 403, 404, 405, 5xx): it turns
/// others, 409 and 410 among them, into a network error with no text ("core unreachable").
fn err(req: Request, status: u16, message: &str) -> Option<Request> {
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

/// The folders files are served from, canonicalized: rebuilt at most once a minute once a file
/// under a folder missed at start has been asked for (they are made when the first game of their
/// kind comes, long after Borne started).
fn fresh_roots(app: &Shared) -> Vec<PathBuf> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<(std::time::Instant, Vec<PathBuf>)>> = std::sync::OnceLock::new();
    let cell = CACHE.get_or_init(|| std::sync::Mutex::new((std::time::Instant::now(), Vec::new())));
    let mut guard = cell.lock().unwrap_or_else(|e| e.into_inner());
    if guard.1.is_empty() || guard.0.elapsed() > std::time::Duration::from_secs(60) {
        let paths = &app.paths;
        guard.1 =
            [paths.covers(), paths.screenshots(), paths.videos(), paths.art(), paths.manuals(), app.resources.clone()]
                .into_iter()
                .filter_map(|r| r.canonicalize().ok())
                .collect();
        guard.0 = std::time::Instant::now();
    }
    guard.1.clone()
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

fn serve_file(req: Request, raw: &str, app: &Shared, roots: &[PathBuf]) -> Option<Request> {
    let Ok(path) = PathBuf::from(raw).canonicalize() else {
        let _ = req.respond(Response::empty(StatusCode(404)));
        return None;
    };
    // The folder a file is served from is one Borne made itself (covers, screenshots, videos,
    // art, manuals, its own resources): a path outside those is refused, and the list is tried
    // once more, canonicalized now, for a folder made after Borne started (the covers of a
    // console never played before, the manuals of a game never downloaded before).
    let roots = if roots.iter().any(|r| path.starts_with(r)) {
        std::borrow::Cow::Borrowed(roots)
    } else {
        std::borrow::Cow::Owned(fresh_roots(app))
    };
    if !roots.iter().any(|r| path.starts_with(r)) {
        let _ = req.respond(Response::empty(StatusCode(403)));
        return None;
    }
    let Ok(mut file) = File::open(&path) else {
        let _ = req.respond(Response::empty(StatusCode(404)));
        return None;
    };
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let range = req.headers().iter().find(|h| h.field.equiv("Range")).and_then(|h| parse_range(h.value.as_str(), size));
    let mut headers = vec![header("Content-Type", mime(&path)), header("Accept-Ranges", "bytes")];
    match range {
        Some((start, end)) => {
            let len = end - start + 1;
            if file.seek(SeekFrom::Start(start)).is_err() {
                let _ = req.respond(Response::empty(StatusCode(416)));
                return None;
            }
            headers.push(header("Content-Range", &format!("bytes {start}-{end}/{size}")));
            let _ = req.respond(Response::new(StatusCode(206), headers, file.take(len), Some(len as usize), None));
        }
        None => {
            let _ = req.respond(Response::new(StatusCode(200), headers, file, Some(size as usize), None));
        }
    }
    None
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
            // Remote play for the active profile (a child's: off until its parent allows it).
            "remote_play": app.active_profile().map(|p| crate::netplay::remote_play(app, &p.id)).unwrap_or(true),
            "media": crate::media::report(app), "screenscraper": crate::screenscraper::status(app),
            "emulators": crate::emulators::list(app),
            "system_files": crate::systemfiles::status(app),
            "display": crate::gamesettings::view(app, crate::gamesettings::Scope::All, ""),
            "save_sync": crate::savesync::enabled(app),
            "hd_videos": crate::hdvideo::view(app),
            "share_play": crate::playlog::enabled(app),
            "downloads_playing": crate::downloads::Beside::of(app).id(),
            "favourites_denied": crate::mine::denied(app),
            "background": { "on": crate::background::enabled(app), "error": crate::background::unavailable() },
            "dev": crate::devmode::view(app),
            "system_pics": crate::screenscraper::system_pics(app),
            "console_models": console_models(app) })
}

/// The consoles' 3D models the player added to the data folder's `consoles/` (a file per console,
/// named by its slug: `ngc.glb`, `ps2.gltf`, `nes.obj`; 200 MB at most), shown in the Store in place
/// of Borne's own: { dir, models: { slug: { path, bounds: { min, max } | null } } } (its extent, read
/// from the file: models3d).
pub(crate) fn console_models(app: &Shared) -> Value {
    let dir = app.paths.console_models();
    let mut models = serde_json::Map::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut files: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        for path in files {
            let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
            let Some(slug) = path.file_stem().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase()) else { continue };
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(u64::MAX);
            if !["glb", "gltf", "obj"].contains(&ext.as_str()) || size > 200 * 1024 * 1024 || models.contains_key(&slug) {
                continue;
            }
            let extent = crate::models3d::bounds(&path).map(|(lo, hi)| json!({ "min": lo, "max": hi }));
            models.insert(slug, json!({ "path": path.to_string_lossy(), "bounds": extent }));
        }
    }
    json!({ "dir": dir.to_string_lossy(), "models": models })
}

/// Sets a console's 3D model of one's own: {path} copies the file (glTF or OBJ, 200 MB at most)
/// into consoles/ as <slug>.<ext>, replacing the one there; {remove: true} deletes it. A .gltf's
/// other files (its .bin, its textures) are not copied: a .glb holds everything.
pub(crate) fn set_console_model(app: &Shared, slug: &str, body: &Value) -> Result<(), String> {
    let slug: String =
        slug.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(40).collect::<String>().to_ascii_lowercase();
    if slug.is_empty() {
        return Err("no console".into());
    }
    let dir = app.paths.console_models();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Whatever model it had, however its name was written (NGC.glb, ngc.gltf).
    let remove_old = || {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            let stem = p.file_stem().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase());
            let ext = p.extension().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            if stem.as_deref() == Some(slug.as_str()) && ["glb", "gltf", "obj"].contains(&ext.as_str()) {
                let _ = std::fs::remove_file(&p);
            }
        }
    };
    if body["remove"] == true {
        remove_old();
        return Ok(());
    }
    let path = std::path::Path::new(body["path"].as_str().ok_or("no file chosen")?.trim()).to_path_buf();
    if !path.is_absolute() || !path.is_file() {
        return Err("this path is not a file".into());
    }
    let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
    if !["glb", "gltf", "obj"].contains(&ext.as_str()) {
        return Err("a 3D model is a .glb, .gltf or .obj file".into());
    }
    if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(u64::MAX) > 200 * 1024 * 1024 {
        return Err("this model is too large (200 MB at most)".into());
    }
    let target = dir.join(format!("{slug}.{ext}"));
    let tmp = dir.join(format!(".{slug}.{ext}.part"));
    std::fs::copy(&path, &tmp).map_err(|e| e.to_string())?;
    remove_old();
    std::fs::rename(&tmp, &target).map_err(|e| e.to_string())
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

fn handle(req: Request, app: &Shared, token: &str, roots: &[PathBuf]) {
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

    // Each domain's routes in turn; the first that knows the route answers.
    let routes: [Route; 7] =
        [system::route, profiles::route, browse::route, games::route, consoles::route, screenscraper::route, debug::route];
    let mut req = req;
    for r in routes {
        match r(req, app, roots, &method, &parts, &q) {
            Some(back) => req = back,
            None => return,
        }
    }
    err(req, 404, "unknown route");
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
    fn lists_the_players_console_models() {
        let root = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(root.path(), Default::default());
        app.paths.ensure().unwrap();
        let dir = app.paths.console_models();
        for f in ["NGC.glb", "ps2.gltf", "nes.obj", "snes.fbx", "notes.txt"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let v = console_models(&app);
        let models = v["models"].as_object().unwrap();
        let mut keys: Vec<_> = models.keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, vec!["nes", "ngc", "ps2"], "glb, gltf and obj only, named by their slug");
        assert!(models["ngc"]["path"].as_str().unwrap().ends_with("NGC.glb"));
        assert!(models["ngc"]["bounds"].is_null(), "not a model: no extent");
        assert_eq!(v["dir"].as_str().unwrap(), dir.to_string_lossy());
        // One's own model for a console, copied in, replacing the one there; then removed.
        let src = root.path().join("cube.GLB");
        std::fs::write(&src, b"glb").unwrap();
        set_console_model(&app, "ngc", &json!({ "path": src.to_string_lossy() })).unwrap();
        // The file it had (NGC.glb) is gone, whatever the file system's case rules.
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(names.contains(&"ngc.glb".to_string()) && !names.contains(&"NGC.glb".to_string()), "{names:?}");
        assert_eq!(std::fs::read(dir.join("ngc.glb")).unwrap(), b"glb");
        assert!(set_console_model(&app, "ngc", &json!({ "path": root.path().join("notes.txt").to_string_lossy() })).is_err());
        set_console_model(&app, "ngc", &json!({ "remove": true })).unwrap();
        assert!(!dir.join("ngc.glb").exists());
    }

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
