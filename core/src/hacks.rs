//! Hack-ROMs: games made by players out of an official one (Pokémon Radical Red out of FireRed).
//!
//! RomM keeps a hack as a game of its own, tagged in its file name ("Pokemon Radical Red
//! (Hack).gba"), or made by its patcher ("Pokemon FireRed (USA) (patched-Radical Red).gba"). RomM
//! may still match it to the official game (same id, same sheet): Borne would then show it as one
//! more version of that game. So a hack has a group key of its own (`<console>:hack:<title>`), is
//! never joined to the official game (`library::merge_groups`), keeps its own title whatever
//! ScreenScraper says, and is shown as a hack. The versions of one hack ("v4.0", "v4.1") are
//! grouped together, the latest first. A translation is not a hack: it stays a version of its game.

use crate::library::normalize_title;
use serde_json::Value;

const MARK: &str = ":hack:";
/// What RomM's patcher adds to the name of the file it makes.
const PATCHED: &str = "patched-";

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
    let fs_name = rom["fs_name"].as_str().unwrap_or("");
    let mut tags = tags_of(fs_name);
    tags.extend(rom["tags"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(String::from)));
    if let Some(p) = tags.iter().find_map(|t| patched_name(t)) {
        if is_translation(p) {
            return None;
        }
        let name = without_extension(p).replace('_', " ");
        return Some(name.split_whitespace().collect::<Vec<_>>().join(" "));
    }
    if !tags.iter().any(|t| says_hack(t) && !is_translation(t)) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
}
