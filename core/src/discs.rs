//! Games on several discs (Final Fantasy VII, Metal Gear Solid, a GameCube game on two discs).
//!
//! An emulator changes discs through a playlist: an `.m3u` file listing them in order. Borne writes
//! one wherever a game's discs are known:
//! - a game RomM keeps as one entry with all its discs: next to them, when it is installed
//!   (`downloads.rs`), or in `cache/discs/` for one played from the network (`stream.rs`);
//! - discs RomM keeps as separate entries (grouped as one game's versions, `library.rs`): at
//!   launch, from those installed, the missing ones queued for download.
//!
//! The playlist is named after disc 1 (`Game (Disc 1).m3u`): RetroArch names saves and memory cards
//! after the file it is given, so a game already played from its first disc keeps its saves.
//! Only emulators that read a playlist get one (`reads_playlist`); the others start disc 1.

use crate::state::Shared;
use std::path::{Path, PathBuf};

/// Disc image formats, by preference when one disc comes in several (a .cue rather than the .bin
/// it points to, which is no disc on its own).
const DISC_EXT: &[&str] = &["cue", "gdi", "cdi", "chd", "ccd", "iso", "rvz", "gcz", "ciso", "wbfs"];

/// RetroArch cores that read a playlist and change discs from it.
const CORES_READING: &[&str] = &[
    "swanstation",
    "mednafen_psx_hw",
    "mednafen_psx",
    "pcsx_rearmed",
    "genesis_plus_gx",
    "picodrive",
    "mednafen_saturn",
    "flycast",
    "mednafen_pce_fast",
    "mednafen_pce",
    "mednafen_pcfx",
];

/// Whether this emulator is given a playlist (else disc 1): DuckStation and Dolphin read one (Dolphin
/// changes discs by itself when the game asks), and RetroArch with the cores above.
pub fn reads_playlist(program: &str, core: Option<&str>) -> bool {
    match program {
        "duckstation" | "dolphin" => true,
        "retroarch" => core.is_some_and(|c| CORES_READING.contains(&c)),
        _ => false,
    }
}

/// Consoles whose games come on several discs and whose emulators in Borne read a playlist: their
/// installs get one. Elsewhere (PlayStation 2: PCSX2 reads none) disc 1 stays the game's file.
const PLAYLIST_CONSOLES: &[&str] = &["psx", "segacd", "saturn", "dc", "turbografx-cd", "pc-fx", "ngc"];

pub fn reads_any(console: &str) -> bool {
    PLAYLIST_CONSOLES.contains(&console)
}

/// The disc number a file name carries: "(Disc 2)", "(Disk 2 of 3)", "(CD2)", "Disc 2".
pub fn disc_number(name: &str) -> Option<u32> {
    let lower = name.to_ascii_lowercase();
    for tag in ["disc", "disk", "cd"] {
        let mut from = 0;
        while let Some(i) = lower[from..].find(tag) {
            let at = from + i;
            from = at + tag.len();
            // A word of its own: "(cd2)" or "disc 2", not "abcd2" nor "discovery".
            let before = lower[..at].chars().next_back();
            if before.is_some_and(|c| c.is_ascii_alphanumeric()) {
                continue;
            }
            let rest = lower[from..].trim_start_matches([' ', '_', '-']);
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() || digits.len() > 2 {
                continue;
            }
            let after = rest[digits.len()..].chars().next();
            if after.is_some_and(|c| c.is_ascii_alphanumeric() && !c.is_ascii_whitespace()) {
                continue;
            }
            return digits.parse().ok().filter(|n| *n > 0);
        }
    }
    None
}

fn ext_rank(p: &Path) -> Option<usize> {
    let ext = p.extension()?.to_str()?.to_ascii_lowercase();
    DISC_EXT.iter().position(|e| *e == ext)
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The discs among a game's files, in order: one file per disc (its preferred format), when there
/// are two or more, all of one title, and the files hold no playlist already.
pub fn discs_of(files: &[PathBuf]) -> Option<Vec<PathBuf>> {
    if files.iter().any(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("m3u"))) {
        return None;
    }
    let mut by_disc: std::collections::BTreeMap<u32, (usize, PathBuf)> = Default::default();
    let mut titles = std::collections::HashSet::new();
    for p in files {
        let (Some(rank), Some(n)) = (ext_rank(p), disc_number(&name_of(p))) else { continue };
        titles.insert(crate::library::title_key(&name_of(p)));
        match by_disc.get(&n) {
            Some((r, _)) if *r <= rank => {}
            _ => {
                by_disc.insert(n, (rank, p.clone()));
            }
        }
    }
    (by_disc.len() >= 2 && titles.len() == 1).then(|| by_disc.into_values().map(|(_, p)| p).collect())
}

/// A playlist's text: one disc per line, relative to the playlist's folder when inside it.
pub fn playlist_text(dir: &Path, discs: &[PathBuf]) -> String {
    let mut out = String::new();
    for d in discs {
        let line = match d.strip_prefix(dir) {
            Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
            Err(_) => d.to_string_lossy().into_owned(),
        };
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Writes a playlist of `discs` in `dir`, named after the first disc. Returns its path.
pub fn write_playlist(dir: &Path, discs: &[PathBuf]) -> Result<PathBuf, String> {
    let first = discs.first().ok_or("no disc")?;
    let stem = first.file_stem().map(|s| s.to_string_lossy().into_owned()).ok_or("no disc name")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{stem}.m3u"));
    crate::paths::write_atomic(&path, playlist_text(dir, discs)).map_err(|e| e.to_string())?;
    Ok(path)
}

/// An installed game's folder: a playlist next to disc 1 when the game has several discs. Returns
/// the playlist written, if any.
pub fn prepare_installed(files: &[PathBuf]) -> Option<PathBuf> {
    let discs = discs_of(files)?;
    let dir = discs[0].parent()?.to_path_buf();
    write_playlist(&dir, &discs).ok()
}

/// The discs a playlist lists, resolved from its folder.
pub fn read_playlist(m3u: &Path) -> Vec<PathBuf> {
    let dir = m3u.parent().unwrap_or(Path::new(""));
    std::fs::read_to_string(m3u)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let p = Path::new(l);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                dir.join(p)
            }
        })
        .collect()
}

fn is_playlist(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("m3u"))
}

/// The file given to the emulator for `rom` (the game's file as found): a playlist for an emulator
/// that reads one, disc 1 for another. A disc RomM keeps as its own entry gets a playlist of the
/// game's discs installed here, and the missing ones are queued for download.
pub fn for_launch(app: &Shared, game: &crate::db::GameRow, rom: &Path, reads: bool) -> PathBuf {
    if is_playlist(rom) {
        if reads {
            return rom.to_path_buf();
        }
        return read_playlist(rom).into_iter().next().unwrap_or_else(|| rom.to_path_buf());
    }
    let Some(this) = disc_number(&name_of(rom)) else { return rom.to_path_buf() };
    if !reads {
        return rom.to_path_buf();
    }
    // A game installed with all its discs before Borne wrote playlists: one next to them now.
    if let Some(dir) = rom.parent() {
        let mut here = vec![];
        if let Ok(rd) = std::fs::read_dir(dir) {
            here.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_file()));
        }
        if discs_of(&here).is_some_and(|d| d.iter().any(|p| p == rom)) {
            if let Some(m3u) = prepare_installed(&here) {
                return m3u;
            }
        }
    }
    // The other discs: the same game's versions that are discs of the same title.
    let title = crate::library::title_key(&game.fs_name);
    let siblings: Vec<_> = app
        .db
        .group(&game.group_key)
        .into_iter()
        .filter(|v| v.platform_slug == game.platform_slug && crate::library::title_key(&v.fs_name) == title)
        .filter_map(|v| disc_number(&v.fs_name).map(|n| (n, v)))
        .collect();
    let mut discs: std::collections::BTreeMap<u32, PathBuf> = Default::default();
    discs.insert(this, rom.to_path_buf());
    for (n, v) in &siblings {
        if discs.contains_key(n) {
            continue;
        }
        if let (true, Some(main)) = (v.local_state == "local", v.local_main.as_deref()) {
            discs.insert(*n, PathBuf::from(main));
        } else if v.download_state.is_none() {
            match crate::downloads::enqueue(app, v.rom_id) {
                Ok(_) => app.db.log("download", &format!("{}: disc {n} queued, to change discs in the game", game.name)),
                Err(e) => app.db.log("download", &format!("{}: disc {n} not queued: {e}", game.name)),
            }
        }
    }
    if discs.len() < 2 {
        return rom.to_path_buf();
    }
    let list: Vec<PathBuf> = discs.into_values().collect();
    let dir = app.paths.disc_lists().join(game.group_key.replace(['/', '\\', ':'], "_"));
    write_playlist(&dir, &list).unwrap_or_else(|_| rom.to_path_buf())
}

/// How many discs the emulator was given: the playlist's, else one.
pub fn count(rom: &Path) -> usize {
    if is_playlist(rom) {
        read_playlist(rom).len().max(1)
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disc_numbers_from_names() {
        assert_eq!(disc_number("Final Fantasy VII (Europe) (Disc 2).cue"), Some(2));
        assert_eq!(disc_number("Metal Gear Solid (USA) (Disc 1) (v1.1).chd"), Some(1));
        assert_eq!(disc_number("Shenmue (Disk 3 of 3).gdi"), Some(3));
        assert_eq!(disc_number("Snatcher (CD2).cue"), Some(2));
        assert_eq!(disc_number("Lunar - Disc_2.iso"), Some(2));
        assert_eq!(disc_number("Discovery (Europe).cue"), None);
        assert_eq!(disc_number("Ys Book I & II (CD).cue"), None);
        assert_eq!(disc_number("Abcd2 Racing.iso"), None);
        assert_eq!(disc_number("Disc 0.iso"), None);
    }

    #[test]
    fn one_file_per_disc_in_order() {
        let f = |n: &str| PathBuf::from(format!("/g/{n}"));
        let files = vec![
            f("Final Fantasy VII (Europe) (Disc 2).bin"),
            f("Final Fantasy VII (Europe) (Disc 2).cue"),
            f("Final Fantasy VII (Europe) (Disc 3).chd"),
            f("Final Fantasy VII (Europe) (Disc 1).bin"),
            f("Final Fantasy VII (Europe) (Disc 1).cue"),
            f("readme.txt"),
        ];
        assert_eq!(
            discs_of(&files).unwrap(),
            vec![
                f("Final Fantasy VII (Europe) (Disc 1).cue"),
                f("Final Fantasy VII (Europe) (Disc 2).cue"),
                f("Final Fantasy VII (Europe) (Disc 3).chd")
            ]
        );
        // One disc, two games, or a playlist already there: nothing to write.
        assert!(discs_of(&[f("Game (Disc 1).cue")]).is_none());
        assert!(discs_of(&[f("Game A (Disc 1).cue"), f("Game B (Disc 2).cue")]).is_none());
        assert!(discs_of(&[f("Game (Disc 1).cue"), f("Game (Disc 2).cue"), f("Game.m3u")]).is_none());
    }

    #[test]
    fn a_playlist_named_after_disc_one_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("cd");
        std::fs::create_dir_all(&sub).unwrap();
        let discs = vec![sub.join("Game (Disc 1).cue"), sub.join("Game (Disc 2).cue")];
        for d in &discs {
            std::fs::write(d, "x").unwrap();
        }
        let m3u = prepare_installed(&discs).unwrap();
        assert_eq!(m3u, sub.join("Game (Disc 1).m3u"));
        assert_eq!(std::fs::read_to_string(&m3u).unwrap(), "Game (Disc 1).cue\nGame (Disc 2).cue\n");
        assert_eq!(read_playlist(&m3u), discs);
        assert_eq!(count(&m3u), 2);
        // Outside its folder (a network game's discs): absolute paths.
        let other = dir.path().join("lists");
        let m = write_playlist(&other, &discs).unwrap();
        assert_eq!(read_playlist(&m), discs);
        // The game's install now launches the playlist (it is preferred to the discs).
        assert_eq!(crate::downloads::pick_main(&sub).unwrap(), m3u);
    }

    #[test]
    fn only_emulators_that_read_a_playlist_get_one() {
        assert!(reads_playlist("retroarch", Some("swanstation")));
        assert!(reads_playlist("dolphin", None));
        assert!(reads_playlist("duckstation", None));
        assert!(!reads_playlist("retroarch", Some("opera")));
        assert!(!reads_playlist("pcsx2", None));
        assert!(reads_any("psx") && reads_any("ngc") && !reads_any("ps2"));
    }

    #[test]
    fn disc_one_for_an_emulator_without_playlists() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(dir.path(), crate::pad::PadState::default());
        let discs = vec![dir.path().join("G (Disc 1).cue"), dir.path().join("G (Disc 2).cue")];
        let m3u = write_playlist(dir.path(), &discs).unwrap();
        let game = crate::db::GameRow {
            platform_slug: "psx".into(),
            fs_name: "G (Disc 1).cue".into(),
            group_key: "g".into(),
            ..Default::default()
        };
        assert_eq!(for_launch(&app, &game, &m3u, false), discs[0]);
        assert_eq!(for_launch(&app, &game, &m3u, true), m3u);
    }

    #[test]
    fn a_game_installed_before_playlists_gets_one_at_launch() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(dir.path(), crate::pad::PadState::default());
        let g = dir.path().join("lib");
        std::fs::create_dir_all(&g).unwrap();
        for n in ["FF (Disc 1).cue", "FF (Disc 1).bin", "FF (Disc 2).cue", "FF (Disc 2).bin"] {
            std::fs::write(g.join(n), "x").unwrap();
        }
        let game = crate::db::GameRow { platform_slug: "psx".into(), fs_name: "FF".into(), group_key: "ff".into(), ..Default::default() };
        let rom = g.join("FF (Disc 1).cue");
        assert_eq!(for_launch(&app, &game, &rom, true), g.join("FF (Disc 1).m3u"));
        assert_eq!(count(&g.join("FF (Disc 1).m3u")), 2);
        // An emulator without playlists keeps disc 1.
        assert_eq!(for_launch(&app, &game, &rom, false), rom);
    }
}
