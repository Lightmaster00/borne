//! Updates from GitHub releases.
//!
//! Two channels, chosen in the settings:
//!   stable  the latest published release (tag vX.Y.Z)        …/releases/latest/download/latest.json
//!   dev     rebuilt on every change of main (pre-release "dev") …/releases/download/dev/latest.json
//!
//! `latest.json` (written by CI, `scripts/release/manifest.py`) lists, per platform, the full
//! archive (URL, size, SHA-256) and the package split in parts (`parts`): `core` (the programs),
//! `ui` (views, sounds, fonts, translations) and `runtime` (Qt), each with its archive and the
//! hash of its files (`tree`, see `tree_hash`). Builds are ordered by their CI build number
//! (`BORNE_BUILD`, set at compile time).
//!
//! Install: only the parts whose files differ from the installed ones are downloaded (a usual
//! update: a few MB instead of the whole package), verified (SHA-256), and laid over a copy of the
//! installed package next to it; the copy must then match every part's hash exactly, else the full
//! archive is fetched instead. On "apply" the directories are swapped (the previous package is
//! kept as `.borne-previous`) and the new core restarts. Local builds (no build number) and
//! read-only installs are not updated. `BORNE_UPDATE_URL` replaces the GitHub address (tests).

use crate::state::Shared;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const DEFAULT_BASE: &str = "https://github.com/Lightmaster00/borne/releases";

pub const VERSION: &str = match option_env!("BORNE_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
pub const COMMIT: &str = match option_env!("BORNE_COMMIT") {
    Some(c) => c,
    None => "local",
};

/// CI build number; 0 for a local build.
pub fn build() -> u64 {
    option_env!("BORNE_BUILD").and_then(|b| b.parse().ok()).unwrap_or(0)
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Asset {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    /// The package's parts (core, ui, runtime); absent in manifests of older builds.
    #[serde(default)]
    pub parts: std::collections::BTreeMap<String, Part>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Part {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    /// `tree_hash` of the part's files in the package.
    pub tree: String,
}

/// The part a package file belongs to, by its path in the package (`/` separators). Same rules
/// as `scripts/release/parts.py`.
pub fn part_of(rel: &str) -> &'static str {
    // Borne's own QML module (Borne.Theme), copied by macdeployqt among Qt's (qml/Borne/), is
    // part of the interface: checked first, so a change to the theme never ships Qt again.
    let (runtime, ui): (&[&str], &[&str]) = if cfg!(target_os = "macos") {
        (
            &["Contents/Frameworks/", "Contents/PlugIns/", "Contents/Resources/qml/"],
            &["Contents/Resources/ui/", "Contents/Resources/resources/", "Contents/Resources/qml/Borne/"],
        )
    } else {
        (&["lib/", "plugins/", "qml/", "translations/"], &["ui/", "resources/", "qml/Borne/"])
    };
    // Windows: Qt's libraries sit beside the programs, in bin/.
    let qt_dll = cfg!(windows) && rel.starts_with("bin/") && rel.to_ascii_lowercase().ends_with(".dll");
    if ui.iter().any(|p| rel.starts_with(p)) {
        "ui"
    } else if qt_dll || runtime.iter().any(|p| rel.starts_with(p)) {
        "runtime"
    } else {
        "core"
    }
}

/// Every file and symbolic link of a package, with its path relative to it (sorted).
fn package_entries(root: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut out = vec![];
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let p = e.map_err(|e| e.to_string())?.path();
            let meta = std::fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
            if meta.is_dir() {
                stack.push(p);
            } else {
                let rel = p.strip_prefix(root).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
                out.push((rel, p));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// The hash of each part of a package: SHA-256 over its files, sorted by path, one line each:
/// `path \0 f \0 sha256(content) x|-` (executable or not) or `path \0 l \0 link target`.
/// Same computation as `scripts/release/parts.py`.
pub fn tree_hashes(root: &Path) -> Result<std::collections::BTreeMap<String, String>, String> {
    let mut hashers: std::collections::BTreeMap<String, Sha256> =
        ["core", "ui", "runtime"].iter().map(|p| (p.to_string(), Sha256::new())).collect();
    for (rel, path) in package_entries(root)? {
        let meta = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        let line = if meta.file_type().is_symlink() {
            let target = std::fs::read_link(&path).map_err(|e| e.to_string())?;
            format!("{rel}\0l\0{}\n", target.to_string_lossy())
        } else {
            let mut f = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let mut h = Sha256::new();
            let mut buf = vec![0u8; 1 << 16];
            loop {
                let n = std::io::Read::read(&mut f, &mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
            }
            let exec = if crate::sys::exec_bit(&meta) { "x" } else { "-" };
            format!("{rel}\0f\0{}{exec}\n", hex(&h.finalize()))
        };
        hashers.get_mut(part_of(&rel)).unwrap().update(line.as_bytes());
    }
    Ok(hashers.into_iter().map(|(k, h)| (k, hex(&h.finalize()))).collect())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Manifest {
    pub version: String,
    pub build: u64,
    #[serde(default)]
    pub channel: String,
    #[serde(default)]
    pub commit: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub notes: String,
    pub assets: std::collections::HashMap<String, Asset>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct UpdateState {
    /// idle | checking | uptodate | available | downloading | ready | error | unsupported
    pub state: String,
    pub available: Option<Manifest>,
    pub received: u64,
    pub total: u64,
    /// What the available build costs to download here: the parts that differ from the installed
    /// ones (`parts`), or the whole archive when they cannot be used (`parts` empty).
    pub size: u64,
    pub parts: Vec<String>,
    pub error: Option<String>,
    pub checked_at: Option<i64>,
    /// Grows with each change: a client keeps the newest state it saw (an answer computed
    /// before an event may arrive after it).
    pub seq: u64,
}

static STATE: Mutex<Option<UpdateState>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

/// Frees BUSY when dropped: at the end of a check or a download, whatever happened.
struct Free;
impl Drop for Free {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
    }
}
/// Set when an update was applied: the supervisor restarts on the new core instead of exiting.
pub static RESTART: AtomicBool = AtomicBool::new(false);

fn get_state() -> UpdateState {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| UpdateState { state: "idle".into(), ..Default::default() })
}

fn set_state(app: &Shared, f: impl FnOnce(&mut UpdateState)) {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = guard.clone().unwrap_or_else(|| UpdateState { state: "idle".into(), ..Default::default() });
    f(&mut s);
    s.seq += 1;
    *guard = Some(s.clone());
    drop(guard);
    app.emit(json!({ "type": "update", "update": s }));
}

pub fn channel(app: &Shared) -> String {
    // Until chosen, a build follows the channel it came from: a dev build updates from dev
    // (stable may not even have a release yet).
    app.db.setting("update_channel").unwrap_or_else(|| if VERSION.contains("-dev") { "dev".into() } else { "stable".into() })
}
pub fn auto_check(app: &Shared) -> bool {
    app.db.setting("update_auto").as_deref() != Some("0")
}

fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// The installed package: Linux `<dir>/Borne` (bin/, ui/, lib/…), macOS `…/Borne.app`.
pub fn package_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let bin = exe.parent()?;
    if bin.file_name()? == "MacOS" {
        let app = bin.parent()?.parent()?;
        return app.extension().map(|e| e == "app").unwrap_or(false).then(|| app.to_path_buf());
    }
    let pkg = bin.parent()?;
    (bin.file_name()? == "bin" && pkg.join("ui").is_dir()).then(|| pkg.to_path_buf())
}

/// Why this installation cannot update itself, if it cannot.
pub fn unsupported_reason() -> Option<String> {
    if build() == 0 {
        return Some("this copy was built locally; updates come with the builds published on GitHub".into());
    }
    if std::env::current_exe().map(|p| p.to_string_lossy().contains("/AppTranslocation/")).unwrap_or(false) {
        return Some("macOS runs Borne from a temporary read-only copy: move Borne.app to Applications and open it again".into());
    }
    if std::env::var_os("FLATPAK_ID").is_some() {
        return Some("installed with Flatpak: update it with Flatpak".into());
    }
    if std::env::var_os("APPIMAGE").is_some() {
        return Some("an AppImage does not change itself: download the new one from the releases".into());
    }
    let Some(pkg) = package_dir() else {
        return Some("installation folder not recognized".into());
    };
    let parent = pkg.parent()?;
    let probe = parent.join(".borne-write-test");
    match std::fs::write(&probe, b"") {
        Ok(()) => {
            let _ = std::fs::remove_file(probe);
            None
        }
        Err(_) => Some(format!("{} is not writable", parent.display())),
    }
}

pub fn status(app: &Shared) -> Value {
    json!({
        "current": { "version": VERSION, "build": build(), "commit": COMMIT, "platform": platform() },
        "channel": channel(app),
        "auto_check": auto_check(app),
        "unsupported": unsupported_reason(),
        "release_page": release_page(app),
        "update": get_state(),
    })
}

/// Whether this build may take the test hooks that change where updates and emulator files come
/// from (`BORNE_UPDATE_URL`, `BORNE_EMU_MIRROR`). A released Borne never does — the address is
/// GitHub's, whatever the environment says. Debug builds and the cores the test scripts of this
/// repository build with `BORNE_TEST_BUILD` may.
pub fn test_hooks_allowed() -> bool {
    cfg!(debug_assertions) || option_env!("BORNE_TEST_BUILD").is_some()
}

fn base() -> String {
    if test_hooks_allowed() {
        if let Ok(u) = std::env::var("BORNE_UPDATE_URL") {
            let u = u.trim().trim_end_matches('/');
            if !u.is_empty() {
                return u.to_string();
            }
        }
    }
    DEFAULT_BASE.into()
}

/// Packages are only fetched from where the manifest lives (GitHub releases of this project,
/// or the test server given in BORNE_UPDATE_URL), over HTTPS for the real one.
fn asset_url_allowed(url: &str) -> bool {
    if test_hooks_allowed() && std::env::var("BORNE_UPDATE_URL").is_ok() {
        return url.starts_with(&format!("{}/", base()));
    }
    url.starts_with("https://github.com/Lightmaster00/borne/releases/download/")
        || url.starts_with("https://objects.githubusercontent.com/")
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .tls_config(crate::romm::tls())
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .user_agent(format!("Borne/{VERSION}"))
        .build()
        .into()
}

fn fetch_manifest(channel: &str) -> Result<Manifest, String> {
    let url =
        if channel == "dev" { format!("{}/download/dev/latest.json", base()) } else { format!("{}/latest/download/latest.json", base()) };
    // A minute at most, whole answer included: a check never stays "checking".
    let quick: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .tls_config(crate::romm::tls())
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent(format!("Borne/{VERSION}"))
        .build()
        .into();
    let mut resp = quick.get(&url).call().map_err(|e| format!("update server unreachable ({e})"))?;
    if resp.status().as_u16() == 404 {
        return Err(if channel == "dev" {
            "no version published on this channel yet".into()
        } else {
            "no stable version published yet: choose the dev channel".into()
        });
    }
    if !resp.status().is_success() {
        return Err(format!("update server answered {}", resp.status().as_u16()));
    }
    let body = resp.body_mut().with_config().limit(1 << 20).read_to_vec().map_err(|e| e.to_string())?;
    verify_manifest(&body, option_env!("BORNE_UPDATE_PUBKEY").unwrap_or(""))?;
    let manifest: Manifest = serde_json::from_slice(&body).map_err(|e| format!("unreadable update information ({e})"))?;
    // The manifest must belong to the channel asked for: a stable Borne takes no dev manifest,
    // even signed (its URL says where it came from, but the content signs for itself).
    if !manifest.channel.is_empty() && manifest.channel != channel {
        return Err(format!("the manifest is for the {} channel, not {channel}: refused", manifest.channel));
    }
    // Nothing here tracks what was seen: the build record is persistent (a setting, per channel)
    // and `check` gates the manifest against it, so a replay is refused across restarts too.
    Ok(manifest)
}

/// The settings key holding the highest build a channel offered to this installation.
fn max_build_key(channel: &str) -> String {
    format!("update_max_build.{channel}")
}

/// The channel the installed build came from: recorded when an update is applied, and for a
/// first run guessed from the version (a `-dev` version is a dev build).
fn installed_channel(db: &crate::db::Db) -> String {
    db.setting("update_installed_channel")
        .unwrap_or_else(|| if VERSION.contains("-dev") { "dev".into() } else { "stable".into() })
}

/// Records that this channel offered `build`, the record the gate's floor reads.
fn remember(db: &crate::db::Db, channel: &str, build: u64) {
    let key = max_build_key(channel);
    let last: u64 = db.setting(&key).and_then(|v| v.parse().ok()).unwrap_or(0);
    if build > last {
        db.set_setting(&key, &build.to_string());
    }
}

/// What a fetched manifest may do, against the builds this installation already knows:
/// `Update` (higher than anything the channel offered), `Reinstall` (the installed build itself,
/// which the interface offers on purpose), `ChannelChange` (another channel's build, lower than
/// the installed one but new to that channel — the deliberate dev → stable move).
#[derive(Debug, PartialEq)]
enum Verdict {
    Update,
    Reinstall,
    ChannelChange,
}

/// The anti-rollback gate. A manifest older than the channel's record is a replay or a downgrade
/// and is refused; nothing the caller passes in reopens it — `force` only decides whether an
/// offered build is presented, it never reaches this function. The record is persisted per
/// channel (a setting, so it survives restarts), and the installed build is the floor of its own
/// channel even with no record yet.
fn gate(db: &crate::db::Db, channel: &str, installed: u64, home: &str, m: &Manifest) -> Result<Verdict, String> {
    let last: u64 = db.setting(&max_build_key(channel)).and_then(|v| v.parse().ok()).unwrap_or(0);
    let floor = last.max(if channel == home { installed } else { 0 });
    if m.build < floor {
        return Err(format!(
            "update refused: build {} is older than build {floor} the {channel} channel already offered (a replay or a downgrade is never installed, force included)",
            m.build
        ));
    }
    remember(db, channel, m.build);
    Ok(match (m.build, channel == home) {
        (b, _) if b == installed => Verdict::Reinstall,
        (b, false) if b < installed => Verdict::ChannelChange,
        _ => Verdict::Update,
    })
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    s.len().is_multiple_of(2).then_some(())?;
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// A build made with the release key (BORNE_UPDATE_PUBKEY, Ed25519, hex) takes only manifests
/// signed with it: `{"signature":"<hex>",` then the rest of the manifest, the signature made over
/// that manifest without its first key (`{` and the rest). The parts' hashes are in the manifest,
/// so nothing downloaded can be replaced without the key. A build made without it checks nothing.
/// A build with no release key accepts no manifest at all: fail closed, so an official build can
/// never end up checking nothing by a misconfigured CI.
fn verify_manifest(body: &[u8], pubkey: &str) -> Result<(), String> {
    if pubkey.is_empty() {
        return Err("update refused: this build carries no release key".into());
    }
    let refused = || "update refused: its signature is missing or wrong".to_string();
    let rest = body.strip_prefix(br#"{"signature":""#).ok_or_else(refused)?;
    let end = rest.iter().position(|b| *b == b'"').ok_or_else(refused)?;
    let sig = unhex(std::str::from_utf8(&rest[..end]).map_err(|_| refused())?).ok_or_else(refused)?;
    let signed: Vec<u8> = [b"{".as_slice(), rest[end + 1..].strip_prefix(b",").ok_or_else(refused)?].concat();
    let key: [u8; 32] = unhex(pubkey).and_then(|k| k.try_into().ok()).ok_or("the update key of this build is unreadable")?;
    let key = ed25519_dalek::VerifyingKey::from_bytes(&key).map_err(|_| "the update key of this build is unreadable")?;
    let sig = ed25519_dalek::Signature::from_slice(&sig).map_err(|_| refused())?;
    key.verify_strict(&signed, &sig).map_err(|_| refused())
}

/// The page to download a build by hand: the channel's release on GitHub.
pub fn release_page(app: &Shared) -> String {
    if channel(app) == "dev" {
        format!("{DEFAULT_BASE}/tag/dev")
    } else {
        format!("{DEFAULT_BASE}/latest")
    }
}

/// Looks for a newer build on the chosen channel (background thread). `force` offers the
/// channel's latest build even when it is not newer (reinstall, or move from dev to stable); it
/// never reopens the anti-rollback gate, which refuses an older-than-record manifest either way.
/// Works even where Borne cannot install itself: the build is then offered as a manual download.
pub fn check(app: &Shared, force: bool) {
    if BUSY.swap(true, Ordering::SeqCst) {
        // Already at work (a check or a download): its state is said again, never nothing.
        set_state(app, |_| {});
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        // BUSY freed however the check ends (an error, a panic).
        let _free = Free;
        // A build already downloaded and waiting for its restart stays so.
        let before = get_state();
        let waiting = before.available.as_ref().map(|m| m.build).filter(|_| before.state == "ready");
        set_state(&app, |s| {
            s.state = "checking".into();
            s.error = None;
        });
        let ch = channel(&app);
        let result = fetch_manifest(&ch).and_then(|m| {
            let home = installed_channel(&app.db);
            gate(&app.db, &ch, build(), &home, &m).map(|_| m)
        });
        set_state(&app, |s| {
            s.checked_at = Some(crate::db::now());
            match result {
                Ok(m) if waiting == Some(m.build) => s.state = "ready".into(),
                Err(_) if waiting.is_some() => s.state = "ready".into(),
                Ok(m) if (force || m.build > build()) && m.assets.contains_key(&platform()) => {
                    let (size, parts) = download_size(&m.assets[&platform()]);
                    s.state = "available".into();
                    s.available = Some(m);
                    s.size = size;
                    s.parts = parts;
                }
                Ok(_) => {
                    s.state = "uptodate".into();
                    s.available = None;
                }
                Err(e) => {
                    s.state = "error".into();
                    s.error = Some(e);
                }
            }
        });
    });
}

/// The bytes an update will download: the parts whose hash differs from the installed package's,
/// else the whole archive (no parts published, or the installed package cannot be read).
fn download_size(asset: &Asset) -> (u64, Vec<String>) {
    if asset.parts.is_empty() {
        return (asset.size, vec![]);
    }
    match package_dir().map(|p| tree_hashes(&p)) {
        Some(Ok(local)) => {
            let changed: Vec<(&String, &Part)> = asset.parts.iter().filter(|(name, p)| local.get(*name) != Some(&p.tree)).collect();
            (changed.iter().map(|(_, p)| p.size).sum(), changed.iter().map(|(n, _)| n.to_string()).collect())
        }
        _ => (asset.size, vec![]),
    }
}

fn staging_dir(pkg: &Path, build: u64) -> PathBuf {
    pkg.parent().unwrap_or(Path::new("/")).join(format!(".borne-update-{build}"))
}

/// Downloads, verifies and extracts the available build next to the installed package.
pub fn download(app: &Shared) -> Result<(), String> {
    if let Some(reason) = unsupported_reason() {
        return Err(reason);
    }
    let manifest = get_state().available.ok_or("no update available")?;
    // The gate again, against what the channel has accepted since: a pending manifest must never
    // outlive its own anti-rollback record.
    let ch = if manifest.channel.is_empty() { channel(app) } else { manifest.channel.clone() };
    let home = installed_channel(&app.db);
    gate(&app.db, &ch, build(), &home, &manifest)?;
    let asset = manifest.assets.get(&platform()).cloned().ok_or("no build for this platform")?;
    let pkg = package_dir().ok_or("installation folder not recognized")?;
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("an update is already in progress".into());
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let _free = Free;
        let r = fetch_and_extract(&app, &manifest, &asset, &pkg);
        set_state(&app, |s| match r {
            Ok(()) => {
                s.state = "ready".into();
                s.error = None;
            }
            Err(e) => {
                s.state = "error".into();
                s.error = Some(e);
            }
        });
    });
    Ok(())
}

/// Downloads `url` to `dest`, refusing more bytes than announced and a SHA-256 mismatch;
/// progress is counted from `offset` (several files of one update).
fn fetch_file(app: &Shared, url: &str, size: u64, sha256: &str, dest: &Path, offset: u64) -> Result<u64, String> {
    if !asset_url_allowed(url) {
        return Err("the update points to an unexpected address: refused".into());
    }
    // A transfer that stalls (the network gone, the computer put to sleep) ends with an error, not
    // "downloading" until Borne is started again: what 64 KB/s would take, ten minutes at least.
    let limit = Duration::from_secs((size / (64 * 1024)).max(600));
    let resp = agent().get(url).config().timeout_recv_body(Some(limit)).build().call().map_err(|e| format!("download failed ({e})"))?;
    if !resp.status().is_success() {
        return Err(format!("download failed (HTTP {})", resp.status().as_u16()));
    }
    let mut reader = resp.into_body().into_reader();
    let mut out = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut received = 0u64;
    let mut last = std::time::Instant::now();
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("download interrupted ({e})"))?;
        if n == 0 {
            break;
        }
        received += n as u64;
        if size > 0 && received > size {
            drop(out);
            let _ = std::fs::remove_file(dest);
            return Err("the downloaded file is larger than announced: refused".into());
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        if last.elapsed() > Duration::from_millis(250) {
            last = std::time::Instant::now();
            set_state(app, |s| s.received = offset + received);
        }
    }
    out.flush().map_err(|e| e.to_string())?;
    if !hex(&hasher.finalize()).eq_ignore_ascii_case(sha256.trim()) {
        let _ = std::fs::remove_file(dest);
        return Err("the downloaded file is damaged (SHA-256 mismatch)".into());
    }
    set_state(app, |s| s.received = offset + received);
    Ok(received)
}

/// Extracts an archive into `dir` with the system's tools, which keep permissions and symbolic
/// links (Qt frameworks on macOS) intact.
fn extract(archive: &Path, dir: &Path) -> Result<(), String> {
    let zip = archive.extension().map(|e| e == "zip").unwrap_or(false);
    if zip && cfg!(windows) {
        return unzip(archive, dir);
    }
    let status = if zip {
        std::process::Command::new("ditto").arg("-x").arg("-k").arg(archive).arg(dir).status()
    } else {
        // -m: the files dated now, not the fixed date of the archives (every version has the same):
        // Qt's compiled-QML cache, checked by date, would otherwise keep running the old interface.
        // (Windows 10 and later have tar, bsdtar's.)
        let mut tar = std::process::Command::new("tar");
        if !cfg!(windows) {
            tar.arg("--no-same-owner");
        }
        tar.arg("-m").arg("-xzf").arg(archive).arg("-C").arg(dir).status()
    };
    match status {
        Ok(s) if s.success() => Ok(()),
        _ => Err("cannot extract the update".into()),
    }
}

/// Windows: the update's zip (the files dated now, as `tar -m` does elsewhere).
fn unzip(archive: &Path, dir: &Path) -> Result<(), String> {
    let f = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut a = zip::ZipArchive::new(f).map_err(|_| "cannot extract the update".to_string())?;
    for i in 0..a.len() {
        let mut e = a.by_index(i).map_err(|e| e.to_string())?;
        let rel =
            e.enclosed_name().and_then(|p| crate::downloads::safe_relative(&p.to_string_lossy())).ok_or("cannot extract the update")?;
        let dest = dir.join(rel);
        if e.is_dir() {
            std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(p) = dest.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let mut w = std::fs::File::create(&dest).map_err(|e| e.to_string())?;
        std::io::copy(&mut e, &mut w).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Copies a folder and all it holds (Windows: no `cp -a`).
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let dst = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_tree(&e.path(), &dst)?;
        } else {
            std::fs::copy(e.path(), dst)?;
        }
    }
    Ok(())
}

/// Copies the installed package (symbolic links and permissions kept).
fn copy_package(from: &Path, to: &Path) -> Result<(), String> {
    if cfg!(windows) {
        return copy_tree(from, to).map_err(|_| "cannot copy the installed version".into());
    }
    let status = if cfg!(target_os = "macos") {
        std::process::Command::new("ditto").arg(from).arg(to).status()
    } else {
        std::process::Command::new("cp").arg("-a").arg(from).arg(to).status()
    };
    match status {
        Ok(s) if s.success() => Ok(()),
        _ => Err("cannot copy the installed version".into()),
    }
}

fn fetch_and_extract(app: &Shared, m: &Manifest, asset: &Asset, pkg: &Path) -> Result<(), String> {
    let dir = app.paths.root.join("updates");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let staging = staging_dir(pkg, m.build);
    let mine = format!("borne-{}", m.build);
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if !(n.starts_with(&format!("{mine}-")) || n.starts_with(&format!("{mine}."))) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    // Builds downloaded earlier and never installed: only the newest is kept.
    if let Some(parent) = pkg.parent() {
        for e in std::fs::read_dir(parent).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with(".borne-update-") && e.path() != staging {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    if !asset.parts.is_empty() {
        match fetch_parts(app, m, asset, pkg, &dir, &staging) {
            Ok(()) => return Ok(()),
            Err(e) => app.db.log("update", &format!("update by parts not possible ({e}): downloading the whole version")),
        }
    }
    set_state(app, |s| {
        s.state = "downloading".into();
        s.received = 0;
        s.total = asset.size;
        s.error = None;
    });
    let archive = dir.join(format!("borne-{}.{}", m.build, if asset.url.ends_with(".zip") { "zip" } else { "tar.gz" }));
    fetch_file(app, &asset.url, asset.size, &asset.sha256, &archive, 0)?;
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    extract(&archive, &staging)?;
    if find_package(&staging).is_none() {
        let found: Vec<String> = std::fs::read_dir(&staging)
            .map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        app.db.log("update", &format!("no Borne package in the archive (found: {})", found.join(", ")));
        return Err("the update does not contain Borne".into());
    }
    let _ = std::fs::remove_file(&archive);
    app.db.log("update", &format!("build {} ({}) downloaded and verified", m.build, m.version));
    Ok(())
}

/// The update by parts: a copy of the installed package, the changed parts replaced, checked
/// against every part's hash.
fn fetch_parts(app: &Shared, m: &Manifest, asset: &Asset, pkg: &Path, dir: &Path, staging: &Path) -> Result<(), String> {
    let local = tree_hashes(pkg)?;
    let changed: Vec<(&String, &Part)> = asset.parts.iter().filter(|(name, p)| local.get(*name) != Some(&p.tree)).collect();
    let total: u64 = changed.iter().map(|(_, p)| p.size).sum();
    set_state(app, |s| {
        s.state = "downloading".into();
        s.received = 0;
        s.total = total;
        s.error = None;
    });
    let mut archives = vec![];
    let mut offset = 0;
    for (name, p) in &changed {
        let archive = dir.join(format!("borne-{}-{name}.tar.gz", m.build));
        offset += fetch_file(app, &p.url, p.size, &p.sha256, &archive, offset)?;
        archives.push((name.as_str(), archive));
    }
    let _ = std::fs::remove_dir_all(staging);
    std::fs::create_dir_all(staging).map_err(|e| e.to_string())?;
    let new_pkg = staging.join(pkg.file_name().ok_or("installation folder not recognized")?);
    copy_package(pkg, &new_pkg)?;
    for (name, archive) in &archives {
        // The part's old files go first: a file the new version no longer has must not stay.
        for (rel, path) in package_entries(&new_pkg)? {
            if part_of(&rel) == *name {
                std::fs::remove_file(&path).map_err(|e| e.to_string())?;
            }
        }
        extract(archive, &new_pkg)?;
    }
    let got = tree_hashes(&new_pkg)?;
    for (name, p) in &asset.parts {
        if got.get(name) != Some(&p.tree) {
            let _ = std::fs::remove_dir_all(staging);
            return Err(format!("the {name} part does not match after the update"));
        }
    }
    for (_, archive) in &archives {
        let _ = std::fs::remove_file(archive);
    }
    let names: Vec<&str> = archives.iter().map(|(n, _)| *n).collect();
    app.db.log(
        "update",
        &format!(
            "build {} ({}) assembled from {} ({:.1} MB instead of {:.1} MB) and verified",
            m.build,
            m.version,
            if names.is_empty() { "the installed files".to_string() } else { names.join(", ") },
            total as f64 / 1048576.0,
            asset.size as f64 / 1048576.0
        ),
    );
    Ok(())
}

/// The package inside an extracted archive, whatever its folder is called (the installed copy may
/// have been renamed, e.g. "Borne 2.app" or "Borne-dev"): the folder, at most two levels down,
/// that holds the core (macOS: `X.app/Contents/MacOS/borne`, Linux: `X/bin/borne`).
fn find_package(staging: &Path) -> Option<PathBuf> {
    let core_of = |p: &Path| {
        if cfg!(target_os = "macos") {
            p.join("Contents/MacOS/borne")
        } else {
            p.join("bin").join(crate::sys::exe_name("borne"))
        }
    };
    let entries = |d: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(d)
            .map(|r| {
                r.filter_map(|e| e.ok())
                    .map(|e| e.path())
                    .filter(|p| p.is_dir() && !p.file_name().map(|n| n.to_string_lossy().starts_with("__MACOSX")).unwrap_or(false))
                    .collect()
            })
            .unwrap_or_default()
    };
    for a in entries(staging) {
        if core_of(&a).is_file() {
            return Some(a);
        }
        for b in entries(&a) {
            if core_of(&b).is_file() {
                return Some(b);
            }
        }
    }
    None
}

/// Swaps the installed package for the downloaded one. The restart happens when the UI quits.
pub fn apply(app: &Shared) -> Result<(), String> {
    if crate::emulators::playing() {
        return Err("a game is running: quit it first".into());
    }
    let state = get_state();
    if state.state != "ready" {
        return Err("no update ready to install".into());
    }
    let m = state.available.ok_or("no update ready to install")?;
    let pkg = package_dir().ok_or("installation folder not recognized")?;
    let parent = pkg.parent().ok_or("installation folder not recognized")?.to_path_buf();
    let staging = staging_dir(&pkg, m.build);
    let new_pkg = find_package(&staging).ok_or("the update does not contain Borne")?;
    let previous = parent.join(".borne-previous");
    // The channel this build comes from, recorded so the gate's floor follows the installed
    // build's own channel; written once the install succeeds, on both platforms.
    let install_channel = if m.channel.is_empty() { channel(app) } else { m.channel.clone() };
    let recorded = |app: &Shared| {
        app.db.set_setting("update_installed_channel", &install_channel);
        remember(&app.db, &install_channel, m.build);
    };
    // Windows: the running programs' files are locked; the folders are swapped once this core has
    // quit, by a copy of the new one (`exec_new_core`, `finish_windows_swap`).
    if cfg!(windows) {
        *PENDING_SWAP.lock().unwrap_or_else(|e| e.into_inner()) = Some([pkg.clone(), new_pkg, previous, staging]);
        *INSTALLED_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some(pkg);
        recorded(app);
        app.db.log("update", &format!("updated to build {} ({}); restarting", m.build, m.version));
        RESTART.store(true, Ordering::SeqCst);
        return Ok(());
    }
    let _ = std::fs::remove_dir_all(&previous);
    std::fs::rename(&pkg, &previous).map_err(|e| format!("cannot move the current version aside ({e})"))?;
    if let Err(e) = std::fs::rename(&new_pkg, &pkg) {
        // Put the current version back: Borne must never be left without a package.
        let _ = std::fs::rename(&previous, &pkg);
        return Err(format!("cannot install the update ({e})"));
    }
    let _ = std::fs::remove_dir_all(&staging);
    *INSTALLED_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some(pkg.clone());
    recorded(app);
    app.db.log("update", &format!("updated to build {} ({}); restarting", m.build, m.version));
    RESTART.store(true, Ordering::SeqCst);
    Ok(())
}

/// Windows: the swap still to do once this core has quit: installed, new, aside, staging.
static PENDING_SWAP: std::sync::Mutex<Option<[PathBuf; 4]>> = std::sync::Mutex::new(None);

/// Path of the new core after an update was applied.
pub fn restart_exe() -> Option<PathBuf> {
    let pkg = package_dir_after_swap()?;
    Some(if cfg!(target_os = "macos") { pkg.join("Contents/MacOS/borne") } else { pkg.join("bin").join(crate::sys::exe_name("borne")) })
}

/// The installed package's path, remembered when an update is applied (it may have been renamed,
/// "Borne 2.app": the running core now lives in .borne-previous and cannot tell).
static INSTALLED_AT: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

fn package_dir_after_swap() -> Option<PathBuf> {
    if let Some(p) = INSTALLED_AT.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return Some(p);
    }
    // current_exe() may now point into .borne-previous: rebuild the original path.
    let exe = std::env::current_exe().ok()?;
    let exe = exe.canonicalize().unwrap_or(exe);
    let mut p = exe.parent()?.to_path_buf();
    if p.file_name()? == "MacOS" {
        p = p.parent()?.parent()?.to_path_buf();
    } else {
        p = p.parent()?.to_path_buf();
    }
    let parent = p.parent()?;
    let name = if p.file_name()? == ".borne-previous" {
        if cfg!(target_os = "macos") {
            "Borne.app".to_string()
        } else {
            "Borne".to_string()
        }
    } else {
        p.file_name()?.to_string_lossy().into_owned()
    };
    Some(parent.join(name))
}

/// Replaces this process with the new core, keeping the arguments: Unix, by exec; Windows, a copy
/// of the new core (outside the folders it swaps) waits for this one to quit, swaps them and starts
/// the new Borne.
pub fn exec_new_core() -> ! {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Windows keeps a running program's file: the background process ends too (the new Borne
    // starts it again).
    #[cfg(windows)]
    crate::background::stop(&crate::paths::Paths::from_env());
    #[cfg(windows)]
    if let Some([pkg, new_pkg, previous, staging]) = PENDING_SWAP.lock().unwrap_or_else(|e| e.into_inner()).take() {
        // The helper lives in a private folder of a random name: %TEMP% is shared, and anything
        // waiting there could be swapped for another program before it runs — it runs with this
        // user's rights and moves folders around.
        let dir = std::env::temp_dir().join(format!(
            ".borne-update-{:016x}-{}",
            {
                use rand::RngExt;
                rand::rng().random::<u64>()
            },
            std::process::id()
        ));
        let helper = dir.join(format!("borne-update-{}.exe", std::process::id()));
        let copied = std::fs::create_dir_all(&dir).and_then(|_| std::fs::copy(new_pkg.join("bin/borne.exe"), &helper));
        let started = copied.and_then(|_| {
            std::process::Command::new(&helper)
                .arg("--apply-update")
                .arg(std::process::id().to_string())
                .args([&pkg, &new_pkg, &previous, &staging])
                .args(&args)
                .spawn()
        });
        match started {
            Ok(_) => std::process::exit(0),
            Err(e) => crate::logfile::write("update", &format!("cannot start the update: {e}")),
        }
        std::process::exit(1);
    }
    let exe = restart_exe().unwrap_or_else(|| PathBuf::from("borne"));
    crate::logfile::write("update", &format!("restarting on {}", exe.display()));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = std::process::Command::new(&exe).args(args).exec();
        crate::logfile::write("update", &format!("cannot restart: {err}"));
    }
    #[cfg(not(unix))]
    if std::process::Command::new(&exe).args(args).spawn().is_ok() {
        std::process::exit(0);
    }
    std::process::exit(1);
}

/// Windows, run from the copy `exec_new_core` made: once the old core has quit (its files are
/// free), the installed folder goes aside and the new one takes its place (put back if that
/// fails: Borne is never left without a package), then Borne starts again.
/// Arguments: `--apply-update <pid> <installed> <new> <aside> <staging> [Borne's own]`.
#[cfg(windows)]
pub fn finish_windows_swap(args: &[String]) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    let Some(i) = args.iter().position(|a| a == "--apply-update") else { return };
    let get = |k: usize| args.get(i + k).map(PathBuf::from);
    let (Some(pid), Some(pkg), Some(new_pkg), Some(previous), Some(staging)) =
        (args.get(i + 1).and_then(|p| p.parse::<u32>().ok()), get(2), get(3), get(4), get(5))
    else {
        return;
    };
    // These four paths are arguments of a process anyone could start: before deleting or moving
    // anything, every one of them must be a plain folder under the same absolute parent (the
    // install folder's parent), named as Borne names them, never the drive's root, never under
    // Windows, and never the folder this very helper lives in.
    let name = |p: &PathBuf| p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
    let home_ok = |h: &PathBuf| {
        h.is_absolute()
            && !h.has_root()
            && !name(h).eq_ignore_ascii_case("Windows")
            && !name(h).eq_ignore_ascii_case("System32")
            && !name(h).eq_ignore_ascii_case("Program Files")
            && !name(h).eq_ignore_ascii_case("ProgramData")
    };
    let plain = |p: &PathBuf, home: &PathBuf| p.parent().is_some_and(|ph| ph == home) && !name(p).is_empty() && !name(p).starts_with('.');
    let home = pkg.parent().cloned();
    let swap_ok = home.as_ref().is_some_and(|h|
        home_ok(h)
            && plain(&pkg, h)
            && plain(&new_pkg, h)
            && name(&previous) == ".borne-previous"
            && previous.parent().is_some_and(|ph| ph == h)
            && name(&staging).starts_with(".borne-update-")
            && staging.parent().is_some_and(|ph| ph == h)
    );
    let helper_home = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf()));
    if !swap_ok || helper_home.as_ref().is_some_and(|h| h == &home) {
        return;
    }
    // The old core's process: one that exists is enough (OpenProcess fails otherwise), but never
    // zero and never this helper itself.
    if pid == 0 || pid == std::process::id() {
        return;
    }
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, 20_000);
            CloseHandle(h);
        }
    }
    let _ = std::fs::remove_dir_all(&previous);
    // An antivirus or the indexer may hold a file a moment longer: a few tries.
    for _ in 0..40 {
        if std::fs::rename(&pkg, &previous).is_ok() {
            if std::fs::rename(&new_pkg, &pkg).is_err() {
                let _ = std::fs::rename(&previous, &pkg);
            }
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let _ = std::fs::remove_dir_all(&staging);
    let rest = args.get(i + 6..).unwrap_or(&[]);
    let _ = std::process::Command::new(pkg.join("bin/borne.exe")).args(rest).spawn();
    // The helper's own folder goes with it (best effort: a running image may not delete right away).
    if let Some(home) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        let _ = std::fs::remove_dir_all(home);
    }
}

/// Checks at startup, then every 6 hours, when automatic checks are on.
pub fn start(app: &Shared) {
    if unsupported_reason().is_some() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(20));
        if auto_check(&app)
            && !crate::emulators::playing()
            && matches!(get_state().state.as_str(), "idle" | "uptodate" | "error" | "available")
        {
            check(&app, false);
        }
        std::thread::sleep(Duration::from_secs(6 * 3600));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifests_are_checked_with_the_release_key() {
        use ed25519_dalek::Signer;
        let k = ed25519_dalek::SigningKey::from_bytes(&[7u8; 32]);
        let pubkey: String = k.verifying_key().to_bytes().iter().map(|b| format!("{b:02x}")).collect();
        let inner = br#"{"build":12,"version":"1.0"}"#;
        let sig: String = k.sign(inner).to_bytes().iter().map(|b| format!("{b:02x}")).collect();
        let signed = format!(r#"{{"signature":"{sig}",{}"#, std::str::from_utf8(&inner[1..]).unwrap());
        assert!(verify_manifest(signed.as_bytes(), &pubkey).is_ok());
        // Changed after signing, unsigned, or no key in this build: all refused (fail closed).
        assert!(verify_manifest(signed.replace("12", "13").as_bytes(), &pubkey).is_err());
        assert!(verify_manifest(inner, &pubkey).is_err());
        assert!(verify_manifest(inner, "").is_err());
        // Still read as a manifest by older builds (the extra key is ignored).
        assert_eq!(serde_json::from_str::<serde_json::Value>(&signed).unwrap()["build"], 12);
    }

    fn manifest(build: u64) -> Manifest {
        Manifest {
            version: format!("0.0.{build}"),
            build,
            channel: String::new(),
            commit: String::new(),
            date: String::new(),
            notes: String::new(),
            assets: Default::default(),
        }
    }

    /// A manifest older than the channel's record is a replay or a downgrade, refused whatever
    /// the interface asked; the installed build itself is a reinstall, which stays allowed.
    #[test]
    fn a_replay_or_downgrade_is_refused_and_the_record_persists() {
        let db = crate::db::Db::memory();
        // Installed from the stable channel at 100: 101 is an update, and its build is recorded.
        assert_eq!(gate(&db, "stable", 100, "stable", &manifest(101)), Ok(Verdict::Update));
        assert_eq!(db.setting(&max_build_key("stable")).unwrap(), "101");
        // 90 is older than the record: refused, and `force` — which never reaches the gate —
        // changes nothing.
        let refused = gate(&db, "stable", 101, "stable", &manifest(90)).unwrap_err();
        assert!(refused.contains("replay or a downgrade"), "{refused}");
        // The installed build itself: a reinstall, which the interface offers on purpose.
        assert_eq!(gate(&db, "stable", 101, "stable", &manifest(101)), Ok(Verdict::Reinstall));
        // Nothing older than the record gets through, at any build number below it.
        assert!(gate(&db, "stable", 101, "stable", &manifest(1)).is_err());
    }

    /// The record is a setting: a Borne restarted on the same database still refuses the old
    /// manifest the in-memory record of the previous one would have forgotten.
    #[test]
    fn the_record_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("borne.db");
        {
            let db = crate::db::Db::open(&path).unwrap();
            gate(&db, "stable", 100, "stable", &manifest(101)).unwrap();
        }
        let db = crate::db::Db::open(&path).unwrap();
        assert!(gate(&db, "stable", 101, "stable", &manifest(95)).is_err());
        assert_eq!(gate(&db, "stable", 101, "stable", &manifest(101)), Ok(Verdict::Reinstall));
    }

    /// Each channel keeps its own record: moving to another channel is not a downgrade, but a
    /// replay on a channel is, and the installed build's own channel never goes backwards.
    #[test]
    fn channels_keep_their_own_record() {
        let db = crate::db::Db::memory();
        // Installed from dev at 100 through the updater: the channel and the build are recorded.
        db.set_setting("update_installed_channel", "dev");
        remember(&db, "dev", 100);
        assert_eq!(gate(&db, "dev", 100, "dev", &manifest(100)), Ok(Verdict::Reinstall));
        // The user moves to the stable channel, whose latest is 90: a channel change, not a
        // rollback — stable has its own record, empty so far.
        assert_eq!(gate(&db, "stable", 100, "dev", &manifest(90)), Ok(Verdict::ChannelChange));
        assert_eq!(db.setting(&max_build_key("stable")).unwrap(), "90");
        db.set_setting("update_installed_channel", "stable");
        // A replay of an older stable manifest, right after the move: refused.
        assert!(gate(&db, "stable", 90, "stable", &manifest(80)).is_err());
        // And dev never goes backwards, whatever the move was.
        assert!(gate(&db, "dev", 90, "stable", &manifest(95)).is_err());
        assert_eq!(gate(&db, "dev", 95, "stable", &manifest(105)), Ok(Verdict::Update));
    }

    #[test]
    fn parts_and_their_hashes() {
        let root = std::env::temp_dir().join(format!("borne-parts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (core, ui, lib) = if cfg!(target_os = "macos") {
            ("Contents/MacOS/borne", "Contents/Resources/ui/Main.qml", "Contents/Frameworks/QtCore")
        } else if cfg!(windows) {
            ("bin/borne.exe", "ui/Main.qml", "bin/Qt6Core.dll")
        } else {
            ("bin/borne", "ui/Main.qml", "lib/libQt6Core.so.6")
        };
        for (p, body) in [(core, "core"), (ui, "ui"), (lib, "qt")] {
            std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap();
            std::fs::write(root.join(p), body).unwrap();
        }
        assert_eq!(part_of(core), "core");
        assert_eq!(part_of(ui), "ui");
        assert_eq!(part_of(lib), "runtime");
        // Borne's theme module, copied among Qt's QML modules, belongs to the interface.
        let theme = if cfg!(target_os = "macos") { "Contents/Resources/qml/Borne/Theme/Theme.qml" } else { "qml/Borne/Theme/Theme.qml" };
        assert_eq!(part_of(theme), "ui");
        assert_eq!(
            part_of(if cfg!(target_os = "macos") { "Contents/Resources/qml/QtQuick/qmldir" } else { "qml/QtQuick/qmldir" }),
            "runtime"
        );
        let a = tree_hashes(&root).unwrap();
        std::fs::write(root.join(ui), "ui 2").unwrap();
        let b = tree_hashes(&root).unwrap();
        assert_eq!(a["core"], b["core"]);
        assert_eq!(a["runtime"], b["runtime"]);
        assert_ne!(a["ui"], b["ui"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn finds_the_package_whatever_its_name() {
        let root = std::env::temp_dir().join(format!("borne-upd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let core = if cfg!(target_os = "macos") {
            "Borne.app/Contents/MacOS/borne"
        } else if cfg!(windows) {
            "Borne/bin/borne.exe"
        } else {
            "Borne/bin/borne"
        };
        let p = root.join("nested").join(core);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"").unwrap();
        let found = find_package(&root).unwrap();
        assert!(found.ends_with(if cfg!(target_os = "macos") { "Borne.app" } else { "Borne" }));
        assert!(find_package(&root.join("nested").join("missing")).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}
