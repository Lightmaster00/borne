//! WebSocket event channel (gamepads, downloads, sync, pairing).
//!
//!   ws://127.0.0.1:<port>/<token>
//!
//! The core pushes JSON messages `{"type": "...", ...}` to every connected client.

use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use tungstenite::handshake::server::{Request, Response};
use tungstenite::http::StatusCode;
use tungstenite::Message;

const MAX_WS_CLIENTS: usize = 32;
const WS_QUEUE_CAPACITY: usize = 256;

#[derive(Clone, Default)]
pub struct Broadcaster {
    clients: Arc<Mutex<Vec<SyncSender<String>>>>,
}

impl Broadcaster {
    pub fn send(&self, msg: String) {
        let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        clients.retain(|c| match c.try_send(msg.clone()) {
            Ok(()) => true,
            // Drop slow/stalled messages rather than blocking or growing unboundedly, keep client
            // alive unless disconnected.
            Err(TrySendError::Full(_)) => true,
            Err(TrySendError::Disconnected(_)) => false,
        });
    }
}

/// Starts the WebSocket server and returns its port.
pub fn start(token: String, hub: Broadcaster) -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let active = Arc::new(AtomicUsize::new(0));
    std::thread::Builder::new().name("borne-ws".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            if active.load(Ordering::Relaxed) >= MAX_WS_CLIENTS {
                drop(stream);
                continue;
            }
            active.fetch_add(1, Ordering::Relaxed);
            let active = active.clone();
            let token = token.clone();
            let hub = hub.clone();
            std::thread::spawn(move || {
                struct DropGuard(Arc<AtomicUsize>);
                impl Drop for DropGuard {
                    fn drop(&mut self) {
                        self.0.fetch_sub(1, Ordering::Relaxed);
                    }
                }
                let _guard = DropGuard(active);
                let expected = format!("/{token}");
                #[allow(clippy::result_large_err)] // tungstenite's handshake callback signature
                let check = |req: &Request, resp: Response| {
                    if req.uri().path() == expected {
                        Ok(resp)
                    } else {
                        let mut r = tungstenite::handshake::server::ErrorResponse::new(None);
                        *r.status_mut() = StatusCode::FORBIDDEN;
                        Err(r)
                    }
                };
                // Each press goes at once: two messages in a row, the second waited for the first's
                // acknowledgement (up to 40 ms).
                let _ = stream.set_nodelay(true);
                // A client that never finishes the handshake must not hold a thread forever.
                let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
                let Ok(mut ws) = tungstenite::accept_hdr(stream, check) else {
                    return;
                };
                let _ = ws.get_ref().set_read_timeout(None);
                let (tx, rx) = sync_channel::<String>(WS_QUEUE_CAPACITY);
                hub.clients.lock().unwrap_or_else(|e| e.into_inner()).push(tx);
                let _ = ws.send(Message::text(r#"{"type":"hello","api":1}"#));
                // Send only: the client has nothing to tell the core on this channel.
                for msg in rx {
                    if ws.send(Message::text(msg)).is_err() {
                        break;
                    }
                }
            });
        }
    })?;
    Ok(port)
}
