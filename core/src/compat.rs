//! A game's compatibility here, as one status with its reasons (the spec's 10.2): what Borne can
//! verify (an emulator, its system files, the machine's power, an accessory), its own rules
//! (compat.json: versioned, each with its source and date) and what the player reported on this
//! machine. Never a lock: a known issue or an impossibility is said once before the first game
//! (Play anyway is remembered for the game), and "requirements met" is a reminder, not a promise.

use crate::state::Shared;
use serde_json::{json, Value};
use std::sync::OnceLock;

/// The statuses, from the best to the worst.
pub const LEVELS: [&str; 5] = ["met", "documented", "known_issue", "missing", "impossible"];

fn rank(level: &str) -> usize {
    LEVELS.iter().position(|l| *l == level).unwrap_or(0)
}

struct Rule {
    id: String,
    consoles: Vec<String>,
    has: Vec<String>,
    start: Vec<String>,
    end: Vec<String>,
    is: Vec<String>,
    except: Vec<String>,
    title_ids: Vec<String>,
    emulators: Vec<String>,
    status: String,
    text: Value,
    fix: Value,
    source: String,
    date: String,
}

fn data() -> &'static Value {
    static D: OnceLock<Value> = OnceLock::new();
    D.get_or_init(|| serde_json::from_str(include_str!("compat.json")).unwrap_or(Value::Null))
}

fn rules() -> &'static Vec<Rule> {
    static R: OnceLock<Vec<Rule>> = OnceLock::new();
    R.get_or_init(|| {
        let list = |r: &Value, k: &str| -> Vec<String> {
            r[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_ascii_lowercase())).collect()).unwrap_or_default()
        };
        data()["rules"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| LEVELS.contains(&r["status"].as_str().unwrap_or("")))
            .map(|r| Rule {
                id: r["id"].as_str().unwrap_or("").to_string(),
                consoles: list(r, "consoles"),
                has: list(r, "has"),
                start: list(r, "start"),
                end: list(r, "end"),
                is: list(r, "is"),
                except: list(r, "except"),
                title_ids: list(r, "title_ids"),
                emulators: list(r, "emulators"),
                status: r["status"].as_str().unwrap_or("").to_string(),
                text: r["text"].clone(),
                fix: r["fix"].clone(),
                source: r["source"].as_str().unwrap_or("").to_string(),
                date: r["date"].as_str().unwrap_or("").to_string(),
            })
            .collect()
    })
}

/// The rules matching a game (its console, name or Switch title id) for the emulator it opens in.
fn matching(console: &str, name: &str, title_id: Option<&str>, program: Option<&str>) -> Vec<&'static Rule> {
    let n = crate::equipment::squeeze(name);
    let tid = title_id.map(|t| t.to_ascii_lowercase());
    rules()
        .iter()
        .filter(|r| r.consoles.iter().any(|c| c == console))
        .filter(|r| r.emulators.is_empty() || program.map(|p| r.emulators.iter().any(|e| e == p)).unwrap_or(false))
        .filter(|r| {
            let by_id = tid.as_ref().map(|t| r.title_ids.iter().any(|x| x == t)).unwrap_or(false);
            let by_name = !n.is_empty()
                && !r.except.iter().any(|x| n.contains(x.as_str()))
                && (r.has.iter().any(|x| n.contains(x.as_str()))
                    || r.start.iter().any(|x| n.starts_with(x.as_str()))
                    || r.end.iter().any(|x| n.ends_with(x.as_str()))
                    || r.is.iter().any(|x| &n == x));
            by_id || by_name
        })
        .collect()
}

fn rule_item(r: &Rule) -> Value {
    json!({ "level": r.status, "code": "rule", "id": r.id, "text": r.text, "fix": r.fix, "source": r.source, "date": r.date })
}

// ---------- what the player reported ----------

fn report_key(group: &str) -> String {
    format!("report.{group}")
}

/// What the player said of the game on this machine: {outcome: works | problem, emulator, date}.
pub fn report(app: &Shared, group: &str) -> Option<Value> {
    app.db.setting(&report_key(group)).and_then(|s| serde_json::from_str(&s).ok())
}

/// Records it ("works", "problem"), or forgets it (anything else), with the emulator in use.
pub fn set_report(app: &Shared, rom_id: i64, outcome: &str) -> Result<Option<Value>, String> {
    let g = app.db.game(rom_id).ok_or("unknown game")?;
    if outcome != "works" && outcome != "problem" {
        app.db.delete_setting(&report_key(&g.group_key));
        return Ok(None);
    }
    let emulator = crate::emulators::chosen_for_game(app, &g.platform_slug, &g.group_key).map(|e| e.name).unwrap_or_default();
    let v = json!({ "outcome": outcome, "emulator": emulator, "date": crate::db::iso_utc(crate::db::now()) });
    app.db.set_setting(&report_key(&g.group_key), &v.to_string());
    Ok(Some(v))
}

/// Every report, for the diagnostic report: [{game, console, outcome, emulator, date}].
pub fn reports(app: &Shared) -> Vec<Value> {
    app.db
        .settings_with_prefix("report.")
        .into_iter()
        .filter_map(|(k, v)| {
            let group = k.strip_prefix("report.")?.to_string();
            let mut r: Value = serde_json::from_str(&v).ok()?;
            let g = app.db.group(&group).into_iter().next()?;
            r["game"] = json!(g.name);
            r["console"] = json!(g.platform_slug);
            Some(r)
        })
        .collect()
}

// ---------- the status ----------

/// The game's status here: {level, items: [{level, code, …}], rules_version}.
pub fn status(app: &Shared, rom_id: i64) -> Option<Value> {
    let g = app.db.game(rom_id)?;
    let console = g.platform_slug.as_str();
    let mut items: Vec<Value> = vec![];
    // An emulator for it, and one Borne can find or install here.
    let engine = crate::emulators::chosen_for_game(app, console, &g.group_key);
    match &engine {
        None => items.push(json!({ "level": "impossible", "code": "no_emulator" })),
        Some(e) => {
            let here = crate::emulators::find(app, &e.program).is_some();
            let installable = crate::emulators::program(&e.program).and_then(|p| p.install_spec()).is_some();
            if !here && !installable {
                items.push(json!({ "level": "impossible", "code": "no_program", "emulator": e.name }));
            }
        }
    }
    // Its system files (BIOS, firmware, keys).
    if let Err(e) = crate::systemfiles::check(app, console) {
        items.push(json!({ "level": "missing", "code": "system_files", "text": e }));
    }
    // The machine's power for the console (perf.rs).
    let hw = crate::consoles::hardware(app);
    if let Some(v) = crate::perf::verdict(console, &hw) {
        match v["level"].as_str() {
            Some("below") => items.push(json!({ "level": "missing", "code": "power" })),
            Some("short") => items.push(json!({ "level": "known_issue", "code": "power_short" })),
            _ => {}
        }
    }
    // The accessory it is made for (equipment.rs).
    if let Some(eq) = crate::equipment::view(console, &g.name, &hw).filter(|e| e["missing"] == true) {
        let level = match eq["kind"].as_str() {
            Some("unsupported") => "impossible",
            Some("required") => "missing",
            _ => "known_issue",
        };
        items.push(json!({ "level": level, "code": "equipment", "need": eq }));
    }
    // Borne's rules.
    let program = engine.as_ref().map(|e| e.program.clone());
    let title_id = app
        .db
        .game_extra(rom_id)
        .and_then(|e| serde_json::from_str::<Value>(&e).ok())
        .and_then(|e| e["title_id"].as_str().map(String::from));
    for r in matching(console, &g.name, title_id.as_deref(), program.as_deref()) {
        items.push(rule_item(r));
    }
    // What the player said of it here.
    if let Some(r) = report(app, &g.group_key) {
        let level = if r["outcome"] == "works" { "documented" } else { "known_issue" };
        items.push(json!({ "level": level, "code": "report", "report": r }));
    }
    items.sort_by_key(|i| std::cmp::Reverse(rank(i["level"].as_str().unwrap_or(""))));
    let level = items.first().map(|i| i["level"].as_str().unwrap_or("met").to_string()).unwrap_or_else(|| "met".into());
    Some(json!({ "level": level, "items": items, "rules_version": data()["version"], "rules_updated": data()["updated"] }))
}

// ---------- before playing ----------

const SEEN: &str = "compat.seen";

/// Before a game: a rule saying it has a known issue or cannot be played here, not yet answered
/// for this game; None to play. `anyway` records the answer (the game's group).
pub fn before_play(app: &Shared, rom_id: i64, anyway: bool) -> Option<Value> {
    let g = app.db.game(rom_id)?;
    let program = crate::emulators::chosen_for_game(app, &g.platform_slug, &g.group_key).map(|e| e.program);
    let title_id = app
        .db
        .game_extra(rom_id)
        .and_then(|e| serde_json::from_str::<Value>(&e).ok())
        .and_then(|e| e["title_id"].as_str().map(String::from));
    let rule = matching(&g.platform_slug, &g.name, title_id.as_deref(), program.as_deref())
        .into_iter()
        .filter(|r| rank(&r.status) >= rank("known_issue"))
        .max_by_key(|r| rank(&r.status))?;
    let mut seen: Vec<String> = app.db.setting(SEEN).unwrap_or_default().split('\n').filter(|s| !s.is_empty()).map(String::from).collect();
    if seen.contains(&g.group_key) {
        return None;
    }
    if anyway {
        seen.push(g.group_key.clone());
        app.db.set_setting(SEEN, &seen.join("\n"));
        return None;
    }
    let mut item = rule_item(rule);
    item["missing"] = json!(true);
    Some(item)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rules_file_is_sound() {
        let d = data();
        assert!(d["version"].as_u64().unwrap_or(0) >= 1);
        let mut ids = std::collections::HashSet::new();
        for r in d["rules"].as_array().unwrap() {
            let id = r["id"].as_str().unwrap();
            assert!(ids.insert(id), "rule id {id} twice");
            assert!(LEVELS.contains(&r["status"].as_str().unwrap()), "{id}: unknown status");
            assert!(r["text"]["en"].is_string(), "{id}: no English text");
            assert!(!r["source"].as_str().unwrap_or("").is_empty(), "{id}: no source");
            assert!(r["date"].as_str().map(|d| d.len() == 10).unwrap_or(false), "{id}: no date");
            assert!(!r["consoles"].as_array().map(|a| a.is_empty()).unwrap_or(true), "{id}: no console");
        }
        assert_eq!(rules().len(), d["rules"].as_array().unwrap().len());
    }

    #[test]
    fn rules_match_by_console_name_and_emulator() {
        assert_eq!(matching("n64", "Pokemon Stadium 2 (Europe)", None, Some("retroarch")).len(), 1);
        assert_eq!(matching("n64", "Pokémon Stadium", None, None).len(), 1);
        assert!(matching("gb", "Pokemon Stadium", None, None).is_empty());
        assert!(matching("n64", "Pokemon Snap", None, None).is_empty());
        assert_eq!(matching("ngc", "The Legend of Zelda: Four Swords Adventures", None, Some("dolphin"))[0].id, "ngc-gba-link");
        assert_eq!(rank("impossible"), 4);
        assert!(rank("known_issue") > rank("documented"));
    }
}
