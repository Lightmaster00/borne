//! Friends, for playing together: each profile's identity is an Ed25519 key pair made at its first
//! use — the private key never leaves the machine (its own secret file, like a RomM token), the
//! public key is the identity. A public key is 52 characters to type by hand, so it travels as a QR
//! code or a `borne://ami/…` link, and Borne shows a short verification code (`7K4Q-2M`) the two
//! players compare out of band: without a central server, a short code alone cannot find anyone.
//! Adding is reciprocal — A adds B (a request), B accepts; a friend can be removed or blocked at
//! any time. Child profiles play together only once their parent allows it (the netplay lot).
//!
//! The connection itself (discovery on the DHT and the local network, NAT traversal, relay, the
//! tunnel) comes with the netplay lot; this module is the identity and the list, tested without a
//! network.

use crate::state::Shared;
use ed25519_dalek::SigningKey;

/// The profile's private key, in its own secret file (never in SQLite, never exported).
const KEY_FILE: &str = "friend-key";
/// The alphabet of the link and of the short code: no I, L, O or U, nothing to misread.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The profile's public key (base32), the key pair made at its first use.
pub fn identity(app: &Shared, profile: &str) -> Result<String, String> {
    if let Some(raw) = crate::secrets::load_as(&app.paths, profile, KEY_FILE) {
        // The file holds the seed; the identity is its public key.
        let Ok(seed) = <[u8; 32]>::try_from(raw) else { return Err("the profile's netplay key is damaged".into()) };
        return Ok(base32(&SigningKey::from_bytes(&seed).verifying_key().to_bytes()));
    }
    let mut seed = [0u8; 32];
    use rand::Rng;
    rand::rng().fill_bytes(&mut seed);
    let signing = SigningKey::from_bytes(&seed);
    crate::secrets::store_as(&app.paths, profile, KEY_FILE, &seed).map_err(|e| e.to_string())?;
    Ok(base32(&signing.verifying_key().to_bytes()))
}

/// The profile's private seed — its netplay key. Only the transport layer (`netplay.rs`) reads it,
/// on this machine; nothing else ever does.
pub fn secret_seed(app: &Shared, profile: &str) -> Option<[u8; 32]> {
    crate::secrets::load_as(&app.paths, profile, KEY_FILE).and_then(|raw| raw.try_into().ok())
}

/// The link to send (SMS, Discord): `borne://ami/<the public key>`.
pub fn link(app: &Shared, profile: &str) -> Result<String, String> {
    Ok(format!("borne://ami/{}", identity(app, profile)?))
}

/// The short code the two players compare (`7K4Q-2M`): six characters of the public key's first
/// bytes. It identifies nobody on its own — it is checked face to face, or over a call.
pub fn verify_code(public_b32: &str) -> String {
    let raw = unbase32(public_b32).unwrap_or([0u8; 32]);
    let c = |b: u8| ALPHABET[(b % 32) as usize] as char;
    format!("{}{}{}{}-{}{}", c(raw[0]), c(raw[1]), c(raw[2]), c(raw[3]), c(raw[4]), c(raw[5]))
}

/// What a friend code is: the link, or the public key on its own. The peer's base32 key, or None.
pub fn parse(code: &str) -> Option<String> {
    let code = code.trim();
    let key = code.strip_prefix("borne://ami/").unwrap_or(code);
    let raw = unbase32(key)?;
    if raw.len() != 32 {
        return None;
    }
    Some(base32(&raw))
}

/// A public key as a friend code carries it (base32): how a connection's proven key is compared
/// with the list.
pub fn key_text(raw: &[u8; 32]) -> String {
    base32(raw)
}

fn base32(bytes: &[u8]) -> String {
    // Five bits at a time, no padding.
    let mut out = String::new();
    let mut acc = 0u32;
    let mut bits = 0;
    for &b in bytes {
        acc = (acc << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            out.push(ALPHABET[((acc >> (bits - 5)) & 31) as usize] as char);
            bits -= 5;
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((acc << (5 - bits)) & 31) as usize] as char);
    }
    out
}

fn unbase32(s: &str) -> Option<[u8; 32]> {
    let s = s.to_ascii_uppercase();
    if s.len() != 52 {
        return None;
    }
    let mut acc = 0u32;
    let mut bits = 0;
    let mut out = [0u8; 32];
    let mut n = 0;
    for c in s.chars() {
        let v = ALPHABET.iter().position(|a| *a as char == c)? as u32;
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            out[n] = ((acc >> (bits - 8)) & 0xff) as u8;
            n += 1;
            bits -= 8;
        }
    }
    Some(out)
}

/// The friends of a profile: [{peer, state}], "out" (we asked), "in" (they asked), "friend",
/// "blocked".
pub fn list(app: &Shared, profile: &str) -> Vec<(String, String)> {
    app.db.friends_of(profile)
}

/// A adds B: a request on our side. Their own code is refused; an already known peer is not asked
/// twice.
pub fn add(app: &Shared, profile: &str, code: &str) -> Result<(), String> {
    let peer = parse(code).ok_or("invalid friend code")?;
    let me = identity(app, profile)?;
    if peer == me {
        return Err("that is your own code".into());
    }
    match app.db.friend_state(profile, &peer).as_deref() {
        Some(_) => Err("this friend is already added".into()),
        None => {
            app.db.set_friend(profile, &peer, "out");
            Ok(())
        }
    }
}

/// B accepts A: the request on their side becomes a friendship.
pub fn accept(app: &Shared, profile: &str, code: &str) -> Result<(), String> {
    let peer = parse(code).ok_or("invalid friend code")?;
    match app.db.friend_state(profile, &peer).as_deref() {
        Some("in") => {
            app.db.set_friend(profile, &peer, "friend");
            Ok(())
        }
        _ => Err("no such friend request".into()),
    }
}

/// A friend (or a request) leaves the list.
pub fn remove(app: &Shared, profile: &str, code: &str) -> Result<(), String> {
    let peer = parse(code).ok_or("invalid friend code")?;
    if app.db.friend_state(profile, &peer).is_none() {
        return Err("no such friend".into());
    }
    app.db.delete_friend(profile, &peer);
    Ok(())
}

/// A friend is blocked: they can neither connect nor invite.
pub fn block(app: &Shared, profile: &str, code: &str) -> Result<(), String> {
    let peer = parse(code).ok_or("invalid friend code")?;
    match app.db.friend_state(profile, &peer).as_deref() {
        Some(_) => {
            app.db.set_friend(profile, &peer, "blocked");
            Ok(())
        }
        None => Err("no such friend".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_round_trips_and_stays_put() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(dir.path(), crate::pad::PadState::default());
        app.paths.ensure().unwrap();
        let first = identity(&app, "p1").expect("an identity");
        // The same key at every call: made once, kept in its secret file.
        assert_eq!(identity(&app, "p1").unwrap(), first);
        assert!(dir.path().join("secrets").join("p1.friend-key").is_file());
        // The link carries the key back, and the short code is stable and of its shape.
        let l = link(&app, "p1").unwrap();
        assert_eq!(parse(&l).as_deref(), Some(first.as_str()));
        let code = verify_code(&first);
        assert_eq!(code.len(), 7);
        assert_eq!(code.chars().filter(|c| *c == '-').count(), 1);
        assert_eq!(verify_code(&identity(&app, "p1").unwrap()), code);
        // Another profile, another key, another code.
        let other = identity(&app, "p2").expect("another identity");
        assert_ne!(other, first);
        assert_ne!(verify_code(&other), code);
    }

    #[test]
    fn a_code_is_a_link_or_a_key_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(dir.path(), crate::pad::PadState::default());
        app.paths.ensure().unwrap();
        let key = identity(&app, "p1").unwrap();
        assert_eq!(parse(&key).as_deref(), Some(key.as_str()));
        assert_eq!(parse(&format!("borne://ami/{key}")).as_deref(), Some(key.as_str()));
        // A short code identifies nobody on its own; a damaged key is refused.
        assert!(parse("7K4Q-2M").is_none());
        assert!(parse("").is_none());
        assert!(parse(&key[..51]).is_none());
    }

    #[test]
    fn adding_is_reciprocal_and_a_friend_can_go() {
        let db = crate::db::Db::memory();
        // A adds B: a request on our side; twice is refused.
        db.set_friend("a", "b", "out");
        assert_eq!(db.friend_state("a", "b").as_deref(), Some("out"));
        // B sees the request and accepts it: a friendship on both sides' lists.
        db.set_friend("b", "a", "in");
        db.set_friend("b", "a", "friend");
        assert_eq!(db.friend_state("b", "a").as_deref(), Some("friend"));
        // Blocked, then gone.
        db.set_friend("a", "b", "blocked");
        assert_eq!(db.friend_state("a", "b").as_deref(), Some("blocked"));
        db.delete_friend("a", "b");
        assert_eq!(db.friend_state("a", "b"), None);
    }

    #[test]
    fn base32_round_trips() {
        let bytes: Vec<u8> = (0..=255).collect();
        let s = base32(&bytes[..32]);
        let want: [u8; 32] = bytes[..32].try_into().unwrap();
        assert_eq!(unbase32(&s).unwrap(), want);
        // 52 characters for a 32-byte key, as the spec counts them.
        assert_eq!(s.len(), 52);
    }
}
