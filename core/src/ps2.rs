//! The PlayStation 2's own settings for a game: which BIOS (a console of the game's region), and
//! the console's language, which the games read. PCSX2 has no setting for it: like the console, it
//! keeps it in the EEPROM's image beside the BIOS (`<bios>.nvm`), written here before each game.

use crate::state::Shared;
use std::path::{Path, PathBuf};

const NVM: usize = 1024;

/// A BIOS's version (0x146 is 1.70) and region letter, from its ROMVER ("0160EC20010704"), found
/// through its table of files as PCSX2 does.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bios {
    version: u32,
    region: u8,
}

fn identify(rom: &[u8]) -> Option<Bios> {
    let entry = |at: usize| rom.get(at..at + 16);
    let mut at = (0..512 * 1024).step_by(16).find(|a| entry(*a).is_some_and(|e| &e[..6] == b"RESET\0"))?;
    let mut offset = 0usize;
    loop {
        let e = entry(at)?;
        if e[0] == 0 {
            return None;
        }
        if &e[..7] == b"ROMVER\0" {
            let v = rom.get(offset..offset + 14)?;
            let two = |i: usize| std::str::from_utf8(&v[i..i + 2]).ok()?.parse::<u32>().ok();
            return Some(Bios { version: two(0)? << 8 | two(2)?, region: v[4] });
        }
        let size = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
        offset = offset.checked_add(size.checked_add(15)? & !15)?;
        at += 16;
    }
}

/// The region letter of the console a game is for: its version's, else its language's.
fn wanted(regions: &str, language: &str) -> u8 {
    let has = |n: &str| regions.split(',').any(|r| r.trim() == n);
    match () {
        _ if has("Europe") || has("France") || has("Germany") || has("Spain") || has("Italy") || has("UK") || has("Australia") => b'E',
        _ if has("USA") || has("Canada") => b'A',
        _ if has("Japan") => b'J',
        _ if language == "ja" => b'J',
        _ if language == "en" => b'A',
        _ => b'E',
    }
}

/// The best BIOS of those here: the region wanted, any but a Japanese one otherwise (it knows no
/// other language than Japanese and English), then the most recent.
fn choose(list: &[(PathBuf, Bios)], want: u8) -> Option<&(PathBuf, Bios)> {
    list.iter().max_by_key(|(_, b)| (b.region == want, b.region != b'J', matches!(b.region, b'A' | b'E'), b.version))
}

/// The EEPROM's offsets, which moved with BIOS 1.70: (language block, iLink id, region).
fn layout(version: u32) -> (usize, usize, usize) {
    if version >= 0x146 {
        (0x2B0 + 0x10, 0x1E0, 0x180)
    } else {
        (0x300 + 0x10, 0x1C0, 0x180)
    }
}

/// The region letters PStwo consoles (BIOS 2.x) keep, PCSX2's own defaults.
fn pstwo(region: u8) -> &'static [u8; 12] {
    match region {
        b'A' => b"AAengAU\0\0\0\0\0",
        b'E' => b"EEengEE\0\0\0\0\0",
        b'H' => b"HHengJA\0\0\0\0\0",
        b'C' => b"CCschJC\0\0\0\0\0",
        _ => b"JJjpnJJ\0\0\0\0\0",
    }
}

/// The EEPROM image with this language: the one PCSX2 left, only its language changed, or a new
/// one as PCSX2 makes it (it would write its own, in English, otherwise).
fn with_language(old: Option<Vec<u8>>, bios: Bios, language: &str) -> Vec<u8> {
    let (lang, ilink, region) = layout(bios.version);
    let slim = bios.version >> 8 == 2 && bios.version & 0xff != 10;
    let sane = |n: &Vec<u8>| n.len() == NVM && n[lang..lang + 16] != [0; 16] && !(slim && n[region..region + 12] == [0; 12]);
    let mut n = old.filter(sane).unwrap_or_else(|| {
        let mut n = vec![0u8; NVM];
        if slim {
            n[region..region + 12].copy_from_slice(pstwo(bios.region));
        }
        n[ilink..ilink + 8].copy_from_slice(&[0x00, 0xAC, 0xFF, 0xFF, 0xFF, 0xFF, 0xB9, 0x86]);
        if bios.version >= 0x146 {
            n[ilink + 8..ilink + 10].copy_from_slice(&[0x00, 0x18]);
        }
        n[lang..lang + 6].copy_from_slice(&[0x30, 0x21, 0, 0, 0, 0x70]);
        n
    });
    let code = match language {
        "ja" => 0,
        "fr" => 2,
        "es" => 3,
        "de" => 4,
        "it" => 5,
        "nl" => 6,
        "pt" => 7,
        _ => 1,
    };
    // The first byte's bit 4: a console that speaks another language than Japanese.
    n[lang] = if code == 0 { n[lang] & !0x10 } else { n[lang] | 0x10 };
    n[lang + 1] = (n[lang + 1] & 0xE0) | code;
    n[lang + 15] = n[lang..lang + 15].iter().fold(0u8, |a, b| a.wrapping_add(*b)) & 0x7F;
    n
}

/// Editions that ignore a language their disc holds: (PCSX2's CRC, the languages it refuses, the
/// patch that lets them through).
const LOCKED: &[(u32, &[&str], &str)] = &[
    // Need for Speed: Most Wanted (SLES-53559): its texts are there in ten languages, but its
    // program turns anything but English, Italian and Spanish into English (first line). The
    // police voices are on the disc in those three only, and the game sets up its table of sounds
    // once they are loaded: without them, the scenes (safe house, shops) play from a table that
    // was never made. Second line: the voices, and only them, stay in English.
    (0xCA2A_1B04, &["fr", "de", "nl"], "patch=0,EE,00312A04,word,0000102D\npatch=0,EE,001A3CDC,word,0000102D\n"),
];

/// The patch this game needs to start in this language, if any.
pub fn language_patch(crc: u32, language: &str) -> Option<&'static str> {
    LOCKED.iter().find(|(c, l, _)| *c == crc && l.contains(&language)).map(|x| x.2)
}

/// A game's own controls in PCSX2 (`InputProfileName` in its gamesettings/<serial>_<CRC>.ini, kept
/// from PCSX2's own windows) are read in place of those Borne writes: that choice is taken away,
/// the profile itself kept. `crc` None (not an .iso): every game's. Returns the files changed.
pub fn drop_input_profile(data: &Path, crc: Option<u32>) -> usize {
    let mut changed = 0;
    for e in std::fs::read_dir(data.join("PCSX2/gamesettings")).into_iter().flatten().flatten() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().to_uppercase();
        let ours = name.ends_with(".INI") && crc.is_none_or(|c| name.ends_with(&format!("{c:08X}.INI")));
        let Some(text) = ours.then(|| std::fs::read_to_string(&path).ok()).flatten() else { continue };
        let kept: Vec<&str> = text.lines().filter(|l| l.split('=').next().is_none_or(|k| k.trim() != "InputProfileName")).collect();
        if kept.len() != text.lines().count() && crate::paths::write_atomic(&path, kept.join("\n") + "\n").is_ok() {
            changed += 1;
        }
    }
    changed
}

/// Before a game: the BIOS PCSX2 starts with, and its language.
pub fn console(app: &Shared, data: &Path, regions: &str, language: &str) -> Result<(), String> {
    let files = crate::systemfiles::ps2_bios(app);
    let known: Vec<(PathBuf, Bios)> =
        files.iter().filter_map(|f| Some((f.clone(), std::fs::read(f).ok().and_then(|b| identify(&b))?))).collect();
    let best = choose(&known, wanted(regions, language));
    // None recognised: the first, as it is.
    let Some(file) = best.map(|b| &b.0).or(files.first()) else { return Ok(()) };
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    crate::emulators::ini_set(&data.join("PCSX2/inis/PCSX2.ini"), &[("Filenames", "BIOS", &name)])?;
    let Some((_, bios)) = best else { return Ok(()) };
    let nvm = file.with_extension("nvm");
    let old = std::fs::read(&nvm).ok();
    let new = with_language(old.clone(), *bios, language);
    if old.as_ref() != Some(&new) {
        crate::paths::write_atomic(&nvm, new).map_err(|e| e.to_string())?;
    }
    app.db.log(
        "play",
        &format!("PCSX2: BIOS {name} ({}, {}.{:02}), in {language}", bios.region as char, bios.version >> 8, bios.version & 0xff),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_games_own_profile_in_pcsx2_gives_way() {
        let d = std::env::temp_dir().join(format!("borne-ps2-profile-{}", std::process::id()));
        let g = d.join("PCSX2/gamesettings");
        std::fs::create_dir_all(&g).unwrap();
        let text = "[EmuCore]\nInputProfileName = mine\nEnableCheats = true\n";
        std::fs::write(g.join("SLES-53559_CA2A1B04.ini"), text).unwrap();
        std::fs::write(g.join("SLES-00001_00000001.ini"), text).unwrap();
        assert_eq!(drop_input_profile(&d, Some(0xCA2A_1B04)), 1);
        assert_eq!(std::fs::read_to_string(g.join("SLES-53559_CA2A1B04.ini")).unwrap(), "[EmuCore]\nEnableCheats = true\n");
        assert_eq!(std::fs::read_to_string(g.join("SLES-00001_00000001.ini")).unwrap(), text);
        assert_eq!(drop_input_profile(&d, Some(0xCA2A_1B04)), 0);
        assert_eq!(drop_input_profile(&d.join("none"), None), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A BIOS image of three files: RESET, ROMDIR, ROMVER.
    fn rom(ver: &str) -> Vec<u8> {
        let mut r = vec![0u8; 4096];
        for (i, (name, size)) in [("RESET", 0x105u32), ("ROMDIR", 0x40), ("ROMVER", 16)].iter().enumerate() {
            let at = 0x110 + i * 16;
            r[at..at + name.len()].copy_from_slice(name.as_bytes());
            r[at + 12..at + 16].copy_from_slice(&size.to_le_bytes());
        }
        r[0x150..0x150 + ver.len()].copy_from_slice(ver.as_bytes());
        r
    }

    #[test]
    fn the_bios_of_the_games_region() {
        let e = identify(&rom("0160EC20010704")).unwrap();
        assert_eq!(e, Bios { version: 0x13C, region: b'E' });
        assert_eq!(identify(&rom("0220AC20060210")).unwrap(), Bios { version: 0x214, region: b'A' });
        assert_eq!(identify(&[0; 64]), None);
        let list: Vec<(PathBuf, Bios)> = [("j", b'J', 0x214), ("e", b'E', 0x13C), ("e2", b'E', 0x146), ("a", b'A', 0x214)]
            .iter()
            .map(|(n, region, version)| (PathBuf::from(n), Bios { version: *version, region: *region }))
            .collect();
        let pick = |regions: &str, l: &str| choose(&list, wanted(regions, l)).unwrap().0.to_string_lossy().into_owned();
        assert_eq!(pick("Europe", "fr"), "e2");
        assert_eq!(pick("USA", "fr"), "a");
        assert_eq!(pick("Japan", "ja"), "j");
        assert_eq!(pick("", "fr"), "e2");
        assert_eq!(choose(&list[..1], b'E').unwrap().0, PathBuf::from("j"));
    }

    #[test]
    fn a_locked_language_is_let_through() {
        let patch = language_patch(0xCA2A_1B04, "fr").unwrap();
        assert!(patch.starts_with("patch=0,EE,00312A04,"));
        // Its voices are not on the disc in French: they are kept in English.
        assert!(patch.lines().any(|l| l == "patch=0,EE,001A3CDC,word,0000102D"));
        // Those the edition speaks already, and any other game: nothing to patch.
        assert_eq!(language_patch(0xCA2A_1B04, "it"), None);
        assert_eq!(language_patch(0x1234_5678, "fr"), None);
    }

    #[test]
    fn the_language_in_the_eeprom() {
        // PCSX2's own blocks for English and Japanese, its checksums included.
        let (old, new) = (Bios { version: 0x13C, region: b'E' }, Bios { version: 0x214, region: b'E' });
        let block = |n: &[u8], b: Bios| n[layout(b.version).0..][..16].to_vec();
        assert_eq!(block(&with_language(None, old, "en"), old), [0x30, 0x21, 0, 0, 0, 0x70, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x41]);
        assert_eq!(block(&with_language(None, new, "ja"), new), [0x20, 0x20, 0, 0, 0, 0x70, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x30]);
        let fr = with_language(None, new, "fr");
        assert_eq!(block(&fr, new)[1], 0x22);
        assert_eq!(&fr[0x180..0x187], b"EEengEE");
        // What the console holds besides is kept.
        let mut kept = fr.clone();
        kept[5] = 7;
        let de = with_language(Some(kept), new, "de");
        assert_eq!((de[5], block(&de, new)[1]), (7, 0x24));
        // A file cut short is made again.
        assert_eq!(with_language(Some(vec![1; 10]), new, "fr"), fr);
    }
}
