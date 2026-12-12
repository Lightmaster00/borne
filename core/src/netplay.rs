//! Playing together over the network: the transport under the netplay lot. Each profile's Borne is
//! an iroh node — its identity is the Ed25519 key of `friends.rs`, so a friend can dial it by the
//! public key alone (the DHT and the relays find the way, direct when possible). iroh runs on tokio
//! while the core is synchronous: everything here lives on its own runtime thread.
//!
//! Two Borne talk over QUIC streams with small JSON messages (`Msg`): an invitation for a game, the
//! answer, and — once both emulators are up — a tunnel: the guest's emulator connects to
//! 127.0.0.1 where its own Borne listens, and Borne carries that connection over iroh to the host's
//! Borne, which joins it to the port its emulator hosts on. No port is ever opened on either box.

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
    /// A asks B to play this game (its file's SHA-1 and the emulator's version, checked by both).
    Invite {
        game: i64,
        name: String,
        sha1: Option<String>,
        emu: String,
    },
    /// B answers.
    Accept {
        game: i64,
    },
    Decline {
        game: i64,
    },
    /// The invitation is dropped before an answer (A quit the page).
    Cancel {
        game: i64,
    },
    /// Both emulators are up: each side's netplay port, for the tunnel.
    Ready {
        game: i64,
        port: u16,
    },
    /// The guest asks the host to join its emulator's port and carry it over this stream.
    Pipe {
        game: i64,
        port: u16,
    },
    /// A session ends on both sides (quitting from the Guide menu).
    Bye {
        game: i64,
    },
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

/// Reads one message from a stream (its sender finished it).
async fn recv_msg(recv: &mut iroh::endpoint::RecvStream) -> Result<Msg, String> {
    let bytes = recv.read_to_end(1 << 16).await.map_err(|e| e.to_string())?;
    decode(&bytes).ok_or_else(|| "the friend sent something Borne does not speak".to_string())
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
/// `host_port`, where the host's Borne joins it to its emulator. Returns the local port. It wakes
/// with the session start — when Borne launches the emulator behind the tunnel (launch.rs).
#[allow(dead_code)]
async fn listen_tunnel(conn: iroh::endpoint::Connection, host_port: u16) -> std::io::Result<u16> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    tokio::spawn(async move {
        loop {
            let Ok((sock, _)) = listener.accept().await else { break };
            let conn = conn.clone();
            tokio::spawn(async move {
                // The request on its own stream; the tunnel's bytes on a second one.
                let (mut ask, _) = match conn.open_bi().await {
                    Ok(s) => s,
                    Err(_) => return,
                };
                if send_msg(&mut ask, &Msg::Pipe { game: 0, port: host_port }).await.is_err() {
                    return;
                }
                let (send, recv) = match conn.open_bi().await {
                    Ok(s) => s,
                    Err(_) => return,
                };
                pipe(sock, send, recv).await;
            });
        }
    });
    Ok(port)
}

/// Asking a friend to play: the invitation goes over, their Borne shows it to its player and
/// answers — the answer arrives as an event (`netplay` / `answer`, carrying the game). Listening
/// starts too: a friend may invite us at any time.
pub fn invite(app: &Shared, profile: &str, peer: &str, game: i64, name: String, sha1: Option<String>, emu: String) -> Result<(), String> {
    serve(app, profile)?;
    let ep = endpoint(app, profile)?;
    let target = parse_peer(peer)?;
    let app2 = app.clone();
    runtime().spawn(async move {
        // Their player may be away: two minutes to answer, then the question is dropped.
        let answer = tokio::time::timeout(std::time::Duration::from_secs(120), async {
            let conn = ep.connect(target, ALPN).await.map_err(|e| e.to_string())?;
            let (mut send, mut recv) = conn.open_bi().await.map_err(|e| e.to_string())?;
            send_msg(&mut send, &Msg::Invite { game, name: name.clone(), sha1, emu }).await?;
            match recv_msg(&mut recv).await {
                Ok(Msg::Accept { .. }) => Ok(true),
                Ok(_) => Ok(false),
                Err(e) => Err(e),
            }
        })
        .await;
        let (accepted, error) = match answer {
            Ok(Ok(a)) => (a, None),
            Ok(Err(e)) => (false, Some(e)),
            Err(_) => (false, Some("no answer".to_string())),
        };
        app2.emit(serde_json::json!({ "type": "netplay", "event": "answer", "game": game, "accepted": accepted, "error": error }));
    });
    Ok(())
}

/// The invitations waiting for an answer, by game: the interface's "accept" resolves them.
fn pending() -> &'static Mutex<HashMap<i64, tokio::sync::oneshot::Sender<bool>>> {
    static PENDING: OnceLock<Mutex<HashMap<i64, tokio::sync::oneshot::Sender<bool>>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Answers the invitation waiting for `game` (the interface's overlay).
pub fn respond(game: i64, accept: bool) -> bool {
    let tx = pending().lock().unwrap_or_else(|e| e.into_inner()).remove(&game);
    match tx {
        Some(tx) => tx.send(accept).is_ok(),
        None => false,
    }
}

/// The host side of a session: connections arriving at the endpoint are answered here — an
/// invitation is shown to the player (event `netplay`), and a tunnel request joins its port.
pub fn serve(app: &Shared, profile: &str) -> Result<(), String> {
    static SERVED: Mutex<Option<Vec<String>>> = Mutex::new(None);
    let mut served = SERVED.lock().unwrap_or_else(|e| e.into_inner());
    let list = served.get_or_insert_with(Vec::new);
    if list.iter().any(|p| p == profile) {
        return Ok(());
    }
    list.push(profile.to_string());
    drop(served);
    let ep = endpoint(app, profile)?;
    let app = app.clone();
    runtime().spawn(async move {
        loop {
            // None once the endpoint is closed: the session ends with Borne.
            let Some(incoming) = ep.accept().await else { break };
            let app = app.clone();
            tokio::spawn(async move {
                if let Ok(conn) = incoming.await {
                    handle(app, conn).await;
                }
            });
        }
    });
    Ok(())
}

/// One connection from a friend: an invitation (shown to the player), or a tunnel request.
async fn handle(app: Shared, conn: iroh::endpoint::Connection) {
    let (mut send, mut recv) = match conn.accept_bi().await {
        Ok(s) => s,
        Err(_) => return,
    };
    let msg = match recv_msg(&mut recv).await {
        Ok(m) => m,
        Err(_) => return,
    };
    match msg {
        Msg::Invite { game, name, .. } => {
            app.emit(serde_json::json!({ "type": "netplay", "event": "invite", "game": game, "name": name }));
            let (tx, rx) = tokio::sync::oneshot::channel();
            pending().lock().unwrap_or_else(|e| e.into_inner()).insert(game, tx);
            // The answer comes from the interface; meanwhile the stream waits.
            if matches!(tokio::time::timeout(std::time::Duration::from_secs(120), rx).await, Ok(Ok(true))) {
                let _ = send_msg(&mut send, &Msg::Accept { game }).await;
            } else {
                pending().lock().unwrap_or_else(|e| e.into_inner()).remove(&game);
                let _ = send_msg(&mut send, &Msg::Decline { game }).await;
            }
            // The connection stays until the friend closes it: what was written reaches him.
            conn.closed().await;
        }
        Msg::Pipe { port, .. } => {
            // The guest's emulator wants the host's: join it and carry both ways, on the stream
            // after the request.
            if let Ok(sock) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await {
                if let Ok((send, recv)) = conn.accept_bi().await {
                    pipe(sock, send, recv).await;
                }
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
    fn messages_round_trip() {
        for msg in [
            Msg::Invite { game: 7, name: "Super Mario Bros. 3".into(), sha1: Some("ab".into()), emu: "retroarch 1.20".into() },
            Msg::Accept { game: 7 },
            Msg::Decline { game: 7 },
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
        crate::friends::identity(&app_a, "p1").unwrap();
        crate::friends::identity(&app_b, "p2").unwrap();

        let ep_a = endpoint_with(&app_a, "p1", presets::Minimal).expect("endpoint a");
        let ep_b = endpoint_with(&app_b, "p2", presets::Minimal).expect("endpoint b");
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
                send_msg(&mut send, &Msg::Invite { game: 7, name: "Super Mario Bros. 3".into(), sha1: None, emu: "retroarch".into() })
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
        crate::friends::identity(&app_a, "p1").unwrap();
        crate::friends::identity(&app_b, "p2").unwrap();

        let ep_host = endpoint_with(&app_a, "p1", presets::Minimal).expect("host endpoint");
        let ep_guest = endpoint_with(&app_b, "p2", presets::Minimal).expect("guest endpoint");
        let addr_host = ep_host.addr();
        runtime().block_on(async move {
            // The host's emulator: a TCP server on its port, echoing what it receives.
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let host_port = listener.local_addr().unwrap().port();
            let echo = tokio::spawn(async move {
                eprintln!("[t] echo: waiting on the port");
                let (mut sock, _) = listener.accept().await.expect("the tunnel");
                eprintln!("[t] echo: accepted");
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                let mut buf = [0u8; 64];
                let n = sock.read(&mut buf).await.unwrap();
                sock.write_all(&buf[..n]).await.unwrap();
            });

            // The host's Borne: a tunnel request joins that port and carries it.
            let host_side = tokio::spawn(async move {
                let incoming = ep_host.accept().await.expect("an incoming connection");
                let conn = incoming.await.expect("accepted");
                handle_raw(conn).await;
            });

            // The guest: a local port whose connections Borne carries to the host's port.
            let conn = ep_guest.connect(addr_host, ALPN).await.unwrap();
            let local = listen_tunnel(conn, host_port).await.unwrap();
            eprintln!("[t] guest: listening on {local}");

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

    /// The host side of one connection: a `Pipe` request joins its port, anything else is ignored.
    async fn handle_raw(conn: iroh::endpoint::Connection) {
        let (_ask, mut recv) = match conn.accept_bi().await {
            Ok(s) => s,
            Err(_) => return,
        };
        if let Ok(Msg::Pipe { port, .. }) = recv_msg(&mut recv).await {
            // The request is read; the tunnel's bytes come on the stream after it.
            if let Ok(sock) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await {
                if let Ok((send, recv)) = conn.accept_bi().await {
                    pipe(sock, send, recv).await;
                }
            }
        }
    }
}
