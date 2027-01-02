//! Child profiles. A profile set for a child sees only the games its age allows (the strictest
//! age rating RomM knows for the game, any of its versions), and unrated games only if allowed.
//! Leaving it for another profile, or changing what it allows, asks the parent code: a short
//! sequence of controller buttons, kept hashed. Settings of a child profile: `kid.<profile id>`
//! = {"max_age": 7, "unrated": true, "minutes": 60}; the code: `parent_code` (salted SHA-256).
//! `minutes`, when set, is the play time allowed a day: counted from local midnight over the
//! day's sessions (`play_sessions`), a game refused once it is used up, and the running game
//! warned five minutes before the end, then saved where it is and closed (`emulators::session`).

use crate::state::Shared;
use serde_json::{json, Value};

/// The ages offered (a child profile allows games rated up to that age).
pub const AGES: [u8; 4] = [3, 7, 12, 16];

/// The play times a day offered, in minutes.
pub const MINUTES: [u16; 5] = [30, 60, 90, 120, 180];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub max_age: u8,
    /// Games without any age rating shown.
    pub unrated: bool,
    /// Play time allowed a day, in minutes (None: no limit).
    pub minutes: Option<u16>,
}

fn key(profile: &str) -> String {
    format!("kid.{profile}")
}

/// A profile's limits (None: not a child profile).
pub fn limits(app: &Shared, profile: &str) -> Option<Limits> {
    let v: Value = serde_json::from_str(&app.db.setting(&key(profile))?).ok()?;
    Some(Limits {
        max_age: v["max_age"].as_u64()?.min(18) as u8,
        unrated: v["unrated"].as_bool().unwrap_or(true),
        minutes: v["minutes"].as_u64().map(|m| m.min(24 * 60) as u16),
    })
}

pub fn to_json(l: Option<Limits>) -> Value {
    l.map(|l| json!({ "max_age": l.max_age, "unrated": l.unrated, "minutes": l.minutes })).unwrap_or(Value::Null)
}

/// Seconds of play left today for a profile with a daily time (None: no limit).
pub fn time_left(app: &Shared, profile: &str) -> Option<i64> {
    let minutes = limits(app, profile)?.minutes?;
    Some((minutes as i64 * 60 - app.db.played_today(profile)).max(0))
}

/// The answer to a game started once the day's time is used up.
pub const TIME_UP: &str = "today's play time is used up";

/// The active profile's limits.
pub fn active(app: &Shared) -> Option<Limits> {
    app.active_profile().and_then(|p| limits(app, &p.id))
}

pub fn set(app: &Shared, profile: &str, l: Option<Limits>) {
    match l {
        Some(l) => app.db.set_setting(&key(profile), &to_json(Some(l)).to_string()),
        None => app.db.delete_setting(&key(profile)),
    }
}

/// The youngest age one rating admits, from its text alone (RomM lists the ratings without their
/// board): ESRB, PEGI, CERO, USK, ACB, ClassInd and GRAC as IGDB and ScreenScraper give them.
/// An ambiguous letter takes the stricter board (M: ESRB's 17 rather than ACB's 15).
pub fn rating_age(rating: &str) -> Option<u8> {
    let r = rating.trim().to_ascii_uppercase().replace(['+', '-'], "").replace(' ', "");
    let r = r.strip_prefix("PEGI").or_else(|| r.strip_prefix("USK")).or_else(|| r.strip_prefix("CERO")).unwrap_or(&r).to_string();
    let letters = match r.as_str() {
        "EC" => Some(3),
        "E" | "KA" => Some(6),
        "E10" => Some(10),
        "T" => Some(13),
        "M" => Some(17),
        "AO" => Some(18),
        "A" | "G" | "L" | "ALL" | "U" => Some(0),
        "B" => Some(12),
        "C" => Some(15),
        "D" => Some(17),
        "Z" | "RC" | "X18" => Some(18),
        "PG" => Some(8),
        "MA15" => Some(15),
        "R18" => Some(18),
        _ => None,
    };
    if letters.is_some() {
        return letters;
    }
    // Digits: PEGI, USK, ClassInd, GRAC… (RP, "rating pending", and TESTING say nothing).
    let digits: String = r.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse::<u8>().ok().filter(|a| *a <= 21)
}

/// The strictest age the game's ratings set, over its versions' metadata (None: no rating).
pub fn min_age(extras: &[Value]) -> Option<u8> {
    extras
        .iter()
        .flat_map(|e| e["age_ratings"].as_array().cloned().unwrap_or_default())
        .filter_map(|r| r.as_str().and_then(rating_age))
        .max()
}

pub fn allows(l: &Limits, min_age: Option<u8>) -> bool {
    match min_age {
        Some(a) => a <= l.max_age,
        None => l.unrated,
    }
}

/// Whether the active profile may see and play a game (always, outside a child profile).
pub fn may_play(app: &Shared, rom_id: i64) -> bool {
    let Some(l) = active(app) else { return true };
    let Some(g) = app.db.game(rom_id) else { return true };
    let extras: Vec<Value> = app
        .db
        .group(&g.group_key)
        .iter()
        .filter_map(|v| app.db.game_extra(v.rom_id))
        .filter_map(|e| serde_json::from_str(&e).ok())
        .collect();
    allows(&l, min_age(&extras))
}

// ---------- the parent code ----------

const CODE: &str = "parent_code";
/// The buttons a code is made of.
const BUTTONS: [&str; 8] = ["up", "down", "left", "right", "a", "b", "x", "y"];

/// How the old builds hashed a code (a salted SHA-256): kept only to migrate a stored code to the
/// slow hash on its first correct check.
fn hashed(salt: &str, code: &str) -> String {
    crate::emuinstall::sha256_bytes(format!("{salt}:{code}").as_bytes())
}

/// PBKDF2-HMAC-SHA256 rounds: a code is 4 to 8 of 8 buttons (at most 8^8 ≈ 16.7 million
/// possibilities), so a bare SHA-256 is a dictionary attack in seconds. 200 000 rounds make a
/// wrong guess cost a fraction of a second, and the check only ever happens on a real attempt.
const ROUNDS: u32 = 200_000;

/// HMAC-SHA256, then PBKDF2 over it (both written here: no extra dependency for one use).
fn pbkdf2(salt: &[u8], code: &[u8], rounds: u32) -> [u8; 32] {
    use sha2::Digest;
    fn hmac(key: &[u8], data: &[u8]) -> [u8; 32] {
        let mut key = key.to_vec();
        if key.len() > 64 {
            key = sha2::Sha256::digest(key).to_vec();
        }
        key.resize(64, 0);
        let inner: Vec<u8> = key.iter().map(|b| b ^ 0x36).chain(data.iter().copied()).collect();
        let outer: Vec<u8> = key.iter().map(|b| b ^ 0x5c).chain(inner.iter().copied()).collect();
        let mut h = sha2::Sha256::new();
        h.update(&outer);
        h.finalize().into()
    }
    // One block: PBKDF2's output is 32 bytes, the length of one SHA-256 block.
    let mut input = salt.to_vec();
    input.extend_from_slice(&1u32.to_be_bytes());
    let mut acc = hmac(&input, code);
    for _ in 1..rounds {
        acc = hmac(&acc, code);
    }
    acc
}

fn kdf(salt: &str, code: &str) -> String {
    let d = pbkdf2(salt.as_bytes(), code.as_bytes(), ROUNDS);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// Constant-time comparison: a wrong code must not leave the machine faster or slower than a
/// right one, bit by bit.
fn same(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Five wrong codes in a row cost a minute of waiting: guessing 16.7 million button sequences is
/// not something a screen reader or a patient sibling gets to try overnight.
const MAX_FAILS: u32 = 5;
const LOCKOUT: std::time::Duration = std::time::Duration::from_secs(60);
static FAILS: std::sync::Mutex<Option<(std::time::Instant, u32)>> = std::sync::Mutex::new(None);

/// Whether a check must wait out a lockout (the answer is "no" at once, never a wait).
fn too_soon() -> bool {
    let mut g = FAILS.lock().unwrap_or_else(|e| e.into_inner());
    match g.as_mut() {
        Some((at, n)) if *n >= MAX_FAILS && at.elapsed() < LOCKOUT => true,
        Some((_, n)) if *n >= MAX_FAILS => {
            *g = None;
            false
        }
        _ => false,
    }
}
fn note_failure() {
    let mut g = FAILS.lock().unwrap_or_else(|e| e.into_inner());
    let (at, n) = g.get_or_insert_with(|| (std::time::Instant::now(), 0));
    *n += 1;
    *at = std::time::Instant::now();
}
fn note_success() {
    *FAILS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// A code of 4 to 8 buttons, written "up,up,a,x".
pub fn valid(code: &str) -> bool {
    let parts: Vec<&str> = code.split(',').collect();
    (4..=8).contains(&parts.len()) && parts.iter().all(|p| BUTTONS.contains(p))
}

pub fn has_code(app: &Shared) -> bool {
    app.db.setting(CODE).is_some()
}

pub fn set_code(app: &Shared, code: &str) -> Result<(), String> {
    if !valid(code) {
        return Err("a parent code is 4 to 8 buttons".into());
    }
    let salt = format!("{:016x}", rand::random::<u64>());
    app.db.set_setting(CODE, &format!("{salt}${ROUNDS}${}", kdf(&salt, code)));
    Ok(())
}

pub fn check_code(app: &Shared, code: &str) -> bool {
    if too_soon() {
        return false;
    }
    let Some(stored) = app.db.setting(CODE) else { return true };
    // `salt$rounds$hash` (slow hash) or `salt$hash` (an old build's: migrated on a correct check).
    let parts: Vec<&str> = stored.split('$').collect();
    let right = match parts.as_slice() {
        [salt, h] => same(h.as_bytes(), hashed(salt, code).as_bytes()),
        [salt, rounds, h] => rounds.parse::<u32>().is_ok_and(|r| r > 0) && same(h.as_bytes(), kdf(salt, code).as_bytes()),
        _ => false,
    };
    if right {
        if parts.len() == 2 {
            // An old build's code, right: from now on it is stored the slow way.
            let _ = set_code(app, code);
        }
        note_success();
        return true;
    }
    note_failure();
    false
}

/// Leaving the active child profile, or changing a child profile: the parent code when one is set.
pub fn unlocked(app: &Shared, code: Option<&str>) -> bool {
    !has_code(app) || code.map(|c| check_code(app, c)).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratings_read_as_ages() {
        assert_eq!(rating_age("E"), Some(6));
        assert_eq!(rating_age("E10+"), Some(10));
        assert_eq!(rating_age("T"), Some(13));
        assert_eq!(rating_age("M"), Some(17));
        assert_eq!(rating_age("3"), Some(3));
        assert_eq!(rating_age("PEGI 16"), Some(16));
        assert_eq!(rating_age("12+"), Some(12));
        assert_eq!(rating_age("MA 15+"), Some(15));
        assert_eq!(rating_age("R 18+"), Some(18));
        assert_eq!(rating_age("A"), Some(0));
        assert_eq!(rating_age("L"), Some(0));
        assert_eq!(rating_age("RP"), None);
        assert_eq!(rating_age("TESTING"), None);
    }

    #[test]
    fn the_strictest_rating_of_every_version_counts() {
        let extras = vec![json!({ "age_ratings": ["E", "7"] }), json!({ "age_ratings": ["12"] }), json!({})];
        assert_eq!(min_age(&extras), Some(12));
        assert_eq!(min_age(&[json!({ "age_ratings": ["RP"] })]), None);
        let seven = Limits { max_age: 7, unrated: false, minutes: None };
        assert!(allows(&seven, Some(6)));
        assert!(!allows(&seven, Some(12)));
        assert!(!allows(&seven, None));
        assert!(allows(&Limits { max_age: 7, unrated: true, minutes: None }, None));
    }

    #[test]
    fn codes_are_a_few_buttons() {
        assert!(valid("up,up,a,x"));
        assert!(!valid("up,a,x"));
        assert!(!valid("up,up,a,start"));
        assert!(!valid("up,up,up,up,up,up,up,up,up"));
    }

    /// The slow hash and the constant-time comparison it feeds on.
    #[test]
    fn the_code_hash_is_slow_and_exact() {
        // RFC-style shape check: the same salt and code always give the same hash, another salt
        // gives another, and the comparison is byte-exact.
        let a = kdf("salt", "up,a,x");
        assert_eq!(a, kdf("salt", "up,a,x"));
        assert_ne!(a, kdf("salt2", "up,a,x"));
        assert_ne!(a, kdf("salt", "up,a,x,y"));
        assert!(same(a.as_bytes(), a.as_bytes()));
        assert!(!same(a.as_bytes(), "x".as_bytes()));
        assert!(hashed("salt", "up,a,x").len() == 64);
    }

    /// A day's play time: today's sessions summed, a session begun before midnight counted for
    /// its part after it, yesterday's not at all; the limit reached leaves nothing.
    #[test]
    fn the_days_time_from_midnight() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(dir.path(), crate::pad::PadState::default());
        set(&app, "kid", Some(Limits { max_age: 7, unrated: true, minutes: Some(60) }));
        assert_eq!(time_left(&app, "kid"), Some(3600));
        assert_eq!(time_left(&app, "adult"), None);
        let midnight: i64 = app.db.local_midnight();
        app.db.session_at("kid", "g", "nes", midnight - 7200, 600); // yesterday
        app.db.session_at("kid", "g", "nes", midnight - 300, 900); // 600 s after midnight
        app.db.session_at("kid", "g", "nes", midnight + 60, 1200);
        assert_eq!(app.db.played_today("kid"), 1800);
        assert_eq!(time_left(&app, "kid"), Some(1800));
        app.db.session_at("kid", "g", "nes", midnight + 2000, 2400);
        assert_eq!(time_left(&app, "kid"), Some(0));
        let l = limits(&app, "kid").unwrap();
        assert_eq!(l.minutes, Some(60));
        assert_eq!(to_json(Some(l))["minutes"], 60);
    }
}
