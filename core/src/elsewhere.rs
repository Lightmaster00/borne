//! What the player played on another device, picked up here.
//!
//! RomM knows when each account last played a game, on any device. Every two minutes while Borne is
//! open (and after a sync, a wake, a change of profile) that list is read: the home's row follows
//! it, and the save states another device left since are brought here with their picture, so that
//! "Resume" is offered before the game is ever started here. A game's page asks for its own when
//! it opens. Saves in the game are still exchanged as the game starts (`savesync::pull`), where
//! the player is asked when both sides changed.
//!
//! Only RetroArch has save states Borne can exchange, and only the same core reads them.

use crate::romm::Client;
use crate::state::Shared;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(120);
/// A game's page opened again and again asks once in that time.
const AGAIN: Duration = Duration::from_secs(20);
/// The games read at each look, the last played first.
const RECENT: usize = 12;
/// Not offered to resume after that (as on the home).
const DAYS: i64 = 30 * 86_400;

pub fn watch(app: &Shared) {
    let app = app.clone();
    let _ = std::thread::Builder::new().name("borne-elsewhere".into()).spawn(move || {
        let (mut last, mut who): (Option<Instant>, Option<String>) = (None, None);
        loop {
            std::thread::sleep(Duration::from_secs(5));
            let now = app.active_profile().map(|p| p.id);
            if last.is_some_and(|t| t.elapsed() < EVERY) && now == who {
                continue;
            }
            (last, who) = (Some(Instant::now()), now);
            refresh(&app);
        }
    });
}

/// Reads what was played last on any device. Nothing while a game runs: the network is its own.
pub fn refresh(app: &Shared) {
    if crate::emulators::playing() || !crate::savesync::enabled(app) {
        return;
    }
    let (Some(p), Some(client)) = (app.active_profile(), app.client()) else { return };
    let Ok(list) = client.recently_played(RECENT) else { return };
    let mut moved = false;
    for (rom_id, played) in list {
        let Some(g) = app.db.game(rom_id) else { continue };
        moved |= app.db.played_elsewhere(&p.id, &g.group_key, played);
        // Its save states, once for each time it was played.
        let key = format!("elsewhere.{}.{rom_id}", p.id);
        if crate::db::now() - played > DAYS || app.db.setting(&key).as_deref() == Some(&played.to_string()) {
            continue;
        }
        if g.local_state != "local" && !g.linked {
            continue;
        }
        if states_of(app, &client, &p.id, rom_id).is_ok() {
            app.db.set_setting(&key, &played.to_string());
        }
    }
    if moved {
        app.emit(json!({ "type": "library" }));
    }
}

/// A game's page was opened: its save states on RomM, in the background.
pub fn look(app: &Shared, rom_id: i64) {
    static ASKED: OnceLock<Mutex<HashMap<(String, i64), Instant>>> = OnceLock::new();
    let Some(p) = app.active_profile() else { return };
    if crate::emulators::playing() || !crate::savesync::enabled(app) {
        return;
    }
    {
        let mut asked = ASKED.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        asked.retain(|_, t| t.elapsed() < AGAIN);
        if asked.contains_key(&(p.id.clone(), rom_id)) {
            return;
        }
        asked.insert((p.id.clone(), rom_id), Instant::now());
    }
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(client) = app.client() {
            let _ = states_of(&app, &client, &p.id, rom_id);
        }
    });
}

fn states_of(app: &Shared, client: &Client, profile: &str, rom_id: i64) -> Result<(), String> {
    let Some((system, core, rom)) = crate::emulators::retroarch_game(app, rom_id) else { return Ok(()) };
    let notes = crate::savesync::pull_states(app, client, profile, rom_id, &system, &rom, &core)?;
    if !notes.is_empty() {
        for n in &notes {
            app.db.log("saves", &format!("{}: {n}", app.db.game(rom_id).map(|g| g.name).unwrap_or_default()));
        }
        app.emit(json!({ "type": "states", "rom_id": rom_id }));
    }
    Ok(())
}

/// "Borne – console (Light)", as Borne names a device at pairing, is "console".
pub fn device_name(name: &str) -> String {
    let n = name.strip_prefix("Borne – ").unwrap_or(name);
    n.rfind(" (").filter(|_| n.len() < name.len() && n.ends_with(')')).map(|i| &n[..i]).unwrap_or(n).trim().to_string()
}

/// The name of the device a state on RomM comes from ("" when RomM does not say).
pub fn origin(client: &Client, names: &mut Option<HashMap<String, String>>, state: &Value) -> String {
    let Some(id) = state["origin_device_id"].as_str() else { return String::new() };
    names.get_or_insert_with(|| client.device_names().unwrap_or_default()).get(id).map(|n| device_name(n)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Arc;

    type State = (String, String, String, Vec<u8>, Option<Vec<u8>>, i64);
    /// RomM's side: the states received (name, core, device, content, picture) and when.
    #[derive(Default)]
    struct Romm {
        states: Vec<State>,
        played: i64,
    }

    /// The parts of a form: (field, file name, content).
    fn parts(body: &[u8]) -> Vec<(String, String, Vec<u8>)> {
        let text: String = body.iter().map(|b| *b as char).collect();
        let boundary = text.split("\r\n").next().unwrap().to_string();
        let one = |p: &str| {
            let (head, data) = p.split_once("\r\n\r\n")?;
            let at = |k: &str| head.split(&format!("{k}=\"")).nth(1).and_then(|v| v.split('"').next()).unwrap_or("").to_string();
            Some((at(" name"), at("filename"), data.strip_suffix("\r\n")?.chars().map(|c| c as u8).collect()))
        };
        text.split(&boundary).filter_map(one).collect()
    }

    fn answer(r: &mut Romm, method: &str, path: &str, body: &[u8]) -> (u16, Vec<u8>) {
        let arg = |k: &str| path.split(&format!("{k}=")).nth(1).and_then(|v| v.split('&').next()).unwrap_or("").to_string();
        let id = || path.split('/').nth(3).and_then(|i| i.parse::<usize>().ok()).unwrap_or(0);
        let view = |all: &[State], i: usize| {
            let s = &all[i];
            // As RomM does: the game's last picture, whichever state it is of.
            let shot = all.iter().enumerate().rfind(|(_, s)| s.4.is_some());
            json!({ "id": i, "file_name": s.0, "emulator": s.1, "origin_device_id": s.2, "updated_at": crate::db::iso_utc(s.5),
                    "screenshot": shot.map(|(n, s)| json!({ "id": n, "file_name": format!("{}.png", s.0) })) })
        };
        let v = match (method, path.split('?').next().unwrap()) {
            ("GET", "/api/roms") => {
                json!({ "total": 1, "items": [{ "id": 1, "rom_user": { "last_played": crate::db::iso_utc(r.played) } }] })
            }
            ("GET", "/api/devices") => {
                json!([{ "id": "deck", "name": "Borne – steamdeck (Light)" }, { "id": "tv", "name": "Borne – salon (Light)" }])
            }
            ("GET", "/api/saves") => json!([]),
            ("GET", "/api/states") => (0..r.states.len()).map(|i| view(&r.states, i)).collect(),
            ("POST", "/api/states") => {
                let p = parts(body);
                let of = |f: &str| p.iter().find(|x| x.0 == f);
                let s = of("stateFile").unwrap();
                r.states.retain(|x| x.0 != s.1);
                r.states.push((
                    s.1.clone(),
                    arg("emulator"),
                    arg("device_id"),
                    s.2.clone(),
                    of("screenshotFile").map(|p| p.2.clone()),
                    r.played,
                ));
                view(&r.states, r.states.len() - 1)
            }
            ("GET", p) if p.starts_with("/api/states/") => return (200, r.states[id()].3.clone()),
            ("GET", p) if p.starts_with("/api/screenshots/") => return (200, r.states[id()].4.clone().unwrap()),
            _ => return (404, vec![]),
        };
        (200, v.to_string().into_bytes())
    }

    struct Device {
        app: Shared,
        client: Client,
        rom: PathBuf,
        states: PathBuf,
        _root: tempfile::TempDir,
    }

    /// A device with the game installed, its profile paired.
    fn device(base: &str, id: &str) -> Device {
        let root = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(root.path(), Default::default());
        app.paths.ensure().unwrap();
        app.db.set_setting("romm_url", base);
        app.db.add_profile("p", "Light").unwrap();
        app.db.set_paired("p", "light", 1, id);
        app.db.set_setting("active_profile", "p");
        crate::secrets::store(&app.paths, "p", "t").unwrap();
        let v =
            json!({ "id": 1, "platform_id": 1, "platform_slug": "gba", "fs_name": "Golden (Europe).gba", "name": "Golden", "igdb_id": 1 });
        app.db.upsert_games(&[crate::catalog::map_rom(&v).unwrap()], 1);
        let dir = app.paths.library().join("gba/1");
        std::fs::create_dir_all(&dir).unwrap();
        let rom = dir.join("Golden (Europe).gba");
        std::fs::write(&rom, b"rom").unwrap();
        app.db.set_local(1, &dir.to_string_lossy(), &rom.to_string_lossy(), 3);
        let states = app.paths.profiles().join("p/states/gba");
        std::fs::create_dir_all(&states).unwrap();
        Device { client: Client::new(base, Some("t".into())), app, rom, states, _root: root }
    }

    impl Device {
        /// The game was played here: where the player left off, sent as after a game.
        fn play(&self, core: &str, content: &[u8]) {
            std::fs::write(self.states.join("Golden (Europe).state.auto"), content).unwrap();
            std::fs::write(self.states.join("Golden (Europe).state.auto.png"), [content, b" picture"].concat()).unwrap();
            crate::savesync::push(&self.app, "p", 1, "gba", "retroarch", &self.rom, core).unwrap();
        }
        fn read(&self, name: &str) -> Vec<u8> {
            std::fs::read(self.states.join(name)).unwrap_or_default()
        }
        fn auto(&self) -> Value {
            crate::emulators::states(&self.app, 1).into_iter().find(|s| s["slot"] == "auto").unwrap_or(Value::Null)
        }
    }

    #[test]
    fn a_game_left_on_one_device_is_resumed_on_the_other_and_back() {
        let romm = Arc::new(Mutex::new(Romm::default()));
        let r = romm.clone();
        let base = crate::romm::fake(move |m, p, b| answer(&mut r.lock().unwrap(), m, p, b));
        let (deck, tv) = (device(&base, "deck"), device(&base, "tv"));
        let core = crate::emulators::retroarch_game(&tv.app, 1).expect("played with RetroArch").1;
        let t0 = crate::db::now() - 3600;

        romm.lock().unwrap().played = t0;
        deck.play(&core, b"\x00\xffroute 29");
        refresh(&tv.app);
        assert_eq!(tv.read("Golden (Europe).state.auto"), b"\x00\xffroute 29");
        assert_eq!(tv.read("Golden (Europe).state.auto.png"), b"\x00\xffroute 29 picture");
        let s = tv.auto();
        assert_eq!((s["device"].as_str(), s["modified"].as_i64(), s["picture"].as_bool()), (Some("steamdeck"), Some(t0), Some(true)));
        assert_eq!(tv.app.db.play_stats("p")["gba:igdb_id:1"].0, Some(t0), "the home's row follows");
        assert_eq!(deck.auto()["device"], Value::Null, "left off here");

        // Played on from there, then back on the first.
        romm.lock().unwrap().played = t0 + 1800;
        tv.play(&core, b"azalea");
        assert_eq!(tv.auto()["device"], Value::Null, "now it is from here");
        refresh(&deck.app);
        assert_eq!((deck.read("Golden (Europe).state.auto"), deck.auto()["device"].clone()), (b"azalea".to_vec(), json!("salon")));

        // Played here since, without the network: the older one of RomM never replaces it.
        std::fs::write(deck.states.join("Golden (Europe).state.auto"), b"ilex forest").unwrap();
        romm.lock().unwrap().states.last_mut().unwrap().5 += 60;
        romm.lock().unwrap().played += 60;
        refresh(&deck.app);
        assert_eq!(deck.read("Golden (Europe).state.auto"), b"ilex forest");
    }

    #[test]
    fn another_cores_state_is_left_where_it_is() {
        let romm = Arc::new(Mutex::new(Romm { played: crate::db::now() - 60, ..Default::default() }));
        let r = romm.clone();
        let base = crate::romm::fake(move |m, p, b| answer(&mut r.lock().unwrap(), m, p, b));
        let (deck, tv) = (device(&base, "deck"), device(&base, "tv"));
        deck.play("another_core", b"unreadable");
        assert_eq!(pull(&tv), Vec::<String>::new());
        assert!(tv.auto().is_null());
        // A name that would leave the folder.
        let core = crate::emulators::retroarch_game(&tv.app, 1).unwrap().1;
        let bad = ("Golden (Europe).state/../../../x".to_string(), core, String::new(), b"x".to_vec(), None, crate::db::now());
        romm.lock().unwrap().states.push(bad);
        assert_eq!(pull(&tv), Vec::<String>::new());
    }

    fn pull(d: &Device) -> Vec<String> {
        let (system, core, rom) = crate::emulators::retroarch_game(&d.app, 1).unwrap();
        crate::savesync::pull_states(&d.app, &d.client, "p", 1, &system, &rom, &core).unwrap()
    }

    #[test]
    fn devices_are_named_as_the_player_knows_them() {
        assert_eq!(device_name("Borne – steamdeck (Light)"), "steamdeck");
        assert_eq!(device_name("Borne – pc (salon) (Light)"), "pc (salon)");
        assert_eq!(device_name("Mon téléphone (perso)"), "Mon téléphone (perso)");
    }
}
