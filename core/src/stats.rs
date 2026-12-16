//! A profile's play, told back: the time played in a year, its most played games and consoles,
//! from the dated sessions (`play_sessions`, kept since this version), and the time since the
//! first game (`play_stats`). Only the profile's own play: nothing goes anywhere.

use crate::state::Shared;
use serde_json::{json, Value};
use std::collections::HashMap;

/// The games listed for a year, most played first.
const TOP_GAMES: usize = 10;

/// The year `year` (the latest one played when absent or unknown) of `profile`'s play.
pub fn report(app: &Shared, profile: &str, year: Option<&str>) -> Value {
    let years = app.db.play_years(profile);
    let all_time: i64 = app.db.play_stats(profile).values().map(|(_, secs, _)| *secs).sum();
    let chosen = year.filter(|y| years.iter().any(|(x, ..)| x == y)).map(String::from).or_else(|| years.first().map(|y| y.0.clone()));
    let years_json: Vec<Value> =
        years.iter().map(|(y, secs, n, days)| json!({ "year": y, "seconds": secs, "sessions": n, "days": days })).collect();
    let Some(year) = chosen else {
        return json!({ "years": years_json, "year": null, "all_time": all_time, "total": null, "games": [], "consoles": [] });
    };
    let total = years.iter().find(|(y, ..)| *y == year).map(|(_, secs, n, days)| (*secs, *n, *days)).unwrap_or_default();
    let names: HashMap<String, String> = app.db.groups_with_platform().into_iter().map(|(_, slug, name)| (slug, name)).collect();
    let by_game = app.db.play_year_by(profile, &year, "group_key");
    let games: Vec<Value> = by_game
        .iter()
        .filter_map(|(key, secs, n, days)| {
            let v = app.db.group(key);
            let first = v.first()?;
            Some(json!({ "group_key": key, "rom_id": first.rom_id, "name": first.name, "console": first.platform_name,
                         "seconds": secs, "sessions": n, "days": days }))
        })
        .take(TOP_GAMES)
        .collect();
    let consoles: Vec<Value> = app
        .db
        .play_year_by(profile, &year, "platform_slug")
        .into_iter()
        .map(|(slug, secs, n, _)| {
            let name = names.get(&slug).cloned().unwrap_or_else(|| slug.clone());
            json!({ "slug": slug, "name": name, "seconds": secs, "sessions": n })
        })
        .collect();
    json!({ "years": years_json, "year": year, "all_time": all_time,
            "total": { "seconds": total.0, "sessions": total.1, "days": total.2, "games": by_game.len() },
            "games": games, "consoles": consoles })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_year_of_play() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(dir.path(), crate::pad::PadState::default());
        // Nothing played yet.
        let r = report(&app, "p", None);
        assert!(r["year"].is_null());
        assert_eq!(r["games"].as_array().unwrap().len(), 0);
        // Two years; the latest is shown, the other can be asked for.
        let jan_2025 = 1_736_000_000; // 2025-01-04
        app.db.session_at("p", "zelda", "snes", jan_2025, 3600);
        app.db.session_at("p", "zelda", "snes", jan_2025 + 86_400, 1800);
        app.db.session_at("p", "mario", "nes", jan_2025 + 86_400, 600);
        app.db.session_at("p", "sonic", "genesis", 1_704_000_000, 900); // 2023-12-31
        app.db.session_at("other", "zelda", "snes", jan_2025, 99_999);
        app.db.record_play("p", "zelda", 5400);
        let r = report(&app, "p", None);
        assert_eq!(r["year"], "2025");
        assert_eq!(r["years"].as_array().unwrap().len(), 2);
        assert_eq!(r["total"]["seconds"], 6000);
        assert_eq!(r["total"]["sessions"], 3);
        assert_eq!(r["total"]["games"], 2);
        assert_eq!(r["total"]["days"], 2);
        assert_eq!(r["all_time"], 5400);
        // Games no longer in the library are left out of the list (their time still counts).
        assert_eq!(r["games"].as_array().unwrap().len(), 0);
        let consoles = r["consoles"].as_array().unwrap();
        assert_eq!(consoles[0]["slug"], "snes");
        assert_eq!(consoles[0]["seconds"], 5400);
        assert_eq!(report(&app, "p", Some("2023"))["total"]["seconds"], 900);
        assert_eq!(report(&app, "p", Some("1999"))["year"], "2025");
    }
}
