//! Where each emulator keeps its data (per profile on Linux), and its settings files.

use super::*;

/// Where an emulator keeps its configuration, saves and system files for a profile. On Linux it is
/// Borne's own per-profile folder (the XDG variables point there, see `xdg_env`); on macOS,
/// where those variables are not read, the emulator's usual folder.
pub fn data_dir(app: &Shared, profile: &str, program: &str) -> PathBuf {
    let base = app.paths.profiles().join(profile).join(program);
    let (xdg_data, xdg_config) = (base.join("data"), base.join("config"));
    let mac = home().join("Library/Application Support");
    // Windows: where each emulator keeps its own folder (AppData\Roaming, or Documents).
    let roaming = dirs::config_dir().unwrap_or_else(|| base.clone());
    let documents = dirs::document_dir().unwrap_or_else(|| base.clone());
    // macOS, Windows, Linux (Borne's per-profile folder: see `xdg_env`).
    let per_os = |mac: PathBuf, win: PathBuf, linux: PathBuf| {
        if cfg!(target_os = "macos") {
            mac
        } else if cfg!(windows) {
            win
        } else {
            linux
        }
    };
    match program {
        "eden" => per_os(mac.join("eden"), roaming.join("eden"), xdg_data.join("eden")),
        "citron" => per_os(mac.join("citron"), roaming.join("citron"), xdg_data.join("citron")),
        "ryubing" => per_os(mac.join("Ryujinx"), roaming.join("Ryujinx"), xdg_config.join("Ryujinx")),
        "rpcs3" => per_os(mac.join("rpcs3"), roaming.join("rpcs3"), xdg_config.join("rpcs3")),
        "pcsx2" => per_os(mac, documents, xdg_config),
        "duckstation" => per_os(base.clone(), documents.join("DuckStation"), base),
        "shadps4" => per_os(mac.join("shadPS4"), roaming.join("shadPS4"), xdg_data.join("shadPS4")),
        "xenia" => xdg_data.join("Xenia"),
        // Cemu: its user data (keys.txt, mlc01); its settings are in the config folder next to it.
        "cemu" => per_os(mac.join("Cemu"), roaming.join("Cemu"), xdg_data.join("Cemu")),
        // Its PS Vita file system (ux0, vs0…).
        "vita3k" => per_os(mac.join("Vita3K/Vita3K/fs"), roaming.join("Vita3K/Vita3K"), xdg_data.join("Vita3K/Vita3K")),
        "azahar" => per_os(mac.join("Azahar"), roaming.join("Azahar"), xdg_data.join("azahar-emu")),
        "melonds" if cfg!(windows) => roaming.join("melonDS"),
        _ => base,
    }
}

/// Where an emulator puts the screenshots taken in a game, for the profile: RetroArch's is set by
/// Borne (`retroarch_config`), the others are each emulator's own folder in its data. Borne only
/// reads there the pictures made during a session (`playlog`).
pub fn screenshot_dirs(app: &Shared, profile: &str, program: &str) -> Vec<PathBuf> {
    let data = data_dir(app, profile, program);
    match program {
        "retroarch" => vec![retroarch_screenshots(app, profile)],
        "dolphin" => vec![app.paths.profiles().join(profile).join("dolphin").join("ScreenShots")],
        "pcsx2" => vec![data.join("PCSX2/snaps")],
        "duckstation" => vec![data.join("data/duckstation/screenshots"), data.join("screenshots")],
        "eden" | "citron" | "rpcs3" | "cemu" | "azahar" => vec![data.join("screenshots")],
        // Ryujinx keeps them in the user's Pictures folder.
        "ryubing" => dirs::picture_dir().map(|p| vec![p.join("Ryujinx")]).unwrap_or_default(),
        _ => vec![],
    }
}

/// RetroArch's screenshots for a profile (its `screenshot_directory`).
pub fn retroarch_screenshots(app: &Shared, profile: &str) -> PathBuf {
    app.paths.profiles().join(profile).join("screenshots").join("retroarch")
}

/// Linux: the emulator's data and configuration in Borne's per-profile folder.
pub fn xdg_env(app: &Shared, profile: &str, program: &str) -> Vec<(String, String)> {
    if !cfg!(target_os = "linux") || program == "retroarch" || program == "dolphin" {
        return vec![];
    }
    let base = app.paths.profiles().join(profile).join(program);
    vec![
        ("XDG_DATA_HOME".into(), base.join("data").to_string_lossy().into_owned()),
        ("XDG_CONFIG_HOME".into(), base.join("config").to_string_lossy().into_owned()),
        ("XDG_CACHE_HOME".into(), base.join("cache").to_string_lossy().into_owned()),
    ]
}

/// Sets keys in an INI file, each on one line, keeping everything else (created when missing).
pub fn ini_set(path: &Path, values: &[(&str, &str, &str)]) -> Result<(), String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    for (section, key, value) in values {
        let safe = |s: &str| s.replace(['\r', '\n'], " ");
        let (section, key, value) = (safe(section), safe(key), safe(value));
        let header = format!("[{section}]");
        let start = lines.iter().position(|l| l.trim() == header);
        let start = match start {
            Some(i) => i,
            None => {
                if !lines.is_empty() && !lines.last().map(|l| l.is_empty()).unwrap_or(true) {
                    lines.push(String::new());
                }
                lines.push(header.clone());
                lines.len() - 1
            }
        };
        let end = lines[start + 1..].iter().position(|l| l.trim_start().starts_with('[')).map(|i| start + 1 + i).unwrap_or(lines.len());
        let line = format!("{key} = {value}");
        let same = |l: &String| l.split('=').next().map(|k| k.trim() == key.as_str()).unwrap_or(false);
        match lines[start + 1..end].iter().position(same) {
            Some(i) => {
                let at = start + 1 + i;
                lines[at] = line;
                // The same key again: PCSX2 and DuckStation read every line of a button as one
                // more binding, and an older one would go on beside the button chosen in Borne.
                for j in (at + 1..end).rev() {
                    if same(&lines[j]) {
                        lines.remove(j);
                    }
                }
            }
            None => lines.insert(end, line),
        }
    }
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    crate::paths::write_atomic(path, lines.join("\n") + "\n").map_err(|e| e.to_string())
}

/// A key's place in an INI file's lines: its section's bounds, then the key's own line.
fn ini_find(lines: &[&str], section: &str, key: &str) -> Option<usize> {
    let header = format!("[{section}]");
    let start = lines.iter().position(|l| l.trim() == header)? + 1;
    let end = lines[start..].iter().position(|l| l.trim_start().starts_with('[')).map(|i| start + i).unwrap_or(lines.len());
    (start..end).find(|i| lines[*i].split_once('=').is_some_and(|(k, _)| k.trim() == key))
}

/// A key's value in an INI file, None when it has none.
pub fn ini_get(path: &Path, section: &str, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let lines: Vec<&str> = text.lines().collect();
    let i = ini_find(&lines, section, key)?;
    lines[i].split_once('=').map(|(_, v)| v.trim().to_string())
}

/// Takes a key out of an INI file, everything else kept.
pub fn ini_remove(path: &Path, section: &str, key: &str) -> Result<(), String> {
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(()) };
    let mut lines: Vec<&str> = text.lines().collect();
    let Some(i) = ini_find(&lines, section, key) else { return Ok(()) };
    lines.remove(i);
    crate::paths::write_atomic(path, lines.join("\n") + "\n").map_err(|e| e.to_string())
}

/// The Wii's own list (SYSCONF, IPL.LNG).
pub(super) fn wii_language(code: &str) -> &'static str {
    match code {
        "ja" => "0",
        "de" => "2",
        "fr" => "3",
        "es" => "4",
        "it" => "5",
        "nl" => "6",
        _ => "1",
    }
}

/// Dolphin's GameCube language numbers.
pub(super) fn dolphin_language(code: &str) -> Option<&'static str> {
    Some(match code {
        "en" => "0",
        "de" => "1",
        "fr" => "2",
        "es" => "3",
        "it" => "4",
        "nl" => "5",
        _ => return None,
    })
}
