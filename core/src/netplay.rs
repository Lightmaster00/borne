//! Playing together over the network: the transport under the netplay lot. Each profile's Borne is
//! an iroh node — its identity is the Ed25519 key of `friends.rs`, so a friend can dial it by the
//! public key alone (the DHT and the relays find the way, direct when possible). iroh runs on tokio
//! while the core is synchronous: everything here lives on its own runtime thread.
//!
//! Two Borne talk over QUIC streams with small JSON messages (`Msg`): an invitation for a game,
//! the answer, and — once both emulators are up — a tunnel: the guest's emulator connects to
//! 127.0.0.1 where its own Borne listens, and Borne carries that connection over iroh to the host's
//! Borne, which joins it to the port its emulator hosts on. No port is ever opened on either box.
//!
//! A session: the inviter hosts — RetroArch starts with `--host` on its netplay port, and every
//! tunnel request joins it; the acceptor joins — it waits for that port (`Ready`), opens the
//! tunnel, and starts its own copy of the game behind it (`--connect 127.0.0.1`). The two sides
//! agree on the game's file (its SHA-1) and the emulator's version before anything starts; when a
//! game ends however it ended — quit from the Guide menu, crash — the friend is told (`Bye`) and
//! the session closes on both sides.

use crate::state::Shared;
use iroh::{endpoint::presets, Endpoint, SecretKey};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// The protocol's ALPN: connections carrying anything else are refused.
pub const ALPN: &[u8] = b"borne/netplay/1";

/// What two Borne say to each other on their streams.
#[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq, Clone)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Msg {
    /// A asks B to play this game (its file's SHA-1 and the emulator's version, checked by both),
    /// from the profile that invites (`from`, shown over B's interface).
    Invite { game: i64, name: String, sha1: Option<String>, emu: String, from: String },
    /// B answers.
    Accept { game: i64 },
    /// B refuses, with the reason in Borne's words when there is one (a different file or
    /// emulator, remote play off for a child's profile…).
    Decline { game: i64, reason: Option<String> },
    /// The invitation is dropped before an answer (A quit the page).
    Cancel { game: i64 },
    /// Both emulators are up: each side's netplay port, for the tunnel.
    Ready { game: i64, port: u16 },
    /// The guest asks the host to join its emulator's port and carry it over this stream.
    Pipe { game: i64, port: u16 },
    /// A session ends on both sides (quitting from the Guide menu).
    Bye { game: i64 },
    /// "I added you" — the asker's key, so the asked one can accept from its list.
    Friend { peer: String },
    /// "They accepted" — the acceptor's key, completing the friendship on the asker's side.
    FriendOk { peer: String },
}

fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("borne-net")
            .enable_all()
            .build()
            .expect("the netplay runtime")
    })
}

/// The profile's endpoint, made at its first use from its netplay key: the same identity as its
/// friend code, so a friend dials it by the public key alone. The n0 preset brings the relays and
/// the DHT — direct when possible, relayed when not.
pub fn endpoint(app: &Shared, profile: &str) -> Result<Endpoint, String> {
    endpoint_with(app, profile, presets::N0)
}

/// The same, with another preset (the tests run on a machine without DNS: Minimal dials direct).
fn endpoint_with<P: iroh::endpoint::presets::Preset>(app: &Shared, profile: &str, preset: P) -> Result<Endpoint, String> {
    static EPS: Mutex<Option<HashMap<String, Endpoint>>> = Mutex::new(None);
    let mut eps = EPS.lock().unwrap_or_else(|e| e.into_inner());
    let map = eps.get_or_insert_with(HashMap::new);
    if let Some(ep) = map.get(profile) {
        return Ok(ep.clone());
    }
    let seed = crate::friends::secret_seed(app, profile).ok_or("no netplay key for this profile")?;
    let sk = SecretKey::from_bytes(&seed);
    let ep = runtime()
        .block_on(async { Endpoint::builder(preset).secret_key(sk).alpns(vec![ALPN.to_vec()]).bind().await.map_err(|e| e.to_string()) })?;
    map.insert(profile.to_string(), ep.clone());
    Ok(ep)
}

fn encode(msg: &Msg) -> Vec<u8> {
    serde_json::to_vec(msg).unwrap_or_default()
}

fn decode(bytes: &[u8]) -> Option<Msg> {
    serde_json::from_slice(bytes).ok()
}

/// Sends one message on a stream and finishes it: the answer side reads it whole. A tunnel gets
/// its own stream afterwards, so nothing is ever left half-read in a buffer.
async fn send_msg(send: &mut iroh::endpoint::SendStream, msg: &Msg) -> Result<(), String> {
    let bytes = encode(msg);
    send.write_all(&bytes).await.map_err(|e| e.to_string())?;
    send.finish().map_err(|e| e.to_string())?;
    Ok(())
}

/// Reads one message from a stream (its sender finished it). A friend gone silent mid-message
/// ends it after a minute, like every other read here: no wait has no end.
async fn recv_msg(recv: &mut iroh::endpoint::RecvStream) -> Result<Msg, String> {
    let bytes = tokio::time::timeout(std::time::Duration::from_secs(60), recv.read_to_end(MAX_MSG))
        .await
        .map_err(|_| "the friend stopped mid-message")?
        .map_err(|e| e.to_string())?;
    decode(&bytes).ok_or_else(|| "the friend sent something Borne does not speak".to_string())
}

/// The longest message a friend may send: anything larger is not Borne speaking.
const MAX_MSG: usize = 1 << 16;

/// Writes one message at the head of a stream that goes on carrying bytes (a tunnel): its length,
/// then its JSON. The stream is not finished: the tunnel's bytes follow on it.
async fn send_frame(send: &mut iroh::endpoint::SendStream, msg: &Msg) -> Result<(), String> {
    let bytes = encode(msg);
    send.write_all(&(bytes.len() as u32).to_be_bytes()).await.map_err(|e| e.to_string())?;
    send.write_all(&bytes).await.map_err(|e| e.to_string())
}

/// Reads the message at the head of a stream (`send_frame`); what follows stays in the stream.
/// Its length and its bytes are both read with a limit: a stream that never finishes would
/// otherwise hold the tunnel's task forever.
async fn recv_frame(recv: &mut iroh::endpoint::RecvStream) -> Result<Msg, String> {
    let read = async {
        let mut len = [0u8; 4];
        recv.read_exact(&mut len).await.map_err(|e| e.to_string())?;
        let len = u32::from_be_bytes(len) as usize;
        if len > MAX_MSG {
            return Err("the friend sent something Borne does not speak".to_string());
        }
        let mut bytes = vec![0u8; len];
        recv.read_exact(&mut bytes).await.map_err(|e| e.to_string())?;
        Ok(bytes)
    };
    let bytes = tokio::time::timeout(std::time::Duration::from_secs(60), read)
        .await
        .map_err(|_| "the friend stopped mid-message")??;
    decode(&bytes).ok_or_else(|| "the friend sent something Borne does not speak".to_string())
}

/// Who is at the other end: the key its connection proved in the handshake, as a friend code
/// carries it. A message's own words about who sent it are never believed.
fn remote_key(conn: &iroh::endpoint::Connection) -> String {
    crate::friends::key_text(conn.remote_id().as_bytes())
}

/// What an inviter calls itself, shown over the interface: a short name of plain characters.
fn shown_name(from: &str) -> String {
    from.chars().filter(|c| !c.is_control()).take(32).collect::<String>().trim().to_string()
}

/// The peer's public key (base32, as a friend code carries it) as an iroh id.
fn parse_peer(peer: &str) -> Result<iroh::PublicKey, String> {
    let raw = unbase32(peer).ok_or("invalid friend code")?;
    iroh::PublicKey::from_bytes(&raw).map_err(|_| "invalid friend code".to_string())
}

/// base32 of the Crockford alphabet friends.rs uses (no padding, 52 characters for a key).
fn unbase32(s: &str) -> Option<[u8; 32]> {
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let s = s.to_ascii_uppercase();
    if s.len() != 52 {
        return None;
    }
    let mut acc = 0u32;
    let mut bits = 0;
    let mut out = [0u8; 32];
    let mut n = 0;
    for c in s.chars() {
        let v = ALPHABET.iter().position(|a| *a as char == c)? as u32;
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            out[n] = ((acc >> (bits - 8)) & 0xff) as u8;
            n += 1;
            bits -= 8;
        }
    }
    Some(out)
}

/// Carries a TCP connection and an iroh stream both ways: the tunnel's heart. Each direction ends
/// on its own — when one side closes, the other is told (a finished stream, a shut-down socket),
/// so bytes still in flight are never lost to a sudden close.
async fn pipe(mut sock: tokio::net::TcpStream, mut send: iroh::endpoint::SendStream, mut recv: iroh::endpoint::RecvStream) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut up = vec![0u8; 8192];
    let mut down = vec![0u8; 8192];
    let mut sock_done = false;
    let mut iroh_done = false;
    while !(sock_done && iroh_done) {
        tokio::select! {
            r = sock.read(&mut up), if !sock_done => match r {
                Ok(0) | Err(_) => { sock_done = true; let _ = send.finish(); }
                Ok(n) => if send.write_all(&up[..n]).await.is_err() { break },
            },
            r = recv.read(&mut down), if !iroh_done => match r {
                Ok(Some(0)) | Ok(None) | Err(_) => { iroh_done = true; let _ = sock.shutdown().await; }
                Ok(Some(n)) => if sock.write_all(&down[..n]).await.is_err() { break },
            },
        }
    }
}

/// The guest side of the tunnel: a local TCP port; each connection is carried over `conn` to
/// `host_port`, where the host's Borne joins it to its emulator. Returns the local port.
async fn listen_tunnel(conn: iroh::endpoint::Connection, host_port: u16) -> std::io::Result<u16> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    tokio::spawn(async move {
        loop {
            // Each connection waits at most a second before the next accept: the host's iroh
            // connection gone (closed, timed out), the loop ends with it — and the local port
            // stops answering with it, instead of accepting connections that can never be carried.
            let accepted = tokio::select! {
                r = listener.accept() => r,
                // The host's connection gone (closed, timed out): the loop ends with it.
                _ = conn.closed() => break,
            };
            let Ok((sock, _)) = accepted else { break };
            let conn = conn.clone();
            tokio::spawn(async move {
                // One stream per connection: the request at its head, the tunnel's bytes after it
                // — two connections at once can never take each other's stream.
                let (mut send, recv) = match tokio::time::timeout(std::time::Duration::from_secs(30), conn.open_bi()).await {
                    Ok(Ok(s)) => s,
                    _ => return,
                };
                if send_frame(&mut send, &Msg::Pipe { game: 0, port: host_port }).await.is_err() {
                    return;
                }
                pipe(sock, send, recv).await;
            });
        }
    });
    Ok(port)
}

/// The port RetroArch hosts its netplay session on (its own default): the inviter's side.
pub const HOST_PORT: u16 = 55435;

/// What a session needs at its launch, armed before the game starts and taken once by the
/// emulator's command (`launch.rs`): RetroArch hosts on its netplay port — the inviter's side — or
/// joins the tunnel at a local port — the acceptor's. Keyed by the game so that no other start can
/// take it; a game still downloading keeps it until it starts by itself.
#[derive(Clone)]
struct Launch {
    host_port: Option<u16>,
    connect_port: Option<u16>,
    /// The session's password, the same on both sides (derived from their two keys): RetroArch's
    /// host port is open to the whole network otherwise, and only the two friends know it.
    password: Option<String>,
}

static LAUNCH: Mutex<Option<(i64, Launch)>> = Mutex::new(None);

fn arm_launch(game: i64, launch: Launch) {
    *LAUNCH.lock().unwrap_or_else(|e| e.into_inner()) = Some((game, launch));
}

fn drop_launch(game: i64) {
    let mut slot = LAUNCH.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_some_and(|(g, _)| *g == game) {
        *slot = None;
    }
}

/// The netplay flags for `game`'s emulator command, taken once (RetroArch only: its `--host` or
/// `--connect`, per the session this machine is in).
pub fn take_launch(game: i64) -> Vec<String> {
    let mut slot = LAUNCH.lock().unwrap_or_else(|e| e.into_inner());
    if !slot.as_ref().is_some_and(|(g, _)| *g == game) {
        return vec![];
    }
    let (_, launch) = slot.take().expect("just checked");
    match (launch.host_port, launch.connect_port) {
        (Some(port), _) => vec!["--host".into(), "--port".into(), port.to_string()],
        (None, Some(port)) => vec!["--connect".into(), "127.0.0.1".into(), "--port".into(), port.to_string()],
        (None, None) => vec![],
    }
}

/// The settings the session's RetroArch runs with, read before the launch is taken (the config
/// is written before the arguments are built): the session's password on both sides — a stranger
/// reaching the host's port cannot join without it — and no public announce, so the game is never
/// offered in any lobby but this one's.
pub fn launch_config(game: i64) -> Vec<(String, String)> {
    let slot = LAUNCH.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = vec![];
    if let Some((_, launch)) = slot.as_ref().filter(|(g, _)| *g == game) {
        out.push(("netplay_public_announce_enable".to_string(), "false".to_string()));
        if let Some(pw) = launch.password.as_deref() {
            out.push(("netplay_password".to_string(), pw.to_string()));
        }
    }
    out
}

/// The word Borne gives when the two sides do not agree — the same for the file and the version,
/// per the spec: one clear message rather than a technical diff.
pub const MISMATCH: &str = "your friend does not have the same version of this game";

/// Whether the two sides must refuse to play: different files (SHA-1), or different emulator
/// versions. An unknown side (no SHA-1, no version — a program of one's own) is not compared.
pub fn mismatch(own_sha1: Option<&str>, their_sha1: Option<&str>, own_emu: &str, their_emu: &str) -> bool {
    if let (Some(a), Some(b)) = (own_sha1, their_sha1) {
        if a != b {
            return true;
        }
    }
    !own_emu.is_empty() && !their_emu.is_empty() && own_emu != their_emu
}

/// The installed RetroArch's version, when Borne installed it (a program of one's own has none to
/// compare, and an unknown version is not compared).
pub fn retroarch_version(app: &Shared) -> String {
    crate::emuinstall::installed(app, "retroarch").and_then(|v| v["version"].as_str().map(String::from)).unwrap_or_default()
}

/// The RetroArch cores that play over the network: those whose save states libretro calls
/// deterministic (`savestate_features` in its core info files, December 2026), which RetroArch's
/// netplay needs to keep both sides in step. Left out though they are: the handhelds' cores
/// (Gambatte, mGBA, Beetle NeoPop…), one screen and one controller, where a friend could only watch.
const CORES: &[&str] = &[
    "a5200",
    "fbneo",
    "fceumm",
    "gearcoleco",
    "genesis_plus_gx",
    "mame",
    "mednafen_pce_fast",
    "mednafen_psx_hw",
    "mednafen_saturn",
    "mednafen_supergrafx",
    "mesen",
    "nestopia",
    "picodrive",
    "snes9x",
    "stella",
    "virtualjaguar",
];

/// Consoles in hand played by a core of the list all the same.
const HANDHELDS: &[&str] = &["gamegear"];

/// The core a game would play over the network with; None when it cannot be: its console, the
/// emulator chosen for it, or a game known to be for one player.
pub fn core_for(app: &Shared, game: &crate::db::GameRow) -> Option<String> {
    let core = crate::emulators::chosen_for_game(app, &game.platform_slug, &game.group_key)?.core?;
    let extra: Vec<serde_json::Value> = app.db.game_extra(game.rom_id).and_then(|e| serde_json::from_str(&e).ok()).into_iter().collect();
    let most = crate::criteria::of(&extra, game.players.as_deref().unwrap_or(""), "").0;
    can_play(&game.platform_slug, &core, most).then_some(core)
}

/// `most`: the players the game is for, 0 when nobody says.
fn can_play(console: &str, core: &str, most: u64) -> bool {
    CORES.contains(&core) && !HANDHELDS.contains(&console) && most != 1
}

/// What both sides must have alike to play this game: RetroArch's version and the core.
pub fn emulator(app: &Shared, core: &str) -> String {
    match retroarch_version(app) {
        v if v.is_empty() => v,
        v => format!("{v} {core}"),
    }
}

/// Remote play for a profile: always for the others; for a child's, off until its parent turns it
/// on with the parent code (`netplay.<profile id>` = "on").
pub fn remote_play(app: &Shared, profile: &str) -> bool {
    if crate::kids::limits(app, profile).is_none() {
        return true;
    }
    app.db.setting(&format!("netplay.{profile}")).as_deref() == Some("on")
}

/// A child's parent turns remote play on or off: turning it ON for a child asks the parent code
/// (turning it off is always allowed — nothing is gained by forcing it).
pub fn set_remote_play(app: &Shared, profile: &str, on: bool, code: Option<&str>) -> Result<(), String> {
    if on && crate::kids::limits(app, profile).is_some() && !crate::kids::unlocked(app, code) {
        return Err("parent code needed".into());
    }
    let key = format!("netplay.{profile}");
    if on {
        app.db.set_setting(&key, "on");
    } else {
        app.db.delete_setting(&key);
    }
    Ok(())
}

/// The connection of the session being played, so its end can be told to the friend: set when the
/// game runs, gone when it ends however it ended.
static ACTIVE: Mutex<Option<(i64, iroh::endpoint::Connection)>> = Mutex::new(None);

fn set_active(game: i64, conn: iroh::endpoint::Connection) {
    *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = Some((game, conn));
}

/// A game ended (however it ended — quit from the Guide menu, crash): a netplay session goes with
/// it. The friend is told (`Bye`) and the connection closes, its tunnel ending on both sides; the
/// armed launch of that game is dropped too, so nothing carries over to the next start.
pub fn session_ended(game: i64) {
    drop_launch(game);
    let mut slot = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    if !slot.as_ref().is_some_and(|(g, _)| *g == game) {
        return;
    }
    let (_, conn) = slot.take().expect("just checked");
    drop(slot);
    runtime().spawn(async move {
        if let Ok((mut send, _)) = conn.open_bi().await {
            if send_frame(&mut send, &Msg::Bye { game }).await.is_ok() {
                let _ = send.finish();
            }
        }
        conn.close(0u8.into(), b"the session ended");
    });
}

/// Waits for the game to actually run: it may still be downloading, installing or preparing, and
/// then starts by itself (the waiting paths of `play_from`). A save question stops the session:
/// the player answers it on the game's page, and invites again.
async fn wait_running(app: &Shared, game: i64, started: Result<Result<serde_json::Value, String>, tokio::task::JoinError>) -> bool {
    use serde_json::json;
    let fail = |error: String| app.emit(json!({ "type": "netplay", "event": "start_failed", "game": game, "error": error }));
    let s = match started {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            fail(e);
            return false;
        }
        Err(_) => {
            fail("the session could not start".into());
            return false;
        }
    };
    if s["running"] == true {
        return true;
    }
    if s["conflicts"].as_array().is_some_and(|a| !a.is_empty()) {
        fail("answer the saves question first".into());
        return false;
    }
    // Downloading, installing or preparing: it starts by itself once ready — up to half an hour.
    let start = std::time::Instant::now();
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let now = crate::emulators::session();
        if now["running"] == true {
            // Running, but for which game? The one this session was made for, or the invite is
            // accepted over a game the friend never asked for (another window, another invite).
            if now["rom_id"] == json!(game) {
                return true;
            }
            fail("another game started in the meantime".into());
            return false;
        }
        if start.elapsed() > std::time::Duration::from_secs(1800) {
            fail("the game did not start".into());
            return false;
        }
    }
}

/// Carries every tunnel of one session until the connection ends or the friend says goodbye:
/// each stream opens with its request and carries its bytes after it, joined to `port` — the
/// host's emulator, the only port a friend's tunnel ever reaches (the port a request names is not
/// believed: any other would open this machine's own services to the friend).
async fn serve_pipes(conn: iroh::endpoint::Connection, port: u16) {
    loop {
        let Ok((send, mut recv)) = conn.accept_bi().await else { break };
        match recv_frame(&mut recv).await {
            Ok(Msg::Pipe { .. }) => {
                tokio::spawn(async move {
                    // The host's emulator may still be opening its game: the friend's waits.
                    for _ in 0..60 {
                        if let Ok(sock) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await {
                            return pipe(sock, send, recv).await;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    }
                });
            }
            Ok(Msg::Bye { .. }) => break,
            _ => {}
        }
    }
}

/// The password a session runs behind: the same on both sides, derived from their two public keys
/// (each side holds its own key and knows the other's): a stranger reaching the host's netplay
/// port has no way to join, and neither side has to send the password over the wire.
fn session_password(app: &Shared, profile: &str, peer: &str) -> Option<String> {
    let seed = crate::friends::secret_seed(app, profile)?;
    let mine = crate::friends::key_text(SecretKey::from_bytes(&seed).public().as_bytes());
    let (a, b) = if mine.as_str() < peer { (mine, peer.to_string()) } else { (peer.to_string(), mine) };
    let h = crate::emuinstall::sha256_bytes(format!("netplay:{a}{b}").as_bytes());
    Some(h[..16].to_string())
}

/// The inviter's half of an accepted session: it hosts. Its emulator starts on the netplay port
/// (the game may still be downloading — it starts by itself once ready), the friend is told the
/// port (`Ready`), and every tunnel request then joins that port until the session ends.
async fn host_session(app: Shared, conn: iroh::endpoint::Connection, game: i64, profile: String) {
    let password = session_password(&app, &profile, &remote_key(&conn));
    arm_launch(game, Launch { host_port: Some(HOST_PORT), connect_port: None, password });
    // The emulator starts on its own thread: `play` is the interface's one, saves and all.
    let app2 = app.clone();
    let started = tokio::task::spawn_blocking(move || crate::emulators::play(&app2, game)).await;
    if !wait_running(&app, game, started).await {
        drop_launch(game);
        return;
    }
    // The friend's Borne waits for the port on a stream of its own.
    match conn.open_bi().await {
        Ok((mut send, _recv)) => {
            if send_msg(&mut send, &Msg::Ready { game, port: HOST_PORT }).await.is_err() {
                return;
            }
        }
        Err(_) => return,
    }
    set_active(game, conn.clone());
    serve_pipes(conn.clone(), HOST_PORT).await;
    // The friend left, or the connection ended: a session still up goes with it.
    if crate::emulators::playing_rom() == Some(game) {
        crate::emulators::stop();
    }
}

/// The acceptor's half of a session: it joins. The host's port arrives on a stream of its own once
/// its emulator is up (`Ready`); with it Borne opens the tunnel and starts its own copy of the game
/// behind it. When the connection ends — the friend quit, or this machine did — the game goes too.
async fn join_session(app: Shared, conn: iroh::endpoint::Connection, rom_id: i64, profile: String) {
    let password = session_password(&app, &profile, &remote_key(&conn));
    let ready = tokio::time::timeout(std::time::Duration::from_secs(1800), async {
        let (_ask_send, mut ask_recv) = conn.accept_bi().await.map_err(|e| e.to_string())?;
        match recv_msg(&mut ask_recv).await? {
            Msg::Ready { port, .. } => Ok(port),
            _ => Err("the host did not say it was ready".to_string()),
        }
    })
    .await;
    let host_port = match ready {
        Ok(Ok(port)) => port,
        _ => {
            app.emit(
                serde_json::json!({ "type": "netplay", "event": "start_failed", "game": rom_id, "error": "the session did not start" }),
            );
            return;
        }
    };
    let local = match listen_tunnel(conn.clone(), host_port).await {
        Ok(port) => port,
        Err(e) => {
            app.emit(serde_json::json!({ "type": "netplay", "event": "start_failed", "game": rom_id, "error": e.to_string() }));
            return;
        }
    };
    arm_launch(rom_id, Launch { host_port: None, connect_port: Some(local), password });
    let app2 = app.clone();
    let started = tokio::task::spawn_blocking(move || crate::emulators::play(&app2, rom_id)).await;
    if !wait_running(&app, rom_id, started).await {
        drop_launch(rom_id);
        return;
    }
    set_active(rom_id, conn.clone());
    // The connection ends when the session does — on either side: the game goes with it.
    conn.closed().await;
    if crate::emulators::playing_rom() == Some(rom_id) {
        crate::emulators::stop();
    }
}

/// Asking a friend to play: the invitation goes over, their Borne shows it to its player and
/// answers — the answer arrives as an event (`netplay` / `answer`, carrying the game). Accepted,
/// the inviter hosts the session. Listening starts too: a friend may invite us at any time.
pub fn invite(app: &Shared, profile: &str, peer: &str, game: i64, name: String, sha1: Option<String>, emu: String) -> Result<(), String> {
    // The inviter's name travels with the invitation: B's interface says who is asking.
    let from = app.db.profile(profile).map(|p| p.name).unwrap_or_default();
    serve(app, profile)?;
    let ep = endpoint(app, profile)?;
    let target = parse_peer(peer)?;
    let app2 = app.clone();
    let profile = profile.to_string();
    runtime().spawn(async move {
        // Their player may be away: two minutes to answer, then the question is dropped.
        let answer = tokio::time::timeout(std::time::Duration::from_secs(120), async {
            let conn = ep.connect(target, ALPN).await.map_err(|e| e.to_string())?;
            let (mut send, mut recv) = conn.open_bi().await.map_err(|e| e.to_string())?;
            send_msg(&mut send, &Msg::Invite { game, name: name.clone(), sha1, emu, from: from.clone() }).await?;
            match recv_msg(&mut recv).await {
                Ok(Msg::Accept { .. }) => Ok(conn),
                Ok(Msg::Decline { reason, .. }) => Err(reason.unwrap_or_else(|| "declined".into())),
                Ok(_) => Err("the friend sent something Borne does not speak".to_string()),
                Err(e) => Err(e),
            }
        })
        .await;
        match answer {
            Ok(Ok(conn)) => host_session(app2, conn, game, profile.clone()).await,
            Ok(Err(reason)) => {
                app2.emit(serde_json::json!({ "type": "netplay", "event": "answer", "game": game, "accepted": false, "error": reason }))
            }
            Err(_) => app2
                .emit(serde_json::json!({ "type": "netplay", "event": "answer", "game": game, "accepted": false, "error": "no answer" })),
        }
    });
    Ok(())
}

/// The two words making adding reciprocal without any server: "I added you" (the asker to the
/// asked) and "they accepted" (back). Best effort — a friend whose Borne is off hears it when
/// this one asks again (opening its friends page, or listening).
async fn friend_word(app: Shared, profile: String, peer: String, accepted: bool) {
    let Ok(ep) = endpoint(&app, &profile) else { return };
    let Ok(target) = parse_peer(&peer) else { return };
    let Ok(me) = crate::friends::identity(&app, &profile) else { return };
    if let Ok(conn) = ep.connect(target, ALPN).await {
        if let Ok((mut send, _)) = conn.open_bi().await {
            let msg = if accepted { Msg::FriendOk { peer: me } } else { Msg::Friend { peer: me } };
            // The connection closes with this function: only once the word has reached them.
            if send_msg(&mut send, &msg).await.is_ok() {
                let _ = tokio::time::timeout(std::time::Duration::from_secs(20), send.stopped()).await;
            }
        }
    }
}

/// "I added you", sent once the request is on our side (the API's add route).
pub fn friend_added(app: &Shared, profile: &str, peer: &str) {
    runtime().spawn(friend_word(app.clone(), profile.to_string(), peer.to_string(), false));
}

/// "They accepted", sent once the request is answered on our side (the API's accept route).
pub fn friend_accepted(app: &Shared, profile: &str, peer: &str) {
    runtime().spawn(friend_word(app.clone(), profile.to_string(), peer.to_string(), true));
}

/// The requests still waiting are sent again: their Borne may have been off when we asked.
pub fn resend_requests(app: &Shared, profile: &str) {
    for (peer, state) in app.db.friends_of(profile) {
        if state == "out" {
            friend_added(app, profile, &peer);
        }
    }
}

/// An invitation waiting for an answer: its game (the inviter's) and where the answer goes.
type Waiting = (i64, tokio::sync::oneshot::Sender<bool>);

/// The invitations waiting for an answer, each by its own number: two friends inviting at once —
/// even to games that share a number in their libraries — are two questions, never one.
fn pending() -> &'static Mutex<HashMap<u64, Waiting>> {
    static PENDING: OnceLock<Mutex<HashMap<u64, Waiting>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

fn next_invite() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Answers an invitation (the interface's overlay): by its number (`invite`, as the event gave
/// it), else the one waiting for `game` — an older interface knows only the game.
pub fn respond(invite: Option<u64>, game: i64, accept: bool) -> bool {
    let mut waiting = pending().lock().unwrap_or_else(|e| e.into_inner());
    let id = invite.filter(|id| waiting.contains_key(id)).or_else(|| waiting.iter().find(|(_, (g, _))| *g == game).map(|(id, _)| *id));
    match id.and_then(|id| waiting.remove(&id)) {
        Some((_, tx)) => tx.send(accept).is_ok(),
        None => false,
    }
}

/// The friend requests that may wait unanswered at once: past them, a new "I added you" from an
/// unknown key is dropped — a stranger making key after key cannot flood the list.
const MAX_REQUESTS: usize = 20;

/// The host side of a session: connections arriving at the endpoint are answered here — an
/// invitation is shown to the player (event `netplay`), and a tunnel request joins its port.
pub fn serve(app: &Shared, profile: &str) -> Result<(), String> {
    static SERVED: Mutex<Option<Vec<String>>> = Mutex::new(None);
    let mut served = SERVED.lock().unwrap_or_else(|e| e.into_inner());
    let list = served.get_or_insert_with(Vec::new);
    if list.iter().any(|p| p == profile) {
        return Ok(());
    }
    // Noted once it listens: a failure is tried again.
    let ep = endpoint(app, profile)?;
    list.push(profile.to_string());
    drop(served);
    let app = app.clone();
    let profile = profile.to_string();
    runtime().spawn(async move {
        // Requests still waiting are sent again: their Borne may have been off when we asked.
        resend_requests(&app, &profile);
        loop {
            // None once the endpoint is closed: the session ends with Borne.
            let Some(incoming) = ep.accept().await else { break };
            let (app, profile) = (app.clone(), profile.clone());
            tokio::spawn(async move {
                if let Ok(conn) = incoming.await {
                    handle(app, profile, conn).await;
                }
            });
        }
    });
    Ok(())
}

/// One connection from a peer: an invitation (shown to the player) or a friend's word. Who it is
/// comes from its connection's key, never from what it says; a blocked peer is closed at once, and
/// only a friend may invite. A tunnel exists only inside a session (`serve_pipes`), never here.
async fn handle(app: Shared, profile: String, conn: iroh::endpoint::Connection) {
    let peer = remote_key(&conn);
    let state = app.db.friend_state(&profile, &peer);
    if state.as_deref() == Some("blocked") {
        conn.close(0u8.into(), b"blocked");
        return;
    }
    let (mut send, mut recv) = match conn.accept_bi().await {
        Ok(s) => s,
        Err(_) => return,
    };
    let msg = match recv_msg(&mut recv).await {
        Ok(m) => m,
        Err(_) => return,
    };
    match msg {
        Msg::Invite { game, name, sha1, emu, from } => {
            // Only a friend invites: anyone else who knows this code is not shown to the player.
            if state.as_deref() != Some("friend") {
                let _ = send_msg(&mut send, &Msg::Decline { game, reason: Some("you are not friends".into()) }).await;
                conn.closed().await;
                return;
            }
            let from = shown_name(&from);
            // A child's profile plays together only once its parent allows it.
            if !remote_play(&app, &profile) {
                let _ = send_msg(&mut send, &Msg::Decline { game, reason: Some("remote play is off for this profile".into()) }).await;
                conn.closed().await;
                return;
            }
            // The same game and the same emulator on both sides, or one clear word: each plays
            // the file of its own RomM, found here by the invitation's SHA-1 — the two libraries
            // do not share their identifiers.
            // Another profile is playing here now (a child's, perhaps): the question is not for it.
            if app.active_profile().is_none_or(|p| p.id != profile) {
                let _ = send_msg(&mut send, &Msg::Decline { game, reason: Some("no answer".into()) }).await;
                conn.closed().await;
                return;
            }
            // (A child's library does not show the games above its age: they are not in it.)
            let mine = sha1.as_deref().and_then(|s| app.db.game_by_sha1(s)).filter(|g| crate::kids::may_play(&app, g.rom_id));
            let problem = match &mine {
                None => Some("your friend's game is not in your library".to_string()),
                Some(g) => match core_for(&app, g) {
                    None => Some(MISMATCH.to_string()),
                    Some(core) => mismatch(g.sha1.as_deref(), sha1.as_deref(), &emulator(&app, &core), &emu).then(|| MISMATCH.to_string()),
                },
            };
            if let Some(reason) = problem {
                let _ = send_msg(&mut send, &Msg::Decline { game, reason: Some(reason) }).await;
                conn.closed().await;
                return;
            }
            let invite = next_invite();
            let (tx, rx) = tokio::sync::oneshot::channel();
            pending().lock().unwrap_or_else(|e| e.into_inner()).insert(invite, (game, tx));
            app.emit(
                serde_json::json!({ "type": "netplay", "event": "invite", "invite": invite, "game": game, "name": name, "from": from }),
            );
            // The answer comes from the interface; meanwhile the stream waits.
            if matches!(tokio::time::timeout(std::time::Duration::from_secs(120), rx).await, Ok(Ok(true))) {
                let _ = send_msg(&mut send, &Msg::Accept { game }).await;
                // Accepted: this side joins — the host's port, then its own copy of the game.
                if let Some(g) = mine {
                    join_session(app, conn.clone(), g.rom_id, profile.clone()).await;
                }
            } else {
                pending().lock().unwrap_or_else(|e| e.into_inner()).remove(&invite);
                let _ = send_msg(&mut send, &Msg::Decline { game, reason: None }).await;
            }
            // The connection stays until the friend closes it: what was written reaches him.
            conn.closed().await;
        }
        Msg::Friend { .. } => {
            // "I added you", from the key the connection proved. Blocked stays blocked (closed
            // above). We had asked them too: both want it, so it is a friendship on both sides
            // ("they accepted" goes back). Unknown: a request in the list, once — while fewer than
            // MAX_REQUESTS wait unanswered.
            match state.as_deref() {
                Some("out") => {
                    app.db.set_friend(&profile, &peer, "friend");
                    app.emit(serde_json::json!({ "type": "friends" }));
                    friend_accepted(&app, &profile, &peer);
                }
                None => {
                    let waiting = app.db.friends_of(&profile).iter().filter(|(_, s)| s == "in").count();
                    if waiting < MAX_REQUESTS {
                        app.db.set_friend(&profile, &peer, "in");
                        app.emit(serde_json::json!({ "type": "friends" }));
                    }
                }
                _ => {}
            }
        }
        Msg::FriendOk { .. } => {
            // "They accepted": only the one we asked can complete our request — its key proves it.
            if state.as_deref() == Some("out") {
                app.db.set_friend(&profile, &peer, "friend");
                app.emit(serde_json::json!({ "type": "friends" }));
            }
        }
        Msg::Bye { .. } => {}
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_games_that_play_online_offer_it() {
        assert!(can_play("snes", "snes9x", 2));
        // Nobody says how many play: offered.
        assert!(can_play("genesis", "genesis_plus_gx", 0));
        assert!(!can_play("snes", "snes9x", 1), "one player");
        assert!(!can_play("n64", "mupen64plus_next", 4), "its states do not keep both sides in step");
        assert!(!can_play("gb", "gambatte", 2), "a console in hand");
        assert!(!can_play("gamegear", "genesis_plus_gx", 2));
        // Every core named here is one Borne plays.
        let known: Vec<String> = [
            "nes",
            "snes",
            "genesis",
            "arcade",
            "psx",
            "saturn",
            "tg16",
            "supergrafx",
            "atari2600",
            "atari5200",
            "colecovision",
            "jaguar",
            "sega32",
        ]
        .iter()
        .flat_map(|c| crate::emulators::engines(c))
        .filter_map(|e| e.core)
        .collect();
        for c in CORES {
            assert!(known.iter().any(|k| k == c), "{c}");
        }
    }

    #[test]
    fn messages_round_trip() {
        for msg in [
            Msg::Invite {
                game: 7,
                name: "Super Mario Bros. 3".into(),
                sha1: Some("ab".into()),
                emu: "retroarch 1.20".into(),
                from: "Light".into(),
            },
            Msg::Accept { game: 7 },
            Msg::Decline { game: 7, reason: None },
            Msg::Decline { game: 7, reason: Some(MISMATCH.into()) },
            Msg::Cancel { game: 7 },
            Msg::Ready { game: 7, port: 51840 },
            Msg::Pipe { game: 7, port: 51840 },
            Msg::Bye { game: 7 },
        ] {
            assert_eq!(decode(&encode(&msg)).as_ref(), Some(&msg));
        }
        // Something else is not a message.
        assert!(decode(b"hello").is_none());
    }

    #[test]
    fn the_peer_key_is_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(dir.path(), crate::pad::PadState::default());
        app.paths.ensure().unwrap();
        let key = crate::friends::identity(&app, "p1").expect("an identity");
        // The friend code's key is the endpoint's id.
        let id = parse_peer(&key).expect("the peer");
        assert_eq!(id.as_bytes(), iroh::SecretKey::from_bytes(&crate::friends::secret_seed(&app, "p1").unwrap()).public().as_bytes());
    }

    /// Two Borne in one process: the invitation goes over, the answer comes back.
    #[test]
    fn two_endpoints_invite_and_answer_over_loopback() {
        let dir = tempfile::tempdir().unwrap();
        let app_a = crate::state::test_app(&dir.path().join("a"), crate::pad::PadState::default());
        let app_b = crate::state::test_app(&dir.path().join("b"), crate::pad::PadState::default());
        app_a.paths.ensure().unwrap();
        app_b.paths.ensure().unwrap();
        // Profiles named for this test: the endpoint cache is keyed by profile, and two tests
        // sharing a name would share (and steal from) the same endpoint.
        crate::friends::identity(&app_a, "invite-a").unwrap();
        crate::friends::identity(&app_b, "invite-b").unwrap();
        let ep_a = endpoint_with(&app_a, "invite-a", presets::Minimal).expect("endpoint a");
        let ep_b = endpoint_with(&app_b, "invite-b", presets::Minimal).expect("endpoint b");
        let addr_b = ep_b.addr();
        runtime().block_on(async move {
            // B listens for an invitation and accepts it.
            let acceptor = tokio::spawn(async move {
                let incoming = ep_b.accept().await.expect("an incoming connection");
                let conn = incoming.await.expect("accepted");
                let (mut send, mut recv) = conn.accept_bi().await.expect("a stream");
                match recv_msg(&mut recv).await.expect("the invitation") {
                    Msg::Invite { game, .. } => send_msg(&mut send, &Msg::Accept { game }).await.expect("the answer"),
                    other => panic!("not an invitation: {other:?}"),
                }
                // The connection stays until the dialer is done reading.
                conn.closed().await;
            });
            let said = async {
                // Direct over the loopback: no discovery needed between two Borne of one machine.
                let conn = ep_a.connect(addr_b, ALPN).await.expect("connected");
                let (mut send, mut recv) = conn.open_bi().await.expect("a stream");
                send_msg(
                    &mut send,
                    &Msg::Invite { game: 7, name: "Super Mario Bros. 3".into(), sha1: None, emu: "retroarch".into(), from: String::new() },
                )
                .await
                .unwrap();
                recv_msg(&mut recv).await.expect("the answer")
            }
            .await;
            acceptor.await.unwrap();
            assert_eq!(said, Msg::Accept { game: 7 });
        });
    }

    /// The tunnel carries bytes: the guest's local port reaches the host's port through iroh.
    #[test]
    fn the_tunnel_carries_bytes_between_two_local_ports() {
        let dir = tempfile::tempdir().unwrap();
        let app_a = crate::state::test_app(&dir.path().join("a"), crate::pad::PadState::default());
        let app_b = crate::state::test_app(&dir.path().join("b"), crate::pad::PadState::default());
        app_a.paths.ensure().unwrap();
        app_b.paths.ensure().unwrap();
        crate::friends::identity(&app_a, "tunnel-a").unwrap();
        crate::friends::identity(&app_b, "tunnel-b").unwrap();

        let ep_host = endpoint_with(&app_a, "tunnel-a", presets::Minimal).expect("host endpoint");
        let ep_guest = endpoint_with(&app_b, "tunnel-b", presets::Minimal).expect("guest endpoint");
        let addr_host = ep_host.addr();
        runtime().block_on(async move {
            // The host's emulator: a TCP server on its port, echoing what it receives.
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let host_port = listener.local_addr().unwrap().port();
            let echo = tokio::spawn(async move {
                let (mut sock, _) = listener.accept().await.expect("the tunnel");
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                let mut buf = [0u8; 64];
                let n = sock.read(&mut buf).await.unwrap();
                sock.write_all(&buf[..n]).await.unwrap();
            });

            // The host's Borne: every tunnel request joins that port and is carried.
            let host_side = tokio::spawn(async move {
                let incoming = ep_host.accept().await.expect("an incoming connection");
                let conn = incoming.await.expect("accepted");
                serve_pipes(conn, host_port).await;
            });

            // The guest: a local port whose connections Borne carries to the host's port.
            let conn = ep_guest.connect(addr_host, ALPN).await.unwrap();
            let local = listen_tunnel(conn, host_port).await.unwrap();

            // The guest's emulator connects to 127.0.0.1, as it would for a local netplay session.
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut sock = tokio::net::TcpStream::connect(("127.0.0.1", local)).await.expect("the local port");
            sock.write_all(b"mario kart").await.unwrap();
            let mut buf = [0u8; 64];
            let n = sock.read(&mut buf).await.unwrap();
            assert_eq!(&buf[..n], b"mario kart");
            echo.await.unwrap();
            host_side.abort();
        });
    }

    /// The whole session choreography over loopback: invitation, answer, the host's port on its
    /// own stream, and the tunnel carrying the emulators' bytes — then goodbye ends it.
    #[test]
    fn the_session_protocol_over_loopback() {
        let dir = tempfile::tempdir().unwrap();
        let app_a = crate::state::test_app(&dir.path().join("a"), crate::pad::PadState::default());
        let app_b = crate::state::test_app(&dir.path().join("b"), crate::pad::PadState::default());
        app_a.paths.ensure().unwrap();
        app_b.paths.ensure().unwrap();
        crate::friends::identity(&app_a, "session-a").unwrap();
        crate::friends::identity(&app_b, "session-b").unwrap();

        let ep_host = endpoint_with(&app_a, "session-a", presets::Minimal).expect("host endpoint");
        let ep_guest = endpoint_with(&app_b, "session-b", presets::Minimal).expect("guest endpoint");
        let addr_host = ep_host.addr();
        runtime().block_on(async move {
            // The host's emulator: a TCP server echoing what it receives, on its netplay port.
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let host_port = listener.local_addr().unwrap().port();
            let echo = tokio::spawn(async move {
                let (mut sock, _) = listener.accept().await.expect("the tunnel");
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                let mut buf = [0u8; 64];
                let n = sock.read(&mut buf).await.unwrap();
                sock.write_all(&buf[..n]).await.unwrap();
            });

            // The host's Borne: it answers, tells its port on a stream of its own, carries every
            // tunnel until the goodbye.
            let host_side = tokio::spawn(async move {
                let incoming = ep_host.accept().await.expect("an incoming connection");
                let conn = incoming.await.expect("accepted");
                let (mut send, mut recv) = conn.accept_bi().await.expect("the first stream");
                match recv_msg(&mut recv).await.expect("the invitation") {
                    Msg::Invite { game, .. } => send_msg(&mut send, &Msg::Accept { game }).await.expect("the answer"),
                    other => panic!("not an invitation: {other:?}"),
                }
                let (mut send, _recv) = conn.open_bi().await.expect("a stream");
                send_msg(&mut send, &Msg::Ready { game: 7, port: host_port }).await.expect("the port");
                serve_pipes(conn, host_port).await;
            });

            // The guest's Borne: the invitation, the answer, the port — then its tunnel.
            let conn = ep_guest.connect(addr_host, ALPN).await.unwrap();
            let (mut send, mut recv) = conn.open_bi().await.unwrap();
            send_msg(
                &mut send,
                &Msg::Invite {
                    game: 7,
                    name: "Mario Kart 8 Deluxe".into(),
                    sha1: Some("ab".into()),
                    emu: "1.20".into(),
                    from: "Light".into(),
                },
            )
            .await
            .unwrap();
            assert_eq!(recv_msg(&mut recv).await.unwrap(), Msg::Accept { game: 7 });
            let (_ask, mut ready) = conn.accept_bi().await.expect("the host's stream");
            match recv_msg(&mut ready).await.unwrap() {
                Msg::Ready { port, .. } => assert_eq!(port, host_port),
                other => panic!("not the port: {other:?}"),
            }
            let local = listen_tunnel(conn.clone(), host_port).await.unwrap();

            // The guest's emulator connects to 127.0.0.1, as it would behind a real tunnel.
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut sock = tokio::net::TcpStream::connect(("127.0.0.1", local)).await.expect("the local port");
            sock.write_all(b"mario kart").await.unwrap();
            let mut buf = [0u8; 64];
            let n = sock.read(&mut buf).await.unwrap();
            assert_eq!(&buf[..n], b"mario kart");

            // Goodbye: the host stops carrying, and the session is over on both sides.
            let (mut send, _recv) = conn.open_bi().await.unwrap();
            send_frame(&mut send, &Msg::Bye { game: 7 }).await.unwrap();
            send.finish().unwrap();
            echo.await.unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(5), host_side).await.expect("the session ended").unwrap();
        });
    }

    /// The two sides must agree on the game's file and the emulator's version; an unknown side is
    /// not compared.
    #[test]
    fn the_two_sides_must_agree() {
        assert!(!mismatch(Some("ab"), Some("ab"), "1.20", "1.20"));
        assert!(mismatch(Some("ab"), Some("cd"), "1.20", "1.20"));
        assert!(mismatch(None, None, "1.20", "1.21"));
        assert!(!mismatch(None, Some("ab"), "", "1.20"));
        assert!(!mismatch(Some("ab"), None, "1.20", ""));
    }

    /// A child's profile plays together only once its parent allows it — with the parent code.
    #[test]
    fn a_child_plays_together_only_when_allowed() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(dir.path(), crate::pad::PadState::default());
        app.paths.ensure().unwrap();
        // Outside a child profile: always.
        assert!(remote_play(&app, "p1"));
        // A child's: off until its parent turns it on, the code asked when one is set.
        crate::kids::set(&app, "kid", Some(crate::kids::Limits { max_age: 7, unrated: true, minutes: None }));
        assert!(!remote_play(&app, "kid"));
        crate::kids::set_code(&app, "up,up,a,x").unwrap();
        assert_eq!(set_remote_play(&app, "kid", true, None), Err("parent code needed".to_string()));
        set_remote_play(&app, "kid", true, Some("nope")).unwrap_err();
        set_remote_play(&app, "kid", true, Some("up,up,a,x")).unwrap();
        assert!(remote_play(&app, "kid"));
        // And off again, freely.
        set_remote_play(&app, "kid", false, None).unwrap();
        assert!(!remote_play(&app, "kid"));
    }

    /// Adding is reciprocal without a server: "I added you" lands as a request on the asked side,
    /// "they accepted" completes it on the asker's, and blocked stays blocked. The words are
    /// carried like any friend's message; here they go over a direct loopback connection.
    #[test]
    fn the_friend_words_make_adding_reciprocal() {
        let dir = tempfile::tempdir().unwrap();
        let app_a = crate::state::test_app(&dir.path().join("a"), crate::pad::PadState::default());
        let app_b = crate::state::test_app(&dir.path().join("b"), crate::pad::PadState::default());
        app_a.paths.ensure().unwrap();
        app_b.paths.ensure().unwrap();
        let a_key = crate::friends::identity(&app_a, "words-a").unwrap();
        let b_key = crate::friends::identity(&app_b, "words-b").unwrap();
        let ep_a = endpoint_with(&app_a, "words-a", presets::Minimal).expect("endpoint a");
        let ep_b = endpoint_with(&app_b, "words-b", presets::Minimal).expect("endpoint b");
        let addr_a = ep_a.addr();
        let addr_b = ep_b.addr();
        runtime().block_on(async move {
            // Both listen: every connection is handled as any friend's would be.
            let ep_al = ep_a.clone();
            let app_la = app_a.clone();
            let listening_a = tokio::spawn(async move {
                loop {
                    let Some(incoming) = ep_al.accept().await else { break };
                    let app = app_la.clone();
                    tokio::spawn(async move {
                        if let Ok(conn) = incoming.await {
                            handle(app, "words-a".into(), conn).await;
                        }
                    });
                }
            });
            let ep_bl = ep_b.clone();
            let app_lb = app_b.clone();
            let listening = tokio::spawn(async move {
                loop {
                    let Some(incoming) = ep_bl.accept().await else { break };
                    let app = app_lb.clone();
                    tokio::spawn(async move {
                        if let Ok(conn) = incoming.await {
                            handle(app, "words-b".into(), conn).await;
                        }
                    });
                }
            });
            // A adds B: "I added you" goes over and lands as a request on B's side.
            app_a.db.set_friend("words-a", &b_key, "out");
            let conn = ep_a.connect(addr_b.clone(), ALPN).await.expect("connected");
            let (mut send, _recv) = conn.open_bi().await.expect("a stream");
            send_msg(&mut send, &Msg::Friend { peer: a_key.clone() }).await.unwrap();
            let mut waited = 0;
            while app_b.db.friend_state("words-b", &a_key).is_none() && waited < 200 {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                waited += 1;
            }
            assert_eq!(app_b.db.friend_state("words-b", &a_key).as_deref(), Some("in"));

            // B accepts: "they accepted" goes back and completes the friendship on A's side.
            app_b.db.set_friend("words-b", &a_key, "friend");
            let conn = ep_b.connect(addr_a.clone(), ALPN).await.expect("connected");
            let (mut send, _recv) = conn.open_bi().await.expect("a stream");
            send_msg(&mut send, &Msg::FriendOk { peer: b_key.clone() }).await.unwrap();
            let mut waited = 0;
            while app_a.db.friend_state("words-a", &b_key).as_deref() != Some("friend") && waited < 200 {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                waited += 1;
            }
            assert_eq!(app_a.db.friend_state("words-a", &b_key).as_deref(), Some("friend"));

            // Blocked stays blocked: the word comes back, and nothing changes.
            app_b.db.set_friend("words-b", &a_key, "blocked");
            // Its connection is closed at once: the word may not even get through.
            if let Ok(conn) = ep_a.connect(addr_b.clone(), ALPN).await {
                if let Ok((mut send, _recv)) = conn.open_bi().await {
                    let _ = send_msg(&mut send, &Msg::Friend { peer: a_key.clone() }).await;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            assert_eq!(app_b.db.friend_state("words-b", &a_key).as_deref(), Some("blocked"));
            listening.abort();
            listening_a.abort();
        });
    }

    /// What a peer says about who it is is never believed, and only a friend invites: a stranger
    /// who knows the code cannot complete a request it was not asked, nor pose as someone else, nor
    /// reach the player with an invitation; and no tunnel opens outside a session.
    #[test]
    fn a_stranger_cannot_pose_invite_nor_tunnel() {
        let dir = tempfile::tempdir().unwrap();
        let app_a = crate::state::test_app(&dir.path().join("a"), crate::pad::PadState::default());
        let app_c = crate::state::test_app(&dir.path().join("c"), crate::pad::PadState::default());
        app_a.paths.ensure().unwrap();
        app_c.paths.ensure().unwrap();
        crate::friends::identity(&app_a, "stranger-a").unwrap();
        let c_key = crate::friends::identity(&app_c, "stranger-c").unwrap();
        // A asked B (a key that is not C's) and waits for its answer.
        let b_key = crate::friends::key_text(SecretKey::from_bytes(&[7u8; 32]).public().as_bytes());
        app_a.db.set_friend("stranger-a", &b_key, "out");
        let ep_a = endpoint_with(&app_a, "stranger-a", presets::Minimal).expect("endpoint a");
        let ep_c = endpoint_with(&app_c, "stranger-c", presets::Minimal).expect("endpoint c");
        let addr_a = ep_a.addr();
        runtime().block_on(async move {
            let app_la = app_a.clone();
            let listening = tokio::spawn(async move {
                loop {
                    let Some(incoming) = ep_a.accept().await else { break };
                    let app = app_la.clone();
                    tokio::spawn(async move {
                        if let Ok(conn) = incoming.await {
                            handle(app, "stranger-a".into(), conn).await;
                        }
                    });
                }
            });
            // C says "they accepted" in B's name: A's request stays a request.
            let conn = ep_c.connect(addr_a.clone(), ALPN).await.expect("connected");
            let (mut send, _recv) = conn.open_bi().await.expect("a stream");
            send_msg(&mut send, &Msg::FriendOk { peer: b_key.clone() }).await.unwrap();
            // C says "I added you" in B's name: the request that lands is C's, not B's.
            let conn = ep_c.connect(addr_a.clone(), ALPN).await.expect("connected");
            let (mut send, _recv) = conn.open_bi().await.expect("a stream");
            send_msg(&mut send, &Msg::Friend { peer: b_key.clone() }).await.unwrap();
            let mut waited = 0;
            while app_a.db.friend_state("stranger-a", &c_key).is_none() && waited < 200 {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                waited += 1;
            }
            assert_eq!(app_a.db.friend_state("stranger-a", &b_key).as_deref(), Some("out"));
            assert_eq!(app_a.db.friend_state("stranger-a", &c_key).as_deref(), Some("in"));

            // C, not a friend, invites: declined before the player sees anything.
            let conn = ep_c.connect(addr_a.clone(), ALPN).await.expect("connected");
            let (mut send, mut recv) = conn.open_bi().await.expect("a stream");
            let invite = Msg::Invite { game: 7, name: "x".into(), sha1: None, emu: String::new(), from: "B".into() };
            send_msg(&mut send, &invite).await.unwrap();
            assert!(matches!(recv_msg(&mut recv).await.unwrap(), Msg::Decline { .. }));
            assert!(!pending().lock().unwrap().values().any(|(g, _)| *g == 7));

            // C asks for a tunnel to one of A's own ports outside any session: nothing is joined.
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let conn = ep_c.connect(addr_a.clone(), ALPN).await.expect("connected");
            let (mut send, _recv) = conn.open_bi().await.expect("a stream");
            send_msg(&mut send, &Msg::Pipe { game: 0, port }).await.unwrap();
            let joined = tokio::time::timeout(std::time::Duration::from_millis(500), listener.accept()).await;
            assert!(joined.is_err(), "a tunnel reached a local port outside a session");
            listening.abort();
        });
    }

    /// Inside a session, a tunnel only ever reaches the session's port, whatever port it names.
    #[test]
    fn a_tunnel_reaches_only_the_sessions_port() {
        let dir = tempfile::tempdir().unwrap();
        let app_a = crate::state::test_app(&dir.path().join("a"), crate::pad::PadState::default());
        let app_b = crate::state::test_app(&dir.path().join("b"), crate::pad::PadState::default());
        app_a.paths.ensure().unwrap();
        app_b.paths.ensure().unwrap();
        crate::friends::identity(&app_a, "port-a").unwrap();
        crate::friends::identity(&app_b, "port-b").unwrap();
        let ep_host = endpoint_with(&app_a, "port-a", presets::Minimal).expect("host endpoint");
        let ep_guest = endpoint_with(&app_b, "port-b", presets::Minimal).expect("guest endpoint");
        let addr_host = ep_host.addr();
        runtime().block_on(async move {
            // The session's emulator, and another service of the host's that must stay out of reach.
            let session = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let session_port = session.local_addr().unwrap().port();
            let other = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let other_port = other.local_addr().unwrap().port();
            let host_side = tokio::spawn(async move {
                let conn = ep_host.accept().await.expect("incoming").await.expect("accepted");
                serve_pipes(conn, session_port).await;
            });
            let conn = ep_guest.connect(addr_host, ALPN).await.unwrap();
            // The guest names the other service's port.
            let local = listen_tunnel(conn, other_port).await.unwrap();
            let _sock = tokio::net::TcpStream::connect(("127.0.0.1", local)).await.unwrap();
            let reached = tokio::time::timeout(std::time::Duration::from_secs(5), session.accept()).await;
            assert!(reached.is_ok(), "the tunnel did not reach the session's port");
            let leaked = tokio::time::timeout(std::time::Duration::from_millis(300), other.accept()).await;
            assert!(leaked.is_err(), "the tunnel reached another port");
            host_side.abort();
        });
    }

    #[test]
    fn an_inviters_name_is_short_and_plain() {
        assert_eq!(shown_name("Light"), "Light");
        assert_eq!(shown_name("A\nB\u{7}C"), "ABC");
        assert_eq!(shown_name(&"x".repeat(100)).chars().count(), 32);
    }

    /// Two invitations at once for games sharing a number are two questions: each is answered on
    /// its own, by its number; an older interface answering by the game still reaches one.
    #[test]
    fn two_invitations_never_collide() {
        let (tx1, rx1) = tokio::sync::oneshot::channel();
        let (tx2, rx2) = tokio::sync::oneshot::channel();
        let (a, b) = (next_invite(), next_invite());
        pending().lock().unwrap().insert(a, (4242, tx1));
        pending().lock().unwrap().insert(b, (4242, tx2));
        assert!(respond(Some(b), 4242, false));
        assert!(respond(None, 4242, true));
        assert!(!respond(Some(a), 4242, true));
        assert_eq!(rx1.blocking_recv(), Ok(true));
        assert_eq!(rx2.blocking_recv(), Ok(false));
    }

    /// Two players who add each other are friends without either accepting; and a stranger
    /// making key after key cannot fill the list past MAX_REQUESTS waiting requests.
    #[test]
    fn adding_each_other_and_no_flood() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(&dir.path().join("a"), crate::pad::PadState::default());
        app.paths.ensure().unwrap();
        crate::friends::identity(&app, "flood-a").unwrap();
        let ep_a = endpoint_with(&app, "flood-a", presets::Minimal).expect("endpoint a");
        let addr_a = ep_a.addr();
        // Peers dialing in, each with a key of its own.
        let mut peers = vec![];
        for i in 0..(MAX_REQUESTS + 3) {
            let other = crate::state::test_app(&dir.path().join(format!("p{i}")), crate::pad::PadState::default());
            other.paths.ensure().unwrap();
            let name = format!("flood-p{i}");
            let key = crate::friends::identity(&other, &name).unwrap();
            peers.push((key, endpoint_with(&other, &name, presets::Minimal).expect("endpoint")));
        }
        // The first one was asked by A already: their word makes a friendship.
        app.db.set_friend("flood-a", &peers[0].0, "out");
        let app_l = app.clone();
        runtime().block_on(async move {
            let listening = tokio::spawn(async move {
                loop {
                    let Some(incoming) = ep_a.accept().await else { break };
                    let app = app_l.clone();
                    tokio::spawn(async move {
                        if let Ok(conn) = incoming.await {
                            handle(app, "flood-a".into(), conn).await;
                        }
                    });
                }
            });
            for (key, ep) in &peers {
                let conn = ep.connect(addr_a.clone(), ALPN).await.expect("connected");
                let (mut send, _recv) = conn.open_bi().await.expect("a stream");
                send_msg(&mut send, &Msg::Friend { peer: key.clone() }).await.unwrap();
                let mut waited = 0;
                while app.db.friend_state("flood-a", key).as_deref().is_none_or(|s| s == "out") && waited < 20 {
                    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                    waited += 1;
                }
            }
            assert_eq!(app.db.friend_state("flood-a", &peers[0].0).as_deref(), Some("friend"));
            let waiting = app.db.friends_of("flood-a").iter().filter(|(_, s)| s == "in").count();
            assert_eq!(waiting, MAX_REQUESTS);
            listening.abort();
        });
    }

    /// The session arms the emulator's command once: `--host` for the inviter, `--connect` for the
    /// acceptor; no other game's start takes it.
    #[test]
    fn the_session_arms_the_emulator_once() {
        arm_launch(7, Launch { host_port: Some(HOST_PORT), connect_port: None, password: None });
        assert!(take_launch(8).is_empty());
        assert_eq!(take_launch(7), vec!["--host".to_string(), "--port".into(), HOST_PORT.to_string()]);
        assert!(take_launch(7).is_empty());
        arm_launch(9, Launch { host_port: None, connect_port: Some(40000), password: None });
        assert_eq!(take_launch(9), vec!["--connect".to_string(), "127.0.0.1".into(), "--port".into(), "40000".to_string()]);
    }
}
