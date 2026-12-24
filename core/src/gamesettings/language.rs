//! The console's language, set in each emulator: RetroArch's, and the standalone ones' own
//! settings.

use super::*;

/// RetroArch's language (RETRO_LANGUAGE): the cores that ask for one get it.
pub fn retroarch_language(code: &str) -> Vec<(String, String)> {
    let n = match code {
        "ja" => 1,
        "fr" => 2,
        "es" => 3,
        "de" => 4,
        "it" => 5,
        "nl" => 6,
        "pt" => 8,
        "ru" => 9,
        "ko" => 10,
        "zh" => 12,
        "pl" => 14,
        _ => 0,
    };
    vec![("user_language".into(), n.to_string())]
}

/// The PS3, PS4 and PS Vita list (CellSysutilLang, SceSystemParamLang).
pub(super) fn sony_language(code: &str) -> u32 {
    match code {
        "ja" => 0,
        "fr" => 2,
        "es" => 3,
        "de" => 4,
        "it" => 5,
        "nl" => 6,
        "pt" => 7,
        "ru" => 8,
        "ko" => 9,
        "zh" => 11,
        "fi" => 12,
        "sv" => 13,
        "da" => 14,
        "no" => 15,
        "pl" => 16,
        _ => 1,
    }
}

pub fn language_apply(program: &str, data: &Path, userdir: &Path, code: &str) -> Result<(), String> {
    let ini = crate::emulators::ini_set;
    match program {
        // Dolphin (GameCube): given on its command line (emulators.json, dolphin_language).
        // Switch: 0 Japanese, 1 American English, 2 French, 3 German, 4 Italian, 5 Spanish,
        // 6 Chinese, 7 Korean, 8 Dutch, 9 Portuguese, 10 Russian.
        "eden" | "citron" => {
            let n = match code {
                "ja" => "0",
                "fr" => "2",
                "de" => "3",
                "it" => "4",
                "es" => "5",
                "zh" => "6",
                "ko" => "7",
                "nl" => "8",
                "pt" => "9",
                "ru" => "10",
                _ => "1",
            };
            let path = if cfg!(target_os = "macos") {
                data.join("config/qt-config.ini")
            } else {
                userdir.join("config").join(program).join("qt-config.ini")
            };
            ini(&path, &[("System", "language_index\\default", "false"), ("System", "language_index", n)])
        }
        "ryubing" => {
            let name = match code {
                "ja" => "Japanese",
                "fr" => "French",
                "de" => "German",
                "it" => "Italian",
                "es" => "Spanish",
                "zh" => "SimplifiedChinese",
                "ko" => "Korean",
                "nl" => "Dutch",
                "pt" => "Portuguese",
                "ru" => "Russian",
                _ => "AmericanEnglish",
            };
            json_patch(&data.join("Config.json"), &[("system_language", json!(name))])
        }
        "rpcs3" => {
            let names = [
                "Japanese",
                "English (US)",
                "French",
                "Spanish",
                "German",
                "Italian",
                "Dutch",
                "Portuguese (Portugal)",
                "Russian",
                "Korean",
                "Chinese (Trad.)",
                "Chinese (Simp.)",
                "Finnish",
                "Swedish",
                "Danish",
                "Norwegian",
                "Polish",
            ];
            yaml_set(&data.join("config.yml"), &[("System", "Language", names[sony_language(code) as usize])])
        }
        "shadps4" => shadps4_settings(data, &[("console_language", json!(sony_language(code)))]),
        // PS Vita: Vita3K's config.yml, which it makes at its first start (its folder: macOS, then
        // Linux's per-profile one).
        "vita3k" => {
            for path in [data.join("config.yml"), data.with_file_name("config.yml"), userdir.join("config/Vita3K/config.yml")] {
                let Ok(text) = std::fs::read_to_string(&path) else { continue };
                let new = vita_language(&text, sony_language(code));
                if new != text {
                    crate::paths::write_atomic(&path, new).map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        }
        // Xbox 360: in the console's own settings, which Xenia makes at its first start. 1 English,
        // 2 Japanese, 3 German, 4 French, 5 Spanish, 6 Italian, 7 Korean, 8 traditional Chinese,
        // 9 Portuguese, 11 Polish, 12 Russian, 13 Swedish, 15 Norwegian, 16 Dutch, 17 simplified
        // Chinese (XLanguage).
        "xenia" => {
            let n = match code {
                "ja" => 2,
                "de" => 3,
                "fr" => 4,
                "es" => 5,
                "it" => 6,
                "ko" => 7,
                "pt" => 9,
                "pl" => 11,
                "ru" => 12,
                "sv" => 13,
                "no" => 15,
                "nl" => 16,
                "zh" => 17,
                _ => 1,
            };
            let path = data.join("xconfig.settings");
            let Ok(mut bytes) = std::fs::read(&path) else { return Ok(()) };
            match x360_language(&mut bytes, n) {
                true => crate::paths::write_atomic(&path, bytes).map_err(|e| e.to_string()),
                false => Ok(()),
            }
        }
        // Wii U: 0 Japanese, 1 English, 2 French, 3 German, 4 Italian, 5 Spanish, 6 Chinese,
        // 7 Korean, 8 Dutch, 9 Portuguese, 10 Russian.
        "cemu" => {
            let n = match code {
                "ja" => "0",
                "fr" => "2",
                "de" => "3",
                "it" => "4",
                "es" => "5",
                "zh" => "6",
                "ko" => "7",
                "nl" => "8",
                "pt" => "9",
                "ru" => "10",
                _ => "1",
            };
            cemu_settings(data, &[("console_language", n)])
        }
        // 3DS: in the console's own settings (its "config" save), which Azahar makes at its first
        // start: 0 Japanese, 1 English, 2 French, 3 German, 4 Italian, 5 Spanish, 6 Chinese,
        // 7 Korean, 8 Dutch, 9 Portuguese, 10 Russian.
        "azahar" => {
            let n = match code {
                "ja" => 0,
                "fr" => 2,
                "de" => 3,
                "it" => 4,
                "es" => 5,
                "zh" => 6,
                "ko" => 7,
                "nl" => 8,
                "pt" => 9,
                "ru" => 10,
                _ => 1,
            };
            let path = data.join("nand/data/00000000000000000000000000000000/sysdata/00010017/00000000/config");
            let Ok(mut bytes) = std::fs::read(&path) else { return Ok(()) };
            match n3ds_language(&mut bytes, n) {
                true => crate::paths::write_atomic(&path, bytes).map_err(|e| e.to_string()),
                false => Ok(()),
            }
        }
        _ => Ok(()),
    }
}

/// Vita3K's config.yml with this language, everything else as it was.
fn vita_language(text: &str, n: u32) -> String {
    let line = format!("sys-lang: {n}");
    let mut found = false;
    let mut lines: Vec<&str> = text
        .lines()
        .map(|l| match l.starts_with("sys-lang:") {
            true => {
                found = true;
                line.as_str()
            }
            false => l,
        })
        .collect();
    if !found {
        // Before the end of the document, if it is marked.
        let at = if lines.last() == Some(&"...") { lines.len() - 1 } else { lines.len() };
        lines.insert(at, &line);
    }
    lines.join("\n") + "\n"
}

/// Sets the language in Xenia's xconfig.settings (XConfigData: static, statistic and secured
/// settings, then the user's, whose language is at 0x2C). False when nothing changed, or when the
/// file is not laid out as known: its video region (secured, 0x28) says so.
fn x360_language(b: &mut [u8], n: u32) -> bool {
    const SECURED: usize = 0x10E + 0x5D8;
    const LANGUAGE: usize = SECURED + 0x200 + 0x2C;
    let at = |b: &[u8], o: usize| b.get(o..o + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]));
    let known = matches!(at(b, SECURED + 0x28), Some(0x0040_0100 | 0x0040_0200 | 0x0040_0400 | 0x0080_0300));
    match at(b, LANGUAGE) {
        Some(now) if known && (1..18).contains(&now) && now != n => {
            b[LANGUAGE..LANGUAGE + 4].copy_from_slice(&n.to_be_bytes());
            true
        }
        _ => false,
    }
}

/// Sets the language block (0x000A0002, one byte kept in its entry) of a 3DS "config" save: a
/// count, then entries of 12 bytes (block, value, size, flags). False when nothing changed.
fn n3ds_language(b: &mut [u8], n: u8) -> bool {
    if b.len() != 0x8000 {
        return false;
    }
    let count = u16::from_le_bytes([b[0], b[1]]) as usize;
    for i in 0..count.min(1479) {
        let at = 4 + i * 12;
        if b[at..at + 4] == 0x000A_0002u32.to_le_bytes() && b[at + 8..at + 10] == [1, 0] {
            let changed = b[at + 4] != n;
            b[at + 4] = n;
            return changed;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_3ds_language_is_changed_in_place() {
        let mut b = vec![0u8; 0x8000];
        b[0] = 2;
        b[4..16].copy_from_slice(&[1, 0, 5, 0, 9, 0, 0, 0, 1, 0, 0xE, 0]);
        b[16..28].copy_from_slice(&[2, 0, 0xA, 0, 1, 0, 0, 0, 1, 0, 0xE, 0]);
        let before = b.clone();
        assert!(super::n3ds_language(&mut b, 2));
        assert_eq!(b[20], 2);
        assert_eq!(b.iter().zip(&before).filter(|(x, y)| x != y).count(), 1);
        assert!(!super::n3ds_language(&mut b, 2));
        assert!(!super::n3ds_language(&mut [0u8; 4], 2));
    }
}

#[cfg(test)]
mod consoles {
    use super::*;

    #[test]
    fn the_vita_speaks_the_language_chosen() {
        let t = "---\ninitial-setup: true\nsys-lang: 1\nsys-button: 1\n...\n";
        assert_eq!(vita_language(t, 2), "---\ninitial-setup: true\nsys-lang: 2\nsys-button: 1\n...\n");
        assert_eq!(vita_language("a: 1\n...", 2), "a: 1\nsys-lang: 2\n...\n");
    }

    #[test]
    fn the_xbox_360_speaks_the_language_chosen() {
        let mut b = vec![0u8; 8192];
        // Not laid out as known: left alone.
        assert!(!x360_language(&mut b, 4));
        b[1806..1810].copy_from_slice(&0x0040_0100u32.to_be_bytes());
        b[2322..2326].copy_from_slice(&1u32.to_be_bytes());
        assert!(x360_language(&mut b, 4));
        assert_eq!(b[2322..2326], [0, 0, 0, 4]);
        assert!(!x360_language(&mut b, 4), "already there");
        assert!(!x360_language(&mut b[..100], 4));
    }

    #[test]
    fn the_ps4_reads_both_its_files() {
        let d = std::env::temp_dir().join(format!("borne-ps4-lang-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // What shadPS4 keeps besides stays.
        std::fs::write(d.join("config.json"), r#"{"General": {"volume_slider": 40}, "GPU": {"vblank": 60}}"#).unwrap();
        language_apply("shadps4", &d, &d, "fr").unwrap();
        let read = || serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(d.join("config.json")).unwrap()).unwrap();
        let v = read();
        assert_eq!(
            (&v["General"]["console_language"], &v["General"]["volume_slider"], &v["GPU"]["vblank"]),
            (&json!(2), &json!(40), &json!(60))
        );
        assert!(std::fs::read_to_string(d.join("config.toml")).unwrap().contains("consoleLanguage = 2"));
        // A file cut short is not thrown away.
        std::fs::write(d.join("config.json"), "{").unwrap();
        language_apply("shadps4", &d, &d, "de").unwrap();
        assert_eq!(std::fs::read_to_string(d.join("config.json")).unwrap(), "{");
        // Before its first start: made, or shadPS4 would stop on a question about the old file.
        std::fs::remove_file(d.join("config.json")).unwrap();
        language_apply("shadps4", &d, &d, "de").unwrap();
        assert_eq!(read()["General"]["console_language"], 4);
        let _ = std::fs::remove_dir_all(&d);
    }
}
