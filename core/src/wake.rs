//! Waking from sleep: a Steam Deck's power button, a closed laptop, a PC put to sleep from Game
//! Mode. Noticed without any system service as a jump of the wall clock against the monotonic
//! clock, which stops while the machine sleeps (Linux, macOS). Then, once the network is back:
//! RomM is asked again (the status says online or not), the library catches up, downloads cut by
//! the sleep go on from where they stopped, and saves, play time and screenshots still waiting
//! are sent. The interface is told (`woke`) and refreshes what it shows.

use crate::state::Shared;
use serde_json::json;
use std::time::{Duration, Instant, SystemTime};

/// How often the clocks are compared, and the gap that means the machine slept.
const TICK: Duration = Duration::from_secs(5);
const SLEPT: Duration = Duration::from_secs(20);
/// How long the network has to come back after waking (Wi-Fi reconnecting).
const NETWORK_WAIT: Duration = Duration::from_secs(60);

pub fn watch(app: &Shared) {
    let app = app.clone();
    let _ = std::thread::Builder::new().name("borne-wake".into()).spawn(move || {
        let (mut wall, mut mono) = (SystemTime::now(), Instant::now());
        loop {
            std::thread::sleep(TICK);
            let (w, m) = (SystemTime::now(), Instant::now());
            if let Some(slept) = slept_for(w.duration_since(wall).ok(), m.duration_since(mono)) {
                woke(&app, slept);
            }
            (wall, mono) = (w, m);
        }
    });
}

/// The time the machine slept between two ticks, when it did: the wall clock moved on by much
/// more than the monotonic clock (a clock set back, or forward by a few seconds, is not a sleep).
fn slept_for(wall: Option<Duration>, mono: Duration) -> Option<Duration> {
    let gap = wall?.checked_sub(mono)?;
    (gap >= SLEPT).then_some(gap)
}

/// Downloads that failed because the network went away (the sleep cut them).
pub fn cut_by_network(error: &str) -> bool {
    let e = error.to_ascii_lowercase();
    ["unreachable", "interrupted", "timed out", "timeout", "connection", "network", "dns"].iter().any(|w| e.contains(w))
}

fn woke(app: &Shared, slept: Duration) {
    app.db.log("system", &format!("woke after {} min asleep", slept.as_secs() / 60));
    app.emit(json!({ "type": "woke", "slept": slept.as_secs() }));
    let app = app.clone();
    std::thread::spawn(move || {
        // The network first: RomM asked again until it answers, or the wait ends (offline).
        let Some(client) = app.client() else { return };
        let start = Instant::now();
        let online = loop {
            if client.heartbeat().is_ok() {
                break true;
            }
            if start.elapsed() >= NETWORK_WAIT {
                break false;
            }
            std::thread::sleep(Duration::from_secs(3));
        };
        app.set_online(online);
        if !online {
            app.db.log("system", "RomM still unreachable after waking");
            return;
        }
        let resume_cut = || {
            let n = app
                .db
                .downloads()
                .into_iter()
                .filter(|d| d.state == "failed" && d.error.as_deref().map(cut_by_network).unwrap_or(false))
                .filter(|d| crate::downloads::resume(&app, d.id))
                .count();
            if n > 0 {
                app.db.log("download", &format!("{n} download(s) cut by the sleep resumed"));
            }
        };
        resume_cut();
        crate::catalog::start_sync(&app);
        crate::savesync::retry_pending(&app);
        crate::playlog::flush(&app);
        // A transfer that was under way when the machine slept may only fail now, its
        // connection found dead: once more a little later.
        std::thread::sleep(Duration::from_secs(20));
        resume_cut();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sleep_is_a_jump_of_the_wall_clock_only() {
        let s = Duration::from_secs;
        assert_eq!(slept_for(Some(s(5)), s(5)), None, "an ordinary tick");
        assert_eq!(slept_for(Some(s(12)), s(5)), None, "a clock set forward a little");
        assert_eq!(slept_for(None, s(5)), None, "a clock set back");
        assert_eq!(slept_for(Some(s(1805)), s(5)), Some(s(1800)), "half an hour asleep");
    }

    #[test]
    fn only_downloads_cut_by_the_network_go_on() {
        assert!(cut_by_network("RomM server unreachable (network): connection refused"));
        assert!(cut_by_network("transfer interrupted: connection reset by peer"));
        assert!(!cut_by_network("SHA-1 mismatch"));
        assert!(!cut_by_network("not enough free space"));
    }
}
