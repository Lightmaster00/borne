//! Shared core state.

use crate::db::{Db, Profile};
use crate::events::Broadcaster;
use crate::pad::SharedPadState;
use crate::paths::Paths;
use crate::{romm, secrets};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

#[derive(Serialize, Clone, Debug, Default)]
pub struct PairingState {
    pub profile_id: String,
    /// waiting | approved | denied | expired | error
    pub state: String,
    pub user_code: String,
    pub verification_url: String,
    pub expires_at: i64,
    pub error: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct SyncState {
    pub running: bool,
    pub done: usize,
    pub total: usize,
    pub covers_pending: usize,
    pub media_pending: usize,
    pub last_sync: Option<i64>,
    pub error: Option<String>,
}

pub struct App {
    pub paths: Paths,
    pub db: Db,
    pub hub: Broadcaster,
    pub pads: SharedPadState,
    pub resources: PathBuf,
    /// The interface's folder (packaged beside the core's): its pictures are read from here.
    pub ui: PathBuf,
    pub pairing: Mutex<Option<PairingState>>,
    /// Bumped on every new pairing: an older polling thread stops by itself.
    pub pairing_gen: AtomicU64,
    pub sync: Mutex<SyncState>,
    pub dl_cancel: Mutex<HashMap<i64, Arc<AtomicBool>>>,
    /// Downloads stopped by a pause rather than cancelled (their partial files are kept).
    pub dl_pause: Mutex<std::collections::HashSet<i64>>,
    pub dl_wake: (Mutex<bool>, Condvar),
    pub online: AtomicBool,
    pub debug_input: bool,
}

pub type Shared = Arc<App>;

/// When the core started, and how long the interface took to show its first frame and the
/// library (milliseconds since that start; 0 = not yet). Logged and put in the diagnostic report.
static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
pub static UI_FRAME_MS: AtomicU64 = AtomicU64::new(0);
pub static UI_LIBRARY_MS: AtomicU64 = AtomicU64::new(0);

pub fn mark_start() {
    let _ = STARTED.set(std::time::Instant::now());
}
pub fn since_start_ms() -> u64 {
    STARTED.get().map(|t| t.elapsed().as_millis() as u64).unwrap_or(0)
}

impl App {
    pub fn emit(&self, v: Value) {
        self.hub.send(v.to_string());
    }

    pub fn server_url(&self) -> Option<String> {
        self.db.setting("romm_url")
    }

    pub fn active_profile(&self) -> Option<Profile> {
        self.db.setting("active_profile").and_then(|id| self.db.profile(&id))
    }

    /// RomM client authenticated with the active profile's token.
    pub fn client(&self) -> Option<romm::Client> {
        let url = self.server_url()?;
        let p = self.active_profile().filter(|p| p.paired)?;
        let token = secrets::load(&self.paths, &p.id)?;
        Some(romm::Client::new(&url, Some(token)))
    }

    pub fn anonymous_client(&self) -> Option<romm::Client> {
        self.server_url().map(|u| romm::Client::new(&u, None))
    }

    /// The client of a profile, paired or not: what waits for one profile goes out under its own
    /// token, never under the profile shown on screen (a game played as a child, sent as the
    /// parent's account, would land in the wrong gallery).
    pub fn client_for(&self, profile: &str) -> Option<romm::Client> {
        let url = self.server_url()?;
        let p = self.db.profiles().into_iter().find(|p| p.id == profile)?;
        if !p.paired {
            return None;
        }
        let token = secrets::load(&self.paths, &p.id)?;
        Some(romm::Client::new(&url, Some(token)))
    }

    pub fn wake_downloads(&self) {
        let (lock, cv) = &self.dl_wake;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
        cv.notify_all();
    }

    pub fn set_online(&self, online: bool) {
        if self.online.swap(online, Ordering::SeqCst) != online {
            self.emit(serde_json::json!({ "type": "status", "online": online }));
        }
    }

    pub fn status(&self) -> Value {
        serde_json::json!({
            "server_url": self.server_url(),
            "online": self.online.load(Ordering::SeqCst),
            "active_profile": self.active_profile(),
            "profiles": self.db.profiles(),
            "pairing": *self.pairing.lock().unwrap_or_else(|e| e.into_inner()),
            "sync": *self.sync.lock().unwrap_or_else(|e| e.into_inner()),
            // Games already in the catalog: a library being filled for the first time has none.
            "games": self.db.game_count(),
            "free_space": crate::sys::free_space(&self.paths.root),
            "data_dir": self.paths.root,
        })
    }
}

/// An App for tests: its database in memory, its files under `root`, the pads given.
#[cfg(test)]
pub fn test_app(root: &std::path::Path, pads: crate::pad::PadState) -> Shared {
    use std::sync::{Condvar, Mutex};
    std::sync::Arc::new(App {
        paths: Paths { root: root.to_path_buf() },
        db: Db::memory(),
        hub: Broadcaster::default(),
        pads: std::sync::Arc::new(Mutex::new(pads)),
        resources: root.join("resources"),
        ui: root.join("ui"),
        pairing: Mutex::new(None),
        pairing_gen: AtomicU64::new(0),
        sync: Mutex::new(SyncState::default()),
        dl_cancel: Mutex::new(Default::default()),
        dl_pause: Mutex::new(Default::default()),
        dl_wake: (Mutex::new(false), Condvar::new()),
        online: AtomicBool::new(false),
        debug_input: false,
    })
}
