//! Borne's own ScreenScraper access (Settings → RomM & images), independent of RomM: with the
//! user's ScreenScraper account, the core asks ScreenScraper for every game and keeps its case
//! scans (front, spine, back), cartridge or disc, logo and fanart.
//!
//! ScreenScraper also requires the software's developer credentials. They are compiled into the
//! official builds from CI secrets (see build.rs): never in the repository, never readable in the
//! binary, never logged, never returned by the API. A build without them reports it plainly.
//!
//! Games are matched by ScreenScraper's game id when RomM has it, else by the file's hashes,
//! name and size. Titles and images follow the interface language (French → fr, then eu, wor…;
//! Japanese → jp…); the record is kept (without credentials) so a new language needs no new
//! lookup. A spine
//! missing on ScreenScraper is cut from the unfolded case texture ("box-texture": back, spine,
//! front) when there is one. What comes from ScreenScraper takes precedence over RomM's copies.
//!
//! One request at a time, within the account's daily quota; a game asked once is not asked
//! again until "Fetch again". Credentials live in a 0600 file and never reach the logs.

use crate::state::Shared;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const API: &str = "https://api.screenscraper.fr/api2";
/// The API address; BORNE_SCREENSCRAPER_API points tests at a local stand-in.
fn api() -> String {
    std::env::var("BORNE_SCREENSCRAPER_API").unwrap_or_else(|_| API.to_string())
}
const SECRET_ID: &str = "screenscraper";

/// The user's ScreenScraper account (the developer credentials are Borne's, compiled in).
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Credentials {
    pub user: String,
    pub password: String,
}

mod dev {
    include!(concat!(env!("OUT_DIR"), "/ss_dev.rs"));
}
fn unmask((data, key): (&[u8], &[u8])) -> String {
    String::from_utf8(data.iter().zip(key).map(|(b, k)| b ^ k).collect()).unwrap_or_default()
}
/// Borne's developer credentials: compiled in, else (development builds) BORNE_SS_DEV_ID and
/// BORNE_SS_DEV_PASSWORD in the environment when the core starts.
fn developer() -> Option<(String, String)> {
    let (id, pw) = (unmask(dev::SS_DEV_ID), unmask(dev::SS_DEV_PASSWORD));
    if !id.is_empty() && !pw.is_empty() {
        return Some((id, pw));
    }
    match (std::env::var("BORNE_SS_DEV_ID"), std::env::var("BORNE_SS_DEV_PASSWORD")) {
        (Ok(i), Ok(p)) if !i.is_empty() && !p.is_empty() => Some((i, p)),
        _ => None,
    }
}
pub fn developer_access() -> bool {
    developer().is_some()
}

#[derive(Serialize, Clone, Default)]
pub struct Status {
    pub running: bool,
    pub paused: bool,
    pub threads: usize,
    pub max_threads: Option<i64>,
    pub done: usize,
    pub total: usize,
    pub found: usize,
    pub error: Option<String>,
    pub requests_today: Option<i64>,
    pub max_requests: Option<i64>,
}

static RUNNING: AtomicBool = AtomicBool::new(false);
static PAUSED: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);

/// Pauses or resumes the run under way (the game being asked finishes first).
pub fn pause(app: &Shared, paused: bool) {
    PAUSED.store(paused, Ordering::SeqCst);
    status_set(app, |s| s.paused = paused && s.running);
}

/// Stops the run under way; what was fetched stays, the rest is asked next time.
pub fn stop(app: &Shared) {
    if RUNNING.load(Ordering::SeqCst) {
        STOP.store(true, Ordering::SeqCst);
        PAUSED.store(false, Ordering::SeqCst);
        status_set(app, |s| s.paused = false);
    }
}
static STATUS: Mutex<Option<Status>> = Mutex::new(None);

fn status_get() -> Status {
    STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}
fn status_set(app: &Shared, f: impl FnOnce(&mut Status)) {
    let s = {
        let mut g = STATUS.lock().unwrap_or_else(|e| e.into_inner());
        let s = g.get_or_insert_with(Status::default);
        f(s);
        s.clone()
    };
    app.emit(json!({ "type": "screenscraper", "screenscraper": s }));
}

pub fn credentials(app: &Shared) -> Option<Credentials> {
    let raw = crate::secrets::load(&app.paths, SECRET_ID)?;
    serde_json::from_str(&raw).ok()
}

/// One connection pool for every ScreenScraper call (a scan makes thousands): made once, shared.
fn agent() -> ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT
        .get_or_init(|| {
            ureq::Agent::config_builder()
                .http_status_as_error(false)
                .tls_config(crate::romm::tls())
                .timeout_connect(Some(Duration::from_secs(10)))
                .timeout_recv_response(Some(Duration::from_secs(40)))
                .user_agent(format!("Borne/{}", env!("CARGO_PKG_VERSION")))
                .build()
                .into()
        })
        .clone()
}

/// Removes credentials from a ScreenScraper URL (media URLs carry them) before it is stored or
/// logged.
fn redact(url: &str) -> String {
    let Some((base, q)) = url.split_once('?') else { return url.to_string() };
    let kept: Vec<&str> = q
        .split('&')
        .filter(|kv| !["devid=", "devpassword=", "ssid=", "sspassword=", "softname="].iter().any(|k| kv.starts_with(k)))
        .collect();
    format!("{base}?{}", kept.join("&"))
}

fn call(c: &Credentials, endpoint: &str, params: &[(&str, String)]) -> Result<Value, String> {
    let (dev_id, dev_password) = developer().ok_or("this build of Borne has no ScreenScraper developer access")?;
    let mut req = agent()
        .get(format!("{}/{endpoint}", api()))
        .query("devid", &dev_id)
        .query("devpassword", &dev_password)
        .query("softname", "borne")
        .query("output", "json")
        .query("ssid", &c.user)
        .query("sspassword", &c.password);
    for (k, v) in params {
        req = req.query(*k, v);
    }
    // The error text is not kept: it could carry the request URL, credentials included.
    let mut resp = req.call().map_err(|_| "ScreenScraper unreachable (network)".to_string())?;
    let code = resp.status().as_u16();
    let body = resp.body_mut().with_config().limit(8 << 20).read_to_string().unwrap_or_default();
    match code {
        200 => serde_json::from_str(&body).map_err(|_| {
            let t: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
            format!("unexpected answer: {}", t.chars().take(120).collect::<String>())
        }),
        404 => Err("not found".into()),
        400 => Err("request refused (400)".into()),
        401 => Err("ScreenScraper is closed to non-members for now (server saturated)".into()),
        403 => Err("credentials refused: check the account and the developer id".into()),
        423 => Err("ScreenScraper's API is closed for now".into()),
        426 => Err("this version of the software is refused by ScreenScraper".into()),
        429 | 430 => Err("ScreenScraper's daily quota for this account is used up".into()),
        431 => Err("too many unknown games for today on ScreenScraper".into()),
        c => Err(format!("ScreenScraper answered {c}")),
    }
}

/// Checks the credentials (ssuserInfos.php) and keeps the quota figures.
pub fn test(app: &Shared, c: &Credentials) -> Result<Value, String> {
    let v = call(c, "ssuserInfos.php", &[])?;
    let u = &v["response"]["ssuser"];
    let num = |k: &str| u[k].as_str().and_then(|s| s.parse::<i64>().ok()).or_else(|| u[k].as_i64());
    status_set(app, |s| {
        s.requests_today = num("requeststoday");
        s.max_requests = num("maxrequestsperday");
        s.max_threads = num("maxthreads");
        s.error = None;
    });
    Ok(json!({ "user": u["id"], "level": u["niveau"], "requests_today": num("requeststoday"), "max_requests": num("maxrequestsperday") }))
}

pub fn save(app: &Shared, c: &Credentials) -> Result<Value, String> {
    let info = test(app, c)?;
    crate::secrets::store(&app.paths, SECRET_ID, &serde_json::to_string(c).unwrap()).map_err(|e| e.to_string())?;
    app.db.log("screenscraper", "account saved");
    Ok(info)
}

pub fn forget(app: &Shared) {
    crate::secrets::delete(&app.paths, SECRET_ID);
}

pub fn status(app: &Shared) -> Value {
    let c = credentials(app);
    let (asked, found) = app.db.ss_counts();
    json!({
        "developer_access": developer_access(),
        "configured": c.is_some(),
        "user": c.map(|c| c.user),
        "state": status_get(),
        "asked": asked,
        "found": found,
        "games": app.db.group_keys().len(),
    })
}

/// The URL of one media type, in the order of the regions.
fn pick<'a>(medias: &'a [Value], types: &[&str], regions: &[&str]) -> Option<&'a str> {
    for t in types {
        for r in regions {
            if let Some(m) = medias.iter().find(|m| {
                m["type"].as_str() == Some(t)
                    && m["parent"].as_str().unwrap_or("jeu") == "jeu"
                    && m["region"].as_str().unwrap_or("unk") == *r
            }) {
                return m["url"].as_str();
            }
        }
        if let Some(m) = medias.iter().find(|m| m["type"].as_str() == Some(t) && m["parent"].as_str().unwrap_or("jeu") == "jeu") {
            return m["url"].as_str();
        }
    }
    None
}

/// A media request: the address is kept without credentials, they are added for the request only.
fn media_get(c: &Credentials, noted: &str) -> Result<ureq::RequestBuilder<ureq::typestate::WithoutBody>, String> {
    let (dev_id, dev_password) = developer().ok_or("this build of Borne has no ScreenScraper developer access")?;
    // Only ScreenScraper's own hosts get the credentials, whatever the database holds.
    let host_ok = noted
        .strip_prefix("https://")
        .and_then(|r| r.split('/').next())
        .map(|h| h == "screenscraper.fr" || h.ends_with(".screenscraper.fr"))
        .unwrap_or(false);
    if !host_ok && std::env::var("BORNE_SCREENSCRAPER_API").is_err() {
        return Err("unexpected media address".into());
    }
    Ok(agent()
        .get(noted)
        .query("devid", &dev_id)
        .query("devpassword", &dev_password)
        .query("softname", "borne")
        .query("ssid", &c.user)
        .query("sspassword", &c.password))
}

/// Errors never include the address (it carries the credentials).
fn download(c: &Credentials, noted: &str) -> Result<Vec<u8>, String> {
    let mut resp = media_get(c, noted)?.call().map_err(|_| "image unreachable (network)".to_string())?;
    if resp.status().as_u16() != 200 {
        return Err(format!("image answered {}", resp.status().as_u16()));
    }
    let bytes = resp.body_mut().with_config().limit(30 << 20).read_to_vec().map_err(|_| "image download interrupted".to_string())?;
    if crate::catalog::looks_like_image(&bytes) {
        return Ok(bytes);
    }
    // ScreenScraper answers a text (not an error code): "NOMEDIA" when it has none, else a passing
    // word (quota, maintenance, too many threads).
    let said = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).to_ascii_uppercase();
    Err(if said.contains("NOMEDIA") { NO_IMAGE } else { "ScreenScraper did not send the image" }.to_string())
}

const NO_IMAGE: &str = "ScreenScraper has no such image";

/// A failure that may be gone the next time (no network, the quota used up): the picture is asked
/// again later, and there is no use in asking for the next one now.
fn passing(e: &str) -> bool {
    let answered = e.strip_prefix("image answered ").and_then(|c| c.parse::<u16>().ok());
    match answered {
        Some(code) => !matches!(code, 400 | 404 | 410),
        None => ["image unreachable", "image download interrupted", "ScreenScraper did not send"].iter().any(|w| e.starts_with(w)),
    }
}

/// Frees RUNNING however a run ends: after a panic it stayed taken, and nothing was fetched again
/// until Borne was started anew.
struct Running(Shared);
impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::SeqCst);
        if status_get().running {
            status_set(&self.0, |s| s.running = false);
        }
    }
}

/// The record without the credentials ScreenScraper puts in its media addresses.
fn redact_record(rec: &Value) -> Value {
    let mut r = rec.clone();
    if let Some(ms) = r["jeu"]["medias"].as_array_mut() {
        for m in ms {
            if let Some(u) = m["url"].as_str().map(redact) {
                m["url"] = json!(u);
            }
        }
    }
    r
}

/// ScreenScraper regions for the interface language: the title and the case scans shown are
/// those of the language Borne is displayed in (French → fr, then European…; Japanese → jp…).
pub fn ui_regions(lang: &str) -> Vec<&'static str> {
    let first: &[&str] = match lang {
        "fr" => &["fr", "eu"],
        "de" => &["de", "eu"],
        "es" => &["sp", "eu"],
        "it" => &["it", "eu"],
        "nl" => &["nl", "eu"],
        "pt" => &["pt", "br", "eu"],
        "sv" => &["se", "eu"],
        "da" => &["dk", "eu"],
        "no" => &["no", "eu"],
        "fi" => &["fi", "eu"],
        "pl" => &["pl", "eu"],
        "ru" => &["ru", "eu"],
        "ja" => &["jp"],
        "ko" => &["kr", "jp"],
        "zh" => &["cn", "tw", "jp"],
        _ => &["us", "wor", "uk", "eu"],
    };
    let mut out: Vec<&'static str> = first.to_vec();
    for c in ["wor", "eu", "us", "uk", "ss", "jp", "unk"] {
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

fn ui_lang(app: &Shared) -> String {
    app.db.setting("ui_lang").unwrap_or_else(|| "en".into())
}

/// The game's title in the interface language, from its ScreenScraper record.
pub fn title_in(rec: &Value, lang: &str) -> Option<String> {
    let names = rec["jeu"]["noms"].as_array()?;
    for r in ui_regions(lang) {
        if let Some(t) = names.iter().find(|n| n["region"].as_str() == Some(r)).and_then(|n| n["text"].as_str()) {
            let t = t.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

/// The game's description in the interface language, from its ScreenScraper record.
pub fn synopsis_in(rec: &Value, lang: &str) -> Option<String> {
    let code = match lang {
        "ja" => "jp",
        l => l,
    };
    rec["jeu"]["synopsis"]
        .as_array()?
        .iter()
        .find(|s| s["langue"].as_str() == Some(code))
        .and_then(|s| s["text"].as_str())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

/// A game of the library shown in the interface language: its title, and its description when
/// ScreenScraper has one in that language (RomM's, usually English, stays otherwise).
pub fn localize(app: &Shared, v: &mut Value, lang: &str) {
    let Some(key) = v["group_key"].as_str().map(str::to_string) else { return };
    if let Some(rec) = app.db.ss_record(&key).and_then(|r| serde_json::from_str::<Value>(&r).ok()) {
        localize_in(&rec, v, lang);
    }
}

/// The library's listing: the title and description in the interface language, and every
/// region's title (`alt_names`, for the search), from one reading of the record. (A record is
/// tens of kilobytes: read once a game, not once a field; and one at a time, not all held.)
#[allow(dead_code)]
pub fn localize_listing(app: &Shared, v: &mut Value, lang: &str) {
    let Some(key) = v["group_key"].as_str().map(str::to_string) else { return };
    let raw = app.db.ss_record(&key);
    localize_listing_raw(raw.as_deref(), v, lang);
}

/// Same as `localize_listing`, using a preloaded `ss_records` map to avoid N+1 DB queries.
pub fn localize_listing_with(records: &std::collections::HashMap<String, String>, v: &mut Value, lang: &str) {
    let raw = v["group_key"].as_str().and_then(|k| records.get(k)).map(String::as_str);
    localize_listing_raw(raw, v, lang);
}

fn localize_listing_raw(raw: Option<&str>, v: &mut Value, lang: &str) {
    // Only its titles and descriptions: the rest (the media list, most of it) is skipped, not
    // built.
    #[derive(serde::Deserialize)]
    struct Light {
        jeu: LightGame,
    }
    #[derive(serde::Deserialize)]
    struct LightGame {
        #[serde(default)]
        noms: Value,
        #[serde(default)]
        synopsis: Value,
    }
    let light = raw.and_then(|r| serde_json::from_str::<Light>(r).ok());
    let Some(rec) = light.map(|l| json!({ "jeu": { "noms": l.jeu.noms, "synopsis": l.jeu.synopsis } })) else {
        v["alt_names"] = json!("");
        return;
    };
    localize_in(&rec, v, lang);
    v["alt_names"] = json!(all_titles_in(&rec).join(" | "));
}

fn localize_in(rec: &Value, v: &mut Value, lang: &str) {
    // A hack given the official game's box by the player keeps its own title and description.
    if v["group_key"].as_str().is_some_and(crate::hacks::is_hack) {
        return;
    }
    if let Some(t) = title_in(rec, lang) {
        v["name"] = json!(t);
    }
    if let Some(s) = synopsis_in(rec, lang).or_else(|| v["summary"].is_null().then(|| synopsis_in(rec, "en")).flatten()) {
        v["summary"] = json!(s);
    }
}

/// Every title ScreenScraper knows for the game (each region's), for the search.
fn all_titles_in(rec: &Value) -> Vec<String> {
    let mut out: Vec<String> = rec["jeu"]["noms"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n["text"].as_str().map(|t| t.trim().to_string()))
        .filter(|t| !t.is_empty())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The interface language changed: titles follow at once, and the scans of that language are
/// fetched from the kept records (no new lookup), in the background.
pub fn set_ui_lang(app: &Shared, lang: &str) {
    if app.db.setting("ui_lang").as_deref() == Some(lang) {
        return;
    }
    app.db.set_setting("ui_lang", lang);
    RELOCALIZE.store(true, Ordering::SeqCst);
    relocalize(app);
}

/// Set when the scans must follow a new language; done as soon as ScreenScraper is free.
static RELOCALIZE: AtomicBool = AtomicBool::new(false);

fn relocalize(app: &Shared) {
    let Some(c) = credentials(app) else { return };
    if developer().is_none() || !RELOCALIZE.load(Ordering::SeqCst) || RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let running = Running(app.clone());
        while RELOCALIZE.swap(false, Ordering::SeqCst) {
            for (i, key) in app.db.ss_record_keys().iter().enumerate() {
                if let Some(rec) = app.db.ss_record(key).and_then(|j| serde_json::from_str::<Value>(&j).ok()) {
                    fetch_game(&app, &c, key, &rec);
                }
                if i % 20 == 19 {
                    app.emit(json!({ "type": "library" }));
                }
            }
        }
        drop(running);
        app.emit(json!({ "type": "library" }));
    });
}

/// The game's gameplay video from ScreenScraper, downloaded once into `dir` (the credentials are
/// added back to the noted address only for the request). Err when the game has none.
pub fn video(app: &Shared, group_key: &str, dir: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let m = app.db.media(group_key, "video").ok_or("no gameplay video known for this game")?;
    if !m.path.is_empty() && std::path::Path::new(&m.path).is_file() {
        return Ok(m.path.into());
    }
    let noted = m.stamp.strip_prefix("ss|").ok_or("no gameplay video on ScreenScraper for this game")?;
    let c = credentials(app).ok_or("no ScreenScraper account")?;
    // One download per game at a time (the selected game's and its neighbours' are asked together):
    // a second ask waits for the first, then finds the file.
    let lock = {
        static LOCKS: std::sync::Mutex<Option<std::collections::HashMap<String, std::sync::Arc<std::sync::Mutex<()>>>>> =
            std::sync::Mutex::new(None);
        let mut g = LOCKS.lock().unwrap_or_else(|e| e.into_inner());
        g.get_or_insert_with(std::collections::HashMap::new).entry(group_key.to_string()).or_default().clone()
    };
    let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(m) = app.db.media(group_key, "video").filter(|m| !m.path.is_empty() && std::path::Path::new(&m.path).is_file()) {
        return Ok(m.path.into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let name: String = group_key.chars().map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' }).take(80).collect();
    let path = dir.join(format!("ss-{name}.mp4"));
    let tmp = dir.join(format!("ss-{name}.part"));
    let mut resp = media_get(&c, noted)?
        .config()
        .timeout_recv_body(Some(Duration::from_secs(180)))
        .build()
        .call()
        .map_err(|_| "video unreachable (network)".to_string())?;
    if resp.status().as_u16() != 200 {
        return Err(format!("video answered {}", resp.status().as_u16()));
    }
    let ctype = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let bytes = resp.body_mut().with_config().limit(150 << 20).read_to_vec().map_err(|_| "video download interrupted".to_string())?;
    // ScreenScraper answers a text message (not an error code) when the media is missing.
    if bytes.len() < 4096 || ctype.starts_with("text") || ctype.contains("json") {
        // Only "NOMEDIA" means there is none: any other message (quota, maintenance, too many
        // threads) is passing, and the video is asked again next time.
        let said: String = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).trim().to_string();
        if said.to_ascii_uppercase().contains("NOMEDIA") {
            app.db.set_media(group_key, "video", "", 0, 0, "none");
            return Err("no gameplay video on ScreenScraper for this game".into());
        }
        app.db.log("media", &format!("gameplay video of {group_key} not received: {said}"));
        return Err(format!("ScreenScraper did not send the video: {said}"));
    }
    crate::paths::write_atomic(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    app.db.set_media(group_key, "video", &path.to_string_lossy(), 0, 0, &m.stamp);
    Ok(path)
}

/// The game's ScreenScraper record, matched by id, else by hashes, name and size.
fn lookup(app: &Shared, c: &Credentials, versions: &[crate::db::GameRow]) -> Result<Option<Value>, String> {
    let systems: Value = app.db.setting("ss_systems").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    // A match the user chose by hand wins over everything.
    let chosen = versions.first().and_then(|g| app.db.setting(&format!("ss_match.{}", g.group_key))).and_then(|v| v.parse::<i64>().ok());
    // A hack is only looked up when the player picked its game: ScreenScraper would answer with the
    // official one (same name, same size).
    if chosen.is_none() && versions.first().is_some_and(|g| crate::hacks::is_hack(&g.group_key)) {
        return Ok(None);
    }
    for g in versions {
        let extra: Value = app.db.game_extra(g.rom_id).and_then(|e| serde_json::from_str(&e).ok()).unwrap_or(Value::Null);
        let ss = &extra["ss"];
        let mut params: Vec<(&str, String)> = vec![];
        if let Some(id) = chosen.or_else(|| ss["id"].as_i64()) {
            params.push(("gameid", id.to_string()));
        } else {
            if let Some(sys) = systems[&g.platform_slug].as_i64() {
                params.push(("systemeid", sys.to_string()));
            }
            params.push(("romtype", "rom".into()));
            params.push(("romnom", g.fs_name.clone()));
            if g.fs_size > 0 {
                params.push(("romtaille", g.fs_size.to_string()));
            }
            if let Some(h) = ss["crc"].as_str() {
                params.push(("crc", h.to_string()));
            }
            if let Some(h) = ss["md5"].as_str() {
                params.push(("md5", h.to_string()));
            }
            if let Some(h) = &g.sha1 {
                params.push(("sha1", h.clone()));
            }
        }
        match call(c, "jeuInfos.php", &params) {
            Ok(v) if v["response"]["jeu"].is_object() => {
                let u = &v["response"]["ssuser"];
                let num = |k: &str| u[k].as_str().and_then(|s| s.parse::<i64>().ok()).or_else(|| u[k].as_i64());
                status_set(app, |s| {
                    s.requests_today = num("requeststoday").or(s.requests_today);
                    s.max_requests = num("maxrequestsperday").or(s.max_requests);
                });
                return Ok(Some(json!({ "jeu": v["response"]["jeu"], "regions": g.regions.clone().unwrap_or_default() })));
            }
            Err(e) if e == "not found" => continue,
            Err(e) => return Err(e),
            Ok(_) => continue,
        }
    }
    Ok(None)
}

/// ScreenScraper's media types for the art without any text ("Steam Grid Vierge", "ScreenMarquee
/// Vierge"), found by their French names in the list of media types (kept a week), then the
/// usual types as a fallback.
fn blank_types(app: &Shared, c: &Credentials) -> (Vec<String>, Vec<String>) {
    let cached: Option<Value> = app.db.setting("ss_media_types").and_then(|s| serde_json::from_str(&s).ok());
    let list = match cached.filter(|v| v["at"].as_i64().unwrap_or(0) > now() - 7 * 86400) {
        Some(v) => v["types"].clone(),
        None => match call(c, "mediasJeuListe.php", &[]) {
            Ok(v) => {
                let types = json!(v["response"]["medias"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|m| json!({ "short": m["nomcourt"], "name": m["nom"] }))
                    .collect::<Vec<_>>());
                app.db.set_setting("ss_media_types", &json!({ "at": now(), "types": types }).to_string());
                types
            }
            Err(_) => Value::Null,
        },
    };
    let find = |words: &[&str]| -> Vec<String> {
        list.as_array()
            .into_iter()
            .flatten()
            .filter(|m| {
                let n = m["name"].as_str().unwrap_or("").to_lowercase();
                n.contains("vierge") && words.iter().all(|w| n.contains(w))
            })
            .filter_map(|m| m["short"].as_str().map(String::from))
            .collect()
    };
    let mut steam = find(&["steam"]);
    steam.push("steamgrid".into());
    let mut marquee = find(&["marquee"]);
    marquee.push("screenmarquee".into());
    (steam, marquee)
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Short names of ScreenScraper's system media without any text on them whose name has all the
/// given words (from its list of system media types, "… vierge" in French), most specific first.
fn system_blank_types(c: &Credentials, words: &[&str]) -> Vec<String> {
    let Ok(v) = call(c, "mediasSystemeListe.php", &[]) else { return Vec::new() };
    v["response"]["medias"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| {
            let n = m["nom"].as_str().unwrap_or("").to_lowercase();
            n.contains("vierge") && words.iter().all(|w| n.contains(w))
        })
        .filter_map(|m| m["nomcourt"].as_str().map(String::from))
        .collect()
}

/// The consoles' own images (logo, monochrome logo, photo, and the frame drawn round the screen:
/// the console's blank Steam grid, else its Steam grid or fan art), from ScreenScraper's list of
/// systems, for the consoles of the library. Kept as media of "system:<slug>".
fn fetch_systems(app: &Shared, c: &Credentials, again: bool) {
    let ids: Value = app.db.setting("ss_systems").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    let slugs: Vec<(String, i64)> = app.db.platforms().into_iter().filter_map(|p| ids[&p.slug].as_i64().map(|id| (p.slug, id))).collect();
    // A logo or a photo never received, or whose file is gone: asked again, once a day (a console
    // ScreenScraper has no photo of would otherwise be asked for at every sync).
    let here =
        |slug: &str, kind: &str| app.db.media(&format!("system:{slug}"), kind).is_some_and(|m| std::path::Path::new(&m.path).is_file());
    let missing = |slug: &str| !here(slug, "logo") || !here(slug, "photo");
    let tried = app.db.setting("ss_systems_tried").and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    // A console new to the library is asked for at once.
    let known = |slug: &str| app.db.setting(&format!("ss_system_pics.{slug}")).is_some();
    let due = crate::db::now() - tried > 86_400;
    // Frames came later than the logos: look once for every console already fetched.
    let frames_asked = app.db.setting("ss_system_frames").is_some();
    // The consoles' other pictures (to choose from) came later still: once for all.
    // v2: the console's first photo by default (its first model), taken once for all.
    let pics_asked = app.db.setting("ss_system_pics_v2").is_some();
    if slugs.is_empty() || !(again || !frames_asked || !pics_asked || slugs.iter().any(|(s, _)| missing(s) && (due || !known(s)))) {
        return;
    }
    let mut frame_types = system_blank_types(c, &["steam"]);
    frame_types.extend(["steamgrid".to_string(), "fanart".to_string()]);
    let frame_types: Vec<&str> = frame_types.iter().map(String::as_str).collect();
    let Ok(v) = call(c, "systemesListe.php", &[]) else { return };
    app.db.set_setting("ss_systems_tried", &crate::db::now().to_string());
    app.db.set_setting("ss_system_frames", "1");
    app.db.set_setting("ss_system_pics_v2", "1");
    let systems = v["response"]["systemes"].as_array().cloned().unwrap_or_default();
    let regions = ui_regions(&ui_lang(app));
    for (slug, id) in slugs {
        let Some(sys) = systems.iter().find(|s| s["id"].as_i64() == Some(id) || s["id"].as_str() == Some(&id.to_string())) else {
            continue;
        };
        let medias: Vec<Value> = sys["medias"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|mut m| {
                // System media carry no "parent": treat them as the game's own for `pick`.
                m["parent"] = json!("jeu");
                if let Some(u) = m["url"].as_str().map(redact) {
                    m["url"] = json!(u);
                }
                m
            })
            .collect();
        let key = format!("system:{slug}");
        // Every picture of the console ScreenScraper has, for the player to choose another
        // (Settings → Consoles → the console → Picture in the Store).
        let pics: Vec<Value> = medias
            .iter()
            .filter(|m| PIC_TYPES.contains(&m["type"].as_str().unwrap_or("")))
            .map(|m| json!({ "type": m["type"], "region": m["region"], "url": m["url"] }))
            .collect();
        app.db.set_setting(&format!("ss_system_pics.{slug}"), &Value::Array(pics).to_string());
        // Their small copies (system_pic_preview) follow the list's order: made again.
        if let Ok(rd) = std::fs::read_dir(app.paths.art().join("previews")) {
            let prefix = format!("system-{slug}-");
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with(&prefix) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let own_pic = here(&slug, "photo") && app.db.setting(&format!("system_pic.{slug}")).is_some_and(|v| !v.is_empty());
        for (kind, types) in [
            ("logo", &["wheel", "wheel-hd"][..]),
            ("logo-mono", &["logo-monochrome", "wheel-carbon"][..]),
            ("photo", &["photo", "illustration"][..]),
            ("frame", &frame_types[..]),
        ] {
            // A picture the player chose stays.
            if kind == "photo" && own_pic {
                continue;
            }
            // The console's picture: ScreenScraper's first photo of it (its first model, as it
            // lists them), the player choosing another in the Store (X) or the settings.
            let first = if kind == "photo" { first_photo(&medias) } else { None };
            let Some(url) = first.or_else(|| pick(&medias, types, &regions)) else { continue };
            let stamp = format!("ss|{url}");
            if !again && app.db.media(&key, kind).map(|m| m.stamp == stamp && std::path::Path::new(&m.path).is_file()).unwrap_or(false) {
                continue;
            }
            match download(c, url).and_then(|b| crate::media::store(app, &key, kind, &b)) {
                Ok((path, w, h)) => app.db.set_media(&key, kind, &path.to_string_lossy(), w, h, &stamp),
                Err(e) => app.db.log("screenscraper", &format!("{kind} of {slug}: {e}")),
            }
        }
    }
    app.emit(json!({ "type": "platforms" }));
}

/// A console's first photo as ScreenScraper lists them (whatever the region), else None.
fn first_photo(medias: &[Value]) -> Option<&str> {
    medias
        .iter()
        .find(|m| m["type"].as_str() == Some("photo") && m["parent"].as_str().unwrap_or("jeu") == "jeu")
        .and_then(|m| m["url"].as_str())
}

/// The kinds of ScreenScraper's pictures of a console that can stand in the Store.
const PIC_TYPES: &[&str] = &["photo", "illustration", "BoitierConsole3D", "controller"];

/// The pictures each console of the library can have: {slug: {choices: [{n, type, region}],
/// chosen: "auto" | "<n>" | "own"}}.
pub fn system_pics(app: &Shared) -> Value {
    let mut out = serde_json::Map::new();
    for p in app.db.platforms() {
        let list: Vec<Value> = app
            .db
            .setting(&format!("ss_system_pics.{}", p.slug))
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default();
        let choices: Vec<Value> =
            list.iter().enumerate().map(|(n, m)| json!({ "n": n, "type": m["type"], "region": m["region"] })).collect();
        let chosen = app.db.setting(&format!("system_pic.{}", p.slug)).filter(|v| !v.is_empty()).unwrap_or_else(|| "auto".into());
        out.insert(p.slug.clone(), json!({ "choices": choices, "chosen": chosen }));
    }
    Value::Object(out)
}

/// A small copy of one of a console's pictures (system_pics' {n}; "auto": Borne's choice), so the
/// settings show them side by side: downloaded once and kept with the art.
pub fn system_pic_preview(app: &Shared, slug: &str, n: &str) -> Result<std::path::PathBuf, String> {
    let slug: String = slug.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(40).collect();
    let list: Vec<Value> = app
        .db
        .setting(&format!("ss_system_pics.{slug}"))
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let index = if n == "auto" {
        list.iter().position(|m| m["type"].as_str() == Some("photo")).unwrap_or(0)
    } else {
        n.parse::<usize>().map_err(|_| "invalid picture".to_string())?
    };
    let url = list.get(index).and_then(|m| m["url"].as_str()).ok_or("no such picture")?;
    let dir = app.paths.art().join("previews");
    let base = dir.join(format!("system-{slug}-{index}"));
    for ext in ["png", "jpg"] {
        let p = base.with_extension(ext);
        if p.is_file() {
            return Ok(p);
        }
    }
    let c = credentials(app).ok_or("no ScreenScraper account")?;
    let sep = if url.contains('?') { '&' } else { '?' };
    let bytes = download(&c, &format!("{url}{sep}maxheight=360"))?;
    let ext = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "png" } else { "jpg" };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = base.with_extension(ext);
    crate::paths::write_atomic(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Sets a console's picture: {n} one of ScreenScraper's (system_pics), {path} a picture file of
/// one's own, {auto: true} Borne's choice again.
pub fn choose_system_pic(app: &Shared, slug: &str, choice: &Value) -> Result<(), String> {
    let key = format!("system:{slug}");
    let setting = format!("system_pic.{slug}");
    let list: Vec<Value> = app
        .db
        .setting(&format!("ss_system_pics.{slug}"))
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    if let Some(path) = choice["path"].as_str() {
        let p = std::path::Path::new(path.trim());
        if !p.is_absolute() || !p.is_file() {
            return Err("this path is not a file".into());
        }
        let meta = std::fs::metadata(p).map_err(|e| e.to_string())?;
        if meta.len() > 30 * 1024 * 1024 {
            return Err("this picture is too large (30 MB at most)".into());
        }
        let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
        if bytes.len() > 30 * 1024 * 1024 {
            return Err("this picture is too large (30 MB at most)".into());
        }
        let (stored, w, h) = crate::media::store(app, &key, "photo", &bytes)?;
        app.db.set_media(&key, "photo", &stored.to_string_lossy(), w, h, &format!("own|{path}"));
        app.db.set_setting(&setting, "own");
        return Ok(());
    }
    let (url, mark) = if choice["auto"] == true {
        let medias: Vec<Value> =
            list.iter().map(|m| json!({ "type": m["type"], "region": m["region"], "url": m["url"], "parent": "jeu" })).collect();
        let regions = ui_regions(&ui_lang(app));
        match first_photo(&medias).or_else(|| pick(&medias, &["photo", "illustration"], &regions)) {
            Some(u) => (u.to_string(), String::new()),
            None => {
                app.db.set_setting(&setting, "");
                return Ok(());
            }
        }
    } else {
        let n = choice["n"].as_u64().ok_or("no picture chosen")? as usize;
        let m = list.get(n).ok_or("this picture is not on ScreenScraper any more")?;
        (m["url"].as_str().ok_or("no address for this picture")?.to_string(), n.to_string())
    };
    let c = credentials(app).ok_or("connect a ScreenScraper account first (Settings → RomM & images)")?;
    let bytes = download(&c, &url)?;
    let (stored, w, h) = crate::media::store(app, &key, "photo", &bytes)?;
    app.db.set_media(&key, "photo", &stored.to_string_lossy(), w, h, &format!("ss|{url}"));
    // Only once the picture is here: a failed download leaves the choice as it was.
    app.db.set_setting(&setting, &mark);
    Ok(())
}

/// Games whose pictures were cut short (see `passing`): "ss_missing.<group>".
const MISSING: &str = "ss_missing.";

/// Their pictures, from the records kept (no new lookup).
fn fetch_missing(app: &Shared, c: &Credentials) {
    for (setting, _) in app.db.settings_with_prefix(MISSING) {
        let key = setting[MISSING.len()..].to_string();
        let Some(rec) = app.db.ss_record(&key).and_then(|r| serde_json::from_str::<Value>(&r).ok()) else {
            app.db.delete_setting(&setting);
            continue;
        };
        if STOP.load(Ordering::SeqCst) {
            return;
        }
        fetch_game(app, c, &key, &rec);
        app.emit(json!({ "type": "media", "group_key": key }));
        if app.db.setting(&setting).is_some() {
            return; // still no network, or no quota left
        }
    }
}

/// Fetches and stores one game's media from its ScreenScraper record.
/// `rec` is the redacted record; the scans follow the interface language.
fn fetch_game(app: &Shared, c: &Credentials, group_key: &str, rec: &Value) -> usize {
    let medias: Vec<Value> = rec["jeu"]["medias"].as_array().cloned().unwrap_or_default();
    // The box region the user chose for this game comes first, then the interface language's.
    let chosen = app.db.setting(&format!("ss_region.{group_key}"));
    let mut regions: Vec<&str> = chosen.as_deref().into_iter().collect();
    regions.extend(ui_regions(&ui_lang(app)));
    let mut stored = 0;
    let (steam, marquee) = blank_types(app, c);
    let wanted: Vec<(&str, Vec<String>)> = vec![
        ("front", vec!["box-2D".into()]),
        ("side", vec!["box-2D-side".into()]),
        ("back", vec!["box-2D-back".into()]),
        ("physical", vec!["support-2D".into()]),
        ("logo", vec!["wheel-hd".into(), "wheel".into()]),
        ("fanart", vec!["fanart".into()]),
        // Screenshots: in game and the title screen (the game page's gallery, after RomM's).
        ("shot", vec!["ss".into()]),
        ("shot-title", vec!["sstitle".into()]),
        // Art without any title on it: the library's background and the game page's picture.
        ("steamgrid", steam),
        ("marquee", marquee),
    ];
    let mut front_ar = None;
    for (kind, types) in wanted {
        let types: Vec<&str> = types.iter().map(String::as_str).collect();
        let Some(url) = pick(&medias, &types, &regions) else { continue };
        let stamp = format!("ss|{}", redact(url));
        if app.db.media(group_key, kind).map(|m| m.stamp == stamp && std::path::Path::new(&m.path).is_file()).unwrap_or(false) {
            stored += 1;
            if kind == "front" {
                front_ar = app.db.media(group_key, kind).map(|m| m.w as f64 / m.h as f64);
            }
            continue;
        }
        match download(c, url).and_then(|b| crate::media::store(app, group_key, kind, &b)) {
            Ok((path, w, h)) => {
                app.db.set_media(group_key, kind, &path.to_string_lossy(), w, h, &stamp);
                if kind == "front" {
                    front_ar = Some(w as f64 / h as f64);
                }
                stored += 1;
            }
            Err(e) => {
                app.db.log("screenscraper", &format!("{kind} of {group_key}: {e}"));
                if passing(&e) {
                    app.db.set_setting(&format!("{MISSING}{group_key}"), "1");
                    return stored;
                }
            }
        }
    }
    app.db.delete_setting(&format!("{MISSING}{group_key}"));
    // The gameplay video is only noted here (redacted address): it is downloaded the first
    // time the game is shown with the video background, see `video`.
    let video =
        pick(&medias, &["video", "video-normalized"], &regions).map(|u| format!("ss|{}", redact(u))).unwrap_or_else(|| "none".into());
    if app.db.media(group_key, "video").map(|m| m.stamp != video).unwrap_or(true) {
        app.db.set_media(group_key, "video", "", 0, 0, &video);
    }
    // No spine scan: cut it from the unfolded case texture (back | spine | front). Not for CD
    // jewel cases: their back insert folds into a spine on each side, and the cut would take parts
    // of both (the title twice); their spine shows the title in the case's colour instead.
    let has_side =
        app.db.media(group_key, "side").map(|m| m.stamp.starts_with("ss|") && !m.stamp.starts_with(OLD_SPINE_CUT)).unwrap_or(false);
    if !has_side && !jewel_case(group_key) {
        if let Some(ar) = front_ar {
            if cut_spine(app, c, group_key, &medias, &regions, ar) {
                stored += 1;
            }
        }
    }
    stored
}

/// A game's page opened: its box scans that were stored reduced to 1000 pixels are fetched again
/// once, at the size kept now, in the background.
pub fn sharpen(app: &Shared, group_key: &str) {
    let flag = format!("sharp.{group_key}");
    let reduced = |kind: &str| {
        app.db
            .media(group_key, kind)
            .is_some_and(|m| m.stamp.starts_with("ss|") && !m.stamp.starts_with("ss|texture") && m.w.max(m.h) == crate::media::OLD_BOX_SIDE)
    };
    let kinds: Vec<&'static str> = ["front", "back", "side"].into_iter().filter(|k| reduced(k)).collect();
    if kinds.is_empty() || crate::emulators::playing() || app.db.setting(&flag).is_some() {
        return;
    }
    let Some(c) = credentials(app) else { return };
    // Marked first: the page read again meanwhile asks for nothing.
    app.db.set_setting(&flag, "1");
    let (app, key) = (app.clone(), group_key.to_string());
    std::thread::spawn(move || {
        for kind in kinds {
            let Some(m) = app.db.media(&key, kind) else { continue };
            let Some(url) = m.stamp.strip_prefix("ss|") else { continue };
            match download(&c, url).and_then(|b| crate::media::store(&app, &key, kind, &b)) {
                Ok((path, w, h)) => app.db.set_media(&key, kind, &path.to_string_lossy(), w, h, &m.stamp),
                Err(e) => {
                    app.db.log("screenscraper", &format!("larger {kind} of {key}: {e}"));
                    app.db.delete_setting(&flag); // asked again another time
                    return;
                }
            }
        }
        app.emit(json!({ "type": "media", "group_key": key }));
    });
}

/// CD consoles whose games come in a jewel case.
fn jewel_case(group_key: &str) -> bool {
    matches!(group_key.split(':').next(), Some("psx" | "ps" | "saturn" | "segacd" | "dc" | "neo-geo-cd"))
}

/// Spines cut from the case texture of jewel cases (the title twice, see fetch_game): removed once.
fn drop_jewel_texture_spines(app: &Shared) {
    for key in app.db.group_keys() {
        if jewel_case(&key) && app.db.media(&key, "side").map(|m| m.stamp.starts_with("ss|texture")).unwrap_or(false) {
            app.db.delete_media(&key, "side");
            app.emit(json!({ "type": "media", "group_key": key }));
        }
    }
}

/// Stamp of spines cut before their edges were looked for (often off centre): cut again.
const OLD_SPINE_CUT: &str = "ss|texture|";

/// Cuts the spine out of the unfolded case texture (back | spine | front) and stores it.
/// `ar` is the front's width / height, which gives the spine's place; its two folds are then
/// looked for near there, so the cut sits exactly on the spine.
fn cut_spine(app: &Shared, c: &Credentials, group_key: &str, medias: &[Value], regions: &[&str], ar: f64) -> bool {
    let Some(url) = pick(medias, &["box-texture"], regions) else { return false };
    let Ok(img) = download(c, url).and_then(|b| crate::media::decode(&b)) else { return false };
    let Some((x, w)) = spine_span(&img.to_luma8(), ar) else { return false };
    let cut = img.crop_imm(x, 0, w, img.height());
    let mut png = std::io::Cursor::new(vec![]);
    if cut.write_to(&mut png, image::ImageFormat::Png).is_err() {
        return false;
    }
    match crate::media::store(app, group_key, "side", png.get_ref()) {
        Ok((path, sw, sh)) => {
            app.db.set_media(group_key, "side", &path.to_string_lossy(), sw, sh, &format!("ss|texture2|{}", redact(url)));
            true
        }
        Err(_) => false,
    }
}

/// Where the spine lies in an unfolded case texture: (left edge, width) in pixels. The front's
/// proportions give a first guess (the spine in the middle, between two faces as wide as the
/// front); each fold is then the sharpest vertical edge near that guess, and the cut stays a pixel
/// inside the folds.
fn spine_span(g: &image::GrayImage, ar: f64) -> Option<(u32, u32)> {
    let (w, h) = (g.width() as f64, g.height() as f64);
    let face = h * ar;
    let spine = w - 2.0 * face;
    if !(spine > w * 0.01 && spine < w * 0.25) {
        return None;
    }
    // How sharp a vertical edge is between columns x - 1 and x (rows sampled).
    let step = (g.height() / 200).max(1);
    let edge = |x: u32| -> f64 {
        let mut s = 0u64;
        let mut n = 0u64;
        let mut y = 0;
        while y < g.height() {
            s += (g.get_pixel(x, y)[0] as i32 - g.get_pixel(x - 1, y)[0] as i32).unsigned_abs() as u64;
            n += 1;
            y += step;
        }
        s as f64 / n.max(1) as f64
    };
    let tol = (spine * 0.45).max(2.0);
    let best = |guess: f64| -> f64 {
        let lo = (guess - tol).max(1.0) as u32;
        let hi = (guess + tol).min(w - 1.0) as u32;
        let mut pick = (guess, -1.0);
        for x in lo..=hi {
            let e = edge(x);
            // A slight preference for the guess, so an even texture keeps it.
            let score = e - (x as f64 - guess).abs() * 0.02;
            if score > pick.1 {
                pick = (x as f64, score);
            }
        }
        pick.0
    };
    let (mut l, mut r) = (best(face), best(w - face));
    if !(r - l > spine * 0.6 && r - l < spine * 1.5) {
        (l, r) = (face, w - face);
    }
    let x = (l + 1.0).round() as u32;
    let width = ((r - 1.0) - (l + 1.0)).round().max(1.0) as u32;
    Some((x, width.min(g.width() - x)))
}

/// Fronts stored damaged by an earlier version, fetched again once from the kept records: white
/// cases (Wii, 3DS…) whose white band on top was taken for a scanner's margin (media::trim), and
/// Saturn, Mega-CD and Dreamcast covers whose left band was taken for a case hinge.
fn refetch_fronts(app: &Shared, c: &Credentials) {
    for key in app.db.ss_record_keys() {
        if STOP.load(Ordering::SeqCst) {
            return;
        }
        let (slug, flag) = (key.split(':').next().unwrap_or(""), format!("front_v3.{key}"));
        let damaged = matches!(slug, "wii" | "wiiu" | "3ds" | "nds" | "xbox360") && app.db.setting(&format!("front_v2.{key}")).is_none()
            || matches!(slug, "saturn" | "segacd" | "dc" | "neo-geo-cd");
        if !damaged || app.db.setting(&flag).is_some() {
            continue;
        }
        let Some(rec) = app.db.ss_record(&key).and_then(|r| serde_json::from_str::<Value>(&r).ok()) else { continue };
        let medias: Vec<Value> = rec["jeu"]["medias"].as_array().cloned().unwrap_or_default();
        let chosen = app.db.setting(&format!("ss_region.{key}"));
        let mut regions: Vec<&str> = chosen.as_deref().into_iter().collect();
        regions.extend(ui_regions(&ui_lang(app)));
        if let Some(url) = pick(&medias, &["box-2D"], &regions) {
            match download(c, url).and_then(|b| crate::media::store(app, &key, "front", &b)) {
                Ok((path, w, h)) => {
                    app.db.set_media(&key, "front", &path.to_string_lossy(), w, h, &format!("ss|{}", redact(url)));
                    app.emit(json!({ "type": "media", "group_key": key }));
                }
                Err(e) => {
                    app.db.log("screenscraper", &format!("front of {key}: {e}"));
                    if passing(&e) {
                        return; // tried again next time
                    }
                }
            }
        }
        app.db.set_setting(&flag, "1");
    }
    // Their spines too: the white band on top of a Wii or 3DS spine was trimmed the same way.
    for key in app.db.ss_record_keys() {
        if STOP.load(Ordering::SeqCst) {
            return;
        }
        let flag = format!("side_v3.{key}");
        if !matches!(key.split(':').next(), Some("wii" | "wiiu" | "3ds" | "nds" | "xbox360")) || app.db.setting(&flag).is_some() {
            continue;
        }
        let Some(rec) = app.db.ss_record(&key).and_then(|r| serde_json::from_str::<Value>(&r).ok()) else { continue };
        let medias: Vec<Value> = rec["jeu"]["medias"].as_array().cloned().unwrap_or_default();
        let chosen = app.db.setting(&format!("ss_region.{key}"));
        let mut regions: Vec<&str> = chosen.as_deref().into_iter().collect();
        regions.extend(ui_regions(&ui_lang(app)));
        if let Some(url) = pick(&medias, &["box-2D-side"], &regions) {
            match download(c, url).and_then(|b| crate::media::store(app, &key, "side", &b)) {
                Ok((path, w, h)) => app.db.set_media(&key, "side", &path.to_string_lossy(), w, h, &format!("ss|{}", redact(url))),
                Err(e) => {
                    app.db.log("screenscraper", &format!("spine of {key}: {e}"));
                    if passing(&e) {
                        return;
                    }
                }
            }
        } else if let Some(ar) = app.db.media(&key, "front").filter(|m| m.h > 0).map(|m| m.w as f64 / m.h as f64) {
            cut_spine(app, c, &key, &medias, &regions, ar);
        }
        app.emit(json!({ "type": "media", "group_key": key }));
        app.db.set_setting(&flag, "1");
    }
}

/// Spines stored before their edges were cut (media::trim_spine_sides: pale margins, then 5 % a
/// side): cut once now,
/// at startup.
pub fn trim_stored_spines(app: &Shared) {
    for key in app.db.group_keys() {
        if app.db.setting(&format!("spine_trim2.{key}")).is_some() {
            continue;
        }
        if let Some(m) = app.db.media(&key, "side") {
            if let Ok(bytes) = std::fs::read(&m.path) {
                if let Ok((path, w, h)) = crate::media::store(app, &key, "side", &bytes) {
                    if (w, h) != (m.w, m.h) {
                        app.db.set_media(&key, "side", &path.to_string_lossy(), w, h, &m.stamp);
                        app.emit(json!({ "type": "media", "group_key": key }));
                    }
                }
            }
        }
        app.db.set_setting(&format!("spine_trim2.{key}"), "1");
    }
}

/// Fronts of CD cases stored before their hinge was cut this way: cut once now (see
/// media::cut_hinge), at startup, with or without a ScreenScraper account.
pub fn cut_stored_hinges(app: &Shared) {
    for key in app.db.group_keys() {
        // hinge_cut3: the hinge found by the band's black (media::cut_hinge), every stored front;
        // hinge_more1: those cut by it before its margin grew (2.5 % → 4.5 %) lose 2 % more.
        let cut = app.db.setting(&format!("hinge_cut3.{key}")).is_some();
        if !crate::media::cd_case(&key) || (cut && app.db.setting(&format!("hinge_more1.{key}")).is_some()) {
            continue;
        }
        if let Some(m) = app.db.media(&key, "front") {
            let bytes = std::fs::read(&m.path).ok().and_then(|b| if cut { crate::media::crop_left(&b, 0.02) } else { Some(b) });
            if let Some(bytes) = bytes {
                if let Ok((path, w, h)) = crate::media::store(app, &key, "front", &bytes) {
                    app.db.set_media(&key, "front", &path.to_string_lossy(), w, h, &m.stamp);
                    app.emit(json!({ "type": "media", "group_key": key }));
                }
            }
        }
        app.db.set_setting(&format!("hinge_cut3.{key}"), "1");
        app.db.set_setting(&format!("hinge_more1.{key}"), "1");
    }
}

/// Fronts of CD cases cut by the 4.5 % margin, a little too far into the band: their scan is
/// taken again from ScreenScraper once and cut with today's margin (3.5 %).
pub fn recut_cd_fronts(app: &Shared) {
    let Some(c) = credentials(app) else { return };
    for key in app.db.group_keys() {
        let flag = format!("hinge_less1.{key}");
        if !crate::media::cd_case(&key) || app.db.setting(&flag).is_some() {
            continue;
        }
        let Some(m) = app.db.media(&key, "front") else {
            app.db.set_setting(&flag, "1");
            continue;
        };
        let Some(url) = m.stamp.strip_prefix("ss|") else {
            app.db.set_setting(&flag, "1");
            continue;
        };
        match download(&c, url) {
            Ok(bytes) => {
                if let Ok((path, w, h)) = crate::media::store(app, &key, "front", &bytes) {
                    app.db.set_media(&key, "front", &path.to_string_lossy(), w, h, &m.stamp);
                    app.emit(json!({ "type": "media", "group_key": key }));
                }
                app.db.set_setting(&flag, "1");
            }
            // Quota or network: tried again at the next start.
            Err(_) => return,
        }
    }
}

/// Screenshots (in game, title screen) and the full-size gameplay video, which came later than the
/// rest: taken once from the kept records.
fn fetch_shots(app: &Shared, c: &Credentials) {
    for key in app.db.ss_record_keys() {
        if STOP.load(Ordering::SeqCst) {
            return;
        }
        let flag = format!("shots_v1.{key}");
        if app.db.setting(&flag).is_some() {
            continue;
        }
        let Some(rec) = app.db.ss_record(&key).and_then(|r| serde_json::from_str::<Value>(&r).ok()) else { continue };
        let medias: Vec<Value> = rec["jeu"]["medias"].as_array().cloned().unwrap_or_default();
        let regions = ui_regions(&ui_lang(app));
        for (kind, ty) in [("shot", "ss"), ("shot-title", "sstitle")] {
            let Some(url) = pick(&medias, &[ty], &regions) else { continue };
            match download(c, url).and_then(|b| crate::media::store(app, &key, kind, &b)) {
                Ok((path, w, h)) => app.db.set_media(&key, kind, &path.to_string_lossy(), w, h, &format!("ss|{}", redact(url))),
                Err(e) => {
                    app.db.log("screenscraper", &format!("{kind} of {key}: {e}"));
                    if passing(&e) {
                        return; // tried again next time
                    }
                }
            }
        }
        // The original video rather than the smaller "normalized" one: noted, downloaded on use.
        if let Some(u) = pick(&medias, &["video", "video-normalized"], &regions) {
            let stamp = format!("ss|{}", redact(u));
            if app.db.media(&key, "video").map(|m| m.stamp != stamp).unwrap_or(true) {
                app.db.set_media(&key, "video", "", 0, 0, &stamp);
            }
        }
        app.db.set_setting(&flag, "1");
    }
}

/// Spines cut the old way (often off centre) cut again from the kept records, in the background.
fn recut_spines(app: &Shared, c: &Credentials) {
    for key in app.db.ss_record_keys() {
        if jewel_case(&key) || !app.db.media(&key, "side").map(|m| m.stamp.starts_with(OLD_SPINE_CUT)).unwrap_or(false) {
            continue;
        }
        let Some(rec) = app.db.ss_record(&key).and_then(|r| serde_json::from_str::<Value>(&r).ok()) else { continue };
        let Some(ar) = app.db.media(&key, "front").filter(|m| m.h > 0).map(|m| m.w as f64 / m.h as f64) else { continue };
        let medias: Vec<Value> = rec["jeu"]["medias"].as_array().cloned().unwrap_or_default();
        let chosen = app.db.setting(&format!("ss_region.{key}"));
        let mut regions: Vec<&str> = chosen.as_deref().into_iter().collect();
        regions.extend(ui_regions(&ui_lang(app)));
        cut_spine(app, c, &key, &medias, &regions, ar);
    }
}

/// Asks ScreenScraper for every game not asked yet (all of them with `again`), in the background.
pub fn start(app: &Shared, again: bool) {
    let Some(c) = credentials(app) else { return };
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::Builder::new()
        .name("borne-screenscraper".into())
        .spawn(move || {
            let running = Running(app.clone());
            // Before anything is fetched: a stop asked from now on is heard.
            STOP.store(false, Ordering::SeqCst);
            PAUSED.store(false, Ordering::SeqCst);
            let keys: Vec<String> = app
                .db
                .group_keys()
                .into_iter()
                .filter(|k| {
                    again
                        || match app.db.media(k, "ss") {
                            None => true,
                            // Found before the record was kept (titles, videos): asked once more.
                            Some(m) => m.stamp.starts_with("found") && app.db.ss_record(k).is_none(),
                        }
                })
                .collect();
            status_set(&app, |s| {
                s.running = true;
                s.done = 0;
                s.total = keys.len();
                s.found = 0;
                s.error = None;
            });
            // As many requests at once as the account allows (ScreenScraper's maxthreads, 1 for
            // a free account), up to 4.
            let threads = test(&app, &c).ok().and_then(|_| status_get().max_threads).map(|n| n.clamp(1, 4) as usize).unwrap_or(1);
            fetch_systems(&app, &c, again);
            drop_jewel_texture_spines(&app);
            recut_spines(&app, &c);
            refetch_fronts(&app, &c);
            fetch_shots(&app, &c);
            fetch_missing(&app, &c);
            status_set(&app, |s| {
                s.threads = threads;
                s.paused = false;
            });
            let queue = std::sync::Arc::new(Mutex::new(keys.into_iter().collect::<std::collections::VecDeque<String>>()));
            std::thread::scope(|scope| {
                for _ in 0..threads {
                    let (queue, app, c) = (queue.clone(), &app, &c);
                    scope.spawn(move || loop {
                        while PAUSED.load(Ordering::SeqCst) && !STOP.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(300));
                        }
                        if STOP.load(Ordering::SeqCst) {
                            return;
                        }
                        let Some(key) = queue.lock().unwrap_or_else(|e| e.into_inner()).pop_front() else { return };
                        let versions = app.db.group(&key);
                        match lookup(app, c, &versions) {
                            Ok(Some(rec)) => {
                                let rec = redact_record(&rec);
                                app.db.set_ss_record(&key, &rec.to_string());
                                fetch_game(app, c, &key, &rec);
                                app.db.set_media(&key, "ss", "", 0, 0, &format!("found|{}", rec["jeu"]["id"]));
                                status_set(app, |s| s.found += 1);
                            }
                            Ok(None) => app.db.set_media(&key, "ss", "", 0, 0, "not found"),
                            Err(e) => {
                                app.db.log("screenscraper", &e);
                                status_set(app, |s| s.error = Some(e));
                                STOP.store(true, Ordering::SeqCst);
                                return;
                            }
                        }
                        let done = {
                            let mut d = 0;
                            status_set(app, |s| {
                                s.done += 1;
                                d = s.done;
                            });
                            d
                        };
                        if done % 10 == 0 {
                            app.emit(json!({ "type": "library" }));
                        }
                    });
                }
            });
            if STOP.swap(false, Ordering::SeqCst) {
                app.db.log("screenscraper", "stopped");
            }
            PAUSED.store(false, Ordering::SeqCst);
            status_set(&app, |s| s.paused = false);
            status_set(&app, |s| s.running = false);
            // Games ScreenScraper knows as one: their versions joined.
            crate::catalog::join_versions(&app);
            app.emit(json!({ "type": "library" }));
            let st = status_get();
            app.db.log("screenscraper", &format!("{} of {} game(s) found", st.found, st.done));
            drop(running);
            // The language changed during the run: its scans now.
            relocalize(&app);
        })
        .expect("screenscraper thread");
}

// ---------- the user's corrections ----------

/// A console's name and its games (name, ROM id, ScreenScraper state).
type ConsoleGames = (String, Vec<(String, i64, String)>);

/// Per console: games found on ScreenScraper, not found, not looked up yet, and the names of
/// those not found (for Settings → RomM & images).
pub fn report(app: &Shared) -> Value {
    let mut by: std::collections::BTreeMap<String, ConsoleGames> = Default::default();
    let mut seen = std::collections::HashSet::new();
    for g in app.db.games(None, None, false) {
        if !seen.insert(g.group_key.clone()) {
            continue;
        }
        let state = app.db.media(&g.group_key, "ss").map(|m| m.stamp).unwrap_or_default();
        let e = by.entry(g.platform_slug.clone()).or_insert_with(|| (g.platform_name.clone(), vec![]));
        e.1.push((g.name.clone(), g.rom_id, state));
    }
    json!(by
        .into_iter()
        .map(|(slug, (name, games))| {
            let found = games.iter().filter(|g| g.2.starts_with("found")).count();
            let missing: Vec<Value> = games.iter().filter(|g| g.2 == "not found").map(|g| json!({ "name": g.0, "rom_id": g.1 })).collect();
            json!({ "slug": slug, "name": name, "total": games.len(), "found": found, "not_found": missing.len(),
                    "pending": games.len() - found - missing.len(), "missing": missing })
        })
        .collect::<Vec<_>>())
}

/// Searches ScreenScraper by name (and console), to correct a match: id, title, year, console.
pub fn search(app: &Shared, name: &str, platform: &str) -> Result<Value, String> {
    let c = credentials(app).ok_or("no ScreenScraper account")?;
    let systems: Value = app.db.setting("ss_systems").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    let mut params = vec![("recherche", name.to_string())];
    if let Some(sys) = systems[platform].as_i64() {
        params.push(("systemeid", sys.to_string()));
    }
    let v = call(&c, "jeuRecherche.php", &params)?;
    let regions = ui_regions(&ui_lang(app));
    let list: Vec<Value> = v["response"]["jeux"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|j| j["id"].as_str().map(|s| !s.is_empty() && s != "0").unwrap_or(j["id"].is_number()))
        .map(|j| {
            let names = j["noms"].as_array().cloned().unwrap_or_default();
            let title = regions
                .iter()
                .find_map(|r| names.iter().find(|n| n["region"].as_str() == Some(r)).and_then(|n| n["text"].as_str()))
                .or_else(|| names.first().and_then(|n| n["text"].as_str()))
                .unwrap_or("?");
            let year = j["dates"]
                .as_array()
                .and_then(|d| d.first())
                .and_then(|d| d["text"].as_str())
                .map(|t| t.chars().take(4).collect::<String>());
            json!({
                "id": j["id"].as_str().and_then(|s| s.parse::<i64>().ok()).or_else(|| j["id"].as_i64()),
                "name": title,
                "year": year,
                "system": j["systeme"]["text"],
                "publisher": j["editeur"]["text"],
            })
        })
        .take(12)
        .collect();
    Ok(json!(list))
}

/// The user picked the right ScreenScraper game (Some) or the box region (region): kept, and the
/// game's media fetched again at once, in the background.
pub fn correct(app: &Shared, group_key: &str, ss_id: Option<i64>, region: Option<&str>) -> Result<(), String> {
    let c = credentials(app).ok_or("no ScreenScraper account")?;
    if let Some(id) = ss_id {
        app.db.set_setting(&format!("ss_match.{group_key}"), &id.to_string());
    }
    if let Some(r) = region {
        if r.is_empty() {
            app.db.delete_setting(&format!("ss_region.{group_key}"));
        } else {
            app.db.set_setting(&format!("ss_region.{group_key}"), r);
        }
    }
    let (app, key) = (app.clone(), group_key.to_string());
    std::thread::spawn(move || {
        let versions = app.db.group(&key);
        // The region alone: the record already kept is enough.
        let rec = if ss_id.is_none() { app.db.ss_record(&key).and_then(|r| serde_json::from_str::<Value>(&r).ok()) } else { None };
        let rec = match rec {
            Some(r) => Some(r),
            None => match lookup(&app, &c, &versions) {
                Ok(Some(r)) => {
                    let r = redact_record(&r);
                    app.db.set_ss_record(&key, &r.to_string());
                    app.db.set_media(&key, "ss", "", 0, 0, &format!("found|{}", r["jeu"]["id"]));
                    Some(r)
                }
                Ok(None) => None,
                Err(e) => {
                    app.db.log("screenscraper", &e);
                    None
                }
            },
        };
        if let Some(r) = rec {
            fetch_game(&app, &c, &key, &r);
        }
        app.emit(json!({ "type": "library" }));
        app.emit(json!({ "type": "media", "group_key": key }));
    });
    Ok(())
}

/// A small picture of the game's box for one region, so the cover settings show them side by side:
/// downloaded once (ScreenScraper scales it down) and kept with the game's art.
pub fn box_preview(app: &Shared, group_key: &str, region: &str) -> Result<std::path::PathBuf, String> {
    use std::hash::{Hash, Hasher};
    let region: String = region.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
    if region.is_empty() {
        return Err("invalid region".into());
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    group_key.hash(&mut h);
    let dir = app.paths.art().join("previews");
    let base = dir.join(format!("{:016x}-{region}", h.finish()));
    for ext in ["png", "jpg"] {
        let p = base.with_extension(ext);
        if p.is_file() {
            return Ok(p);
        }
    }
    let c = credentials(app).ok_or("no ScreenScraper account")?;
    let rec: Value = app.db.ss_record(group_key).and_then(|r| serde_json::from_str(&r).ok()).ok_or("no ScreenScraper record")?;
    let url = rec["jeu"]["medias"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|m| m["type"].as_str() == Some("box-2D") && m["region"].as_str() == Some(region.as_str()))
        .and_then(|m| m["url"].as_str())
        .ok_or("no box for this region")?;
    let sep = if url.contains('?') { '&' } else { '?' };
    let bytes = download(&c, &format!("{url}{sep}maxheight=420"))?;
    let ext = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "png" } else { "jpg" };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = base.with_extension(ext);
    crate::paths::write_atomic(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Box regions ScreenScraper has for this game (from the kept record), and the one chosen.
pub fn regions(app: &Shared, group_key: &str) -> Value {
    let rec: Value = app.db.ss_record(group_key).and_then(|r| serde_json::from_str(&r).ok()).unwrap_or(Value::Null);
    let mut list: Vec<String> = rec["jeu"]["medias"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["type"].as_str() == Some("box-2D"))
        .filter_map(|m| m["region"].as_str().map(String::from))
        .collect();
    list.sort();
    list.dedup();
    json!({ "regions": list, "chosen": app.db.setting(&format!("ss_region.{group_key}")) })
}

#[cfg(test)]
mod tests {
    #[test]
    fn description_in_the_interface_language() {
        let rec = serde_json::json!({ "jeu": { "synopsis": [
            { "langue": "en", "text": "A plumber." }, { "langue": "fr", "text": " Un plombier. " }, { "langue": "jp", "text": "配管工" }
        ] } });
        assert_eq!(super::synopsis_in(&rec, "fr").as_deref(), Some("Un plombier."));
        assert_eq!(super::synopsis_in(&rec, "ja").as_deref(), Some("配管工"));
        assert_eq!(super::synopsis_in(&rec, "de"), None);
    }

    use super::*;

    #[test]
    fn spine_cut_sits_on_the_folds() {
        // back 300 px | spine 40 px | front 280 px, 400 px high; the front scan's proportions are
        // a little off (as after trimming), so the first guess misses the folds.
        let mut g = image::GrayImage::new(620, 400);
        for (x, _, p) in g.enumerate_pixels_mut() {
            p[0] = if x < 300 {
                90
            } else if x < 340 {
                220
            } else {
                40
            };
        }
        let (x, w) = spine_span(&g, 290.0 / 400.0).unwrap();
        assert_eq!((x, w), (301, 38));
    }

    #[test]
    fn regions_follow_the_interface_language() {
        assert_eq!(ui_regions("fr")[..3], ["fr", "eu", "wor"]);
        assert_eq!(ui_regions("en")[0], "us");
        assert_eq!(ui_regions("ja")[0], "jp");
    }

    #[test]
    fn credentials_never_kept_in_urls() {
        let u = redact("https://x/api2/mediaJeu.php?devid=a&devpassword=b&softname=c&ssid=d&sspassword=e&systemeid=3&media=box-2D(eu)");
        assert_eq!(u, "https://x/api2/mediaJeu.php?systemeid=3&media=box-2D(eu)");
    }

    #[test]
    fn picks_the_region_then_any() {
        let m = vec![
            json!({"type": "box-2D", "region": "us", "url": "U", "parent": "jeu"}),
            json!({"type": "box-2D", "region": "eu", "url": "E", "parent": "jeu"}),
            json!({"type": "wheel", "region": "jp", "url": "W", "parent": "jeu"}),
        ];
        assert_eq!(pick(&m, &["box-2D"], &ui_regions("fr")), Some("E"));
        assert_eq!(pick(&m, &["wheel-hd", "wheel"], &ui_regions("fr")), Some("W"));
    }

    /// Against the real ScreenScraper (`.github/workflows/screenscraper.yml`): run with
    /// `cargo test --release -- --ignored live_screenscraper`, the developer credentials compiled
    /// in or in BORNE_SS_DEV_ID / BORNE_SS_DEV_PASSWORD, and a ScreenScraper account in
    /// BORNE_SS_TEST_USER / BORNE_SS_TEST_PASSWORD. Without them it says so and passes. About
    /// fifteen requests, one at a time: well inside a free account's daily quota.
    #[test]
    #[ignore]
    fn live_screenscraper() {
        let (Ok(user), Ok(password)) = (std::env::var("BORNE_SS_TEST_USER"), std::env::var("BORNE_SS_TEST_PASSWORD")) else {
            eprintln!("skipped: no ScreenScraper test account (BORNE_SS_TEST_USER, BORNE_SS_TEST_PASSWORD)");
            return;
        };
        if developer().is_none() {
            eprintln!("skipped: no ScreenScraper developer credentials in this build");
            return;
        }
        let c = Credentials { user, password };
        let pause = || std::thread::sleep(Duration::from_millis(1200));

        // The account answers, with its quota.
        let v = call(&c, "ssuserInfos.php", &[]).expect("ssuserInfos");
        let u = &v["response"]["ssuser"];
        assert!(u["id"].as_str().map(|s| !s.is_empty()).unwrap_or(false), "the account is known: {u}");
        let max = u["maxrequestsperday"].as_str().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
        assert!(max > 0, "a daily quota is given");
        eprintln!("account ok, {} of {max} requests used today", u["requeststoday"]);

        // A handful of well-known games, searched by name on their console (ScreenScraper's
        // system ids, as Borne maps RomM's consoles: fetch_systems).
        let games: &[(&str, i64, &str)] = &[
            ("Super Mario Bros.", 3, "mario"),
            ("Sonic the Hedgehog", 1, "sonic"),
            ("Super Mario 64", 14, "mario"),
            ("Final Fantasy VII", 57, "final fantasy"),
            ("The Legend of Zelda: Breath of the Wild", 225, "zelda"),
        ];
        let mut first_id = None;
        for (name, system, word) in games {
            pause();
            let v = call(&c, "jeuRecherche.php", &[("recherche", name.to_string()), ("systemeid", system.to_string())])
                .unwrap_or_else(|e| panic!("search {name}: {e}"));
            let found: Vec<&Value> = v["response"]["jeux"].as_array().into_iter().flatten().filter(|j| !j["id"].is_null()).collect();
            let titles: Vec<String> = found
                .iter()
                .flat_map(|j| j["noms"].as_array().into_iter().flatten().filter_map(|n| n["text"].as_str().map(str::to_lowercase)))
                .collect();
            assert!(titles.iter().any(|t| t.contains(word)), "{name}: no match among {titles:?}");
            if first_id.is_none() {
                first_id = found.first().and_then(|j| j["id"].as_str().and_then(|s| s.parse::<i64>().ok()).or_else(|| j["id"].as_i64()));
            }
            eprintln!("{name}: {} result(s)", found.len());
        }

        // One game's whole record, as a sync reads it: titles, a synopsis, and its box art,
        // downloaded through Borne's own media path (credentials added only for the request).
        pause();
        let id = first_id.expect("a game id");
        let v = call(&c, "jeuInfos.php", &[("gameid", id.to_string())]).expect("jeuInfos");
        let rec = json!({ "jeu": v["response"]["jeu"] });
        assert!(title_in(&rec, "en").is_some() || title_in(&rec, "fr").is_some(), "a title");
        assert!(synopsis_in(&rec, "en").is_some() || synopsis_in(&rec, "fr").is_some(), "a synopsis");
        let medias = rec["jeu"]["medias"].as_array().cloned().unwrap_or_default();
        let url = pick(&medias, &["box-2D", "ss"], &ui_regions("en")).expect("box art or a screenshot listed");
        let noted = redact(url);
        assert!(!noted.contains("devpassword") && !noted.contains("sspassword"), "no credentials kept in the address");
        pause();
        let bytes = download(&c, &noted).expect("media downloaded");
        let picture = bytes.starts_with(&[0x89, b'P', b'N', b'G']) || bytes.starts_with(&[0xFF, 0xD8]);
        assert!(picture && bytes.len() > 1000, "a real picture ({} bytes)", bytes.len());
        eprintln!("record {id}: {} media, a picture of {} KB downloaded", medias.len(), bytes.len() / 1024);
    }

    #[test]
    fn a_picture_is_asked_again_only_when_it_may_come() {
        for e in ["image unreachable (network)", "image answered 430", "image answered 503", "ScreenScraper did not send the image"] {
            assert!(passing(e), "{e}");
        }
        for e in ["image answered 404", NO_IMAGE, "unreadable image (x)", "unexpected media address"] {
            assert!(!passing(e), "{e}");
        }
    }

    #[test]
    fn a_run_that_breaks_leaves_the_place_to_the_next() {
        let root = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(root.path(), Default::default());
        RUNNING.store(true, Ordering::SeqCst);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _running = Running(app.clone());
            panic!("a picture the reader cannot take");
        }));
        assert!(!RUNNING.load(Ordering::SeqCst));
    }
}
