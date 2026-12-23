//! What a player says of their games, shared with their RomM account: favourites (RomM's
//! "Favorites" collection) and where they are with a game (to play, playing, finished, dropped).
//!
//! What is said here is kept here at once and put in an outbox, sent to RomM as soon as it answers.
//! What RomM says is read after each sync: it wins, except on what still waits in the outbox. The
//! first time, the favourites of both sides are joined; nothing is lost on either.
//!
//! Favourites need a permission profiles paired before Borne 0.4 did not ask for: RomM refuses
//! them, they stay here, and the settings say to pair the profile again (`denied`).

use crate::romm::{Client, RommError};
use crate::state::Shared;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

pub const STATUSES: [&str; 4] = ["todo", "playing", "finished", "dropped"];
/// One exchange with RomM at a time.
static BUSY: Mutex<()> = Mutex::new(());

/// Where the player is with a game, from RomM's own fields.
fn status_of(user: &Value) -> &'static str {
    if user["now_playing"] == true {
        return "playing";
    }
    match user["status"].as_str() {
        Some("finished" | "completed_100") => "finished",
        Some("retired" | "never_playing") => "dropped",
        _ if user["backlogged"] == true => "todo",
        Some("incomplete") => "playing",
        _ => "",
    }
}

/// The same, as RomM's fields.
fn fields_of(status: &str) -> Value {
    let romm = match status {
        "playing" => json!("incomplete"),
        "finished" => json!("finished"),
        "dropped" => json!("retired"),
        _ => Value::Null,
    };
    json!({ "backlogged": status == "todo", "now_playing": status == "playing", "status": romm })
}

pub fn set_status(app: &Shared, rom_id: i64, status: &str) -> Result<(), String> {
    if !status.is_empty() && !STATUSES.contains(&status) {
        return Err("status: todo, playing, finished, dropped or empty".into());
    }
    let (g, p) = (app.db.game(rom_id).ok_or("unknown game")?, app.active_profile().ok_or("unknown profile")?);
    app.db.set_status(&p.id, &g.group_key, status);
    app.db.outbox_put(&p.id, &g.group_key, "status", status, rom_id);
    send_soon(app);
    Ok(())
}

pub fn set_favourite(app: &Shared, rom_id: i64, on: bool) -> Result<(), String> {
    let (g, p) = (app.db.game(rom_id).ok_or("unknown game")?, app.active_profile().ok_or("unknown profile")?);
    app.db.set_favourite(&p.id, &g.group_key, on);
    app.db.outbox_put(&p.id, &g.group_key, "fav", if on { "1" } else { "" }, rom_id);
    send_soon(app);
    Ok(())
}

/// The active profile's RomM account refuses its favourites: it has to be paired again.
pub fn denied(app: &Shared) -> bool {
    app.active_profile().is_some_and(|p| app.db.setting(&denied_key(&p.id)).is_some_and(|v| v == "1"))
}

fn denied_key(profile: &str) -> String {
    format!("favourites_denied.{profile}")
}

fn send_soon(app: &Shared) {
    let app = app.clone();
    std::thread::spawn(move || {
        let _one = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        if let (Some(p), Some(client)) = (app.active_profile(), app.client()) {
            send(&app, &p.id, &client);
        }
    });
}

/// After a sync: RomM's side read, then what waits here sent.
pub fn sync(app: &Shared, client: &Client) {
    let Some(p) = app.active_profile() else { return };
    let _one = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    let mut changed = false;
    match client.rom_users() {
        Ok(list) => changed |= take_statuses(app, &p.id, &list),
        Err(e) => app.db.log("sync", &format!("games' status not read: {e}")),
    }
    match client.favourites() {
        Ok(Some((_, roms))) => changed |= take_favourites(app, &p.id, &roms),
        // No favourites there yet: those here are to send.
        Ok(None) => join(app, &p.id, &HashSet::new()),
        Err(e) => app.db.log("sync", &format!("favourites not read: {e}")),
    }
    send(app, &p.id, client);
    if changed {
        app.emit(json!({ "type": "library" }));
    }
}

/// What still waits to be sent: (group, kind).
fn waiting(app: &Shared, profile: &str) -> HashSet<(String, String)> {
    app.db.outbox(profile).into_iter().map(|o| (o.group_key, o.kind)).collect()
}

/// RomM's games with a word of the player: (rom id, status, when). Whether anything changed here.
fn take_statuses(app: &Shared, profile: &str, list: &[Value]) -> bool {
    let groups = app.db.groups_of_games();
    // A game's versions can say different things: the last one said counts.
    let mut said: HashMap<&String, (&str, &'static str)> = HashMap::new();
    for u in list {
        let status = status_of(u);
        let Some(k) = u["rom_id"].as_i64().and_then(|id| groups.get(&id)).filter(|_| !status.is_empty()) else { continue };
        let when = u["updated_at"].as_str().unwrap_or("");
        if said.get(k).is_none_or(|(w, _)| when > *w) {
            said.insert(k, (when, status));
        }
    }
    let here = app.db.statuses(profile);
    let waiting = waiting(app, profile);
    let mut changed = false;
    let all: HashSet<&String> = said.keys().copied().chain(here.keys()).collect();
    for k in all {
        let there = said.get(k).map(|s| s.1).unwrap_or("");
        if here.get(k).map(String::as_str).unwrap_or("") != there && !waiting.contains(&(k.clone(), "status".into())) {
            app.db.set_status(profile, k, there);
            changed = true;
        }
    }
    changed
}

fn favourites_here(app: &Shared, profile: &str) -> HashSet<String> {
    app.db.play_stats(profile).into_iter().filter(|(_, s)| s.2).map(|(k, _)| k).collect()
}

/// The first exchange with this server: the favourites only here are to send, never removed.
fn join(app: &Shared, profile: &str, there: &HashSet<String>) {
    let key = format!("favourites_joined.{profile}.{}", app.server_url().unwrap_or_default());
    if app.db.setting(&key).is_some() {
        return;
    }
    for k in favourites_here(app, profile).difference(there) {
        if let Some(g) = app.db.group(k).first() {
            app.db.outbox_put(profile, k, "fav", "1", g.rom_id);
        }
    }
    app.db.set_setting(&key, "1");
}

fn take_favourites(app: &Shared, profile: &str, roms: &[i64]) -> bool {
    let groups = app.db.groups_of_games();
    let there: HashSet<String> = roms.iter().filter_map(|r| groups.get(r).cloned()).collect();
    join(app, profile, &there);
    let here = favourites_here(app, profile);
    let waiting = waiting(app, profile);
    let mut changed = false;
    for k in here.symmetric_difference(&there).filter(|k| !waiting.contains(&((*k).clone(), "fav".into()))) {
        app.db.set_favourite(profile, k, there.contains(k));
        changed = true;
    }
    changed
}

/// Sends what waits; what RomM cannot take now (away, refused) waits on.
fn send(app: &Shared, profile: &str, client: &Client) {
    let mut collection: Option<Option<(i64, Vec<i64>)>> = None;
    let mut refused = false;
    for o in app.db.outbox(profile) {
        let versions: Vec<i64> = app.db.group(&o.group_key).iter().map(|g| g.rom_id).collect();
        // The game left the library: nothing to say of it any more.
        if versions.is_empty() {
            app.db.outbox_done(profile, &o);
            continue;
        }
        let rom = if versions.contains(&o.rom_id) { o.rom_id } else { versions[0] };
        let r = if o.kind == "status" {
            send_status(client, rom, &versions, &o.value)
        } else if refused {
            continue;
        } else {
            send_favourite(client, &mut collection, rom, &versions, !o.value.is_empty())
        };
        match r {
            Ok(()) => {
                app.db.outbox_done(profile, &o);
                if o.kind == "fav" {
                    app.db.set_setting(&denied_key(profile), "");
                }
            }
            // The favourites were just read with the same token: it may not change them.
            Err(RommError::Unauthorized) if o.kind == "fav" && collection.is_some() => {
                refused = true;
                if !denied(app) {
                    app.db.set_setting(&denied_key(profile), "1");
                    app.db.log("sync", "RomM refuses this profile's favourites: pair it again to share them");
                }
            }
            // A game RomM does not know, a request it cannot read: never sent, whatever the wait.
            Err(RommError::Http(c @ (400 | 404 | 422), _)) => {
                app.db.log("sync", &format!("{} of game {rom} refused by RomM ({c})", o.kind));
                app.db.outbox_done(profile, &o);
            }
            Err(_) => return,
        }
    }
}

/// The status goes on the version shown; another version that had one loses it.
fn send_status(client: &Client, rom: i64, versions: &[i64], status: &str) -> Result<(), RommError> {
    client.set_rom_user(rom, &fields_of(status))?;
    for v in versions.iter().filter(|v| **v != rom) {
        if !status_of(&client.rom_json(*v)?["rom_user"]).is_empty() {
            client.set_rom_user(*v, &fields_of(""))?;
        }
    }
    Ok(())
}

fn send_favourite(
    client: &Client,
    collection: &mut Option<Option<(i64, Vec<i64>)>>,
    rom: i64,
    versions: &[i64],
    on: bool,
) -> Result<(), RommError> {
    if collection.is_none() {
        *collection = Some(client.favourites()?);
    }
    let known = collection.as_mut().expect("just read");
    if known.is_none() {
        if !on {
            return Ok(());
        }
        *known = Some((client.create_favourites()?, vec![]));
    }
    let (id, roms) = known.as_mut().expect("just made");
    if on {
        if !versions.iter().any(|v| roms.contains(v)) {
            client.change_collection(*id, &[rom], true)?;
            roms.push(rom);
        }
    } else {
        let gone: Vec<i64> = versions.iter().copied().filter(|v| roms.contains(v)).collect();
        if !gone.is_empty() {
            client.change_collection(*id, &gone, false)?;
            roms.retain(|r| !gone.contains(r));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::sync::Arc;

    /// RomM's side: the favourites (None: no collection yet), each game's word, what it refuses.
    #[derive(Default)]
    struct Romm {
        favourites: Option<Vec<i64>>,
        users: HashMap<i64, Value>,
        refuse_favourites: bool,
    }

    fn answer(r: &mut Romm, method: &str, path: &str, body: &str) -> (u16, Value) {
        let body: Value = serde_json::from_str(body).unwrap_or(Value::Null);
        let roms = || body["rom_ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect::<Vec<_>>();
        let id = || path.split('/').nth(3).and_then(|i| i.split('?').next()).and_then(|i| i.parse::<i64>().ok()).unwrap_or(0);
        if method != "GET" && path.starts_with("/api/collections") && r.refuse_favourites {
            return (403, json!({}));
        }
        match (method, path) {
            ("GET", "/api/users/me") => (200, json!({ "id": 4, "username": "light" })),
            ("GET", "/api/collections") => {
                let mine =
                    r.favourites.iter().map(|f| json!({ "id": 9, "name": "Favorites", "is_favorite": true, "user_id": 4, "rom_ids": f }));
                // Someone else's, shared: never taken for the player's.
                let other = json!({ "id": 8, "name": "Favorites", "is_favorite": true, "user_id": 5, "rom_ids": [3] });
                (200, Value::Array(std::iter::once(other).chain(mine).collect()))
            }
            ("POST", "/api/collections?is_favorite=true") => {
                r.favourites = Some(vec![]);
                (201, json!({ "id": 9 }))
            }
            ("POST", "/api/collections/9/roms") => {
                r.favourites.as_mut().unwrap().extend(roms());
                (200, json!({}))
            }
            ("DELETE", "/api/collections/9/roms") => {
                let gone = roms();
                r.favourites.as_mut().unwrap().retain(|x| !gone.contains(x));
                (200, json!({}))
            }
            ("PUT", p) if p.ends_with("/props") => {
                r.users.insert(id(), body);
                (200, json!({}))
            }
            ("GET", p) if p.starts_with("/api/roms?") => {
                let items: Vec<Value> = r.users.iter().map(|(id, u)| json!({ "id": id, "rom_user": u })).collect();
                (200, json!({ "total": items.len(), "items": items }))
            }
            ("GET", _) => (200, json!({ "id": id(), "rom_user": r.users.get(&id()).cloned().unwrap_or(json!({})) })),
            _ => (404, json!({})),
        }
    }

    fn serve(state: Arc<Mutex<Romm>>) -> String {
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
                let (m, path) = (p.next().unwrap(), p.next().unwrap());
                let (code, v) = answer(&mut state.lock().unwrap(), m, path, &String::from_utf8_lossy(&body));
                let v = v.to_string();
                let _ = write!(r.get_mut(), "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{v}", v.len());
            }
        });
        base
    }

    /// Four games, the first with two versions (1 and 10).
    fn setup(root: &std::path::Path, romm: Romm) -> (Shared, Client, Arc<Mutex<Romm>>) {
        let app = crate::state::test_app(root, Default::default());
        let state = Arc::new(Mutex::new(romm));
        let base = serve(state.clone());
        app.db.set_setting("romm_url", &base);
        app.db.add_profile("p", "Light").unwrap();
        app.db.set_setting("active_profile", "p");
        let rom = |id: i64, igdb: i64| json!({ "id": id, "platform_slug": "gba", "fs_name": format!("G{igdb} ({id}).gba"), "name": format!("G{igdb}"), "igdb_id": igdb });
        let roms: Vec<_> =
            [(1, 1), (10, 1), (2, 2), (3, 3), (4, 4)].iter().filter_map(|(i, g)| crate::catalog::map_rom(&rom(*i, *g))).collect();
        app.db.upsert_games(&roms, 1);
        (app, Client::new(&base, Some("t".into())), state)
    }

    fn favourites(app: &Shared) -> Vec<String> {
        let mut l: Vec<_> = favourites_here(app, "p").into_iter().collect();
        l.sort();
        l
    }

    #[test]
    fn favourites_are_joined_once_then_follow_either_side() {
        let root = tempfile::tempdir().unwrap();
        let (app, client, romm) = setup(root.path(), Romm { favourites: Some(vec![2]), ..Default::default() });
        app.db.set_favourite("p", "gba:igdb_id:1", true);
        sync(&app, &client);
        assert_eq!(favourites(&app), ["gba:igdb_id:1", "gba:igdb_id:2"], "both sides', not the other account's");
        assert_eq!(romm.lock().unwrap().favourites, Some(vec![2, 1]));
        assert!(app.db.outbox("p").is_empty());
        // Taken out on RomM: gone here. Added there on another version of a game: here too.
        romm.lock().unwrap().favourites = Some(vec![10]);
        sync(&app, &client);
        assert_eq!(favourites(&app), ["gba:igdb_id:1"]);
        // Taken out here: whichever version RomM has.
        app.db.set_favourite("p", "gba:igdb_id:1", false);
        app.db.outbox_put("p", "gba:igdb_id:1", "fav", "", 1);
        sync(&app, &client);
        assert_eq!((favourites(&app).len(), romm.lock().unwrap().favourites.clone()), (0, Some(vec![])));
    }

    #[test]
    fn favourites_refused_stay_here_until_the_profile_is_paired_again() {
        let root = tempfile::tempdir().unwrap();
        let (app, client, romm) = setup(root.path(), Romm { refuse_favourites: true, ..Default::default() });
        app.db.set_favourite("p", "gba:igdb_id:1", true);
        for _ in 0..2 {
            sync(&app, &client);
            assert_eq!(favourites(&app), ["gba:igdb_id:1"]);
            assert!(denied(&app));
        }
        // A word on another game goes through all the same.
        app.db.set_status("p", "gba:igdb_id:2", "todo");
        app.db.outbox_put("p", "gba:igdb_id:2", "status", "todo", 2);
        romm.lock().unwrap().refuse_favourites = false;
        sync(&app, &client);
        assert!(!denied(&app));
        assert_eq!(romm.lock().unwrap().favourites, Some(vec![1]), "the collection made, the game in it");
        assert_eq!(status_of(&romm.lock().unwrap().users[&2]), "todo");
    }

    #[test]
    fn a_status_goes_to_romm_and_comes_back_from_it() {
        let root = tempfile::tempdir().unwrap();
        let users = HashMap::from([
            (10, json!({ "status": "finished", "updated_at": "2026-01-01" })),
            (3, json!({ "status": "completed_100", "updated_at": "2026-01-01" })),
        ]);
        let (app, client, romm) = setup(root.path(), Romm { users, ..Default::default() });
        sync(&app, &client);
        assert_eq!(
            app.db.statuses("p"),
            HashMap::from([("gba:igdb_id:1".into(), "finished".into()), ("gba:igdb_id:3".into(), "finished".into())])
        );
        // Said here on the other version: the one RomM had a word on loses it.
        for (k, rom, s) in [("gba:igdb_id:1", 1, "playing"), ("gba:igdb_id:4", 4, "dropped")] {
            app.db.set_status("p", k, s);
            app.db.outbox_put("p", k, "status", s, rom);
        }
        sync(&app, &client);
        {
            let r = romm.lock().unwrap();
            assert_eq!([1, 10, 4, 3].map(|i| status_of(&r.users[&i])), ["playing", "", "dropped", "finished"]);
        }
        // Taken away on RomM.
        romm.lock().unwrap().users.remove(&4);
        sync(&app, &client);
        assert_eq!(app.db.statuses("p").len(), 2);
        for s in STATUSES {
            assert_eq!(status_of(&fields_of(s)), s);
        }
    }
}
