//! Hack-ROMs: games made by players out of an official one (Pokémon Radical Red out of FireRed).
//!
//! RomM keeps a hack as a game of its own, tagged in its file name ("Pokemon Radical Red
//! (Hack).gba"), or made by its patcher ("Pokemon FireRed (USA) (patched-Radical Red).gba"). RomM
//! may still match it to the official game (same id, same sheet): Borne would then show it as one
//! more version of that game. So a hack has a group key of its own (`<console>:hack:<title>`), is
//! never joined to the official game (`library::merge_groups`), keeps its own title whatever
//! ScreenScraper says, and is shown as a hack. The versions of one hack ("v4.0", "v4.1") are
//! grouped together, the latest first. A translation is not a hack: it stays a version of its game.
//!
//! A file name that does not say it, or says it wrongly, is put right by the player (`set`, a
//! game's settings): the choice is kept per server and game, and read before the name (`marked`).

use crate::library::normalize_title;
use crate::state::Shared;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MARK: &str = ":hack:";
/// What RomM's patcher adds to the name of the file it makes.
const PATCHED: &str = "patched-";
/// Where a RomM game carries what the player said of it (never sent by RomM).
const SAID: &str = "borne_hack";

/// Whether a group is a hack's.
pub fn is_hack(group_key: &str) -> bool {
    group_key.contains(MARK)
}

/// The tags of a file name: what its parentheses and brackets hold.
fn tags_of(fs_name: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur: Option<String> = None;
    for c in fs_name.chars() {
        match c {
            '(' | '[' => cur = Some(String::new()),
            ')' | ']' => out.extend(cur.take().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())),
            c => {
                if let Some(t) = cur.as_mut() {
                    t.push(c);
                }
            }
        }
    }
    out
}

fn words(s: &str) -> Vec<String> {
    normalize_title(s).split(' ').map(String::from).collect()
}

fn is_translation(tag: &str) -> bool {
    words(tag).iter().any(|w| w.starts_with("translat") || w.starts_with("traduc") || w == "trad")
}

/// "Hack", "Hack by X", "Rom Hack", "Romhack": the word itself, never "Hacker" or ".hack".
fn says_hack(tag: &str) -> bool {
    words(tag).iter().any(|w| matches!(w.as_str(), "hack" | "hacks" | "romhack" | "romhacks" | "hackrom" | "hackroms"))
}

fn patched_name(tag: &str) -> Option<&str> {
    let head = tag.get(..PATCHED.len())?;
    head.eq_ignore_ascii_case(PATCHED).then(|| tag[PATCHED.len()..].trim()).filter(|n| !n.is_empty())
}

/// A file name without its extension and tags, its spaces tidied ("Pokemon Radical Red").
fn bare_title(fs_name: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in without_extension(fs_name).chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            '_' if depth == 0 => out.push(' '),
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The name without its extension: letters in it, so the ".1" of a folder named "… v4.1" stays.
fn without_extension(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, ext))
            if !stem.is_empty()
                && (2..=5).contains(&ext.len())
                && ext.chars().all(|c| c.is_ascii_alphanumeric())
                && ext.chars().any(|c| c.is_ascii_alphabetic()) =>
        {
            stem
        }
        _ => name,
    }
}

/// A word that is a version number: "v4.1", "4.1", "v2", "v1.2b" (never a bare "2": a sequel).
fn version_word(w: &str) -> Option<Vec<u32>> {
    let (v, rest) = match w.strip_prefix(['v', 'V']) {
        Some(r) => (true, r),
        None => (false, w),
    };
    let rest = rest.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let parts: Option<Vec<u32>> = rest.split('.').map(|p| p.parse().ok()).collect();
    parts.filter(|p| v || p.len() > 1)
}

/// The version a hack's file name gives, to put the latest first; empty when it gives none.
pub fn version_of(fs_name: &str) -> Vec<u32> {
    without_extension(fs_name)
        .split(|c: char| c.is_whitespace() || "()[]_-".contains(c))
        .filter_map(version_word)
        .next_back()
        .unwrap_or_default()
}

/// The hack's own title, when this RomM game is a hack: the patch's name for a file RomM's
/// patcher made, else the file's name without its tags.
pub fn title_of(rom: &Value) -> Option<String> {
    let said = rom[SAID].as_bool();
    if said == Some(false) {
        return None;
    }
    let fs_name = rom["fs_name"].as_str().unwrap_or("");
    let mut tags = tags_of(fs_name);
    tags.extend(rom["tags"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(String::from)));
    if let Some(p) = tags.iter().find_map(|t| patched_name(t)) {
        if is_translation(p) && said.is_none() {
            return None;
        }
        let name = without_extension(p).replace('_', " ");
        return Some(name.split_whitespace().collect::<Vec<_>>().join(" "));
    }
    if said.is_none() && !tags.iter().any(|t| says_hack(t) && !is_translation(t)) {
        return None;
    }
    let file = bare_title(fs_name);
    // A name RomM holds for a game it matched to nothing is the player's own (typed in RomM).
    let given = rom["name"].as_str().map(str::trim).filter(|n| !n.is_empty() && *n != fs_name);
    match given {
        Some(n) if !crate::library::matched(rom) => Some(bare_title(n)).filter(|t| !t.is_empty()).or(Some(file)),
        _ => Some(file),
    }
    .filter(|t| !t.is_empty())
}

/// A hack's group: its title without its version number.
pub fn key(platform: &str, title: &str) -> String {
    let mut kept: Vec<&str> = title.split_whitespace().collect();
    while kept.len() > 1 && version_word(kept[kept.len() - 1]).is_some() {
        kept.pop();
    }
    format!("{platform}{MARK}{}", normalize_title(&kept.join(" ")))
}

/// The game RomM matched the hack to, when it is not the hack itself: the one it is made from.
pub fn made_from(rom: &Value, title: &str) -> Option<String> {
    if !crate::library::matched(rom) {
        return None;
    }
    let name = rom["name"].as_str().map(str::trim).filter(|n| !n.is_empty())?;
    let platform = "x";
    let plain = |s: &str| crate::library::title_sort_key(s);
    (key(platform, &plain(name)) != key(platform, &plain(title))).then(|| name.to_string())
}

fn marks_key(app: &Shared) -> String {
    format!("hack_marks.{}", app.server_url().unwrap_or_default())
}

/// What the player said: game id -> a hack, or not one.
fn marks(app: &Shared) -> HashMap<String, bool> {
    app.db.setting(&marks_key(app)).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// RomM's games with what the player said of them, before they are read (`title_of`).
pub fn marked(app: &Shared, mut roms: Vec<Value>) -> Vec<Value> {
    let marks = marks(app);
    if !marks.is_empty() {
        for v in &mut roms {
            if let Some(on) = v["id"].as_i64().and_then(|id| marks.get(&id.to_string())) {
                v[SAID] = json!(on);
            }
        }
    }
    roms
}

/// The player says a game is a hack, or is not one: it changes side at once. "Not a hack" holds
/// for every version of it; "a hack" for this version, the others may be the official game.
pub fn set(app: &Shared, rom_id: i64, on: bool) -> Result<(), String> {
    let g = app.db.game(rom_id).ok_or("unknown game")?;
    let mut ids = vec![rom_id];
    if !on {
        ids.extend(app.db.group(&g.group_key).iter().map(|v| v.rom_id).filter(|i| *i != rom_id));
    }
    let client = app.client().ok_or("RomM unreachable")?;
    let mut roms = vec![];
    for id in &ids {
        roms.push(client.rom_json(*id).map_err(|e| e.to_string())?);
    }
    let mut marks = marks(app);
    for v in &roms {
        let id = v["id"].as_i64().unwrap_or(rom_id).to_string();
        // Nothing to keep when the name already says so.
        if title_of(v).is_some() == on {
            marks.remove(&id);
        } else {
            marks.insert(id, on);
        }
    }
    app.db.set_setting(&marks_key(app), &json!(marks).to_string());
    crate::catalog::read_again(app, roms);
    Ok(())
}

/// The save a hack's new version starts from when it has none: a copy of the one last played
/// among its versions up to this one, which keeps its own. Save states are left: they hold the
/// old version's program. Returns the file name of the version it comes from.
pub fn carry_save(app: &Shared, profile: &str, rom_id: i64, system: &str, program: &str, rom: &Path) -> Option<String> {
    let g = app.db.game(rom_id).filter(|g| is_hack(&g.group_key))?;
    let mine = crate::savesync::items(app, profile, system, program, rom).into_iter().find(|i| !i.folder)?.local;
    if mine.exists() {
        return None;
    }
    let version = version_of(&g.fs_name);
    let mains: HashMap<i64, String> = app.db.local_games().into_iter().map(|(id, _, main, _)| (id, main)).collect();
    let mut found: Vec<(std::time::SystemTime, PathBuf, String)> = vec![];
    for v in app.db.group(&g.group_key).into_iter().filter(|v| v.rom_id != rom_id && version_of(&v.fs_name) <= version) {
        // Its file here, or the name RomM gives it once deleted from this device.
        for name in mains.get(&v.rom_id).map(String::as_str).into_iter().chain([v.fs_name.as_str()]) {
            for i in crate::savesync::items(app, profile, system, program, Path::new(name)) {
                if let Some(t) =
                    std::fs::metadata(&i.local).ok().filter(|m| !i.folder && m.is_file() && m.len() > 0).and_then(|m| m.modified().ok())
                {
                    found.push((t, i.local, v.fs_name.clone()));
                }
            }
        }
    }
    let (_, from, name) = found.into_iter().max()?;
    // Written whole or not at all.
    std::fs::create_dir_all(mine.parent()?).ok()?;
    let part = mine.with_extension("part");
    std::fs::copy(&from, &part).and_then(|_| std::fs::rename(&part, &mine)).ok()?;
    Some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(fs: &str) -> Option<String> {
        title_of(&json!({ "fs_name": fs, "name": "Pokémon FireRed Version", "igdb_id": 1514 }))
    }

    #[test]
    fn hacks_from_their_file_names() {
        assert_eq!(title("Pokemon Radical Red (Hack).gba").as_deref(), Some("Pokemon Radical Red"));
        assert_eq!(title("Pokemon Unbound v2.1 [Hack by Skeli].gba").as_deref(), Some("Pokemon Unbound v2.1"));
        assert_eq!(title("Pokemon_Gaia (RomHack).gba").as_deref(), Some("Pokemon Gaia"));
        // Made by RomM's patcher: the patch's name.
        assert_eq!(title("Pokemon FireRed (USA) (patched-Radical Red v4.1).gba").as_deref(), Some("Radical Red v4.1"));
        assert_eq!(title("Pokemon FireRed (USA) (patched-radical_red.bps).gba").as_deref(), Some("radical red"));
        // Not hacks.
        assert_eq!(title("Pokemon FireRed (USA).gba"), None);
        assert_eq!(title(".hack--Infection (USA).iso"), None);
        assert_eq!(title("Hacker (Europe).nes"), None);
        assert_eq!(title("Mother 3 (Japan) (patched-English Translation).gba"), None);
    }

    #[test]
    fn a_tag_in_romm_is_enough_and_a_typed_name_is_kept() {
        let v = json!({ "fs_name": "prism.gbc", "name": "Pokémon Prism", "tags": ["Hack"] });
        assert_eq!(title_of(&v).as_deref(), Some("Pokémon Prism"));
        assert_eq!(made_from(&v, "Pokémon Prism"), None);
    }

    /// What the player says comes before what the file name says, both ways.
    #[test]
    fn the_player_has_the_last_word() {
        let said =
            |fs: &str, on: bool| title_of(&json!({ "fs_name": fs, "name": "Pokémon FireRed Version", "igdb_id": 1514, "borne_hack": on }));
        assert_eq!(said("Pokemon Unbound.gba", true).as_deref(), Some("Pokemon Unbound"));
        assert_eq!(said("Pokemon Radical Red (Hack).gba", false), None);
        assert_eq!(said("Pokemon FireRed (USA) (patched-Radical Red).gba", false), None);
    }

    #[test]
    fn versions_of_one_hack_together() {
        assert_eq!(key("gba", "Pokemon Radical Red v4.0"), key("gba", "Pokemon Radical Red v4.1"));
        assert_eq!(key("gba", "Pokemon Radical Red"), "gba:hack:pokemon radical red");
        assert_ne!(key("gba", "Pokemon Clover 2"), key("gba", "Pokemon Clover"));
        assert!(is_hack("gba:hack:pokemon radical red") && !is_hack("gba:name:hack"));
        assert!(version_of("Radical Red (Hack) (v4.10).gba") > version_of("Radical Red (Hack) (v4.9).gba"));
        assert_eq!(version_of("Pokemon Unbound 2.1 (Hack)"), vec![2, 1]);
        assert!(version_of("Pokemon FireRed (USA).gba").is_empty());
    }

    #[test]
    fn the_latest_version_shown_unless_another_is_installed() {
        let row = |id: i64, fs: &str, regions: &str| crate::db::GameRow {
            rom_id: id,
            fs_name: fs.into(),
            group_key: "nes:hack:redux".into(),
            regions: Some(regions.into()),
            ..Default::default()
        };
        // The older one names a region, as a file of RomM's patcher does: the latest still wins.
        let mut v = vec![row(1, "Odyssey (USA) (patched-Redux v1.2).nes", "USA"), row(2, "Redux v1.3 (Hack).nes", "")];
        assert_eq!(crate::library::pick(&v, None, "en").rom_id, 2);
        // Two builds of one number: the one added last.
        let twins = vec![row(1, "Redux v1.3a (Hack).nes", ""), row(2, "Redux v1.3b (Hack).nes", "")];
        assert_eq!(crate::library::pick(&twins, None, "en").rom_id, 2);
        v[0].local_state = "local".into();
        assert_eq!(crate::library::pick(&v, None, "en").rom_id, 1);
    }

    #[test]
    fn the_game_a_hack_is_made_from() {
        let v = json!({ "name": "Pokémon FireRed Version", "igdb_id": 1514 });
        assert_eq!(made_from(&v, "Pokemon Radical Red").as_deref(), Some("Pokémon FireRed Version"));
        // RomM knew the hack itself: accents and versions aside, the same name.
        let v = json!({ "name": "Pokémon Radical Red", "igdb_id": 9 });
        assert_eq!(made_from(&v, "Pokemon Radical Red v4.1"), None);
    }

    /// A RomM that answers with one game.
    fn romm_saying(game: Value) -> String {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for c in l.incoming() {
                let mut c = c.unwrap();
                let _ = c.read(&mut [0u8; 4096]);
                let v = game.to_string();
                let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{v}", v.len());
            }
        });
        base
    }

    /// Put on the hacks' side by the player, a game keeps its favourite, its play time and its
    /// settings, stays there at the next listing, and comes back with them.
    #[test]
    fn a_game_changes_side_and_keeps_what_the_player_has_on_it() {
        let root = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(root.path(), Default::default());
        let rom = json!({ "id": 7, "platform_id": 1, "platform_slug": "gba", "fs_name": "Pokemon Unbound.gba", "name": "Pokemon Unbound" });
        app.paths.ensure().unwrap();
        app.db.set_setting("romm_url", &romm_saying(rom.clone()));
        app.db.add_profile("p", "Light").unwrap();
        app.db.set_paired("p", "light", 1, "d");
        app.db.set_setting("active_profile", "p");
        crate::secrets::store(&app.paths, "p", "rmm_test").unwrap();
        let listed = || app.db.upsert_games(&[crate::catalog::map_rom(&marked(&app, vec![rom.clone()])[0]).unwrap()], 1);
        listed();
        let key = app.db.game(7).unwrap().group_key;
        app.db.set_favourite("p", &key, true);
        app.db.record_play("p", &key, 90);
        app.db.set_setting(&format!("display.game.{key}.shader"), "crt");

        set(&app, 7, true).unwrap();
        listed();
        let hack = app.db.game(7).unwrap().group_key;
        assert!(is_hack(&hack), "{hack}");
        assert_eq!(app.db.play_stats("p").get(&hack).map(|(_, s, f)| (*s, *f)), Some((90, true)));
        assert_eq!(app.db.setting(&format!("display.game.{hack}.shader")).as_deref(), Some("crt"));

        set(&app, 7, false).unwrap();
        assert_eq!(app.db.game(7).unwrap().group_key, key);
        assert_eq!(app.db.play_stats("p").get(&key).map(|(_, s, f)| (*s, *f)), Some((90, true)));
        // Said as its name says it: nothing left to remember.
        assert!(marks(&app).is_empty());
    }

    /// The new version of a hack starts from the save of the one before, once; an older version
    /// never takes a newer one's, and an official game nobody's.
    #[test]
    fn a_new_version_goes_on_from_the_save_of_the_one_before() {
        let root = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(root.path(), Default::default());
        let names = ["Redux v1.2 (Hack).gba", "Redux v1.3 (Hack).gba", "Redux v1.1 (Hack).gba", "Odyssey (USA).gba"];
        let roms = names.iter().zip(1..).map(|(n, id)| json!({ "id": id, "platform_slug": "gba", "fs_name": n, "name": n, "igdb_id": 3 }));
        let roms: Vec<_> = roms.filter_map(|v| crate::catalog::map_rom(&v)).collect();
        app.db.upsert_games(&roms, 1);
        let dir = app.paths.profiles().join("p/saves/gba");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Redux v1.2 (Hack).srm"), b"badges").unwrap();
        let carry = |id: i64| carry_save(&app, "p", id, "gba", "retroarch", Path::new(names[id as usize - 1]));
        assert_eq!((carry(3), carry(4)), (None, None));
        assert_eq!(carry(2).as_deref(), Some(names[0]));
        assert_eq!(std::fs::read(dir.join("Redux v1.3 (Hack).srm")).unwrap(), b"badges");
        std::fs::write(dir.join("Redux v1.2 (Hack).srm"), b"older one played again").unwrap();
        assert_eq!(carry(2), None);
    }
}
