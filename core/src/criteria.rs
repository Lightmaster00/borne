//! What a game is like, beyond its name, for the search's criteria: how many can play it, together
//! or against each other, on one screen, over a local network or online; horror or feel-good.
//! Read from what RomM knows of it (its metadata's player count, game modes, genres, and IGDB's
//! themes, keywords and multiplayer modes, kept with the game by the catalog: `extra_of`).

use serde_json::{json, Value};

/// What IGDB says of a game's multiplayer, all its platforms together: the most players offline
/// and online, co-op, LAN, split screen (kept in the game's extras by the catalog).
pub fn multiplayer(rom: &Value) -> Value {
    let modes = rom["igdb_metadata"]["multiplayer_modes"].as_array().cloned().unwrap_or_default();
    let int = |m: &Value, k: &str| m[k].as_u64().unwrap_or(0);
    let flag = |m: &Value, k: &str| m[k].as_bool().unwrap_or(false) || m[k].as_u64().unwrap_or(0) > 0;
    let mut offline = 0;
    let mut online = 0;
    let (mut coop, mut lan, mut split) = (false, false, false);
    for m in &modes {
        offline = offline.max(int(m, "offlinemax")).max(int(m, "offlinecoopmax"));
        online = online.max(int(m, "onlinemax")).max(int(m, "onlinecoopmax"));
        coop |= flag(m, "campaigncoop") || flag(m, "offlinecoop") || flag(m, "onlinecoop") || flag(m, "lancoop");
        lan |= flag(m, "lancoop");
        split |= flag(m, "splitscreen") || flag(m, "splitscreenonline");
    }
    json!({ "offline": offline, "online": online, "coop": coop, "lan": lan, "split": split })
}

/// The most players a "1-4", "2", "1 - 8" or "4+" player count allows.
fn most_players(count: &str) -> u64 {
    count.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse::<u64>().ok()).filter(|n| *n <= 100).max().unwrap_or(0)
}

/// A game's criteria, from its versions' extras, its player count and its genres: the most
/// players, and the codes the search filters on: "coop", "split", "lan", "online", "horror",
/// "feelgood". Its themes come too, for the search's words.
pub fn of(extras: &[Value], players: &str, genres: &str) -> (u64, Vec<&'static str>, Vec<String>) {
    let lower = |v: &Value| -> Vec<String> {
        v.as_array().map(|a| a.iter().filter_map(|s| s.as_str()).map(|s| s.to_lowercase()).collect()).unwrap_or_default()
    };
    let mut most = most_players(players);
    let mut themes: Vec<String> = vec![];
    let mut words: Vec<String> = genres.split(", ").filter(|g| !g.is_empty()).map(|g| g.to_lowercase()).collect();
    let mut modes: Vec<String> = vec![];
    let (mut coop, mut lan, mut online, mut split) = (false, false, false, false);
    for e in extras {
        let mp = &e["multiplayer"];
        most = most.max(mp["offline"].as_u64().unwrap_or(0)).max(mp["online"].as_u64().unwrap_or(0));
        coop |= mp["coop"] == true;
        lan |= mp["lan"] == true;
        split |= mp["split"] == true;
        online |= mp["online"].as_u64().unwrap_or(0) > 1;
        for t in e["themes"].as_array().into_iter().flatten().filter_map(|t| t.as_str()) {
            if !themes.iter().any(|x| x == t) {
                themes.push(t.to_string());
            }
        }
        words.extend(lower(&e["themes"]));
        words.extend(lower(&e["keywords"]));
        modes.extend(lower(&e["game_modes"]));
    }
    let has = |list: &[String], w: &[&str]| list.iter().any(|x| w.iter().any(|y| x == y));
    let mentions = |w: &[&str]| words.iter().any(|x| w.iter().any(|y| x.contains(y)));
    coop |= has(&modes, &["co-operative", "cooperative"]);
    split |= has(&modes, &["split screen"]);
    online |= has(&modes, &["massively multiplayer online (mmo)", "battle royale"])
        || mentions(&["online multiplayer", "online co-op", "online play"]);
    lan |= mentions(&["lan party", "lan play", "local area network", "system link", "lan multiplayer"]);
    if most < 2 && (coop || split || lan || online || has(&modes, &["multiplayer"])) {
        most = 2;
    }
    let horror = mentions(&["horror"]);
    let feelgood = !horror
        && (has(&words, &["comedy", "kids", "party", "music", "family", "casual"])
            || mentions(&["family friendly", "wholesome", "cozy", "party game"]));
    let mut codes = vec![];
    for (on, code) in [(coop, "coop"), (split, "split"), (lan, "lan"), (online, "online"), (horror, "horror"), (feelgood, "feelgood")] {
        if on {
            codes.push(code);
        }
    }
    (most, codes, themes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiplayer_from_igdb() {
        let rom = json!({ "igdb_metadata": { "multiplayer_modes": [
            { "offlinemax": 4, "onlinemax": 0, "lancoop": false, "splitscreen": true, "campaigncoop": false },
            { "offlinemax": 2, "onlinemax": 8, "lancoop": true, "onlinecoop": 4 }
        ] } });
        let mp = multiplayer(&rom);
        assert_eq!(mp, json!({ "offline": 4, "online": 8, "coop": true, "lan": true, "split": true }));
        assert_eq!(multiplayer(&json!({})), json!({ "offline": 0, "online": 0, "coop": false, "lan": false, "split": false }));
    }

    #[test]
    fn criteria_of_games() {
        // A party game for four, by its player count and genres alone (no IGDB).
        let (most, codes, _) = of(&[], "1-4", "Party, Music");
        assert_eq!((most, codes), (4, vec!["feelgood"]));
        // A horror game played alone.
        let extra = json!({ "themes": ["Horror", "Survival"], "keywords": ["zombies"], "game_modes": ["Single player"] });
        let (most, codes, themes) = of(&[extra], "1", "Action");
        assert_eq!((most, codes, themes), (1, vec!["horror"], vec!["Horror".to_string(), "Survival".to_string()]));
        // A shooter for many, over LAN and online, with split screen.
        let extra = json!({ "multiplayer": { "offline": 4, "online": 16, "coop": false, "lan": true, "split": true },
                            "game_modes": ["Single player", "Multiplayer", "Split screen"] });
        let (most, codes, _) = of(&[extra], "1", "Shooter");
        assert_eq!((most, codes), (16, vec!["split", "lan", "online"]));
        // Multiplayer said with no count: at least two.
        let extra = json!({ "game_modes": ["Co-operative"] });
        assert_eq!(of(&[extra], "", "").0, 2);
        // A comedy horror game is horror, not feel-good.
        let extra = json!({ "themes": ["Horror", "Comedy"] });
        assert_eq!(of(&[extra], "1", "").1, vec!["horror"]);
        assert_eq!(most_players("1 - 8"), 8);
        assert_eq!(most_players("4+"), 4);
    }
}
