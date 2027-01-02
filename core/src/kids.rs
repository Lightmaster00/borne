//! Child profiles. A profile set for a child sees only the games its age allows (the strictest
//! age rating RomM knows for the game, any of its versions), and unrated games only if allowed.
//! Leaving it for another profile, or changing what it allows, asks the parent code: a short
//! sequence of controller buttons, kept hashed. Settings of a child profile: `kid.<profile id>`
//! = {"max_age": 7, "unrated": true, "minutes": 60}; the code: `parent_code`, PBKDF2-HMAC-SHA256
//! over a per-install salt (see `hash_code` for the stored shapes and their migration).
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

/// How the builds before any slow hash stored a code: a salted SHA-256, `salt$hash`. Kept only
/// to migrate a stored code on its first correct check.
fn legacy_sha(salt: &str, code: &str) -> String {
    crate::emuinstall::sha256_bytes(format!("{salt}:{code}").as_bytes())
}

/// How the audit branch's own early builds stored a code: `salt$rounds$hash`, over a hand-written
/// HMAC whose key and message were the wrong way round (HMAC(salt‖i, code) instead of the
/// standard HMAC(code, salt‖i)) — so those hashes verify with nothing but this construction.
/// Kept only to migrate them; no code is ever stored with it again.
fn legacy_kdf(salt: &[u8], code: &[u8], rounds: u32) -> [u8; 32] {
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

/// PBKDF2-HMAC-SHA256 rounds, the figure OWASP gives for this construction (2023): a code is 4
/// to 8 of 8 buttons (at most 8^8 ≈ 16.7 million possibilities), so a bare SHA-256 is a
/// dictionary attack in seconds, while 600 000 rounds leave an offline guesser only a handful of
/// attempts a second per core. The number travels with the hash, so raising it later migrates
/// nothing, and the check only ever happens on a real attempt.
const ROUNDS: u32 = 600_000;

/// Sanity bound on a stored round count: a corrupted setting must not be able to hang the
/// unlock for minutes on end. Legitimate hashes store 200 000 (early audit builds) or ROUNDS.
const MAX_ROUNDS: u32 = 1_000_000;

/// The code, hashed the standard way: PBKDF2-HMAC-SHA256 (RustCrypto's `pbkdf2` over `sha2`,
/// pinned against the published test vectors in the tests below), hex.
fn hash_code(salt: &str, code: &str, rounds: u32) -> String {
    let mut out = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(code.as_bytes(), salt.as_bytes(), rounds, &mut out);
    out.iter().map(|b| format!("{b:02x}")).collect()
}

/// Constant-time comparison (`subtle`): a wrong code must not leave the machine faster or
/// slower than a right one, bit by bit.
fn same(a: &[u8], b: &[u8]) -> bool {
    use subtle::ConstantTimeEq;
    a.ct_eq(b).unwrap_u8() == 1
}

/// Five wrong codes in a row cost a minute of waiting: guessing 16.7 million button sequences is
/// not something a screen reader or a patient sibling gets to try overnight.
const MAX_FAILS: u32 = 5;
const LOCKOUT: std::time::Duration = std::time::Duration::from_secs(60);
/// The lockout bookkeeping, as a structure so the logic can be tested on a fresh one.
struct Limiter {
    state: std::sync::Mutex<Option<(std::time::Instant, u32)>>,
}
impl Limiter {
    /// Whether a check must wait out a lockout (the answer is "no" at once, never a wait).
    fn too_soon(&self) -> bool {
        let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        match g.as_mut() {
            Some((at, n)) if *n >= MAX_FAILS && at.elapsed() < LOCKOUT => true,
            Some((_, n)) if *n >= MAX_FAILS => {
                *g = None;
                false
            }
            _ => false,
        }
    }
    fn note_failure(&self) {
        let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let (at, n) = g.get_or_insert_with(|| (std::time::Instant::now(), 0));
        *n += 1;
        *at = std::time::Instant::now();
    }
    fn note_success(&self) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}
static FAILS: Limiter = Limiter { state: std::sync::Mutex::new(None) };

fn too_soon() -> bool {
    FAILS.too_soon()
}
fn note_failure() {
    FAILS.note_failure()
}
fn note_success() {
    FAILS.note_success()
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
    app.db.set_setting(CODE, &format!("{salt}${ROUNDS}${}", hash_code(&salt, code, ROUNDS)));
    Ok(())
}

/// A stored code against what was typed. Three shapes are stored, newest first:
///
/// - `salt$rounds$hash` — PBKDF2-HMAC-SHA256, the standard (`hash_code`).
/// - `salt$rounds$hash` — the early audit builds' hand-written KDF, verified with its own
///   construction (`legacy_kdf`) and upgraded on a correct check.
/// - `salt$hash` — the salted SHA-256 of the builds before any slow hash (`legacy_sha`),
///   upgraded the same way.
///
/// The two three-part shapes are told apart by trying the standard construction first, so a
/// hash that verifies either way can never be one that only the broken construction accepts.
pub fn check_code(app: &Shared, code: &str) -> bool {
    if too_soon() {
        return false;
    }
    let Some(stored) = app.db.setting(CODE) else { return true };
    let parts: Vec<&str> = stored.split('$').collect();
    let (right, outdated) = match parts.as_slice() {
        [salt, rounds, h] => {
            let r = rounds.parse().unwrap_or(0);
            let usable = (1..=MAX_ROUNDS).contains(&r);
            let standard = usable && same(h.as_bytes(), hash_code(salt, code, r).as_bytes());
            // The broken construction, only ever checked against a hash it stored itself.
            let legacy = !standard && usable && same(h.as_bytes(), hex(&legacy_kdf(salt.as_bytes(), code.as_bytes(), r)).as_bytes());
            (standard || legacy, standard || legacy)
        }
        [salt, h] => (same(h.as_bytes(), legacy_sha(salt, code).as_bytes()), true),
        _ => (false, false),
    };
    if right {
        if outdated {
            // An old shape, right: from now on it is stored the standard slow way.
            let _ = set_code(app, code);
        }
        note_success();
        return true;
    }
    note_failure();
    false
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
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

    /// The KDF is the standard one: the published PBKDF2-HMAC-SHA256 test vectors, the same
    /// figures OpenSSL and hashlib produce, including the 40-byte output one.
    #[test]
    fn the_kdf_is_the_standard_pbkdf2() {
        let vectors: [(&str, &str, u32, usize, &str); 3] = [
            ("salt", "password", 1, 32, "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"),
            ("NSalt", "password", 2, 32, "22e86f7723516b35875a7ed3bd9dbcb83bed3b8236ffbd768d6563ba8e92ae4d"),
            (
                "saltSALTsaltSALTsaltSALTsaltSALTsalt",
                "passwordPASSWORDpassword",
                3,
                40,
                "325651a5ca818d11f4331cb0c300d6f8b68790c75a09ebad494e74b3f649475856c392e03e00705f",
            ),
        ];
        for (salt, code, rounds, len, want) in vectors {
            // The stored hash: the first 32 bytes, as hex. PBKDF2 is a stream, so the first
            // block does not depend on the requested length.
            let stored = hash_code(salt, code, rounds);
            assert_eq!(&stored[..64], &want[..64], "{rounds} round(s) from {salt:?} and {code:?}");
            if len > 32 {
                let mut out = vec![0u8; len];
                pbkdf2::pbkdf2_hmac::<sha2::Sha256>(code.as_bytes(), salt.as_bytes(), rounds, &mut out);
                assert_eq!(hex(&out), want, "the {len}-byte vector end to end");
            }
        }
    }

    /// The stored hash is deterministic, salted, round-sensitive, and compared bit by bit.
    #[test]
    fn the_code_hash_is_deterministic_and_exact() {
        let a = hash_code("salt", "up,a,x", 1);
        assert_eq!(a, hash_code("salt", "up,a,x", 1));
        assert_ne!(a, hash_code("salt2", "up,a,x", 1));
        assert_ne!(a, hash_code("salt", "up,a,x,y", 1));
        assert_ne!(a, hash_code("salt", "up,a,x", 2));
        assert_eq!(a.len(), 64);
        assert!(same(a.as_bytes(), a.as_bytes()));
        assert!(!same(a.as_bytes(), "x".as_bytes()));
        assert!(!same(a.as_bytes(), format!("{a}x").as_bytes()));
    }

    /// Old shapes verify and are upgraded on a correct check; a wrong code verifies nothing and
    /// leaves them alone.
    #[test]
    fn old_shapes_verify_and_migrate() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(dir.path(), crate::pad::PadState::default());
        FAILS.note_success(); // the lockout counter is process-wide: start clean

        // The builds before any slow hash: `salt$hash` over a salted SHA-256.
        let salt = "0000000000000001";
        app.db.set_setting(CODE, &format!("{salt}${}", legacy_sha(salt, "up,up,a,x")));
        assert!(!check_code(&app, "up,up,a,y"));
        assert_eq!(app.db.setting(CODE).unwrap().split('$').count(), 2, "a wrong code migrates nothing");
        assert!(check_code(&app, "up,up,a,x"));
        let stored = app.db.setting(CODE).unwrap();
        let parts: Vec<&str> = stored.split('$').collect();
        assert_eq!(parts.len(), 3);
        // The migration re-hashes with a fresh salt (set_code picks one): what matters is the
        // shape and that the stored hash is the standard one over that new salt.
        assert_eq!(parts[0].len(), 16);
        assert_eq!(parts[1], ROUNDS.to_string());
        assert_eq!(parts[2], hash_code(parts[0], "up,up,a,x", ROUNDS));
        // The migrated shape verifies like any standard hash now.
        assert!(check_code(&app, "up,up,a,x"));
        assert!(!check_code(&app, "up,up,a,y"));

        // The early audit builds: `salt$rounds$hash` over the hand-written KDF.
        let salt2 = "0000000000000002";
        let legacy = legacy_kdf(salt2.as_bytes(), b"up,up,a,x", 200_000);
        app.db.set_setting(CODE, &format!("{salt2}$200000${}", hex(&legacy)));
        assert!(!check_code(&app, "up,up,a,y"));
        assert!(check_code(&app, "up,up,a,x"));
        let stored = app.db.setting(CODE).unwrap();
        let parts: Vec<&str> = stored.split('$').collect();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[1], ROUNDS.to_string());
        assert_eq!(parts[2], hash_code(parts[0], "up,up,a,x", ROUNDS));
        FAILS.note_success();
    }

    /// Five wrong codes in a row cost a minute of waiting; a right one clears the count.
    #[test]
    fn the_lockout_waits_out_five_failures() {
        let l = Limiter { state: std::sync::Mutex::new(None) };
        for i in 1..MAX_FAILS {
            l.note_failure();
            assert!(!l.too_soon(), "{i} failure(s) are not yet a lockout");
        }
        l.note_failure();
        assert!(l.too_soon(), "five wrong codes lock the check out for a minute");
        l.note_success();
        assert!(!l.too_soon(), "a right code clears the count");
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
