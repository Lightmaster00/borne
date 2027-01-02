//! Local SQLite database: cached catalog, profiles, local presence of games, downloads.
//! Secrets are never stored here (see `secrets.rs`).

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

const SCHEMA_VERSION: i64 = 2;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS profiles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    romm_user TEXT,
    romm_user_id INTEGER,
    device_id TEXT,
    paired INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    last_used_at INTEGER
);
CREATE TABLE IF NOT EXISTS platforms (
    id INTEGER PRIMARY KEY,
    slug TEXT NOT NULL,
    fs_slug TEXT NOT NULL,
    name TEXT NOT NULL,
    rom_count INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS games (
    rom_id INTEGER PRIMARY KEY,
    platform_id INTEGER NOT NULL,
    platform_slug TEXT NOT NULL,
    platform_name TEXT NOT NULL,
    name TEXT NOT NULL,
    sort_key TEXT NOT NULL,
    fs_name TEXT NOT NULL,
    fs_size INTEGER NOT NULL,
    multi_file INTEGER NOT NULL DEFAULT 0,
    summary TEXT,
    year INTEGER,
    genres TEXT,
    regions TEXT,
    languages TEXT,
    revision TEXT,
    group_key TEXT NOT NULL DEFAULT '',
    players TEXT,
    sha1 TEXT,
    cover_remote TEXT,
    cover_local TEXT,
    cover_stamp TEXT,
    video_remote TEXT,
    updated_at TEXT,
    seen_sync INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS games_platform ON games(platform_slug, sort_key);
CREATE INDEX IF NOT EXISTS games_platform_id ON games(platform_id);
CREATE INDEX IF NOT EXISTS games_sha1 ON games(sha1);
CREATE TABLE IF NOT EXISTS local_games (
    rom_id INTEGER PRIMARY KEY,
    dir TEXT NOT NULL,
    main_file TEXT NOT NULL,
    size INTEGER NOT NULL,
    installed_at INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'ok'
);
CREATE TABLE IF NOT EXISTS downloads (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    rom_id INTEGER NOT NULL,
    state TEXT NOT NULL,
    received INTEGER NOT NULL DEFAULT 0,
    total INTEGER NOT NULL DEFAULT 0,
    error TEXT,
    -- The cause of a failure, classified once by the core (downloads::error_kind): the
    -- interface explains it and proposes an action without reading the error's text.
    error_kind TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS downloads_rom_state ON downloads(rom_id, state, id DESC);
-- Per-profile play record of a game group: last played, time played, favourite.
-- Each game session, dated: a child's time today, the year's statistics (play_stats keeps the
-- totals since the first game).
CREATE TABLE IF NOT EXISTS play_sessions (
    profile_id TEXT NOT NULL,
    group_key TEXT NOT NULL,
    platform_slug TEXT NOT NULL,
    started INTEGER NOT NULL,
    seconds INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS play_sessions_profile ON play_sessions(profile_id, started);
CREATE TABLE IF NOT EXISTS play_stats (
    profile_id TEXT NOT NULL,
    group_key TEXT NOT NULL,
    last_played INTEGER,
    seconds INTEGER NOT NULL DEFAULT 0,
    favourite INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (profile_id, group_key)
);
-- Where each profile is with a game (mine.rs): todo, playing, finished, dropped.
CREATE TABLE IF NOT EXISTS game_status (
    profile_id TEXT NOT NULL,
    group_key TEXT NOT NULL,
    status TEXT NOT NULL,
    PRIMARY KEY (profile_id, group_key)
);
-- What a profile said of a game that RomM does not know yet (kind: status, fav).
CREATE TABLE IF NOT EXISTS romm_outbox (
    profile_id TEXT NOT NULL,
    group_key TEXT NOT NULL,
    kind TEXT NOT NULL,
    value TEXT NOT NULL,
    rom_id INTEGER NOT NULL,
    PRIMARY KEY (profile_id, group_key, kind)
);
-- Per-profile choices on a game group: the version to play and the emulator language.
CREATE TABLE IF NOT EXISTS game_prefs (
    profile_id TEXT NOT NULL,
    group_key TEXT NOT NULL,
    rom_id INTEGER,
    emu_language TEXT,
    PRIMARY KEY (profile_id, group_key)
);
-- Games exposed in the Borne virtual mount (played from RomM without a download).
CREATE TABLE IF NOT EXISTS linked_games (
    rom_id INTEGER PRIMARY KEY,
    main_file TEXT NOT NULL,
    linked_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS linked_files (
    file_id INTEGER PRIMARY KEY,
    rom_id INTEGER NOT NULL,
    rel_path TEXT NOT NULL,
    file_name TEXT NOT NULL,
    size INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS media (
    group_key TEXT NOT NULL,
    kind TEXT NOT NULL,
    path TEXT NOT NULL,
    w INTEGER NOT NULL,
    h INTEGER NOT NULL,
    stamp TEXT NOT NULL,
    PRIMARY KEY (group_key, kind)
);
-- ScreenScraper's record of a game (titles per region, media addresses without credentials), kept
-- so that a change of interface language picks other titles and scans without asking again.
CREATE TABLE IF NOT EXISTS ss_records (
    group_key TEXT PRIMARY KEY,
    json TEXT NOT NULL
);
-- Friends for playing together (friends.rs): the peer's public key and where the adding stands.
CREATE TABLE IF NOT EXISTS friends (
    profile_id TEXT NOT NULL,
    peer TEXT NOT NULL,
    state TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (profile_id, peer)
);
CREATE TABLE IF NOT EXISTS oplog (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    ts INTEGER NOT NULL,
    kind TEXT NOT NULL,
    message TEXT NOT NULL
);
"#;

/// The settings kept per game: how their key starts, before the group's; whether more follows it.
const GROUP_SETTINGS: &[(&str, bool)] = &[
    ("report.", false),
    ("emu_for_game.", false),
    ("ss_match.", false),
    ("ss_region.", false),
    ("emu_failed.", true),
    ("display.game.", true),
    ("emuopt.", true),
    ("emuown.", true),
    ("speed.", true),
    ("controls.game.", true),
];

/// Brings a database created by an older version up to date (columns added over time).
/// The catalog is a cache: new columns are filled by the next sync.
fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let mut st = conn.prepare("SELECT name FROM pragma_table_info('games')")?;
    let cols: Vec<String> = st.query_map([], |r| r.get(0))?.filter_map(Result::ok).collect();
    for (col, def) in [("languages", "TEXT"), ("revision", "TEXT"), ("group_key", "TEXT NOT NULL DEFAULT ''"), ("extra", "TEXT")] {
        if !cols.iter().any(|c| c == col) {
            conn.execute_batch(&format!("ALTER TABLE games ADD COLUMN {col} {def}"))?;
        }
    }
    // The downloads' cause, classified by the core since the download diagnostics.
    let mut st = conn.prepare("SELECT name FROM pragma_table_info('downloads')")?;
    let dcols: Vec<String> = st.query_map([], |r| r.get(0))?.filter_map(Result::ok).collect();
    if !dcols.iter().any(|c| c == "error_kind") {
        conn.execute_batch("ALTER TABLE downloads ADD COLUMN error_kind TEXT")?;
    }
    // Its place in the queue, when the player put it first (negative: before the others).
    if !dcols.iter().any(|c| c == "rank") {
        conn.execute_batch("ALTER TABLE downloads ADD COLUMN rank INTEGER NOT NULL DEFAULT 0")?;
    }
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS games_group ON games(group_key);
         CREATE INDEX IF NOT EXISTS games_platform_id ON games(platform_id);
         CREATE INDEX IF NOT EXISTS games_sha1 ON games(sha1);
         CREATE INDEX IF NOT EXISTS downloads_rom_state ON downloads(rom_id, state, id DESC);",
    )?;
    // Sources removed in later versions: LaunchBox (index and images), Wikidata / Wikipedia facts.
    conn.execute_batch(
        "DROP TABLE IF EXISTS lb_games; DROP TABLE IF EXISTS lb_names; DROP TABLE IF EXISTS lb_images;
         DELETE FROM media WHERE kind = 'lb' OR stamp LIKE 'lb|%';
         DELETE FROM settings WHERE key IN ('lb_indexed', 'launchbox');
         DROP TABLE IF EXISTS facts;",
    )?;
    Ok(())
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// A time (seconds since 1970) as its UTC date and second of the day (H. Hinnant's
/// civil-from-days).
pub fn civil_utc(t: i64) -> (i64, i64, i64, i64) {
    let (days, secs) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d, secs)
}

/// A time (seconds since 1970) in ISO 8601, UTC: `2026-11-29T21:40:05Z`.
pub fn iso_utc(t: i64) -> String {
    let (y, m, d, s) = civil_utc(t);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", s / 3600, s % 3600 / 60, s % 60)
}

/// The state database: one connection that writes, one that only reads. With SQLite in WAL mode
/// a read never waits for a write: the library, a game's page or the status answer while a sync
/// writes its thousands of games.
#[derive(Clone)]
pub struct Db {
    w: Arc<Mutex<Connection>>,
    r: Arc<Mutex<Connection>>,
}

/// A word of the player RomM does not know yet (mine.rs).
#[derive(Clone, Debug, PartialEq)]
pub struct Outgoing {
    pub group_key: String,
    pub kind: String,
    pub value: String,
    pub rom_id: i64,
}

#[derive(Serialize, Clone, Debug)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub romm_user: Option<String>,
    pub paired: bool,
    pub device_id: Option<String>,
    pub last_used_at: Option<i64>,
    /// A child profile's limits (kids.rs), null for the others.
    pub kid: serde_json::Value,
}

#[derive(Serialize, Clone, Debug)]
pub struct Platform {
    pub id: i64,
    pub slug: String,
    pub name: String,
    pub rom_count: i64,
    pub local_count: i64,
}

#[derive(Debug, Clone)]
pub struct MediaRow {
    pub kind: String,
    pub path: String,
    pub w: u32,
    pub h: u32,
    pub stamp: String,
}
fn media_from_row(r: &rusqlite::Row) -> rusqlite::Result<MediaRow> {
    Ok(MediaRow { kind: r.get(0)?, path: r.get(1)?, w: r.get(2)?, h: r.get(3)?, stamp: r.get(4)? })
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct GameRow {
    pub rom_id: i64,
    pub platform_slug: String,
    pub platform_name: String,
    pub name: String,
    pub fs_name: String,
    pub fs_size: i64,
    pub multi_file: bool,
    pub summary: Option<String>,
    pub year: Option<i64>,
    /// First release date (Unix seconds), from RomM's metadata.
    pub released: Option<i64>,
    pub genres: Option<String>,
    pub regions: Option<String>,
    pub languages: Option<String>,
    pub revision: Option<String>,
    pub group_key: String,
    pub players: Option<String>,
    pub sha1: Option<String>,
    pub cover_remote: Option<String>,
    pub cover_local: Option<String>,
    pub cover_stamp: Option<String>,
    pub video_remote: Option<String>,
    pub updated_at: Option<String>,
    /// "remote" | "local" | "missing"
    pub local_state: String,
    pub local_dir: Option<String>,
    pub local_main: Option<String>,
    /// Exposed in the Borne virtual mount (played from RomM without a download).
    pub linked: bool,
    /// State of the current download, if any (queued, downloading, verifying, extracting, failed)
    pub download_state: Option<String>,
    pub download_received: Option<i64>,
    pub download_total: Option<i64>,
    pub download_error: Option<String>,
}

// Read by the network mount, which only Linux has.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Clone, Debug)]
pub struct LinkedFile {
    pub file_id: i64,
    pub rom_id: i64,
    pub platform_slug: String,
    pub rel_path: String,
    pub file_name: String,
    pub size: i64,
}

#[derive(Serialize, Clone, Debug)]
pub struct Download {
    pub id: i64,
    pub rom_id: i64,
    pub name: String,
    pub state: String,
    pub received: i64,
    pub total: i64,
    pub error: Option<String>,
    /// The cause of a failure (downloads::error_kind), set when the download failed.
    pub error_kind: Option<String>,
}

const GAME_SELECT: &str = "SELECT g.rom_id, g.platform_slug, g.platform_name, g.name, g.fs_name, g.fs_size, g.multi_file,
    g.summary, g.year, g.genres, g.regions, g.players, g.sha1, g.cover_remote, g.cover_local, g.cover_stamp, g.video_remote,
    g.updated_at, l.status, l.dir, l.main_file,
    d.state, d.received, d.total, d.error,
    g.languages, g.revision, g.group_key, k.rom_id,
    json_extract(g.extra, '$.release')
    FROM games g
    LEFT JOIN local_games l ON l.rom_id = g.rom_id
    LEFT JOIN linked_games k ON k.rom_id = g.rom_id
    LEFT JOIN downloads d ON d.id = (
        SELECT d2.id FROM downloads d2
        WHERE d2.rom_id = g.rom_id AND d2.state NOT IN ('done','cancelled')
        ORDER BY d2.id DESC LIMIT 1
    )";

fn game_from_row(r: &rusqlite::Row) -> rusqlite::Result<GameRow> {
    let status: Option<String> = r.get(18)?;
    Ok(GameRow {
        rom_id: r.get(0)?,
        platform_slug: r.get(1)?,
        platform_name: crate::library::console_name(&r.get::<_, String>(1)?, &r.get::<_, String>(2)?),
        name: r.get(3)?,
        fs_name: r.get(4)?,
        fs_size: r.get(5)?,
        multi_file: r.get::<_, i64>(6)? != 0,
        summary: r.get(7)?,
        year: r.get(8)?,
        genres: r.get(9)?,
        regions: r.get(10)?,
        players: r.get(11)?,
        sha1: r.get(12)?,
        cover_remote: r.get(13)?,
        cover_local: r.get(14)?,
        cover_stamp: r.get(15)?,
        video_remote: r.get(16)?,
        updated_at: r.get(17)?,
        local_state: match status.as_deref() {
            None => "remote".into(),
            Some("ok") => "local".into(),
            Some(_) => "missing".into(),
        },
        local_dir: r.get(19)?,
        local_main: r.get(20)?,
        download_state: r.get(21)?,
        download_received: r.get(22)?,
        download_total: r.get(23)?,
        download_error: r.get(24)?,
        languages: r.get(25)?,
        revision: r.get(26)?,
        group_key: r.get(27)?,
        linked: r.get::<_, Option<i64>>(28)?.is_some(),
        // RomM gives seconds or milliseconds.
        released: r.get::<_, Option<i64>>(29)?.filter(|t| *t != 0).map(|t| if t.abs() > 100_000_000_000 { t / 1000 } else { t }),
    })
}

/// Game data received from RomM, ready to be stored.
#[derive(Clone, Debug, Default)]
pub struct GameUpsert {
    pub rom_id: i64,
    pub platform_id: i64,
    pub platform_slug: String,
    pub platform_name: String,
    pub name: String,
    pub sort_key: String,
    pub fs_name: String,
    pub fs_size: i64,
    pub multi_file: bool,
    pub summary: Option<String>,
    pub year: Option<i64>,
    pub genres: Option<String>,
    pub regions: Option<String>,
    pub languages: Option<String>,
    pub revision: Option<String>,
    pub group_key: String,
    pub players: Option<String>,
    pub sha1: Option<String>,
    pub cover_remote: Option<String>,
    pub video_remote: Option<String>,
    pub updated_at: Option<String>,
    /// Metadata only the game page needs (JSON): studios, series, screenshots, release dates…
    pub extra: Option<String>,
}

/// Whether the database cannot be opened for a reason that passes (a full disk, a file held by
/// another process, a folder not readable): it is sound, and must not be replaced by a new one.
pub fn will_pass(e: &rusqlite::Error) -> bool {
    use rusqlite::ErrorCode::*;
    matches!(
        e.sqlite_error_code(),
        Some(DiskFull | DatabaseBusy | DatabaseLocked | CannotOpen | ReadOnly | PermissionDenied | SystemIoFailure | OutOfMemory)
    )
}

impl Db {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        // (Only a change is written: Borne still opens on a full disk.)
        conn.execute(
            "INSERT INTO settings(key, value) VALUES ('schema_version', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value WHERE value <> excluded.value",
            params![SCHEMA_VERSION.to_string()],
        )?;
        // The operations log only serves recent history: it must not grow forever.
        let _ = conn.execute("DELETE FROM oplog WHERE rowid <= (SELECT MAX(rowid) FROM oplog) - 5000", []);
        let reader = Connection::open(path)?;
        reader.busy_timeout(std::time::Duration::from_secs(5))?;
        reader.pragma_update(None, "query_only", "ON")?;
        Ok(Self { w: Arc::new(Mutex::new(conn)), r: Arc::new(Mutex::new(reader)) })
    }

    #[cfg(test)]
    pub fn memory() -> Self {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        migrate(&conn).unwrap();
        // One connection in memory: reads and writes share it (no Db method holds one while
        // calling another, so this cannot deadlock).
        let c = Arc::new(Mutex::new(conn));
        Self { w: c.clone(), r: c }
    }

    fn c(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.w.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The connection for reads (never waits for a write).
    fn r(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.r.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ---------- settings ----------
    pub fn settings_with_prefix(&self, prefix: &str) -> Vec<(String, String)> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT key, value FROM settings WHERE substr(key, 1, length(?1)) = ?1") else { return vec![] };
        st.query_map([prefix], |r| Ok((r.get(0)?, r.get(1)?))).map(|rows| rows.filter_map(Result::ok).collect()).unwrap_or_default()
    }
    pub fn setting(&self, key: &str) -> Option<String> {
        self.r().query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional().ok().flatten()
    }
    pub fn set_setting(&self, key: &str, value: &str) {
        let _ = self.c().execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        );
    }
    pub fn delete_setting(&self, key: &str) {
        let _ = self.c().execute("DELETE FROM settings WHERE key = ?1", [key]);
    }

    // ---------- friends (friends.rs) ----------
    /// The friends of a profile: [{peer, state}], most recent first.
    pub fn friends_of(&self, profile_id: &str) -> Vec<(String, String)> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT peer, state FROM friends WHERE profile_id = ?1 ORDER BY created_at DESC") else { return vec![] };
        st.query_map([profile_id], |r| Ok((r.get(0)?, r.get(1)?))).map(|rows| rows.filter_map(Result::ok).collect()).unwrap_or_default()
    }
    pub fn friend_state(&self, profile_id: &str, peer: &str) -> Option<String> {
        self.r()
            .query_row("SELECT state FROM friends WHERE profile_id = ?1 AND peer = ?2", [profile_id, peer], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }
    pub fn set_friend(&self, profile_id: &str, peer: &str, state: &str) {
        let _ = self.c().execute(
            "INSERT INTO friends(profile_id, peer, state, created_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(profile_id, peer) DO UPDATE SET state = excluded.state",
            params![profile_id, peer, state, now()],
        );
    }
    pub fn delete_friend(&self, profile_id: &str, peer: &str) {
        let _ = self.c().execute("DELETE FROM friends WHERE profile_id = ?1 AND peer = ?2", [profile_id, peer]);
    }

    pub fn log(&self, kind: &str, message: &str) {
        let _ = self.c().execute("INSERT INTO oplog(ts, kind, message) VALUES (?1, ?2, ?3)", params![now(), kind, message]);
        crate::logfile::write(kind, message);
    }

    // ---------- profiles ----------
    pub fn profiles(&self) -> Vec<Profile> {
        let c = self.r();
        let Ok(mut st) = c.prepare(
            "SELECT p.id, p.name, p.romm_user, p.paired, p.device_id, p.last_used_at, s.value
             FROM profiles p LEFT JOIN settings s ON s.key = 'kid.' || p.id
             ORDER BY p.created_at",
        ) else {
            return vec![];
        };
        st.query_map([], |r| {
            let kid_raw: Option<String> = r.get(6)?;
            let kid = kid_raw.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(serde_json::Value::Null);
            Ok(Profile {
                id: r.get(0)?,
                name: r.get(1)?,
                romm_user: r.get(2)?,
                paired: r.get::<_, i64>(3)? != 0,
                device_id: r.get(4)?,
                last_used_at: r.get(5)?,
                kid,
            })
        })
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
    }
    pub fn profile(&self, id: &str) -> Option<Profile> {
        let c = self.r();
        c.query_row(
            "SELECT p.id, p.name, p.romm_user, p.paired, p.device_id, p.last_used_at, s.value
             FROM profiles p LEFT JOIN settings s ON s.key = 'kid.' || p.id
             WHERE p.id = ?1",
            [id],
            |r| {
                let kid_raw: Option<String> = r.get(6)?;
                let kid = kid_raw.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(serde_json::Value::Null);
                Ok(Profile {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    romm_user: r.get(2)?,
                    paired: r.get::<_, i64>(3)? != 0,
                    device_id: r.get(4)?,
                    last_used_at: r.get(5)?,
                    kid,
                })
            },
        )
        .optional()
        .ok()
        .flatten()
    }
    pub fn add_profile(&self, id: &str, name: &str) -> rusqlite::Result<()> {
        self.c().execute("INSERT INTO profiles(id, name, created_at) VALUES (?1, ?2, ?3)", params![id, name, now()])?;
        Ok(())
    }
    pub fn rename_profile(&self, id: &str, name: &str) -> bool {
        self.c().execute("UPDATE profiles SET name = ?2 WHERE id = ?1", params![id, name]).unwrap_or(0) > 0
    }
    pub fn delete_profile(&self, id: &str) -> bool {
        let mut c = self.c();
        let Ok(tx) = c.transaction() else { return false };
        let deleted = tx.execute("DELETE FROM profiles WHERE id = ?1", [id]).unwrap_or(0) > 0;
        if deleted {
            for table in ["friends", "play_stats", "play_sessions", "game_status", "romm_outbox", "game_prefs"] {
                let _ = tx.execute(&format!("DELETE FROM {table} WHERE profile_id = ?1"), [id]);
            }
            for exact in [
                format!("kid.{id}"),
                format!("netplay.{id}"),
                format!("ra.{id}"),
                format!("playing.{id}"),
                format!("playq.{id}"),
                format!("romm_collections.{id}"),
                format!("favourites_joined.{id}"),
                format!("favourites_denied.{id}"),
            ] {
                let _ = tx.execute("DELETE FROM settings WHERE key = ?1", [exact]);
            }
            for prefix in [format!("savesync.{id}."), format!("edition.{id}."), format!("cheats.{id}.")] {
                let _ = tx.execute("DELETE FROM settings WHERE substr(key, 1, length(?1)) = ?1", [prefix]);
            }
        }
        let _ = tx.commit();
        deleted
    }

    /// Clears cached catalog and server-bound state when switching to a different RomM server so
    /// numeric `rom_id`s from the previous server never collide with the new one.
    pub fn reset_for_new_server(&self) {
        let mut c = self.c();
        let Ok(tx) = c.transaction() else { return };
        for table in ["platforms", "games", "local_games", "linked_games", "linked_files", "downloads", "romm_outbox"] {
            let _ = tx.execute(&format!("DELETE FROM {table}"), []);
        }
        for prefix in ["savesync.", "edition.", "netcache.", "playing.", "romm_collections.", "favourites_joined.", "favourites_denied."] {
            let _ = tx.execute("DELETE FROM settings WHERE substr(key, 1, length(?1)) = ?1", [prefix]);
        }
        let _ = tx.commit();
    }
    /// A profile brought back by a configuration backup (`backup.rs`): known, but to pair again —
    /// its token never left its machine.
    pub fn restore_profile(&self, id: &str, name: &str, romm_user: Option<&str>) -> rusqlite::Result<()> {
        self.c().execute(
            "INSERT INTO profiles(id, name, romm_user, paired, created_at) VALUES (?1, ?2, ?3, 0, ?4)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, romm_user = COALESCE(excluded.romm_user, profiles.romm_user),
               paired = 0, device_id = NULL",
            params![id, name, romm_user, now()],
        )?;
        Ok(())
    }

    pub fn set_paired(&self, id: &str, user: &str, user_id: i64, device_id: &str) {
        let _ = self.c().execute(
            "UPDATE profiles SET paired = 1, romm_user = ?2, romm_user_id = ?3, device_id = ?4 WHERE id = ?1",
            params![id, user, user_id, device_id],
        );
    }
    pub fn set_unpaired(&self, id: &str) {
        let _ = self.c().execute("UPDATE profiles SET paired = 0, device_id = NULL WHERE id = ?1", [id]);
    }
    pub fn touch_profile(&self, id: &str) {
        let _ = self.c().execute("UPDATE profiles SET last_used_at = ?2 WHERE id = ?1", params![id, now()]);
    }

    // ---------- catalog ----------
    pub fn replace_platforms(&self, list: &[(i64, String, String, String, i64)]) {
        let mut c = self.c();
        // A write that fails (disk full, a damaged file) is logged, never a crash of the thread.
        let r = (|| -> rusqlite::Result<()> {
            let tx = c.transaction()?;
            tx.execute("DELETE FROM platforms", [])?;
            for (id, slug, fs_slug, name, count) in list {
                tx.execute(
                    "INSERT INTO platforms(id, slug, fs_slug, name, rom_count) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![id, slug, fs_slug, name, count],
                )?;
            }
            tx.commit()
        })();
        if let Err(e) = r {
            crate::logfile::write("db", &format!("consoles not stored: {e}"));
        }
    }

    pub fn platforms(&self) -> Vec<Platform> {
        let c = self.r();
        let Ok(mut st) = c.prepare(
            "SELECT p.id, p.slug, p.name,
                (SELECT COUNT(*) FROM games g WHERE g.platform_id = p.id),
                (SELECT COUNT(*) FROM games g JOIN local_games l ON l.rom_id = g.rom_id WHERE g.platform_id = p.id AND l.status = 'ok')
             FROM platforms p ORDER BY p.name",
        ) else {
            return vec![];
        };
        st.query_map([], |r| {
            Ok(Platform {
                id: r.get(0)?,
                slug: r.get(1)?,
                name: crate::library::console_name(&r.get::<_, String>(1)?, &r.get::<_, String>(2)?),
                rom_count: r.get(3)?,
                local_count: r.get(4)?,
            })
        })
        .map(|rows| rows.filter_map(Result::ok).filter(|p| p.rom_count > 0).collect())
        .unwrap_or_default()
    }

    /// Stores a batch of games; returns the games whose cover must be (re)downloaded.
    pub fn upsert_games(&self, games: &[GameUpsert], sync_id: i64) -> Vec<(i64, String, String)> {
        let mut covers = vec![];
        let mut c = self.c();
        // A batch that fails (disk full, a damaged file) is logged and stored by the next sync,
        // never a crash of the sync's thread.
        let r = (|| -> rusqlite::Result<()> {
            let tx = c.transaction()?;
            for g in games {
                let old: Option<(Option<String>, Option<String>)> = tx
                    .query_row("SELECT cover_stamp, cover_local FROM games WHERE rom_id = ?1", [g.rom_id], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()?;
                tx.execute(
                    "INSERT INTO games(rom_id, platform_id, platform_slug, platform_name, name, sort_key, fs_name, fs_size, multi_file,
                    summary, year, genres, regions, players, sha1, cover_remote, video_remote, updated_at, seen_sync,
                    languages, revision, group_key, extra)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23)
                 ON CONFLICT(rom_id) DO UPDATE SET platform_id = excluded.platform_id, platform_slug = excluded.platform_slug,
                    platform_name = excluded.platform_name, name = excluded.name, sort_key = excluded.sort_key,
                    fs_name = excluded.fs_name, fs_size = excluded.fs_size, multi_file = excluded.multi_file,
                    summary = excluded.summary, year = excluded.year, genres = excluded.genres, regions = excluded.regions,
                    players = excluded.players, sha1 = excluded.sha1, cover_remote = excluded.cover_remote,
                    video_remote = excluded.video_remote, updated_at = excluded.updated_at, seen_sync = excluded.seen_sync,
                    languages = excluded.languages, revision = excluded.revision, group_key = excluded.group_key,
                    extra = excluded.extra",
                    params![
                        g.rom_id,
                        g.platform_id,
                        g.platform_slug,
                        g.platform_name,
                        g.name,
                        g.sort_key,
                        g.fs_name,
                        g.fs_size,
                        g.multi_file as i64,
                        g.summary,
                        g.year,
                        g.genres,
                        g.regions,
                        g.players,
                        g.sha1,
                        g.cover_remote,
                        g.video_remote,
                        g.updated_at,
                        sync_id,
                        g.languages,
                        g.revision,
                        g.group_key,
                        g.extra
                    ],
                )?;
                if let Some(remote) = &g.cover_remote {
                    // RomM's path contains a timestamp (?ts=…): it serves as a version marker.
                    let stamp = remote.clone();
                    let stale = match &old {
                        Some((Some(s), Some(local))) => s != &stamp || !Path::new(local).exists(),
                        _ => true,
                    };
                    if stale {
                        covers.push((g.rom_id, remote.clone(), stamp));
                    }
                }
            }
            tx.commit()
        })();
        if let Err(e) = r {
            crate::logfile::write("db", &format!("games not stored: {e}"));
            covers.clear();
        }
        covers
    }

    /// The games whose cover is not on disk, or is an older one (as `upsert_games` returns them):
    /// a download cut, Borne closed before the end of the first sync.
    pub fn covers_missing(&self) -> Vec<(i64, String, String)> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT rom_id, cover_remote, cover_stamp, cover_local FROM games WHERE cover_remote IS NOT NULL") else {
            return vec![];
        };
        let rows: Vec<(i64, String, Option<String>, Option<String>)> = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map(|r| r.filter_map(Result::ok).collect())
            .unwrap_or_default();
        rows.into_iter()
            .filter(|(_, remote, stamp, local)| stamp.as_ref() != Some(remote) || !local.as_ref().is_some_and(|p| Path::new(p).exists()))
            .map(|(id, remote, _, _)| (id, remote.clone(), remote))
            .collect()
    }

    pub fn game_extra(&self, rom_id: i64) -> Option<String> {
        self.r().query_row("SELECT extra FROM games WHERE rom_id = ?1", [rom_id], |r| r.get(0)).optional().ok().flatten().flatten()
    }

    /// Removes games that disappeared from RomM from the catalog (unless installed locally).
    pub fn prune_games(&self, sync_id: i64) -> usize {
        self.c()
            .execute(
                "DELETE FROM games WHERE seen_sync <> ?1 AND rom_id NOT IN (SELECT rom_id FROM local_games)
                    AND rom_id NOT IN (SELECT rom_id FROM linked_games)",
                [sync_id],
            )
            .unwrap_or(0)
    }

    /// Moves versions into another game group (see library::merge_groups).
    pub fn set_group_keys(&self, changes: &[(i64, String)]) {
        let mut c = self.c();
        let Ok(tx) = c.transaction() else { return };
        for (rom_id, key) in changes {
            let _ = tx.execute("UPDATE games SET group_key = ?2 WHERE rom_id = ?1", params![rom_id, key]);
        }
        let _ = tx.commit();
    }

    /// The group of every game.
    pub fn groups_of_games(&self) -> HashMap<i64, String> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT rom_id, group_key FROM games") else { return HashMap::new() };
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|rows| rows.filter_map(Result::ok).collect()).unwrap_or_default()
    }

    /// The listing a game was last seen in.
    pub fn seen_sync(&self, rom_id: i64) -> i64 {
        self.r().query_row("SELECT seen_sync FROM games WHERE rom_id = ?1", [rom_id], |r| r.get(0)).unwrap_or(0)
    }

    /// Gives a group's new name to all the players have under its old one: play time and favourites
    /// (added to what the new one has), choices, sessions, pictures, settings (the new one's win).
    pub fn move_group(&self, old: &str, new: &str) {
        let mut c = self.c();
        let r = (|| -> rusqlite::Result<()> {
            let tx = c.transaction()?;
            tx.execute(
                "INSERT INTO play_stats(profile_id, group_key, last_played, seconds, favourite)
                    SELECT profile_id, ?2, last_played, seconds, favourite FROM play_stats WHERE group_key = ?1
                 ON CONFLICT(profile_id, group_key) DO UPDATE SET seconds = seconds + excluded.seconds,
                    last_played = MAX(COALESCE(last_played, 0), COALESCE(excluded.last_played, 0)),
                    favourite = MAX(favourite, excluded.favourite)",
                params![old, new],
            )?;
            tx.execute("DELETE FROM play_stats WHERE group_key = ?1", [old])?;
            for table in ["play_sessions", "game_prefs", "game_status", "romm_outbox", "media", "ss_records"] {
                tx.execute(&format!("UPDATE OR IGNORE {table} SET group_key = ?2 WHERE group_key = ?1"), params![old, new])?;
            }
            for (head, more) in GROUP_SETTINGS {
                let was = format!("{head}{old}");
                let is = format!("{head}{new}");
                tx.execute("UPDATE OR IGNORE settings SET key = ?2 WHERE key = ?1", params![was, is])?;
                if *more {
                    let (was, is) = (format!("{was}."), format!("{is}."));
                    tx.execute(
                        "UPDATE OR IGNORE settings SET key = ?2 || substr(key, length(?1) + 1) WHERE substr(key, 1, length(?1)) = ?1",
                        params![was, is],
                    )?;
                }
            }
            tx.commit()
        })();
        if let Err(e) = r {
            crate::logfile::write("db", &format!("{old} not renamed: {e}"));
        }
    }

    pub fn set_cover(&self, rom_id: i64, local: &str, stamp: &str) {
        let _ = self.c().execute("UPDATE games SET cover_local = ?2, cover_stamp = ?3 WHERE rom_id = ?1", params![rom_id, local, stamp]);
    }

    pub fn games(&self, platform: Option<&str>, query: Option<&str>, local_only: bool) -> Vec<GameRow> {
        let mut sql = format!("{GAME_SELECT} WHERE 1 = 1");
        let mut args: Vec<String> = vec![];
        if let Some(p) = platform.filter(|p| !p.is_empty() && *p != "all") {
            args.push(p.to_string());
            sql += &format!(" AND g.platform_slug = ?{}", args.len());
        }
        if let Some(q) = query.filter(|q| !q.trim().is_empty()) {
            // Search text is literal: % and _ typed by the user are not wildcards.
            let escaped = q.trim().to_lowercase().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
            args.push(format!("%{escaped}%"));
            sql += &format!(" AND lower(g.name) LIKE ?{} ESCAPE '\\'", args.len());
        }
        if local_only {
            sql += " AND (l.status = 'ok' OR g.rom_id IN (SELECT rom_id FROM linked_games))";
        }
        sql += " ORDER BY g.sort_key, g.rom_id";
        let c = self.r();
        let Ok(mut st) = c.prepare(&sql) else { return vec![] };
        st.query_map(rusqlite::params_from_iter(args.iter()), game_from_row)
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }

    /// The games of the catalog (every console).
    pub fn game_count(&self) -> i64 {
        self.r().query_row("SELECT COUNT(*) FROM games", [], |r| r.get(0)).unwrap_or(0)
    }

    pub fn game(&self, rom_id: i64) -> Option<GameRow> {
        let c = self.r();
        c.query_row(&format!("{GAME_SELECT} WHERE g.rom_id = ?1"), [rom_id], game_from_row).optional().ok().flatten()
    }

    /// A game by its file's SHA-1: a friend's netplay invitation carries it, and the two players'
    /// libraries do not share their identifiers. The first match.
    pub fn game_by_sha1(&self, sha1: &str) -> Option<GameRow> {
        let c = self.r();
        c.query_row(&format!("{GAME_SELECT} WHERE g.sha1 = ?1 LIMIT 1"), [sha1], game_from_row).optional().ok().flatten()
    }

    // ---------- local games ----------
    pub fn set_local(&self, rom_id: i64, dir: &str, main_file: &str, size: i64) {
        let _ = self.c().execute(
            "INSERT INTO local_games(rom_id, dir, main_file, size, installed_at, status) VALUES (?1, ?2, ?3, ?4, ?5, 'ok')
             ON CONFLICT(rom_id) DO UPDATE SET dir = excluded.dir, main_file = excluded.main_file, size = excluded.size,
                installed_at = excluded.installed_at, status = 'ok'",
            params![rom_id, dir, main_file, size, now()],
        );
    }
    pub fn local_games(&self) -> Vec<(i64, String, String, String)> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT rom_id, dir, main_file, status FROM local_games") else { return vec![] };
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }
    pub fn set_local_status(&self, rom_id: i64, status: &str) {
        let _ = self.c().execute("UPDATE local_games SET status = ?2 WHERE rom_id = ?1", params![rom_id, status]);
    }
    pub fn remove_local(&self, rom_id: i64) -> Option<String> {
        let c = self.c();
        let dir: Option<String> =
            c.query_row("SELECT dir FROM local_games WHERE rom_id = ?1", [rom_id], |r| r.get(0)).optional().ok().flatten();
        let _ = c.execute("DELETE FROM local_games WHERE rom_id = ?1", [rom_id]);
        dir
    }

    pub fn group(&self, group_key: &str) -> Vec<GameRow> {
        let c = self.r();
        let Ok(mut st) = c.prepare(&format!("{GAME_SELECT} WHERE g.group_key = ?1 ORDER BY g.rom_id")) else { return vec![] };
        st.query_map([group_key], game_from_row).map(|rows| rows.filter_map(Result::ok).collect()).unwrap_or_default()
    }

    /// Every game's versions, by group, in one query: the library lists two thousand games
    /// without a query per game (`group` for one).
    pub fn groups_all(&self) -> HashMap<String, Vec<GameRow>> {
        let c = self.r();
        let Ok(mut st) = c.prepare(&format!("{GAME_SELECT} ORDER BY g.rom_id")) else { return HashMap::new() };
        let mut out: HashMap<String, Vec<GameRow>> = HashMap::new();
        if let Ok(rows) = st.query_map([], game_from_row) {
            for g in rows.filter_map(Result::ok) {
                out.entry(g.group_key.clone()).or_default().push(g);
            }
        }
        out
    }

    /// Every game's metadata for the game page (`game_extra` for one), in one query.
    pub fn extras_all(&self) -> HashMap<i64, String> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT rom_id, extra FROM games WHERE extra IS NOT NULL") else { return HashMap::new() };
        st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }

    // ---------- game media (case scans, cartridge, logo) ----------
    /// Every group's media, in one query (the library; `media_of` for one).
    pub fn media_all(&self) -> HashMap<String, Vec<MediaRow>> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT kind, path, w, h, stamp, group_key FROM media ORDER BY group_key, kind") else {
            return HashMap::new();
        };
        let mut out: HashMap<String, Vec<MediaRow>> = HashMap::new();
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(5)?, media_from_row(r)?))) {
            for (k, m) in rows.filter_map(Result::ok) {
                out.entry(k).or_default().push(m);
            }
        }
        out
    }
    pub fn media(&self, group_key: &str, kind: &str) -> Option<MediaRow> {
        self.r()
            .query_row("SELECT kind, path, w, h, stamp FROM media WHERE group_key = ?1 AND kind = ?2", [group_key, kind], media_from_row)
            .optional()
            .ok()
            .flatten()
    }
    pub fn media_of(&self, group_key: &str) -> Vec<MediaRow> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT kind, path, w, h, stamp FROM media WHERE group_key = ?1") else { return vec![] };
        st.query_map([group_key], media_from_row).map(|rows| rows.filter_map(Result::ok).collect()).unwrap_or_default()
    }
    pub fn set_media(&self, group_key: &str, kind: &str, path: &str, w: u32, h: u32, stamp: &str) {
        let _ = self.c().execute(
            "INSERT OR REPLACE INTO media (group_key, kind, path, w, h, stamp) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![group_key, kind, path, w, h, stamp],
        );
    }
    pub fn delete_media(&self, group_key: &str, kind: &str) {
        let _ = self.c().execute("DELETE FROM media WHERE group_key = ?1 AND kind = ?2", rusqlite::params![group_key, kind]);
    }
    pub fn ss_record(&self, group_key: &str) -> Option<String> {
        self.r().query_row("SELECT json FROM ss_records WHERE group_key = ?1", [group_key], |r| r.get(0)).optional().ok().flatten()
    }
    pub fn ss_records_all(&self) -> HashMap<String, String> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT group_key, json FROM ss_records") else { return HashMap::new() };
        st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }
    pub fn set_ss_record(&self, group_key: &str, json: &str) {
        let _ = self.c().execute("INSERT OR REPLACE INTO ss_records (group_key, json) VALUES (?1, ?2)", rusqlite::params![group_key, json]);
    }
    pub fn ss_record_keys(&self) -> Vec<String> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT group_key FROM ss_records") else { return vec![] };
        st.query_map([], |r| r.get(0)).map(|rows| rows.filter_map(Result::ok).collect()).unwrap_or_default()
    }
    /// Forgets every media file (they are fetched again at the next sync).
    pub fn clear_media(&self) -> Vec<String> {
        let c = self.c();
        let paths: Vec<String> = c
            .prepare("SELECT path FROM media")
            .and_then(|mut st| st.query_map([], |r| r.get(0)).map(|rows| rows.filter_map(Result::ok).collect()))
            .unwrap_or_default();
        let _ = c.execute("DELETE FROM media", []);
        paths
    }
    /// Games asked to ScreenScraper, and found there.
    pub fn ss_counts(&self) -> (i64, i64) {
        self.r()
            .query_row("SELECT COUNT(*), COALESCE(SUM(stamp LIKE 'found|%'), 0) FROM media WHERE kind = 'ss'", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap_or((0, 0))
    }
    // ---------- disk hygiene (see hygiene.rs) ----------
    pub fn rom_ids(&self) -> std::collections::HashSet<i64> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT rom_id FROM games") else { return Default::default() };
        st.query_map([], |r| r.get(0)).map(|rows| rows.filter_map(Result::ok).collect()).unwrap_or_default()
    }
    /// Every media row: its game group, kind and file.
    pub fn media_rows(&self) -> Vec<(String, String, String)> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT group_key, kind, path FROM media") else { return vec![] };
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }
    pub fn cover_paths(&self) -> Vec<String> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT cover_local FROM games WHERE cover_local IS NOT NULL AND cover_local <> ''") else {
            return vec![];
        };
        st.query_map([], |r| r.get(0)).map(|rows| rows.filter_map(Result::ok).collect()).unwrap_or_default()
    }
    /// Forgets ScreenScraper's records of game groups no longer in the catalog.
    pub fn prune_ss_records(&self) -> usize {
        self.c()
            .execute("DELETE FROM ss_records WHERE group_key NOT LIKE 'system:%' AND group_key NOT IN (SELECT group_key FROM games)", [])
            .unwrap_or(0)
    }
    /// `PRAGMA optimize`, and a `VACUUM` when a fifth of the file is free pages. True when
    /// compacted.
    pub fn tidy(&self) -> bool {
        let c = self.c();
        let _ = c.execute_batch("PRAGMA optimize;");
        let pages: i64 = c.query_row("PRAGMA page_count", [], |r| r.get(0)).unwrap_or(0);
        let free: i64 = c.query_row("PRAGMA freelist_count", [], |r| r.get(0)).unwrap_or(0);
        if pages < 256 || free * 5 < pages {
            return false;
        }
        c.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);").is_ok()
    }
    pub fn group_keys(&self) -> Vec<String> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT DISTINCT group_key FROM games") else { return vec![] };
        st.query_map([], |r| r.get(0)).map(|rows| rows.filter_map(Result::ok).collect()).unwrap_or_default()
    }
    /// One row per game (group): its key, console slug and console name.
    pub fn groups_with_platform(&self) -> Vec<(String, String, String)> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT group_key, MIN(platform_slug), MIN(platform_name) FROM games GROUP BY group_key") else {
            return vec![];
        };
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }

    /// Counts for the personal tabs (Installed, Favourites, Recent) in SQL without loading every
    /// game row into memory.
    pub fn tab_counts(&self, profile: Option<&str>) -> (i64, i64, i64) {
        let c = self.r();
        let local: i64 = c
            .query_row(
                "SELECT COUNT(DISTINCT g.group_key) FROM games g
                 LEFT JOIN local_games l ON l.rom_id = g.rom_id
                 LEFT JOIN linked_games k ON k.rom_id = g.rom_id
                 WHERE l.status = 'ok' OR k.rom_id IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let Some(p) = profile else { return (local, 0, 0) };
        let fav: i64 = c
            .query_row(
                "SELECT COUNT(DISTINCT ps.group_key) FROM play_stats ps
                 WHERE ps.profile_id = ?1 AND ps.favourite <> 0
                   AND EXISTS (SELECT 1 FROM games g WHERE g.group_key = ps.group_key)",
                [p],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let recent: i64 = c
            .query_row(
                "SELECT COUNT(DISTINCT ps.group_key) FROM play_stats ps
                 WHERE ps.profile_id = ?1 AND ps.last_played IS NOT NULL
                   AND EXISTS (SELECT 1 FROM games g WHERE g.group_key = ps.group_key)",
                [p],
                |r| r.get(0),
            )
            .unwrap_or(0);
        (local, fav, recent)
    }

    // ---------- per-profile game preferences ----------
    /// All of a profile's choices: group_key -> (chosen version, emulator language).
    /// A session of a game ended: when, and how long.
    pub fn record_play(&self, profile: &str, group_key: &str, seconds: i64) {
        let _ = self.c().execute(
            "INSERT INTO play_stats(profile_id, group_key, last_played, seconds) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(profile_id, group_key) DO UPDATE SET last_played = ?3, seconds = seconds + ?4",
            params![profile, group_key, now(), seconds],
        );
    }

    /// Played last on another device, later than here (a minute's margin: the clocks differ, and
    /// RomM notes a game played here a moment after). True when it changes something.
    pub fn played_elsewhere(&self, profile: &str, group_key: &str, when: i64) -> bool {
        self.c()
            .execute(
                "INSERT INTO play_stats(profile_id, group_key, last_played, seconds) VALUES (?1, ?2, ?3, 0)
                 ON CONFLICT(profile_id, group_key) DO UPDATE SET last_played = ?3 WHERE COALESCE(last_played, 0) < ?3 - 60",
                params![profile, group_key, when],
            )
            .unwrap_or(0)
            > 0
    }

    /// A session of a game ended, kept with its date (`play_sessions`).
    pub fn record_session(&self, profile: &str, group_key: &str, platform: &str, seconds: i64) {
        let _ = self.c().execute(
            "INSERT INTO play_sessions(profile_id, group_key, platform_slug, started, seconds) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![profile, group_key, platform, now() - seconds, seconds],
        );
    }

    /// Local midnight today, as Unix seconds, DST-accurate (avoids SQLite's ±1h DST offset on
    /// transition days).
    pub fn local_midnight(&self) -> i64 {
        #[cfg(unix)]
        {
            let ts = now() as libc::time_t;
            let mut tm: libc::tm = unsafe { std::mem::zeroed() };
            if !unsafe { libc::localtime_r(&ts, &mut tm) }.is_null() {
                tm.tm_hour = 0;
                tm.tm_min = 0;
                tm.tm_sec = 0;
                tm.tm_isdst = -1;
                let mid = unsafe { libc::mktime(&mut tm) };
                if mid >= 0 {
                    return mid as i64;
                }
            }
        }
        self.r()
            .query_row("SELECT CAST(strftime('%s', 'now', 'localtime', 'start of day', 'utc') AS INTEGER)", [], |r| r.get(0))
            .unwrap_or(0)
    }

    /// Seconds a profile played today, since local midnight (a session begun yesterday counts
    /// for its part after midnight).
    pub fn played_today(&self, profile: &str) -> i64 {
        let midnight = self.local_midnight();
        self.r()
            .query_row(
                "SELECT COALESCE(SUM(MIN(seconds, started + seconds - ?2)), 0) FROM play_sessions
                 WHERE profile_id = ?1 AND started + seconds > ?2",
                params![profile, midnight],
                |r| r.get(0),
            )
            .unwrap_or(0)
    }

    /// A profile's time played per year (local), newest first: (year, seconds, sessions, days
    /// played).
    pub fn play_years(&self, profile: &str) -> Vec<(String, i64, i64, i64)> {
        let c = self.r();
        let Ok(mut st) = c.prepare(
            "SELECT strftime('%Y', started, 'unixepoch', 'localtime') AS y, SUM(seconds), COUNT(*),
                    COUNT(DISTINCT date(started, 'unixepoch', 'localtime')) FROM play_sessions
             WHERE profile_id = ?1 GROUP BY y ORDER BY y DESC",
        ) else {
            return vec![];
        };
        st.query_map(params![profile], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }

    /// One year's time per game (group) and per console, most played first: (key, seconds,
    /// sessions, days played). `by` is "group_key" or "platform_slug".
    pub fn play_year_by(&self, profile: &str, year: &str, by: &str) -> Vec<(String, i64, i64, i64)> {
        let col = if by == "platform_slug" { "platform_slug" } else { "group_key" };
        let c = self.r();
        let Ok(mut st) = c.prepare(&format!(
            "SELECT {col}, SUM(seconds), COUNT(*), COUNT(DISTINCT date(started, 'unixepoch', 'localtime')) FROM play_sessions
             WHERE profile_id = ?1 AND strftime('%Y', started, 'unixepoch', 'localtime') = ?2
             GROUP BY {col} ORDER BY SUM(seconds) DESC"
        )) else {
            return vec![];
        };
        st.query_map(params![profile, year], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub fn session_at(&self, profile: &str, group_key: &str, platform: &str, started: i64, seconds: i64) {
        let _ = self.c().execute(
            "INSERT INTO play_sessions(profile_id, group_key, platform_slug, started, seconds) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![profile, group_key, platform, started, seconds],
        );
    }

    pub fn set_favourite(&self, profile: &str, group_key: &str, on: bool) {
        let _ = self.c().execute(
            "INSERT INTO play_stats(profile_id, group_key, favourite) VALUES (?1, ?2, ?3)
             ON CONFLICT(profile_id, group_key) DO UPDATE SET favourite = ?3",
            params![profile, group_key, on as i64],
        );
    }

    /// group key → (last played, seconds played, favourite), for one profile.
    pub fn play_stats(&self, profile: &str) -> std::collections::HashMap<String, (Option<i64>, i64, bool)> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT group_key, last_played, seconds, favourite FROM play_stats WHERE profile_id = ?1") else {
            return Default::default();
        };
        st.query_map(params![profile], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? != 0))))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }

    /// Single-game lookup for `play_stats` (avoids loading all games' stats on a single game page).
    pub fn play_stat(&self, profile: &str, group_key: &str) -> (Option<i64>, i64, bool) {
        self.r()
            .query_row(
                "SELECT last_played, seconds, favourite FROM play_stats WHERE profile_id = ?1 AND group_key = ?2",
                params![profile, group_key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0)),
            )
            .optional()
            .ok()
            .flatten()
            .unwrap_or((None, 0, false))
    }

    /// Single-game status lookup.
    pub fn game_status(&self, profile: &str, group_key: &str) -> String {
        self.r()
            .query_row("SELECT status FROM game_status WHERE profile_id = ?1 AND group_key = ?2", params![profile, group_key], |r| {
                r.get(0)
            })
            .optional()
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    /// Single-game preference lookup.
    pub fn game_pref(&self, profile_id: &str, group_key: &str) -> (Option<i64>, Option<String>) {
        self.r()
            .query_row(
                "SELECT rom_id, emu_language FROM game_prefs WHERE profile_id = ?1 AND group_key = ?2",
                params![profile_id, group_key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .ok()
            .flatten()
            .unwrap_or((None, None))
    }

    /// group key → where the profile is with the game.
    pub fn statuses(&self, profile: &str) -> HashMap<String, String> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT group_key, status FROM game_status WHERE profile_id = ?1") else { return HashMap::new() };
        st.query_map([profile], |r| Ok((r.get(0)?, r.get(1)?)))
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }
    pub fn set_status(&self, profile: &str, group_key: &str, status: &str) {
        let c = self.c();
        let _ = if status.is_empty() {
            c.execute("DELETE FROM game_status WHERE profile_id = ?1 AND group_key = ?2", [profile, group_key])
        } else {
            c.execute("INSERT OR REPLACE INTO game_status(profile_id, group_key, status) VALUES (?1, ?2, ?3)", [profile, group_key, status])
        };
    }
    /// Kept until RomM has it; the last word on a game replaces the one before.
    pub fn outbox_put(&self, profile: &str, group_key: &str, kind: &str, value: &str, rom_id: i64) {
        let _ = self.c().execute(
            "INSERT OR REPLACE INTO romm_outbox(profile_id, group_key, kind, value, rom_id) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![profile, group_key, kind, value, rom_id],
        );
    }
    pub fn outbox(&self, profile: &str) -> Vec<Outgoing> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT group_key, kind, value, rom_id FROM romm_outbox WHERE profile_id = ?1 ORDER BY rowid") else {
            return vec![];
        };
        st.query_map([profile], |r| Ok(Outgoing { group_key: r.get(0)?, kind: r.get(1)?, value: r.get(2)?, rom_id: r.get(3)? }))
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }
    /// Sent. A word changed meanwhile stays, to send in its turn.
    pub fn outbox_done(&self, profile: &str, o: &Outgoing) {
        let _ = self.c().execute(
            "DELETE FROM romm_outbox WHERE profile_id = ?1 AND group_key = ?2 AND kind = ?3 AND value = ?4",
            params![profile, o.group_key, o.kind, o.value],
        );
    }

    /// Every profile's version and language choices, for a configuration backup.
    pub fn all_game_prefs(&self) -> Vec<(String, String, Option<i64>, Option<String>)> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT profile_id, group_key, rom_id, emu_language FROM game_prefs") else { return vec![] };
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }

    pub fn game_prefs(&self, profile_id: &str) -> std::collections::HashMap<String, (Option<i64>, Option<String>)> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT group_key, rom_id, emu_language FROM game_prefs WHERE profile_id = ?1") else {
            return Default::default();
        };
        st.query_map([profile_id], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?))))
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }
    pub fn set_game_pref(&self, profile_id: &str, group_key: &str, rom_id: Option<Option<i64>>, lang: Option<Option<&str>>) {
        let c = self.c();
        let _ = c.execute("INSERT OR IGNORE INTO game_prefs(profile_id, group_key) VALUES (?1, ?2)", params![profile_id, group_key]);
        if let Some(rom_id) = rom_id {
            let _ = c.execute(
                "UPDATE game_prefs SET rom_id = ?3 WHERE profile_id = ?1 AND group_key = ?2",
                params![profile_id, group_key, rom_id],
            );
        }
        if let Some(lang) = lang {
            let _ = c.execute(
                "UPDATE game_prefs SET emu_language = ?3 WHERE profile_id = ?1 AND group_key = ?2",
                params![profile_id, group_key, lang],
            );
        }
    }

    // ---------- linked games (virtual mount) ----------
    pub fn link_game(&self, rom_id: i64, main_file: &str, files: &[(i64, String, String, i64)]) {
        let mut c = self.c();
        let r = (|| -> rusqlite::Result<()> {
            let tx = c.transaction()?;
            tx.execute("DELETE FROM linked_files WHERE rom_id = ?1", [rom_id])?;
            for (file_id, rel, name, size) in files {
                tx.execute(
                    "INSERT OR REPLACE INTO linked_files(file_id, rom_id, rel_path, file_name, size) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![file_id, rom_id, rel, name, size],
                )?;
            }
            tx.execute(
                "INSERT OR REPLACE INTO linked_games(rom_id, main_file, linked_at) VALUES (?1, ?2, ?3)",
                params![rom_id, main_file, now()],
            )?;
            tx.commit()
        })();
        if let Err(e) = r {
            crate::logfile::write("db", &format!("mounted game {rom_id} not stored: {e}"));
        }
    }
    pub fn unlink_game(&self, rom_id: i64) -> bool {
        let c = self.c();
        let _ = c.execute("DELETE FROM linked_files WHERE rom_id = ?1", [rom_id]);
        c.execute("DELETE FROM linked_games WHERE rom_id = ?1", [rom_id]).unwrap_or(0) > 0
    }
    /// Files of linked games: (file_id, rom_id, platform_slug, rel_path, file_name, size).
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn linked_files(&self) -> Vec<LinkedFile> {
        let c = self.r();
        let Ok(mut st) = c.prepare(
            "SELECT f.file_id, f.rom_id, COALESCE(g.platform_slug, 'unknown'), f.rel_path, f.file_name, f.size
             FROM linked_files f LEFT JOIN games g ON g.rom_id = f.rom_id ORDER BY f.rom_id, f.rel_path",
        ) else {
            return vec![];
        };
        st.query_map([], |r| {
            Ok(LinkedFile {
                file_id: r.get(0)?,
                rom_id: r.get(1)?,
                platform_slug: r.get(2)?,
                rel_path: r.get(3)?,
                file_name: r.get(4)?,
                size: r.get(5)?,
            })
        })
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
    }

    // ---------- downloads ----------
    const ACTIVE_DOWNLOAD: &'static str =
        "SELECT id FROM downloads WHERE rom_id = ?1 AND state IN ('queued','downloading','verifying','extracting','paused')";
    /// The game's download still to finish (queued, running or paused), if any.
    pub fn active_download(&self, rom_id: i64) -> Option<i64> {
        self.r().query_row(Self::ACTIVE_DOWNLOAD, [rom_id], |r| r.get(0)).optional().ok().flatten()
    }
    pub fn enqueue_download(&self, rom_id: i64) -> Result<i64, String> {
        let c = self.c();
        let active: Option<i64> = c.query_row(Self::ACTIVE_DOWNLOAD, [rom_id], |r| r.get(0)).optional().map_err(|e| e.to_string())?;
        if let Some(id) = active {
            // Downloading a paused game again resumes it.
            let _ = c.execute("UPDATE downloads SET state = 'queued' WHERE id = ?1 AND state = 'paused'", [id]);
            return Ok(id);
        }
        // Tried again: its failure leaves the list.
        let _ = c.execute("DELETE FROM downloads WHERE rom_id = ?1 AND state = 'failed'", [rom_id]);
        c.execute("INSERT INTO downloads(rom_id, state, created_at, updated_at) VALUES (?1, 'queued', ?2, ?2)", params![rom_id, now()])
            .map_err(|e| e.to_string())?;
        Ok(c.last_insert_rowid())
    }
    /// A queued download before all the others. False when it is not in the queue.
    pub fn download_first(&self, id: i64) -> bool {
        let sql =
            "UPDATE downloads SET rank = (SELECT MIN(rank) FROM downloads WHERE state = 'queued') - 1 WHERE id = ?1 AND state = 'queued'";
        self.c().execute(sql, [id]).unwrap_or(0) > 0
    }
    pub fn next_queued_download(&self) -> Option<(i64, i64)> {
        self.r()
            .query_row("SELECT id, rom_id FROM downloads WHERE state = 'queued' ORDER BY rank, id LIMIT 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .ok()
            .flatten()
    }
    /// The last log lines of a kind, newest first (for a shareable report).
    pub fn logs_of_kind(&self, kind: &str, limit: usize) -> Vec<(i64, String)> {
        let c = self.r();
        let Ok(mut st) = c.prepare("SELECT ts, message FROM oplog WHERE kind = ?1 ORDER BY rowid DESC LIMIT ?2") else { return vec![] };
        st.query_map(rusqlite::params![kind, limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }

    pub fn update_download(&self, id: i64, state: &str, received: i64, total: i64, error: Option<&str>) {
        // The cause is classified once here, so the interface never reads the error's text.
        let kind = error.map(crate::downloads::error_kind);
        let _ = self.c().execute(
            "UPDATE downloads SET state = ?2, received = ?3, total = ?4, error = ?5, error_kind = ?7, updated_at = ?6 WHERE id = ?1",
            params![id, state, received, total, error, now(), kind],
        );
    }
    pub fn download_state(&self, id: i64) -> Option<String> {
        self.r().query_row("SELECT state FROM downloads WHERE id = ?1", [id], |r| r.get(0)).optional().ok().flatten()
    }
    pub fn download_rom(&self, id: i64) -> Option<i64> {
        self.r().query_row("SELECT rom_id FROM downloads WHERE id = ?1", [id], |r| r.get(0)).optional().ok().flatten()
    }
    pub fn download_progress(&self, id: i64) -> (i64, i64) {
        self.r().query_row("SELECT received, total FROM downloads WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap_or((0, 0))
    }
    /// Removes finished and cancelled downloads from the list; returns how many.
    pub fn clear_finished_downloads(&self) -> usize {
        self.c().execute("DELETE FROM downloads WHERE state IN ('done','cancelled')", []).unwrap_or(0)
    }
    /// At startup: downloads interrupted by a shutdown start again (resumed through Range).
    pub fn requeue_interrupted(&self) -> usize {
        self.c().execute("UPDATE downloads SET state = 'queued' WHERE state IN ('downloading','verifying','extracting')", []).unwrap_or(0)
    }
    /// The downloads as the player reads them: the one moving, the queue in its order, the paused
    /// and failed ones, then the finished ones of the last hour, the latest first.
    pub fn downloads(&self) -> Vec<Download> {
        let c = self.r();
        let Ok(mut st) = c.prepare(
            "SELECT d.id, d.rom_id, COALESCE(g.name, '?'), d.state, d.received, d.total, d.error, d.error_kind
             FROM downloads d LEFT JOIN games g ON g.rom_id = d.rom_id
             WHERE d.state NOT IN ('done','cancelled') OR d.updated_at > ?1
             ORDER BY CASE WHEN d.state IN ('downloading','verifying','extracting') THEN 0 WHEN d.state = 'queued' THEN 1
                           WHEN d.state IN ('done','cancelled') THEN 3 ELSE 2 END,
                      CASE WHEN d.state = 'queued' THEN d.rank ELSE 0 END,
                      CASE WHEN d.state IN ('downloading','verifying','extracting','queued') THEN d.id ELSE -d.id END
             LIMIT 50",
        ) else {
            return vec![];
        };
        st.query_map([now() - 3600], |r| {
            Ok(Download {
                id: r.get(0)?,
                rom_id: r.get(1)?,
                name: r.get(2)?,
                state: r.get(3)?,
                received: r.get(4)?,
                total: r.get(5)?,
                error: r.get(6)?,
                error_kind: r.get(7)?,
            })
        })
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_in_iso_8601() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(1_798_573_205), "2026-12-29T19:40:05Z");
        assert_eq!(iso_utc(951_782_400), "2000-02-29T00:00:00Z");
    }

    fn sample(id: i64, name: &str) -> GameUpsert {
        GameUpsert {
            extra: None,
            rom_id: id,
            platform_id: 1,
            platform_slug: "nes".into(),
            platform_name: "NES".into(),
            name: name.into(),
            sort_key: name.to_lowercase(),
            fs_name: format!("{name}.nes"),
            fs_size: 10,
            cover_remote: Some(format!("/assets/{id}.png?ts=1")),
            ..Default::default()
        }
    }

    #[test]
    fn upsert_prune_and_local_state() {
        let db = Db::memory();
        let covers = db.upsert_games(&[sample(1, "Alpha"), sample(2, "Beta")], 1);
        assert_eq!(covers.len(), 2, "new covers to download");
        db.set_local(2, "/tmp/x", "/tmp/x/Beta.nes", 10);
        // New sync: Beta disappeared from RomM but is still installed, Alpha is still there.
        db.upsert_games(&[sample(1, "Alpha")], 2);
        assert_eq!(db.prune_games(2), 0);
        let all = db.games(None, None, false);
        assert_eq!(all.len(), 2);
        assert_eq!(db.game(2).unwrap().local_state, "local");
        assert_eq!(db.game(1).unwrap().local_state, "remote");
        assert_eq!(db.games(None, Some("alp"), false).len(), 1);
        assert_eq!(db.games(None, None, true).len(), 1);
    }

    #[test]
    fn the_download_moving_comes_first_then_the_queue() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("t.db")).unwrap();
        let ids: Vec<i64> = (1..=70).map(|rom| db.enqueue_download(rom).unwrap()).collect();
        for (i, state) in [(0, "done"), (1, "failed"), (2, "downloading"), (5, "paused"), (6, "done")] {
            db.update_download(ids[i], state, 0, 10, None);
        }
        let l = db.downloads();
        assert_eq!(l[..4].iter().map(|d| d.rom_id).collect::<Vec<_>>(), [3, 4, 5, 8]);
        // Put first, the last one put first being the first; the one moving stays at the top.
        assert!(db.download_first(ids[60]) && db.download_first(ids[8]) && !db.download_first(ids[2]));
        assert_eq!(db.downloads()[..4].iter().map(|d| d.rom_id).collect::<Vec<_>>(), [3, 9, 61, 4]);
        assert_eq!(db.next_queued_download().unwrap().1, 9);
        for id in &ids[7..] {
            db.update_download(*id, "cancelled", 0, 10, None);
        }
        let l = db.downloads();
        assert_eq!(l[..7].iter().map(|d| d.rom_id).collect::<Vec<_>>(), [3, 4, 5, 6, 2, 70, 69]);
    }

    #[test]
    fn download_queue_is_idempotent_and_resumable() {
        let db = Db::memory();
        db.upsert_games(&[sample(1, "Alpha")], 1);
        let a = db.enqueue_download(1).unwrap();
        let b = db.enqueue_download(1).unwrap();
        assert_eq!(a, b, "no duplicate for a game already queued");
        db.update_download(a, "downloading", 5, 10, None);
        assert_eq!(db.requeue_interrupted(), 1);
        assert_eq!(db.next_queued_download(), Some((a, 1)));
        db.update_download(a, "failed", 5, 10, Some("connection reset"));
        let again = db.enqueue_download(1).unwrap();
        assert_eq!(db.downloads().iter().map(|d| (d.id, d.state.as_str())).collect::<Vec<_>>(), [(again, "queued")]);
    }

    #[test]
    fn a_cover_cut_or_changed_is_asked_again() {
        let db = Db::memory();
        let d = tempfile::tempdir().unwrap();
        let game = |id: i64, cover: Option<&str>| GameUpsert {
            rom_id: id,
            platform_slug: "gba".into(),
            name: format!("G{id}"),
            cover_remote: cover.map(String::from),
            ..Default::default()
        };
        db.upsert_games(&[game(1, Some("/a?ts=1")), game(2, Some("/b?ts=1")), game(3, None), game(4, Some("/d?ts=2"))], 1);
        let file = d.path().join("1.png");
        std::fs::write(&file, b"x").unwrap();
        db.set_cover(1, &file.to_string_lossy(), "/a?ts=1");
        db.set_cover(4, &file.to_string_lossy(), "/d?ts=1");
        let ids = || db.covers_missing().into_iter().map(|c| c.0).collect::<Vec<_>>();
        assert_eq!(ids(), vec![2, 4]);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(ids(), vec![1, 2, 4]);
    }

    #[test]
    fn only_a_damaged_database_is_replaced() {
        let failed = |code: i32| rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), None);
        for code in [rusqlite::ffi::SQLITE_FULL, rusqlite::ffi::SQLITE_BUSY, rusqlite::ffi::SQLITE_CANTOPEN, rusqlite::ffi::SQLITE_IOERR] {
            assert!(will_pass(&failed(code)));
        }
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("borne.db");
        std::fs::write(&path, vec![b'x'; 8192]).unwrap();
        assert!(!will_pass(&Db::open(&path).err().unwrap()));
    }
}
