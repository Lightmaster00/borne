//! RomM API client (tested against RomM 5.4 and 5.5).
//!
//! Authentication: `rmm_…` device token obtained through the pairing flow
//! (/api/auth/device/*), sent as `Authorization: Bearer`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Read;
use std::time::Duration;

/// Scopes requested at pairing. Write access to "assets" will be used
/// for save sync (stage 2).
pub const SCOPES: &[&str] = &[
    "me.read",
    "roms.read",
    "roms.user.read",
    "roms.user.write",
    "platforms.read",
    "assets.read",
    "assets.write",
    "devices.read",
    "devices.write",
    "firmware.read",
    "collections.read",
    // The favourites (mine.rs).
    "collections.write",
];

#[derive(Debug)]
pub enum RommError {
    /// Server unreachable (network, DNS, timeout).
    Offline(String),
    /// Token refused or expired: pairing must be redone.
    Unauthorized,
    /// Unexpected HTTP response.
    Http(u16, String),
    /// Unreadable response.
    Parse(String),
    /// A game file RomM lists but cannot read from its disk (moved or deleted since its scan).
    Missing(String),
}

impl std::fmt::Display for RommError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RommError::Offline(e) => write!(f, "RomM server unreachable ({e})"),
            RommError::Unauthorized => write!(f, "access denied by RomM: pair again"),
            // Not an answer of RomM's (code 0): Borne's own words.
            RommError::Http(0, d) => write!(f, "{d}"),
            RommError::Http(c, d) => write!(f, "RomM answered {c}: {d}"),
            RommError::Parse(e) => write!(f, "unreadable RomM response ({e})"),
            RommError::Missing(name) => write!(f, "RomM cannot find {name} on its disk: scan the library in RomM"),
        }
    }
}

pub type Result<T> = std::result::Result<T, RommError>;

#[derive(Clone)]
pub struct Client {
    pub base: String,
    token: Option<String>,
    api: ureq::Agent,
    /// Catalog pages: RomM can take a long time to serialize a page of a large library.
    list: ureq::Agent,
    dl: ureq::Agent,
}

#[derive(Deserialize, Debug, Clone)]
pub struct DeviceInit {
    pub device_code: String,
    pub user_code: String,
    pub verification_path_complete: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Debug)]
pub enum TokenPoll {
    Pending,
    SlowDown,
    Denied,
    Expired,
    Approved { token: String, device_id: String },
}

#[derive(Deserialize, Debug, Clone, Serialize)]
pub struct RomFile {
    pub id: i64,
    pub file_name: String,
    #[serde(default)]
    pub file_path: String,
    #[serde(default)]
    pub file_size_bytes: i64,
    #[serde(default)]
    pub sha1_hash: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub full_path: String,
    /// For an archive: the files it contains. RomM then computes `sha1_hash` over the content,
    /// not over the archive itself.
    #[serde(default)]
    pub archive_members: Option<Vec<ArchiveMember>>,
    /// Not found on RomM's disk by its last scan.
    #[serde(default)]
    pub missing_from_fs: bool,
}

#[derive(Deserialize, Debug, Clone, Serialize)]
pub struct ArchiveMember {
    pub name: String,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub sha1_hash: Option<String>,
}

impl RomFile {
    pub fn is_archive(&self) -> bool {
        self.archive_members.as_ref().map(|m| !m.is_empty()).unwrap_or(false)
    }
}

#[derive(Deserialize, Debug, Clone)]
pub struct RomDetail {
    pub fs_name: String,
    #[serde(default)]
    pub fs_path: String,
    #[serde(default)]
    pub files: Vec<RomFile>,
}

impl RomDetail {
    /// Files to install: the game and its related content, not manuals or soundtracks.
    pub fn installable_files(&self) -> Vec<&RomFile> {
        self.files.iter().filter(|f| matches!(f.category.as_deref(), None | Some("game") | Some("dlc") | Some("update"))).collect()
    }
}

fn status_error(code: u16, body: &str) -> RommError {
    if code == 401 || code == 403 {
        return RommError::Unauthorized;
    }
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.get("detail").map(|d| d.as_str().map(String::from).unwrap_or_else(|| d.to_string())))
        .unwrap_or_else(|| body.chars().take(200).collect());
    RommError::Http(code, detail)
}

/// How the refusal of a certificate begins.
const NOT_TRUSTED: &str = "the server's HTTPS certificate is not trusted by this system";

fn map_transport(e: ureq::Error) -> RommError {
    let text = e.to_string();
    let lower = text.to_ascii_lowercase();
    if lower.contains("certificate") || lower.contains("unknownissuer") || lower.contains("invalidcertificate") {
        return RommError::Offline(format!("{NOT_TRUSTED}; install its certificate authority or use http ({text})"));
    }
    if matches!(e, ureq::Error::Timeout(_)) {
        return RommError::Offline(format!("the server took too long to answer ({text})"));
    }
    RommError::Offline(text)
}

/// Normalizes the address typed by the user: http by default, no trailing /.
pub fn normalize_url(input: &str) -> std::result::Result<String, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err("empty address".into());
    }
    let (scheme, rest) = match s.split_once("://") {
        Some((sc, r)) if sc.eq_ignore_ascii_case("http") || sc.eq_ignore_ascii_case("https") => (sc.to_ascii_lowercase(), r),
        Some(_) => return Err("only http:// and https:// are accepted".into()),
        None => ("http".to_string(), s),
    };
    let rest = rest.trim_end_matches('/');
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() || rest.contains(char::is_whitespace) {
        return Err("invalid address".into());
    }
    Ok(format!("{scheme}://{rest}"))
}

/// HTTPS trust: the system's certificate store, so a RomM server signed by a home CA installed
/// on the machine (or a corporate proxy's) is accepted like in the browser.
pub fn tls() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build()
}

/// The three kinds of connection to RomM, made once and shared by every client: their pools keep
/// connections (and TLS sessions) open, instead of a handshake per request.
#[derive(Clone)]
struct Agents {
    api: ureq::Agent,
    /// Catalog pages: RomM can take a long time to serialize a page of a large library.
    list: ureq::Agent,
    dl: ureq::Agent,
}

impl Agents {
    fn new(tls: ureq::tls::TlsConfig) -> Self {
        let base = |connect| {
            ureq::Agent::config_builder()
                .http_status_as_error(false)
                .timeout_connect(Some(Duration::from_secs(connect)))
                .user_agent(concat!("Borne/", env!("CARGO_PKG_VERSION")))
                .tls_config(tls.clone())
        };
        Self {
            api: base(5).timeout_global(Some(Duration::from_secs(30))).build().into(),
            list: base(10).timeout_global(Some(Duration::from_secs(180))).build().into(),
            // Long downloads: no global timeout, but bounded connection and first response.
            dl: base(10).timeout_recv_response(Some(Duration::from_secs(30))).build().into(),
        }
    }

    /// Trusting what this computer trusts.
    fn system() -> &'static Self {
        static SYSTEM: std::sync::OnceLock<Agents> = std::sync::OnceLock::new();
        SYSTEM.get_or_init(|| Self::new(tls()))
    }

    fn home() -> Option<Self> {
        HOME.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// The connections to a RomM whose certificate's authority was chosen in Borne: that authority
/// alone is trusted, and for that server alone.
static HOME: std::sync::RwLock<Option<Agents>> = std::sync::RwLock::new(None);

fn set_home(agents: Option<Agents>) {
    *HOME.write().unwrap_or_else(|e| e.into_inner()) = agents;
}

const MAX_CERTIFICATE: u64 = 1 << 20;

/// The connections trusting the certificates of this file (PEM, one or several, or DER).
fn trusting(data: &[u8]) -> std::result::Result<Agents, String> {
    use ureq::tls::{parse_pem, Certificate, PemItem, RootCerts, TlsConfig};
    let mut certs: Vec<Certificate<'static>> = parse_pem(data)
        .filter_map(|item| match item {
            Ok(PemItem::Certificate(c)) => Some(c),
            _ => None,
        })
        .collect();
    // DER: one ASN.1 sequence, its length on two bytes, holding another.
    if certs.is_empty() && data.len() > 128 && data[..2] == [0x30, 0x82] && data[4] == 0x30 {
        certs.push(Certificate::from_der(data).to_owned());
    }
    if certs.is_empty() {
        return Err("this file is not a certificate (.crt, .pem or .cer)".into());
    }
    Ok(Agents::new(TlsConfig::builder().root_certs(RootCerts::from(certs)).build()))
}

fn read_certificate(path: &std::path::Path) -> std::result::Result<Vec<u8>, String> {
    let mut data = vec![];
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_CERTIFICATE).read_to_end(&mut data))
        .map_err(|_| "this file cannot be found".to_string())?;
    Ok(data)
}

/// At start: the certificate chosen before, if any.
pub fn load_certificate(paths: &crate::paths::Paths) {
    if let Ok(agents) = read_certificate(&paths.certificate()).and_then(|d| trusting(&d)) {
        set_home(Some(agents));
    }
}

/// The certificate files a player may have put on this computer: in the home folder and the folders
/// just under it (Downloads, Desktop, whatever their names here), the last ones first.
pub fn certificate_files(home: &std::path::Path) -> Vec<std::path::PathBuf> {
    let entries =
        |d: &std::path::Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).take(5000).collect::<Vec<_>>();
    let here = entries(home);
    let hidden = |p: &std::path::Path| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
    let folders: Vec<_> = here.iter().filter(|p| p.is_dir() && !p.is_symlink() && !hidden(p)).cloned().collect();
    let mut found: Vec<_> = here
        .into_iter()
        .chain(folders.iter().flat_map(|d| entries(d)))
        .filter(|p| p.extension().is_some_and(|e| ["crt", "pem", "cer", "der"].iter().any(|x| e.eq_ignore_ascii_case(x))))
        .filter(|p| p.is_file() && read_certificate(p).is_ok_and(|d| trusting(&d).is_ok()))
        .map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).ok(), p))
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().map(|f| f.1).take(20).collect()
}

/// The server at the address typed (`find`), trusted as this computer does, else with the
/// certificate given, or the one chosen before. The one that worked is kept in Borne's folder.
pub fn connect(
    paths: &crate::paths::Paths,
    typed: &str,
    certificate: Option<&std::path::Path>,
) -> std::result::Result<(String, String), String> {
    let refused = |r: &Result<(String, String)>| matches!(r, Err(RommError::Offline(e)) if e.contains(NOT_TRUSTED));
    let first = find(typed, Agents::system());
    if !refused(&first) {
        if first.is_ok() {
            set_home(None);
            let _ = std::fs::remove_file(paths.certificate());
        }
        return first.map_err(|e| e.to_string());
    }
    let Some(file) = certificate else {
        return match Agents::home().map(|a| find(typed, &a)) {
            Some(Ok(found)) => Ok(found),
            _ => first.map_err(|e| e.to_string()),
        };
    };
    let data = read_certificate(file)?;
    let agents = trusting(&data)?;
    let found = find(typed, &agents);
    if refused(&found) {
        return Err("this certificate is not the one of the server's authority".into());
    }
    let found = found.map_err(|e| e.to_string())?;
    crate::paths::write_atomic(paths.certificate(), &data).map_err(|e| e.to_string())?;
    set_home(Some(agents));
    Ok(found)
}

/// The RomM server at the address typed: the address to keep, and its version. A server behind a proxy
/// (Caddy, Nginx…) often sends http to https: only questions follow such an answer, neither the
/// pairing nor the profile's token do, so the address kept is the one it leads to. Typed without
/// http:// or https://, both are tried.
fn find(typed: &str, agents: &Agents) -> Result<(String, String)> {
    let url = normalize_url(typed).map_err(RommError::Parse)?;
    // An http address typed for a machine that is not this one's network: https is tried first,
    // so a server that could speak it never has to send the pairing questions in the clear. A
    // local address (a home server on the LAN) keeps http: there, https would only add trouble.
    if let Some(secure) = https_first(&url) {
        let found = Client::with(&secure, None, agents.clone()).heartbeat_at();
        if found.is_ok() || matches!(&found, Err(RommError::Offline(e)) if e.contains(NOT_TRUSTED)) {
            return found;
        }
    }
    let first = Client::with(&url, None, agents.clone()).heartbeat_at();
    if typed.contains("://") || first.is_ok() {
        return first;
    }
    let secure = Client::with(&url.replacen("http://", "https://", 1), None, agents.clone()).heartbeat_at();
    match secure {
        // Its certificate is what is wrong: worth more than http's "connection refused".
        Err(RommError::Offline(e)) if e.contains(NOT_TRUSTED) => Err(RommError::Offline(e)),
        Err(_) => first,
        found => found,
    }
}

/// The https address of an http one, for a host that is not local (None for http already, or for
/// a local address: 127./10./192.168./172.16-31., ::1, fd00::/8, .local, localhost, the link-local
/// 169.254.).
fn https_first(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://")?;
    let host_port = rest.split('/').next().unwrap_or("");
    let host = host_port.rsplit_once('@').map(|(_, h)| h).unwrap_or(host_port);
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let host = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
    let local = host == "localhost" || host.ends_with(".local") || host.parse::<std::net::IpAddr>().is_ok_and(|a| match a {
        std::net::IpAddr::V4(v) => v.is_loopback() || v.is_private() || v.is_link_local(),
        std::net::IpAddr::V6(v) => v.is_loopback() || v.is_unique_local() || v.is_unicast_link_local(),
    });
    (!local).then(|| url.replacen("http://", "https://", 1))
}

/// Whether the kept address is http for a machine that is not local: the interface warns of it
/// (the pairing questions, the token, would go in the clear over that network).
pub fn plaintext_warning(url: &str) -> bool {
    https_first(url).is_some()
}

/// A transfer read with patience, not without end: a connection gone without a word (the Wi-Fi
/// lost, the computer or the server asleep) would leave its reader waiting for days. Nothing
/// received for `QUIET`: an error.
pub struct Steady {
    parts: std::sync::mpsc::Receiver<std::io::Result<Vec<u8>>>,
    part: Vec<u8>,
    at: usize,
    over: Option<std::io::Result<()>>,
    waited: Duration,
}

const QUIET: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 30 });

impl Steady {
    fn new(mut from: impl Read + Send + 'static) -> Self {
        // A few parts ahead, no more: a reader that slows down slows the server.
        let (send, parts) = std::sync::mpsc::sync_channel(4);
        std::thread::spawn(move || loop {
            let mut part = vec![0; 256 * 1024];
            let read = match from.read(&mut part) {
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                r => r.map(|n| {
                    part.truncate(n);
                    part
                }),
            };
            let last = read.as_ref().map_or(true, |p| p.is_empty());
            if send.send(read).is_err() || last {
                return;
            }
        });
        Self { parts, part: vec![], at: 0, over: None, waited: Duration::ZERO }
    }

    /// Waits for something to read (data, the end or an error), at most this long.
    pub fn ready(&mut self, wait: Duration) -> bool {
        use std::sync::mpsc::RecvTimeoutError;
        if self.at < self.part.len() || self.over.is_some() {
            return true;
        }
        match self.parts.recv_timeout(wait) {
            Ok(Ok(p)) if p.is_empty() => self.over = Some(Ok(())),
            Ok(Ok(p)) => (self.part, self.at, self.waited) = (p, 0, Duration::ZERO),
            Ok(Err(e)) => self.over = Some(Err(e)),
            Err(RecvTimeoutError::Disconnected) => self.over = Some(Err(std::io::Error::other("the transfer stopped"))),
            // Only time spent waiting here counts: what the reader does between two parts is not the
            // server's silence.
            Err(RecvTimeoutError::Timeout) => {
                self.waited += wait;
                if self.waited < QUIET {
                    return false;
                }
                let e = format!("nothing received for {} seconds", QUIET.as_secs());
                self.over = Some(Err(std::io::Error::new(std::io::ErrorKind::TimedOut, e)));
            }
        }
        true
    }
}

impl Read for Steady {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        while !self.ready(Duration::from_millis(250)) {}
        if self.at < self.part.len() {
            let n = (self.part.len() - self.at).min(out.len());
            out[..n].copy_from_slice(&self.part[self.at..self.at + n]);
            self.at += n;
            return Ok(n);
        }
        match &self.over {
            Some(Err(e)) => Err(std::io::Error::new(e.kind(), e.to_string())),
            _ => Ok(0),
        }
    }
}

impl Client {
    pub fn new(base: &str, token: Option<String>) -> Self {
        Self::with(base, token, Agents::home().unwrap_or_else(|| Agents::system().clone()))
    }

    fn with(base: &str, token: Option<String>, agents: Agents) -> Self {
        let Agents { api, list, dl } = agents;
        Self { base: base.trim_end_matches('/').to_string(), token, api, list, dl }
    }

    /// A path from the server (a cover, a screenshot) as a full address, and whether it is on
    /// this server: the token is only ever sent there, never to a picture host (IGDB, …).
    fn resolve(&self, path: &str) -> Result<(String, bool)> {
        if path.starts_with("http://") || path.starts_with("https://") {
            let own = path.strip_prefix(self.base.as_str()).map(|r| r.is_empty() || r.starts_with('/')).unwrap_or(false);
            return Ok((path.to_string(), own));
        }
        // A relative path joined to the base must stay on the same host: "@evil/x" or
        // "//evil/x" glued to it would name another one.
        if path.starts_with("//") || path.contains("://") {
            return Err(RommError::Http(0, format!("refused address: {path}")));
        }
        let sep = if path.starts_with('/') { "" } else { "/" };
        Ok((format!("{}{sep}{}", self.base, path), true))
    }

    fn auth(&self) -> Option<String> {
        self.token.as_ref().map(|t| format!("Bearer {t}"))
    }

    fn get_json(&self, path: &str) -> Result<Value> {
        self.get_json_with(&self.api, path)
    }

    fn get_json_with(&self, agent: &ureq::Agent, path: &str) -> Result<Value> {
        let mut req = agent.get(format!("{}{}", self.base, path));
        if let Some(a) = self.auth() {
            req = req.header("Authorization", a);
        }
        let mut resp = req.call().map_err(map_transport)?;
        let code = resp.status().as_u16();
        let body = resp.body_mut().with_config().limit(200 * 1024 * 1024).read_to_string().map_err(|e| RommError::Parse(e.to_string()))?;
        if !(200..300).contains(&code) {
            return Err(status_error(code, &body));
        }
        serde_json::from_str(&body).map_err(|e| RommError::Parse(e.to_string()))
    }

    fn post_json(&self, path: &str, body: &Value) -> Result<(u16, Value)> {
        let mut req = self.api.post(format!("{}{}", self.base, path));
        if let Some(a) = self.auth() {
            req = req.header("Authorization", a);
        }
        let mut resp = req.send_json(body).map_err(map_transport)?;
        let code = resp.status().as_u16();
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        let v = serde_json::from_str(&text).unwrap_or(Value::Null);
        Ok((code, v))
    }

    /// Checks that a RomM server answers and returns its version.
    pub fn heartbeat(&self) -> Result<String> {
        self.heartbeat_at().map(|(_, version)| version)
    }

    /// The same, with the address that answered: this one, or the one it leads to.
    fn heartbeat_at(&self) -> Result<(String, String)> {
        use ureq::ResponseExt;
        const PATH: &str = "/api/heartbeat";
        let mut resp = self.api.get(format!("{}{PATH}", self.base)).call().map_err(map_transport)?;
        let code = resp.status().as_u16();
        let at = resp.get_uri().to_string();
        let body = resp.body_mut().with_config().limit(1 << 20).read_to_string().map_err(|e| RommError::Parse(e.to_string()))?;
        if !(200..300).contains(&code) {
            return Err(status_error(code, &body));
        }
        let v: Value = serde_json::from_str(&body).map_err(|e| RommError::Parse(e.to_string()))?;
        let version = v
            .pointer("/SYSTEM/VERSION")
            .and_then(|x| x.as_str())
            .ok_or_else(|| RommError::Parse("this server does not look like RomM".into()))?;
        // Never from https to http.
        let base = at
            .strip_suffix(PATH)
            .filter(|b| b.starts_with("https://") || !self.base.starts_with("https://"))
            .map_or_else(|| self.base.clone(), String::from);
        Ok((base, version.to_string()))
    }

    // ---------- pairing ----------
    pub fn device_init(&self, identifier: &str, name: &str) -> Result<DeviceInit> {
        self.device_init_with(identifier, name, SCOPES)
    }

    pub fn device_init_with(&self, identifier: &str, name: &str, scopes: &[&str]) -> Result<DeviceInit> {
        let body = serde_json::json!({
            "client_device_identifier": identifier,
            "name": name,
            "client": "borne",
            "platform": std::env::consts::OS,
            "client_version": env!("CARGO_PKG_VERSION"),
            "requested_scopes": scopes,
        });
        let (code, v) = self.post_json("/api/auth/device/init", &body)?;
        if code == 404 {
            return Err(RommError::Http(404, "this RomM version does not support device pairing".into()));
        }
        if !(200..300).contains(&code) {
            return Err(status_error(code, &v.to_string()));
        }
        serde_json::from_value(v).map_err(|e| RommError::Parse(e.to_string()))
    }

    pub fn device_poll(&self, device_code: &str) -> Result<TokenPoll> {
        let (code, v) = self.post_json("/api/auth/device/token", &serde_json::json!({ "device_code": device_code }))?;
        if (200..300).contains(&code) {
            let token = v["access_token"].as_str().unwrap_or_default().to_string();
            let device_id = v["device_id"].as_str().unwrap_or_default().to_string();
            if token.is_empty() {
                return Err(RommError::Parse("missing token".into()));
            }
            return Ok(TokenPoll::Approved { token, device_id });
        }
        Ok(match v["detail"].as_str().unwrap_or("") {
            "authorization_pending" => TokenPoll::Pending,
            "slow_down" => TokenPoll::SlowDown,
            "access_denied" => TokenPoll::Denied,
            "expired_token" => TokenPoll::Expired,
            other if code == 429 => {
                let _ = other;
                TokenPoll::SlowDown
            }
            other => return Err(RommError::Http(code, other.to_string())),
        })
    }

    /// Approves a pairing code with the account's own name and password (HTTP Basic), as the
    /// user would in RomM's web page. Ok(false): the scopes asked exceed the account's role.
    pub fn device_approve(&self, user_code: &str, username: &str, password: &str, scopes: &[&str], device_name: &str) -> Result<bool> {
        let basic = format!("Basic {}", base64(&format!("{username}:{password}")));
        let body = serde_json::json!({ "user_code": user_code, "approved_scopes": scopes, "device_name": device_name });
        let mut resp = self
            .api
            .post(format!("{}/api/auth/device/approve", self.base))
            .header("Authorization", basic)
            .send_json(&body)
            .map_err(map_transport)?;
        let code = resp.status().as_u16();
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        if (200..300).contains(&code) {
            return Ok(true);
        }
        if code == 401 || code == 403 && !text.contains("exceed") {
            return Err(RommError::Unauthorized);
        }
        if text.contains("exceed") {
            return Ok(false);
        }
        Err(status_error(code, &text))
    }

    /// The server's accounts (needs an administrator's token): id, name, role.
    pub fn users(&self) -> Result<Vec<Value>> {
        let v = self.get_json("/api/users")?;
        Ok(v.as_array().cloned().unwrap_or_default())
    }

    /// The account as RomM describes it (RetroAchievements: `ra_username`, `ra_progression`).
    pub fn me_json(&self) -> Result<Value> {
        self.get_json("/api/users/me")
    }

    pub fn me(&self) -> Result<(i64, String)> {
        let v = self.get_json("/api/users/me")?;
        Ok((v["id"].as_i64().unwrap_or(0), v["username"].as_str().unwrap_or("").to_string()))
    }

    // ---------- catalog ----------
    pub fn platforms(&self) -> Result<Vec<Value>> {
        match self.get_json("/api/platforms")? {
            Value::Array(a) => Ok(a),
            other => Err(RommError::Parse(format!("expected a list of platforms, got {}", other))),
        }
    }

    /// The account's collections on RomM (its own and the public ones), then its smart ones:
    /// (key, name, rom ids). A RomM without smart collections: only the others.
    pub fn collections(&self) -> Result<Vec<(String, String, Vec<i64>)>> {
        let read = |v: &Value, prefix: &str| -> Option<(String, String, Vec<i64>)> {
            // The favourites are Borne's own collection (mine.rs).
            if v["is_favorite"] == true {
                return None;
            }
            let id = v["id"].as_i64().map(|i| i.to_string()).or_else(|| v["id"].as_str().map(String::from))?;
            let name = v["name"].as_str()?.trim().to_string();
            let roms: Vec<i64> = v["rom_ids"].as_array()?.iter().filter_map(Value::as_i64).collect();
            (!name.is_empty()).then(|| (format!("{prefix}{id}"), name, roms))
        };
        let mut out: Vec<_> = match self.get_json("/api/collections")? {
            Value::Array(a) => a.iter().filter_map(|v| read(v, "c")).collect(),
            other => return Err(RommError::Parse(format!("expected a list of collections, got {other}"))),
        };
        if let Ok(Value::Array(a)) = self.get_json("/api/collections/smart") {
            out.extend(a.iter().filter_map(|v| read(v, "s")));
        }
        Ok(out)
    }

    /// What the player said of their games (`rom_user`: status, playing, to play), for the games
    /// they said something of.
    pub fn rom_users(&self) -> Result<Vec<Value>> {
        let said: String = ["now_playing", "backlogged", "incomplete", "finished", "completed_100", "retired", "never_playing"]
            .iter()
            .map(|s| format!("&statuses={s}"))
            .collect();
        let mut out = vec![];
        let mut offset = 0;
        loop {
            let v = self.get_json_with(&self.list, &format!("/api/roms?limit=250&offset={offset}{said}"))?;
            let (items, total) = parse_roms_page(v, offset, 250)?;
            offset += items.len();
            let done = items.is_empty() || offset >= total;
            out.extend(items.into_iter().map(|mut r| {
                let mut u = r["rom_user"].take();
                u["rom_id"] = r["id"].clone();
                u
            }));
            if done {
                return Ok(out);
            }
        }
    }

    pub fn set_rom_user(&self, rom_id: i64, fields: &Value) -> Result<()> {
        let req = self.api.put(format!("{}/api/roms/{rom_id}/props", self.base));
        self.send_change(req, fields)
    }

    /// The account's favourites: the collection's id and its games. None: it has none yet.
    pub fn favourites(&self) -> Result<Option<(i64, Vec<i64>)>> {
        let me = self.me()?.0;
        let v = self.get_json("/api/collections")?;
        let list = v.as_array().ok_or_else(|| RommError::Parse("expected a list of collections".into()))?;
        Ok(list.iter().find(|c| c["is_favorite"] == true && c["user_id"].as_i64() == Some(me)).and_then(|c| {
            Some((c["id"].as_i64()?, c["rom_ids"].as_array().map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default()))
        }))
    }

    /// Creates it, as RomM's own page does at the first favourite.
    pub fn create_favourites(&self) -> Result<i64> {
        let mut req = self.api.post(format!("{}/api/collections?is_favorite=true", self.base));
        if let Some(a) = self.auth() {
            req = req.header("Authorization", a);
        }
        let mut resp = req.send_form([("name", "Favorites")]).map_err(map_transport)?;
        let code = resp.status().as_u16();
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        if !(200..300).contains(&code) {
            return Err(status_error(code, &text));
        }
        let v: Value = serde_json::from_str(&text).map_err(|e| RommError::Parse(e.to_string()))?;
        v["id"].as_i64().ok_or_else(|| RommError::Parse("a collection without an id".into()))
    }

    /// Adds games to a collection, or takes them out.
    pub fn change_collection(&self, id: i64, roms: &[i64], add: bool) -> Result<()> {
        let url = format!("{}/api/collections/{id}/roms", self.base);
        let body = serde_json::json!({ "rom_ids": roms });
        if add {
            self.send_change(self.api.post(url), &body)
        } else {
            self.send_change(self.api.delete(url).force_send_body(), &body)
        }
    }

    fn send_change(&self, mut req: ureq::RequestBuilder<ureq::typestate::WithBody>, body: &Value) -> Result<()> {
        if let Some(a) = self.auth() {
            req = req.header("Authorization", a);
        }
        let mut resp = req.send_json(body).map_err(map_transport)?;
        let code = resp.status().as_u16();
        if !(200..300).contains(&code) {
            return Err(status_error(code, &resp.body_mut().read_to_string().unwrap_or_default()));
        }
        Ok(())
    }

    /// The firmware (BIOS, keys…) RomM keeps for a platform.
    pub fn firmware(&self, platform_id: i64) -> Result<Vec<Value>> {
        match self.get_json(&format!("/api/firmware?platform_id={platform_id}"))? {
            Value::Array(a) => Ok(a),
            other => Err(RommError::Parse(format!("expected a list of firmware, got {other}"))),
        }
    }

    /// The games the account played last, on any device: (rom id, when), the last first.
    pub fn recently_played(&self, limit: usize) -> Result<Vec<(i64, i64)>> {
        let path = format!("/api/roms?limit={limit}&offset=0&order_by=last_played&order_dir=desc&last_played=true");
        let (items, _) = parse_roms_page(self.get_json_with(&self.list, &path)?, 0, limit)?;
        Ok(items
            .iter()
            .filter_map(|r| Some((r["id"].as_i64()?, crate::savesync::parse_time(r["rom_user"]["last_played"].as_str()?))))
            .filter(|(_, t)| *t > 0)
            .collect())
    }

    /// The account's devices: id -> name.
    pub fn device_names(&self) -> Result<std::collections::HashMap<String, String>> {
        let v = self.get_json("/api/devices")?;
        Ok(v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| Some((d["id"].as_str()?.to_string(), d["name"].as_str()?.to_string())))
            .collect())
    }

    /// The profile's saves ("saves") or save states ("states") of a game on RomM.
    pub fn assets(&self, kind: &str, rom_id: i64) -> Result<Vec<Value>> {
        self.assets_for(kind, rom_id, None)
    }

    /// A game's saves or states; with this device's id (RomM's Device Sync, saves only), each save
    /// says which devices have its current version (`device_syncs`).
    pub fn assets_for(&self, kind: &str, rom_id: i64, device: Option<&str>) -> Result<Vec<Value>> {
        let dev = device.map(|d| format!("&device_id={}", percent_encode(d))).unwrap_or_default();
        match self.get_json(&format!("/api/{kind}?rom_id={rom_id}{dev}"))? {
            Value::Array(a) => Ok(a),
            other => Err(RommError::Parse(format!("expected a list of saves, got {other}"))),
        }
    }

    /// Sends a save or a state to RomM (multipart), replacing the one of the same name. With this
    /// device's id and without `overwrite`, RomM refuses (409) a save changed by another device
    /// since this one last had it: Device Sync's conflict.
    #[allow(clippy::too_many_arguments)]
    pub fn upload_asset_as(
        &self,
        kind: &str,
        rom_id: i64,
        emulator: &str,
        file_name: &str,
        data: &[u8],
        device: Option<&str>,
        overwrite: bool,
        picture: Option<&[u8]>,
    ) -> Result<Value> {
        let field = if kind == "states" { "stateFile" } else { "saveFile" };
        let dev = device.map(|d| format!("&device_id={}", percent_encode(d))).unwrap_or_default();
        let url = format!("/api/{kind}?rom_id={rom_id}&emulator={}&overwrite={overwrite}{dev}", percent_encode(emulator));
        let picture_name = format!("{file_name}.png");
        let mut parts = vec![(field, file_name, "application/octet-stream", data)];
        parts.extend(picture.map(|p| ("screenshotFile", picture_name.as_str(), "image/png", p)));
        self.post_files(&url, &parts)
    }

    /// A screenshot taken in a game, into the account's gallery for it (private until shared from
    /// RomM).
    pub fn upload_screenshot(&self, rom_id: i64, file_name: &str, data: &[u8]) -> Result<Value> {
        let kind = if file_name.to_ascii_lowercase().ends_with(".png") { "image/png" } else { "image/jpeg" };
        self.post_file(&format!("/api/screenshots?rom_id={rom_id}"), "screenshotFile", file_name, kind, data)
    }

    /// Play sessions (RomM 5.4: `POST /api/play-sessions`, 100 at most), for this device.
    /// Returns RomM's answer: how many were created and skipped (already there).
    pub fn play_sessions(&self, device: Option<&str>, sessions: &[Value]) -> Result<Value> {
        let mut body = serde_json::json!({ "sessions": sessions });
        if let Some(d) = device {
            body["device_id"] = serde_json::json!(d);
        }
        let (code, v) = self.post_json("/api/play-sessions", &body)?;
        if !(200..300).contains(&code) {
            return Err(status_error(code, &v.to_string()));
        }
        Ok(v)
    }

    /// One file sent as a form (the upload agent: no short timeout).
    fn post_file(&self, path: &str, field: &str, file_name: &str, content_type: &str, data: &[u8]) -> Result<Value> {
        self.post_files(path, &[(field, file_name, content_type, data)])
    }

    /// Several files in one form: (field, name, type, content).
    fn post_files(&self, path: &str, parts: &[(&str, &str, &str, &[u8])]) -> Result<Value> {
        let boundary = format!("borne{:016x}", rand::random::<u64>());
        let mut body = Vec::with_capacity(parts.iter().map(|p| p.3.len() + 512).sum());
        for (field, file_name, content_type, data) in parts {
            let safe_name: String = file_name.chars().filter(|c| *c != '"' && *c != '\r' && *c != '\n').collect();
            body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{safe_name}\"\r\nContent-Type: {content_type}\r\n\r\n").as_bytes());
            body.extend_from_slice(data);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        let mut req =
            self.dl.post(format!("{}{path}", self.base)).header("Content-Type", &format!("multipart/form-data; boundary={boundary}"));
        if let Some(a) = self.auth() {
            req = req.header("Authorization", a);
        }
        let mut resp = req.send(&body[..]).map_err(map_transport)?;
        let code = resp.status().as_u16();
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        if !(200..300).contains(&code) {
            return Err(status_error(code, &text));
        }
        serde_json::from_str(&text).map_err(|e| RommError::Parse(e.to_string()))
    }

    /// One catalog page. Returns (games, total).
    /// Accepts both shapes RomM has used: a page object `{items, total}` and a bare list.
    pub fn roms_page(&self, offset: usize, limit: usize) -> Result<(Vec<Value>, usize)> {
        let v = self.get_json_with(&self.list, &format!("/api/roms?limit={limit}&offset={offset}&order_by=name&order_dir=asc"))?;
        parse_roms_page(v, offset, limit)
    }

    /// What RomM's library looks like now, cheaply: how many games, and the last one changed
    /// (one game asked for). Equal to the last sync's, nothing changed since.
    /// How many games RomM holds, and how many changed after a time (ISO 8601): a new manual,
    /// cover or summary changes a game. A RomM that does not know the filter counts them all.
    pub fn roms_changed(&self, since: &str) -> Result<(usize, usize)> {
        let all = parse_roms_page(self.get_json_with(&self.list, "/api/roms?limit=1&offset=0")?, 0, 1)?.1;
        let path = format!("/api/roms?limit=1&offset=0&updated_after={since}");
        let changed = parse_roms_page(self.get_json_with(&self.list, &path)?, 0, 1)?.1;
        Ok((all, changed))
    }

    /// A game as RomM describes it, to be read as one of the listing.
    pub fn rom_json(&self, id: i64) -> Result<Value> {
        self.get_json(&format!("/api/roms/{id}"))
    }

    pub fn rom(&self, id: i64) -> Result<RomDetail> {
        let v = self.get_json(&format!("/api/roms/{id}"))?;
        serde_json::from_value(v).map_err(|e| RommError::Parse(e.to_string()))
    }

    /// Downloads a server-relative resource (cover…).
    pub fn fetch_bytes(&self, path: &str, limit: u64) -> Result<Vec<u8>> {
        let (url, own) = self.resolve(path)?;
        let mut req = if own { &self.api } else { &Agents::system().api }.get(encode_url(&url));
        if let Some(a) = self.auth().filter(|_| own) {
            req = req.header("Authorization", a);
        }
        let mut resp = req.call().map_err(map_transport)?;
        let code = resp.status().as_u16();
        if !(200..300).contains(&code) {
            return Err(status_error(code, ""));
        }
        resp.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| RommError::Parse(e.to_string()))
    }

    /// Downloads a server asset (a trailer…) to `dest`, at most `limit` bytes.
    pub fn fetch_to_file(&self, path: &str, dest: &std::path::Path, limit: u64) -> Result<u64> {
        let mut reader = self.fetch_stream(path, limit)?;
        let mut out = std::fs::File::create(dest).map_err(|e| RommError::Parse(e.to_string()))?;
        std::io::copy(&mut reader, &mut out).map_err(|e| match e.kind() {
            std::io::ErrorKind::TimedOut => RommError::Offline(e.to_string()),
            _ => RommError::Parse(e.to_string()),
        })
    }

    /// Downloads a server asset as a reader, at most `limit` bytes: the caller streams it where
    /// it needs it, instead of a copy through a file of its own (a gigabyte of firmware would
    /// otherwise be written to the disk and read back for nothing).
    pub fn fetch_stream(&self, path: &str, limit: u64) -> Result<Steady> {
        let (url, own) = self.resolve(path)?;
        let mut req = if own { &self.dl } else { &Agents::system().dl }.get(encode_url(&url));
        if let Some(a) = self.auth().filter(|_| own) {
            req = req.header("Authorization", a);
        }
        let resp = req.call().map_err(map_transport)?;
        let code = resp.status().as_u16();
        if !(200..300).contains(&code) {
            return Err(status_error(code, ""));
        }
        Ok(Steady::new(resp.into_body().into_with_config().limit(limit).reader()))
    }

    /// Opens a game file stream starting at byte `from` (resume).
    /// Returns (reader, total file size, resume accepted by the server).
    pub fn open_file(&self, file: &RomFile, from: u64) -> Result<(Steady, u64, bool)> {
        let url = format!("{}/api/roms/{}/files/content/{}", self.base, file.id, percent_encode(&file.file_name));
        // A transfer that stalls ends with an error (`Steady`), then resumes. The connection left
        // behind ends too: the whole body is allowed what 64 KB/s would take, ten minutes at least.
        let left = (file.file_size_bytes.max(0) as u64).saturating_sub(from);
        let body_limit = Duration::from_secs((left / (64 * 1024)).max(600));
        let mut req = self.dl.get(url).config().timeout_recv_body(Some(body_limit)).build();
        if let Some(a) = self.auth() {
            req = req.header("Authorization", a);
        }
        if from > 0 {
            req = req.header("Range", format!("bytes={from}-"));
        }
        let mut resp = req.call().map_err(map_transport)?;
        let code = resp.status().as_u16();
        if code == 416 {
            // File already complete locally.
            return Ok((Steady::new(std::io::empty()), from, true));
        }
        if !(200..300).contains(&code) {
            let body = resp.body_mut().with_config().limit(4096).read_to_string().unwrap_or_default();
            // RomM's own "not found" is JSON (the file is not in its list, or not for this account);
            // its web server's is a page: listed, but not on the disk.
            if code == 404 && serde_json::from_str::<Value>(&body).is_err() {
                return Err(RommError::Missing(file.file_name.clone()));
            }
            return Err(status_error(code, &body));
        }
        let resumed = code == 206;
        let total = if resumed {
            resp.headers()
                .get("content-range")
                .and_then(|h| h.to_str().ok())
                .and_then(|s| s.rsplit('/').next())
                .and_then(|s| s.parse().ok())
                .unwrap_or_else(|| file.file_size_bytes.max(0) as u64)
        } else {
            resp.headers()
                .get("content-length")
                .and_then(|h| h.to_str().ok())
                .and_then(|s| s.parse().ok())
                .unwrap_or_else(|| file.file_size_bytes.max(0) as u64)
        };
        let reader = resp.into_body().into_reader();
        Ok((Steady::new(reader), total, resumed))
    }
}

impl Client {
    /// Reads bytes `start..start + len` of a game file (virtual mount). Shorter at the end of the
    /// file.
    pub fn fetch_range(&self, file_id: i64, file_name: &str, start: u64, len: u64) -> Result<Vec<u8>> {
        let url = format!("{}/api/roms/{}/files/content/{}", self.base, file_id, percent_encode(file_name));
        // A range is small: a stalled one fails within two minutes and is asked again.
        let mut req = self
            .dl
            .get(url)
            .config()
            .timeout_recv_body(Some(Duration::from_secs(120)))
            .build()
            .header("Range", format!("bytes={}-{}", start, start + len.max(1) - 1));
        if let Some(a) = self.auth() {
            req = req.header("Authorization", a);
        }
        let mut resp = req.call().map_err(map_transport)?;
        let code = resp.status().as_u16();
        if code == 416 {
            return Ok(vec![]);
        }
        if code == 404 {
            return Err(RommError::Missing(file_name.to_string()));
        }
        if !(200..300).contains(&code) {
            return Err(status_error(code, ""));
        }
        let body = resp.body_mut().with_config().limit(len + 1024).read_to_vec();
        let mut data = body.map_err(|e| RommError::Offline(e.to_string()))?;
        if code == 200 {
            // Server ignored the Range header: keep the requested part.
            let s = (start as usize).min(data.len());
            let e = (start as usize + len as usize).min(data.len());
            data = data[s..e].to_vec();
        }
        Ok(data)
    }
}

pub fn parse_roms_page(v: Value, offset: usize, limit: usize) -> Result<(Vec<Value>, usize)> {
    match v {
        Value::Array(items) => {
            // No total given: a full page means there may be more.
            let total = offset + items.len() + usize::from(items.len() >= limit);
            Ok((items, total))
        }
        Value::Object(mut o) => {
            let items = match o.remove("items") {
                Some(Value::Array(a)) => a,
                _ => return Err(RommError::Parse("game list without items".into())),
            };
            let total = o.get("total").and_then(|t| t.as_u64()).map(|t| t as usize).unwrap_or(offset + items.len());
            Ok((items, total))
        }
        other => Err(RommError::Parse(format!("unexpected game list: {}", other.to_string().chars().take(80).collect::<String>()))),
    }
}

/// Encodes characters not allowed in an already structured URL (RomM returns for instance
/// `…/big.png?ts=2026-11-08 16:15:31`, with a space) without touching the separators.
pub fn encode_url(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~:/?#[]@!$&'()*+,;=%".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A small RomM for the tests: `answer(method, path, body)` gives the status and the content.
#[cfg(test)]
pub fn fake(mut answer: impl FnMut(&str, &str, &[u8]) -> (u16, Vec<u8>) + Send + 'static) -> String {
    use std::io::{BufRead, BufReader, Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for c in l.incoming().flatten() {
            let mut r = BufReader::new(c);
            let (mut first, mut len, mut line) = (String::new(), 0, String::new());
            r.read_line(&mut first).unwrap();
            while r.read_line(&mut line).unwrap() > 2 {
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = n.trim().parse().unwrap();
                }
                line.clear();
            }
            let mut body = vec![0; len];
            r.read_exact(&mut body).unwrap();
            let mut p = first.split(' ');
            let (code, out) = answer(p.next().unwrap(), p.next().unwrap(), &body);
            let _ = write!(r.get_mut(), "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", out.len());
            let _ = r.get_mut().write_all(&out);
        }
    });
    base
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A server that says `len` bytes, sends `sent`, then says nothing (`hang`) or leaves.
    fn stopping(len: usize, sent: &'static [u8], hang: bool) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                std::thread::spawn(move || {
                    let _ = c.read(&mut [0u8; 4096]);
                    let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {len}\r\n\r\n");
                    let _ = c.write_all(sent);
                    if hang {
                        std::thread::sleep(Duration::from_secs(60));
                    }
                });
            }
        });
        base
    }

    /// The network gone in the middle of a save: an error, never half a save taken for a whole one,
    /// nor a wait without end.
    #[test]
    fn a_file_cut_short_is_an_error() {
        let d = tempfile::tempdir().unwrap();
        for hang in [false, true] {
            let c = Client::new(&stopping(100, b"half", hang), Some("t".into()));
            let start = std::time::Instant::now();
            assert!(c.fetch_to_file("/x", &d.path().join("f"), 1000).is_err(), "hang: {hang}");
            assert!(hang || c.fetch_bytes("/x", 1000).is_err());
            assert!(start.elapsed() < Duration::from_secs(20), "hang: {hang}");
        }
    }

    /// A real server with a certificate made at home (the Windows check does it with Caddy): refused,
    /// then trusted with its authority's file (BORNE_TEST_HOME_CERTIFICATE), or, once that file is
    /// added to this computer, by itself. Whatever is typed: its name alone, http or https.
    #[test]
    #[ignore = "needs a server: BORNE_TEST_HOME_SERVER"]
    fn a_home_certificate_is_trusted() {
        let host = std::env::var("BORNE_TEST_HOME_SERVER").unwrap();
        let file = std::env::var_os("BORNE_TEST_HOME_CERTIFICATE").map(std::path::PathBuf::from);
        let good = Ok((format!("https://{host}"), "5.5.2".to_string()));
        for typed in [format!("https://{host}"), format!("http://{host}"), host.clone()] {
            let d = tempfile::tempdir().unwrap();
            let paths = crate::paths::Paths { root: d.path().to_path_buf() };
            if let Some(file) = &file {
                assert!(connect(&paths, &typed, None).unwrap_err().contains(NOT_TRUSTED), "{typed}");
                assert_eq!(connect(&paths, &typed, Some(file)), good, "{typed}");
                assert!(Client::new(&good.as_ref().unwrap().0, None).heartbeat().is_ok(), "used from now on");
                // Kept: read again at the next start, and used when the address is given again.
                set_home(None);
                load_certificate(&paths);
                assert_eq!(connect(&paths, &typed, None), good, "{typed}");
                set_home(None);
            } else {
                assert_eq!(connect(&paths, &typed, None), good, "{typed}");
            }
        }
    }

    #[test]
    fn only_certificates_are_offered() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let put = |name: &str, data: &[u8]| {
            let p = home.join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, data).unwrap();
            p
        };
        let pem = b"-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n";
        let good = put("T\u{e9}l\u{e9}chargements/root.crt", pem);
        put("Downloads/key.pem", b"-----BEGIN PRIVATE KEY-----\nMIIB\n-----END PRIVATE KEY-----\n");
        put("Downloads/notes.crt", b"nothing");
        put("Downloads/root.txt", pem);
        put(".config/hidden.crt", pem);
        put("a/b/deep.crt", pem);
        assert_eq!(certificate_files(home), [good]);
        assert!(trusting(b"0").is_err() && trusting(b"").is_err());
    }

    /// A server that sends http to https (Caddy, Nginx…): the address it leads to is the one kept.
    #[test]
    fn the_address_kept_is_the_one_a_redirect_leads_to() {
        let real = fake(|m, p, b| {
            let ok = m == "POST" && p == "/romm/api/auth/device/init" && !b.is_empty();
            match p {
                "/romm/api/heartbeat" => (200, br#"{"SYSTEM":{"VERSION":"5.5.2"}}"#.to_vec()),
                _ if ok => (
                    201,
                    br#"{"device_code":"d","user_code":"U","verification_path_complete":"/p","expires_in":600,"interval":5}"#.to_vec(),
                ),
                _ => (404, vec![]),
            }
        });
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let first = format!("http://{}", l.local_addr().unwrap());
        let to = real.clone();
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                let mut b = [0u8; 4096];
                let n = c.read(&mut b).unwrap_or(0);
                let path = String::from_utf8_lossy(&b[..n]).split(' ').nth(1).unwrap_or("/").to_string();
                let _ = write!(c, "HTTP/1.1 308 X\r\nLocation: {to}/romm{path}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            }
        });
        let (base, version) = find(&first, Agents::system()).unwrap();
        assert_eq!((base.as_str(), version.as_str()), (format!("{real}/romm").as_str(), "5.5.2"));
        assert!(Client::new(&base, None).device_init("i", "n").is_ok());
        assert!(Client::new(&first, None).device_init("i", "n").is_err(), "what happened before");
    }

    /// A server that answers each request with the next of `answers` (status line, body).
    fn answering(answers: Vec<(&'static str, &'static str)>) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for (status, body) in answers {
                let (mut c, _) = l.accept().unwrap();
                let _ = c.read(&mut [0u8; 4096]);
                let _ = write!(c, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        base
    }

    #[test]
    fn a_file_gone_from_the_disk_is_told_from_one_unknown() {
        let base = answering(vec![("404 Not Found", "<html>404 nginx</html>"), ("404 Not Found", r#"{"detail":"File not found"}"#)]);
        let client = Client::new(&base, None);
        let file: RomFile = serde_json::from_str(r#"{"id":7,"file_name":"Game [0100][v0].nsz"}"#).unwrap();
        assert!(matches!(client.open_file(&file, 0), Err(RommError::Missing(n)) if n == "Game [0100][v0].nsz"));
        assert!(matches!(client.open_file(&file, 0), Err(RommError::Http(404, d)) if d == "File not found"));
    }

    #[test]
    fn roms_page_shapes() {
        let (items, total) = parse_roms_page(serde_json::json!({"items": [{"id": 1}], "total": 9}), 0, 100).unwrap();
        assert_eq!((items.len(), total), (1, 9));
        let (items, total) = parse_roms_page(serde_json::json!([{"id": 1}, {"id": 2}]), 0, 100).unwrap();
        assert_eq!((items.len(), total), (2, 2));
        assert!(parse_roms_page(serde_json::json!({"detail": "x"}), 0, 100).is_err());
    }

    #[test]
    fn the_token_stays_on_the_server() {
        let c = Client::new("http://romm.lan:8080", Some("t".into()));
        assert_eq!(c.resolve("/assets/a.png").unwrap(), ("http://romm.lan:8080/assets/a.png".into(), true));
        assert_eq!(c.resolve("assets/a.png").unwrap(), ("http://romm.lan:8080/assets/a.png".into(), true));
        assert!(c.resolve("http://romm.lan:8080/x").unwrap().1);
        assert!(!c.resolve("http://romm.lan:8080.evil.com/x").unwrap().1);
        assert!(!c.resolve("https://images.igdb.com/x.jpg").unwrap().1);
        assert!(c.resolve("//evil.com/x").is_err());
        assert_eq!(c.resolve("@evil.com/x").unwrap().0, "http://romm.lan:8080/@evil.com/x");
    }

    #[test]
    fn url_normalization() {
        assert_eq!(normalize_url("192.168.1.10:8080/").unwrap(), "http://192.168.1.10:8080");
        assert_eq!(normalize_url(" https://romm.local ").unwrap(), "https://romm.local");
        assert!(normalize_url("").is_err());
        assert!(normalize_url("http://").is_err());
        assert!(normalize_url("ftp://x").is_err());
        assert_eq!(normalize_url("HTTP://Romm.lan/romm/").unwrap(), "http://Romm.lan/romm");
    }

    #[test]
    fn encodes_romm_asset_urls() {
        assert_eq!(encode_url("http://h/assets/x/big.png?ts=2026-11-08 16:15:31"), "http://h/assets/x/big.png?ts=2026-11-08%2016:15:31");
        assert_eq!(encode_url("http://h/a/é.png"), "http://h/a/%C3%A9.png");
    }

    #[test]
    fn encodes_file_names() {
        assert_eq!(percent_encode("Big Test (World).md"), "Big%20Test%20%28World%29.md");
    }
}

/// Standard base64 (for HTTP Basic credentials).
pub fn base64(s: &str) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let b = s.as_bytes();
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod base64_tests {
    #[test]
    fn encodes() {
        assert_eq!(super::base64("light:gamehub-dev"), "bGlnaHQ6Z2FtZWh1Yi1kZXY=");
        assert_eq!(super::base64("a"), "YQ==");
        assert_eq!(super::base64("ab"), "YWI=");
    }
}
