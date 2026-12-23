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
        "shadps4" => ini(&data.join("config.toml"), &[("Settings", "consoleLanguage", &sony_language(code).to_string())]),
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
