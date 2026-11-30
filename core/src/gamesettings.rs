//! Display settings chosen in Borne, for all games and per game, and written into each
//! emulator's Borne-owned configuration before the game starts: the user never opens an emulator
//! to change them.
//!
//! - aspect: auto (the game's own), 4:3, 16:9, stretch
//! - upscale: 1–4 × the console's resolution (3D consoles: Dolphin, PCSX2, DuckStation, RPCS3)
//! - smooth: sharp pixels, smoothed, or an old CRT television look (2D consoles, RetroArch)
//! - integer: whole-number scaling, no uneven pixels (RetroArch)
//! - fps: show the frame rate
//!
//! A game's own value replaces its console's, which replaces the one for all games; "default"
//! removes a game's or a console's own value.

use crate::state::Shared;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const KEYS: [(&str, &[&str], &str); 5] = [
    ("aspect", &["auto", "4:3", "16:9", "stretch"], "auto"),
    ("upscale", &["1", "2", "3", "4"], "2"),
    ("smooth", &["sharp", "smooth", "crt"], "sharp"),
    ("integer", &["off", "on"], "off"),
    ("fps", &["off", "on"], "off"),
];

fn default_of(key: &str) -> Option<&'static str> {
    KEYS.iter().find(|k| k.0 == key).map(|k| k.2)
}

fn valid(key: &str, value: &str) -> bool {
    KEYS.iter().any(|k| k.0 == key && k.1.contains(&value))
}

fn global_key(key: &str) -> String {
    format!("display.{key}")
}
fn console_key(console: &str, key: &str) -> String {
    format!("display.console.{console}.{key}")
}
fn game_key(group: &str, key: &str) -> String {
    format!("display.game.{group}.{key}")
}

/// Where a value is kept: for all games, a console, or one game.
pub enum Scope<'a> {
    All,
    Console(&'a str),
    Game(&'a str),
}

fn own(app: &Shared, scope: &Scope, key: &str) -> Option<String> {
    let k = match scope {
        Scope::All => global_key(key),
        Scope::Console(c) => console_key(c, key),
        Scope::Game(g) => game_key(g, key),
    };
    app.db.setting(&k).filter(|v| valid(key, v))
}

/// The values for a game (its own, else its console's, else for all games, else the default).
pub fn resolve(app: &Shared, console: &str, group: &str) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, _, d) in KEYS {
        let v = own(app, &Scope::Game(group), k)
            .or_else(|| own(app, &Scope::Console(console), k))
            .or_else(|| own(app, &Scope::All, k))
            .unwrap_or_else(|| d.to_string());
        m.insert(k.to_string(), json!(v));
    }
    m
}

/// The values kept at a scope and those in effect there.
pub fn view(app: &Shared, scope: Scope, console: &str) -> Value {
    let owned: Map<String, Value> = KEYS.iter().filter_map(|(k, _, _)| own(app, &scope, k).map(|v| (k.to_string(), json!(v)))).collect();
    let effective = match scope {
        Scope::Game(g) => resolve(app, console, g),
        Scope::Console(c) => resolve(app, c, "\u{0}"),
        Scope::All => resolve(app, "\u{0}", "\u{0}"),
    };
    json!({
        "keys": KEYS.iter().map(|(k, vals, _)| json!({ "key": k, "values": vals })).collect::<Vec<_>>(),
        "own": owned,
        "effective": effective,
        "global": resolve(app, "\u{0}", "\u{0}"),
    })
}

pub fn set(app: &Shared, scope: Scope, key: &str, value: &str) -> Result<(), String> {
    default_of(key).ok_or("unknown setting")?;
    let k = match &scope {
        Scope::All => global_key(key),
        Scope::Console(c) => console_key(c, key),
        Scope::Game(g) => game_key(g, key),
    };
    if value == "default" && !matches!(scope, Scope::All) {
        app.db.set_setting(&k, "");
        return Ok(());
    }
    if !valid(key, value) {
        return Err("unknown value".into());
    }
    app.db.set_setting(&k, value);
    Ok(())
}

fn s<'a>(m: &'a Map<String, Value>, k: &str) -> &'a str {
    m.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

/// RetroArch settings for these values. `crt`: the CRT shader preset, when it is installed.
pub fn retroarch(m: &Map<String, Value>, crt: Option<&Path>) -> Vec<(String, String)> {
    let aspect = match s(m, "aspect") {
        "4:3" => "0",
        "16:9" => "1",
        "stretch" => "24",
        _ => "22", // the core's own
    };
    let crt = crt.filter(|_| s(m, "smooth") == "crt");
    let mut v = vec![
        ("aspect_ratio_index".to_string(), aspect.to_string()),
        ("video_smooth".into(), (s(m, "smooth") != "sharp").to_string()),
        ("video_scale_integer".into(), (s(m, "integer") == "on").to_string()),
        ("fps_show".into(), (s(m, "fps") == "on").to_string()),
        ("video_font_enable".into(), (s(m, "fps") == "on").to_string()),
        ("video_shader_enable".into(), crt.is_some().to_string()),
        ("auto_shaders_enable".into(), "false".into()),
    ];
    if let Some(p) = crt {
        v.push(("video_shader".into(), p.to_string_lossy().into_owned()));
        // Slang shaders need a modern video driver (OpenGL core or Metal).
        if cfg!(target_os = "linux") {
            v.push(("video_driver".into(), "glcore".into()));
        }
    }
    v
}

/// Sets `Section:` / `  Key: value` lines in a YAML file such as RPCS3's config.yml.
pub fn yaml_set(path: &Path, values: &[(&str, &str, &str)]) -> Result<(), String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    for (section, key, value) in values {
        let header = format!("{section}:");
        let start = match lines.iter().position(|l| l.trim_end() == header) {
            Some(i) => i,
            None => {
                lines.push(header.clone());
                lines.len() - 1
            }
        };
        let end = lines[start + 1..]
            .iter()
            .position(|l| !l.starts_with(' ') && !l.trim().is_empty())
            .map(|i| start + 1 + i)
            .unwrap_or(lines.len());
        let line = format!("  {key}: {value}");
        match lines[start + 1..end]
            .iter()
            .position(|l| l.starts_with("  ") && !l.starts_with("   ") && l.trim_start().starts_with(&format!("{key}:")))
        {
            Some(i) => lines[start + 1 + i] = line,
            None => lines.insert(end, line),
        }
    }
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    crate::paths::write_atomic(path, lines.join("\n") + "\n").map_err(|e| e.to_string())
}

/// Sets keys of a JSON file that already exists (Ryubing's Config.json is created by Ryubing on
/// its first start; a partial file would be thrown away).
fn json_patch(path: &Path, values: &[(&str, Value)]) -> Result<(), String> {
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(()) };
    let Ok(mut v) = serde_json::from_str::<Value>(&text) else { return Ok(()) };
    for (k, val) in values {
        v[*k] = val.clone();
    }
    crate::paths::write_atomic(path, serde_json::to_string_pretty(&v).unwrap()).map_err(|e| e.to_string())
}

/// Writes the values into a standalone emulator's configuration (its Borne-owned folder).
pub fn apply(program: &str, data: &Path, userdir: &Path, m: &Map<String, Value>) -> Result<(), String> {
    let up = s(m, "upscale");
    let fps = s(m, "fps") == "on";
    let ini = crate::emulators::ini_set;
    match program {
        "dolphin" => {
            let aspect = match s(m, "aspect") {
                "16:9" => "1",
                "4:3" => "2",
                "stretch" => "3",
                _ => "0",
            };
            ini(&userdir.join("Config/GFX.ini"), &[("Settings", "InternalResolution", up), ("Settings", "AspectRatio", aspect)])?;
            ini(
                &userdir.join("Config/Dolphin.ini"),
                &[
                    ("Interface", "ShowFPS", if fps { "True" } else { "False" }),
                    ("Interface", "ConfirmStop", "False"),
                    ("Display", "Fullscreen", "True"),
                    // The pad heard even when Dolphin's window is not the focused one (gamescope,
                    // a desktop that gave the focus elsewhere): a game never deaf to its pad.
                    ("Input", "BackgroundInput", "True"),
                ],
            )
        }
        "pcsx2" => {
            let aspect = match s(m, "aspect") {
                "4:3" => "4:3",
                "16:9" => "16:9",
                "stretch" => "Stretch",
                _ => "Auto 4:3/3:2",
            };
            ini(
                &data.join("PCSX2/inis/PCSX2.ini"),
                &[
                    ("EmuCore/GS", "upscale_multiplier", up),
                    ("EmuCore/GS", "AspectRatio", aspect),
                    ("EmuCore/GS", "OsdShowFPS", if fps { "true" } else { "false" }),
                    ("UI", "ConfirmShutdown", "false"),
                    // Its first-run wizard never shows: the version must be there, or PCSX2
                    // takes the file for an old one and starts over with its wizard.
                    ("UI", "SettingsVersion", "1"),
                    ("UI", "SetupWizardIncomplete", "false"),
                    ("UI", "StartFullscreen", "true"),
                    ("UI", "HideMouseCursor", "true"),
                    ("AutoUpdater", "CheckAtStartup", "false"),
                ],
            )
        }
        "duckstation" => {
            let aspect = match s(m, "aspect") {
                "4:3" => "4:3",
                "16:9" => "16:9",
                "stretch" => "Stretch To Fill",
                _ => "Auto (Game Native)",
            };
            ini(
                &data.join("data/duckstation/settings.ini"),
                &[
                    ("GPU", "ResolutionScale", up),
                    ("Display", "AspectRatio", aspect),
                    ("Display", "ShowFPS", if fps { "true" } else { "false" }),
                    ("Main", "ConfirmPowerOff", "false"),
                    // No first-run wizard (the version kept, or DuckStation resets the file).
                    ("Main", "SettingsVersion", "3"),
                    ("Main", "SetupWizardIncomplete", "false"),
                    ("Main", "StartFullscreen", "true"),
                    ("Main", "HideCursorInFullscreen", "true"),
                    ("AutoUpdater", "CheckAtStartup", "false"),
                ],
            )
        }
        "eden" | "citron" => {
            // qt-config.ini: each value with its "\\default=false" line, or it is not used.
            let res = match up {
                "1" => "2",
                "3" => "5",
                "4" => "6",
                _ => "4",
            };
            let aspect = match s(m, "aspect") {
                "4:3" => "1",
                "stretch" => "4",
                _ => "0",
            };
            let path = if cfg!(target_os = "macos") {
                data.join("config/qt-config.ini")
            } else {
                userdir.join("config").join(program).join("qt-config.ini")
            };
            ini(
                &path,
                &[
                    ("Renderer", "resolution_setup\\default", "false"),
                    ("Renderer", "resolution_setup", res),
                    ("Renderer", "aspect_ratio\\default", "false"),
                    ("Renderer", "aspect_ratio", aspect),
                    ("UI", "fullscreen\\default", "false"),
                    ("UI", "fullscreen", "true"),
                    ("UI", "confirmClose\\default", "false"),
                    ("UI", "confirmClose", "false"),
                ],
            )?;
            // On a Mac, Eden's ARM64 recompiler crashes on several cores and with its unsafe
            // shortcuts (macOS crash reports: Dynarmic, EmitWriteMemory, RegAlloc): one core, and
            // the accurate CPU mode, there.
            if cfg!(target_os = "macos") {
                ini(
                    &path,
                    &[
                        ("Core", "use_multi_core\\default", "false"),
                        ("Core", "use_multi_core", "false"),
                        ("Cpu", "cpu_accuracy\\default", "false"),
                        ("Cpu", "cpu_accuracy", "1"),
                    ],
                )?;
            }
            Ok(())
        }
        "ryubing" => {
            let aspect = match s(m, "aspect") {
                "4:3" => "Fixed4x3",
                "stretch" => "Stretched",
                _ => "Fixed16x9",
            };
            json_patch(
                &data.join("Config.json"),
                &[
                    ("res_scale", json!(up.parse::<i64>().unwrap_or(2))),
                    ("aspect_ratio", json!(aspect)),
                    ("start_fullscreen", json!(true)),
                    ("show_confirm_exit", json!(false)),
                ],
            )
        }
        "rpcs3" => {
            // No welcome window, no update check, no "really quit?" (GUI settings).
            ini(
                &data.join("GuiConfigs/CurrentSettings.ini"),
                &[
                    ("main_window", "infoBoxEnabledWelcome", "false"),
                    ("main_window", "confirmationBoxExitGame", "false"),
                    ("Meta", "checkUpdateStart", "false"),
                ],
            )?;
            let scale = (up.parse::<u32>().unwrap_or(1) * 100).to_string();
            let aspect = if s(m, "aspect") == "4:3" { "4:3" } else { "16:9" };
            yaml_set(
                &data.join("config.yml"),
                &[
                    ("Video", "Resolution Scale", &scale),
                    ("Video", "Aspect ratio", aspect),
                    ("Video", "Stretch To Display Area", if s(m, "aspect") == "stretch" { "true" } else { "false" }),
                ],
            )
        }
        _ => Ok(()),
    }
}

// ---------- The console's language ----------
//
// The system language of the emulated console, set before each game so that a game carrying
// several languages starts in the one chosen (library::play_language). Each console numbers its
// languages its own way; a language it does not have leaves English.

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
fn sony_language(code: &str) -> u32 {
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
        _ => Ok(()),
    }
}

// ---------- Cemu (Wii U) ----------

/// Cemu's settings folder: on Linux its XDG config folder (next to the data one Borne gives it),
/// on macOS its data folder.
pub fn cemu_config(data: &Path) -> std::path::PathBuf {
    if cfg!(target_os = "macos") {
        return data.to_path_buf();
    }
    // <profile>/cemu/data/Cemu → <profile>/cemu/config/Cemu
    data.parent().and_then(|d| d.parent()).map(|b| b.join("config").join("Cemu")).unwrap_or_else(|| data.to_path_buf())
}

/// Cemu's graphics API (`<Graphic><api>`: 0 OpenGL, 1 Vulkan). A settings.xml Borne made
/// without it leaves Cemu on OpenGL, which macOS does not run: Cemu dies at once in
/// OpenGLRenderer::Initialize ("Illegal instruction"). Vulkan (MoltenVK) there.
pub fn cemu_graphic_api(data: &Path, api: &str) -> Result<(), String> {
    let file = cemu_config(data).join("settings.xml");
    let mut text =
        std::fs::read_to_string(&file).unwrap_or_else(|_| "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<content>\n</content>\n".into());
    match (text.find("<Graphic>"), text.find("</Graphic>")) {
        (Some(a), Some(b)) if b > a => {
            let section = &text[a..b];
            match (section.find("<api>"), section.find("</api>")) {
                (Some(x), Some(y)) if y > x => text.replace_range(a + x + 5..a + y, api),
                _ => text.insert_str(b, &format!("    <api>{api}</api>\n    ")),
            }
        }
        _ => {
            if let Some(end) = text.rfind("</content>") {
                text.insert_str(end, &format!("    <Graphic>\n        <api>{api}</api>\n    </Graphic>\n"));
            }
        }
    }
    std::fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
    crate::paths::write_atomic(&file, text).map_err(|e| e.to_string())
}

/// Cemu's settings.xml with these values (`<content><key>value</key>…`): written whole the first
/// time (its presence also skips Cemu's first-start wizard), else each value replaced or added.
pub fn cemu_settings(data: &Path, values: &[(&str, &str)]) -> Result<(), String> {
    let file = cemu_config(data).join("settings.xml");
    let defaults: &[(&str, &str)] = &[
        ("check_update", "false"),
        ("vk_warning", "true"),
        ("gp_download", "true"),
        ("macos_disclaimer", "true"),
        ("fullscreen", "true"),
        ("use_discord_presence", "false"),
    ];
    let mut text =
        std::fs::read_to_string(&file).unwrap_or_else(|_| "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<content>\n</content>\n".into());
    for (k, v) in defaults.iter().chain(values.iter()) {
        let (open, close) = (format!("<{k}>"), format!("</{k}>"));
        let explicit = values.iter().any(|(x, _)| x == k);
        match (text.find(&open), text.find(&close)) {
            (Some(a), Some(b)) if b > a => {
                if explicit {
                    text.replace_range(a + open.len()..b, v);
                }
            }
            _ => {
                if let Some(end) = text.rfind("</content>") {
                    text.insert_str(end, &format!("    {open}{v}{close}\n"));
                }
            }
        }
    }
    std::fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
    crate::paths::write_atomic(&file, text).map_err(|e| e.to_string())
}

/// SDL 3's GUID of a pad, as Cemu finds it: Borne's (no name check) with the CRC-16 of the
/// pad's system name in bytes 2-3.
pub fn sdl3_guid(guid: &str, os_name: &str) -> String {
    fn crc16_byte(mut r: u8) -> u16 {
        let mut crc: u16 = 0;
        for _ in 0..8 {
            crc = (if (crc ^ r as u16) & 1 != 0 { 0xA001 } else { 0 }) ^ (crc >> 1);
            r >>= 1;
        }
        crc
    }
    let mut crc: u16 = 0;
    for b in os_name.as_bytes() {
        crc = crc16_byte((crc as u8) ^ b) ^ (crc >> 8);
    }
    if guid.len() != 32 {
        return guid.to_string();
    }
    format!("{}{:02x}{:02x}{}", &guid[..4], crc & 0xff, crc >> 8, &guid[8..])
}

/// Cemu's controller profile of player `slot`: a Wii U GamePad (player 1) or a Pro Controller on
/// the SDL pad, buttons by place (the Wii U's A on the right), as Cemu's own defaults.
fn cemu_controller(data: &Path, slot: usize, rank: usize, guid: &str, name: &str, device: &str) -> Result<(), String> {
    // Cemu's numbers: the emulated buttons, and the pad's (SDL buttons 0-31, then ZL ZR, the
    // D-pad, then the axes: left stick 38/44 for X+/X-, 39/45 for Y+/Y-, right stick 40/46,
    // 41/47, triggers 42/43).
    let pairs: &[(u32, u32)] = &[
        (1, 1),   // A ← east
        (2, 0),   // B ← south
        (3, 3),   // X ← north
        (4, 2),   // Y ← west
        (5, 9),   // L
        (6, 10),  // R
        (7, 42),  // ZL ← left trigger
        (8, 43),  // ZR ← right trigger
        (9, 6),   // +
        (10, 4),  // -
        (11, 11), // up
        (12, 12), // down
        (13, 13), // left
        (14, 14), // right
        (15, 7),  // left stick click
        (16, 8),  // right stick click
        (17, 45), // left stick up
        (18, 39),
        (19, 44),
        (20, 38),
        (21, 47), // right stick up
        (22, 41),
        (23, 46),
        (24, 40),
        (27, 5), // home ← guide
    ];
    let kind = if slot == 0 && device != "pro" { "Wii U GamePad" } else { "Wii U Pro Controller" };
    let mut x = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<emulated_controller>\n    <type>{kind}</type>\n    <controller>\n        <api>SDLController</api>\n        <uuid>{}_{guid}</uuid>\n        <display_name>{}</display_name>\n        <rumble>0</rumble>\n        <axis><deadzone>0.25</deadzone><range>1</range></axis>\n        <rotation><deadzone>0.25</deadzone><range>1</range></rotation>\n        <trigger><deadzone>0.25</deadzone><range>1</range></trigger>\n        <mappings>\n",
        rank.saturating_sub(1),
        name.replace(['<', '>', '&'], "")
    );
    for (m, b) in pairs {
        x.push_str(&format!("            <entry><mapping>{m}</mapping><button>{b}</button></entry>\n"));
    }
    x.push_str("        </mappings>\n    </controller>\n</emulated_controller>\n");
    let dir = cemu_config(data).join("controllerProfiles");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::paths::write_atomic(dir.join(format!("controller{slot}.xml")), x).map_err(|e| e.to_string())
}

// ---------- Emulator options of one game ----------
//
// Settings of the emulator itself, chosen for one game (a widescreen hack, docked mode, rewind…):
// (program, key, values, default). Written before every game of that program, the default when
// the game has none, so one game's choice never leaks into the next.
pub const EMU_OPTIONS: &[(&str, &str, &[&str], &str)] = &[
    ("retroarch", "rewind", &["off", "on"], "off"),
    ("retroarch", "runahead", &["off", "1", "2"], "off"),
    ("dolphin", "widescreen", &["off", "on"], "off"),
    ("dolphin", "overclock", &["off", "150", "200"], "off"),
    ("pcsx2", "widescreen", &["off", "on"], "off"),
    ("pcsx2", "renderer", &["auto", "software"], "auto"),
    ("duckstation", "widescreen", &["off", "on"], "off"),
    ("duckstation", "pgxp", &["off", "on"], "off"),
    ("duckstation", "filtering", &["nearest", "bilinear"], "nearest"),
    ("eden", "docked", &["on", "off"], "on"),
    ("citron", "docked", &["on", "off"], "on"),
    ("ryubing", "docked", &["on", "off"], "on"),
    ("rpcs3", "colorbuffers", &["off", "on"], "off"),
    ("melonds", "console", &["ds", "dsi"], "ds"),
    ("melonds", "renderer", &["software", "opengl"], "software"),
    ("melonds", "jit", &["off", "on"], "off"),
    ("xenia", "license", &["trial", "full"], "trial"),
    ("xenia", "vsync", &["on", "off"], "on"),
    ("shadps4", "pro", &["off", "on"], "off"),
    ("shadps4", "trophies", &["on", "off"], "on"),
];

/// Command-line flags for a game's options (Xenia takes its settings on the command line).
pub fn emu_args(program: &str, m: &Map<String, Value>) -> Vec<String> {
    match program {
        "xenia" => {
            vec![format!("--license_mask={}", if s(m, "license") == "full" { 1 } else { 0 }), format!("--vsync={}", s(m, "vsync") != "off")]
        }
        _ => vec![],
    }
}

/// The group under which an emulator's own defaults are kept (for every game it runs).
pub const ALL_GAMES: &str = "@all";

fn emu_key(group: &str, program: &str, key: &str) -> String {
    format!("emuopt.{group}.{program}.{key}")
}

fn emu_own(app: &Shared, group: &str, program: &str, key: &str, values: &[&str]) -> Option<String> {
    app.db.setting(&emu_key(group, program, key)).filter(|v| values.contains(&v.as_str()))
}

/// The value a game gets when it has none of its own: the emulator's for all games, else Borne's.
fn emu_inherited(app: &Shared, program: &str, key: &str, values: &[&str], default: &str) -> String {
    emu_own(app, ALL_GAMES, program, key, values).unwrap_or_else(|| default.to_string())
}

/// The emulator options in effect for a game run by `program` (its own, else the emulator's for
/// all games, else Borne's default).
pub fn emu_options(app: &Shared, program: &str, group: &str) -> Map<String, Value> {
    EMU_OPTIONS
        .iter()
        .filter(|o| o.0 == program)
        .map(|(p, k, vals, d)| {
            let v = emu_own(app, group, p, k, vals).unwrap_or_else(|| emu_inherited(app, p, k, vals, d));
            (k.to_string(), json!(v))
        })
        .collect()
}

/// The options offered for a game run by `program` (or, with `group` = ALL_GAMES, for every game
/// it runs): each with its values, the one in effect, whether it is set at that level, and what
/// it would be otherwise.
pub fn emu_view(app: &Shared, program: &str, group: &str) -> Value {
    let list: Vec<Value> = EMU_OPTIONS
        .iter()
        .filter(|o| o.0 == program)
        .map(|(p, k, vals, d)| {
            let own = emu_own(app, group, p, k, vals);
            let inherited = if group == ALL_GAMES { d.to_string() } else { emu_inherited(app, p, k, vals, d) };
            json!({
                "key": k, "values": vals, "default": d, "inherited": inherited,
                "value": own.clone().unwrap_or_else(|| inherited.clone()), "own": own.is_some()
            })
        })
        .collect();
    json!({ "program": program, "options": list })
}

/// Sets a game's option, or the emulator's for all games ("default" removes it).
pub fn emu_set(app: &Shared, program: &str, group: &str, key: &str, value: &str) -> Result<(), String> {
    let (_, _, vals, _) = EMU_OPTIONS.iter().find(|o| o.0 == program && o.1 == key).ok_or("unknown option")?;
    if value == "default" {
        app.db.set_setting(&emu_key(group, program, key), "");
        return Ok(());
    }
    if !vals.contains(&value) {
        return Err("unknown value".into());
    }
    app.db.set_setting(&emu_key(group, program, key), value);
    Ok(())
}

/// RetroArch settings for a game's options.
pub fn emu_retroarch(m: &Map<String, Value>) -> Vec<(String, String)> {
    let ahead = s(m, "runahead");
    vec![
        ("rewind_enable".to_string(), (s(m, "rewind") == "on").to_string()),
        ("run_ahead_enabled".into(), (ahead != "off" && !ahead.is_empty()).to_string()),
        ("run_ahead_frames".into(), if ahead == "2" { "2".into() } else { "1".into() }),
    ]
}

/// Writes a game's options into a standalone emulator's configuration (its Borne-owned folder).
pub fn emu_apply(program: &str, data: &Path, userdir: &Path, m: &Map<String, Value>) -> Result<(), String> {
    let ini = crate::emulators::ini_set;
    let on = |k: &str| s(m, k) == "on";
    match program {
        "dolphin" => {
            let oc = s(m, "overclock");
            let ratio = match oc {
                "150" => "1.5",
                "200" => "2",
                _ => "1",
            };
            ini(&userdir.join("Config/GFX.ini"), &[("Settings", "wideScreenHack", if on("widescreen") { "True" } else { "False" })])?;
            ini(
                &userdir.join("Config/Dolphin.ini"),
                &[("Core", "OverclockEnable", if oc == "off" { "False" } else { "True" }), ("Core", "Overclock", ratio)],
            )
        }
        "pcsx2" => ini(
            &data.join("PCSX2/inis/PCSX2.ini"),
            &[
                ("EmuCore", "EnableWideScreenPatches", if on("widescreen") { "true" } else { "false" }),
                ("EmuCore/GS", "Renderer", if s(m, "renderer") == "software" { "13" } else { "-1" }),
            ],
        ),
        "duckstation" => ini(
            &data.join("data/duckstation/settings.ini"),
            &[
                ("GPU", "WidescreenHack", if on("widescreen") { "true" } else { "false" }),
                ("GPU", "PGXPEnable", if on("pgxp") { "true" } else { "false" }),
                ("GPU", "TextureFilter", if s(m, "filtering") == "bilinear" { "Bilinear" } else { "Nearest" }),
            ],
        ),
        "eden" | "citron" => {
            let path = if cfg!(target_os = "macos") {
                data.join("config/qt-config.ini")
            } else {
                userdir.join("config").join(program).join("qt-config.ini")
            };
            ini(
                &path,
                &[
                    ("System", "use_docked_mode\\default", "false"),
                    ("System", "use_docked_mode", if s(m, "docked") == "off" { "false" } else { "true" }),
                ],
            )
        }
        "ryubing" => json_patch(&data.join("Config.json"), &[("docked_mode", json!(s(m, "docked") != "off"))]),
        "rpcs3" => {
            yaml_set(&data.join("config.yml"), &[("Video", "Write Color Buffers", if on("colorbuffers") { "true" } else { "false" })])
        }
        // melonDS 1.x: melonDS.toml in its config folder (per profile on Linux).
        "melonds" => {
            let file =
                [data.join("config/melonDS/melonDS.toml"), data.join("melonDS.toml")].into_iter().find(|f| f.exists()).unwrap_or_else(
                    || if cfg!(target_os = "macos") { data.join("melonDS.toml") } else { data.join("config/melonDS/melonDS.toml") },
                );
            ini(
                &file,
                &[
                    ("Emu", "ConsoleType", if s(m, "console") == "dsi" { "1" } else { "0" }),
                    ("3D", "Renderer", if s(m, "renderer") == "opengl" { "1" } else { "0" }),
                    ("JIT", "Enable", if on("jit") { "true" } else { "false" }),
                ],
            )
        }
        "shadps4" => ini(
            &data.join("config.toml"),
            &[
                ("General", "isPS4Pro", if on("pro") { "true" } else { "false" }),
                ("General", "isTrophyPopupDisabled", if s(m, "trophies") == "off" { "true" } else { "false" }),
            ],
        ),
        _ => Ok(()),
    }
}

/// The controller of a standalone emulator, written before each game so that every emulator plays
/// on the gamepad without being set up: player 1 on the chosen pad (`index`, `pad`, `guid` as SDL
/// sees it), each console button on the pad button of the same place, as the game's controls say
/// (`src`: which pad button gives each pad-space button, None when none does; see controls.rs).
/// A connected pad given to a player: its place among the pads, its name, its SDL GUID, and its
/// rank among the pads of the same name (1 for the first), as RPCS3 numbers them.
#[derive(Clone, Debug, Default)]
pub struct PadRef {
    pub index: usize,
    pub name: String,
    pub guid: Option<String>,
    pub rank: usize,
}

/// The pads of a game, player 1 first (with the game's controls, `src`), the others as they are
/// (local multiplayer, up to eight on the Switch, four elsewhere: controls::max_players). Written
/// before each game.
#[cfg(test)]
pub fn controllers(
    program: &str,
    data: &Path,
    userdir: &Path,
    players: &[PadRef],
    src: &dyn Fn(&str) -> Option<&'static str>,
) -> Result<(), String> {
    controllers_as(program, data, userdir, players, src, "", false)
}

/// The same, player 1 shown to the game as `device` (controls::devices: a Switch Pro Controller,
/// Joy-Con pair or handheld; a Wii Remote with its Nunchuk, alone, sideways, or a Classic
/// Controller; a Wii U GamePad or Pro Controller), "" for the console's usual one; with the
/// multitap in port 1 (`multitap`, controls::multitap: PCSX2 and DuckStation), players 1 to 4 on it.
pub fn controllers_as(
    program: &str,
    data: &Path,
    userdir: &Path,
    players: &[PadRef],
    src: &dyn Fn(&str) -> Option<&'static str>,
    device: &str,
    multitap: bool,
) -> Result<(), String> {
    let same = |b: &str| crate::controls::BUTTONS.iter().find(|x| x.0 == b).map(|x| x.0);
    if program == "rpcs3" {
        // One file for every player.
        let path = data.join("input_configs/global/Default.yml");
        let _ = std::fs::create_dir_all(path.parent().unwrap());
        let mut yml = String::new();
        // RPCS3 has seven pad slots.
        for (slot, p) in players.iter().take(7).enumerate() {
            let s: &dyn Fn(&str) -> Option<&'static str> = if slot == 0 { src } else { &same };
            yml.push_str(&rpcs3_player(slot, p, s));
        }
        if yml.is_empty() {
            return Ok(());
        }
        return crate::paths::write_atomic(&path, yml).map_err(|e| e.to_string());
    }
    if program == "shadps4" {
        return if players.is_empty() { Ok(()) } else { shadps4_controls(data, src) };
    }
    // Cemu: the GamePad on player 1's pad, Pro Controllers for the others (their GUIDs as SDL 3
    // gives them, emulators/launch.rs). The settings that skip its first-start wizard come with it.
    if program == "cemu" {
        // On macOS Cemu crashes when fullscreen comes while its shaders are still being compiled
        // (cemu-project/Cemu#658): it starts in a window there.
        let fs: &[(&str, &str)] = if cfg!(target_os = "macos") { &[("fullscreen", "false")] } else { &[] };
        cemu_settings(data, fs)?;
        if cfg!(target_os = "macos") {
            cemu_graphic_api(data, "1")?;
        }
        for (slot, p) in players.iter().take(8).enumerate() {
            if let Some(g) = p.guid.as_deref() {
                cemu_controller(data, slot, p.rank.max(1), g, &p.name, if slot == 0 { device } else { "" })?;
            }
        }
        return Ok(());
    }
    for (slot, p) in players.iter().take(8).enumerate() {
        // The 3DS has one player.
        if slot > 0 && program == "azahar" {
            break;
        }
        let s: &dyn Fn(&str) -> Option<&'static str> = if slot == 0 { src } else { &same };
        // PCSX2 and DuckStation number pads in SDL's list ("SDL-1"); Dolphin, the yuzu family,
        // Azahar and Ryujinx count among the pads of the same kind ("SDL/0/<name>", "port:0").
        let number = if matches!(program, "pcsx2" | "duckstation") { p.index } else { p.rank.max(1) - 1 };
        let dev = if slot == 0 { device } else { "" };
        player(
            program,
            data,
            userdir,
            slot,
            pad_section(slot, multitap),
            number,
            Some(p.name.as_str()),
            p.guid.as_deref(),
            s,
            players.len() == 1,
            dev,
        )?;
    }
    if !players.is_empty() && matches!(program, "pcsx2" | "duckstation") {
        playstation_ports(program, data, players.len(), multitap)?;
    }
    // The Switch's slots past the players are disconnected: a player of an earlier game (or a pad
    // gone since) would otherwise stay connected, and the game would count him.
    if !players.is_empty() {
        switch_disconnect(program, data, userdir, players.len())?;
    }
    Ok(())
}

/// The pad section ("Pad<n>", from 0) of a player in PCSX2 and DuckStation: their pads are
/// numbered 1A, 2A, then 1B, 1C, 1D on port 1's multitap (both emulators' ConvertPadToPortAndSlot),
/// so with the multitap players 1 to 4 are pads 0, 2, 3, 4.
fn pad_section(slot: usize, multitap: bool) -> usize {
    match (multitap, slot) {
        (true, 0) => 0,
        (true, s @ 1..=3) => s + 1,
        _ => slot,
    }
}

/// PCSX2's and DuckStation's ports: the multitap in port 1 or none, and every pad section no
/// player has set to no controller (an earlier game's players would stay plugged in).
fn playstation_ports(program: &str, data: &Path, count: usize, multitap: bool) -> Result<(), String> {
    let path = if program == "pcsx2" { data.join("PCSX2/inis/PCSX2.ini") } else { data.join("data/duckstation/settings.ini") };
    let used: Vec<usize> = (0..count).map(|s| pad_section(s, multitap)).collect();
    let sections: Vec<String> = (0..8).filter(|n| !used.contains(n)).map(|n| format!("Pad{}", n + 1)).collect();
    let mut v: Vec<(&str, &str, &str)> = sections.iter().map(|s| (s.as_str(), "Type", "None")).collect();
    if program == "pcsx2" {
        v.push(("Pad", "MultitapPort1", if multitap { "true" } else { "false" }));
        v.push(("Pad", "MultitapPort2", "false"));
    } else {
        v.push(("ControllerPorts", "MultitapMode", if multitap { "Port1Only" } else { "Disabled" }));
    }
    crate::emulators::ini_set(&path, &v)
}

/// Eden's and Citron's input settings (qt-config.ini).
fn yuzu_config(program: &str, data: &Path, userdir: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        data.join("config/qt-config.ini")
    } else {
        userdir.join("config").join(program).join("qt-config.ini")
    }
}

/// The Switch emulators' player slots from `count` on (eight in all), disconnected: Eden and
/// Citron's `player_N_connected`, Ryujinx's entries for those players in its Config.json.
fn switch_disconnect(program: &str, data: &Path, userdir: &Path, count: usize) -> Result<(), String> {
    match program {
        "eden" | "citron" => {
            let keys: Vec<String> = (count..8).map(|n| format!("player_{n}_connected")).collect();
            let v: Vec<(&str, &str, &str)> = keys.iter().map(|k| ("Controls", k.as_str(), "false")).collect();
            if v.is_empty() {
                return Ok(());
            }
            crate::emulators::ini_set(&yuzu_config(program, data, userdir), &v)
        }
        "ryubing" => {
            let path = data.join("Config.json");
            let Ok(text) = std::fs::read_to_string(&path) else { return Ok(()) };
            let Ok(mut cfg) = serde_json::from_str::<serde_json::Value>(&text) else { return Ok(()) };
            let gone: Vec<String> = (count + 1..=8).map(|n| format!("Player{n}")).collect();
            let Some(list) = cfg["input_config"].as_array_mut() else { return Ok(()) };
            let before = list.len();
            list.retain(|c| !c["player_index"].as_str().is_some_and(|p| gone.iter().any(|g| g == p)));
            if list.len() == before {
                return Ok(());
            }
            crate::paths::write_atomic(&path, serde_json::to_string_pretty(&cfg).unwrap_or_default()).map_err(|e| e.to_string())
        }
        _ => Ok(()),
    }
}

/// shadPS4: its input file ("output = input" lines, shadPS4's names from
/// src/input/input_handler.h), the keyboard as shadPS4 sets it and the pad by the game's controls.
/// Written as the default and over each game's own file (made from the default by shadPS4).
fn shadps4_controls(data: &Path, src: &dyn Fn(&str) -> Option<&'static str>) -> Result<(), String> {
    let n = |b: &str| match b {
        "a" => "cross",
        "b" => "circle",
        "x" => "square",
        "y" => "triangle",
        "l" => "l1",
        "r" => "r1",
        "l2" => "l2",
        "r2" => "r2",
        "start" => "options",
        _ => "back",
    };
    let mut t = String::from(
        "# Written by Borne before each game: the controls are set in Borne.\n\n\
         triangle = c\ncircle = b\ncross = n\nsquare = v\nl1 = q\nr1 = u\nl2 = e\nr2 = o\nl3 = x\nr3 = m\n\
         options = enter\ntouchpad_center = space\npad_up = up\npad_down = down\npad_left = left\npad_right = right\n\
         axis_left_x_minus = a\naxis_left_x_plus = d\naxis_left_y_minus = w\naxis_left_y_plus = s\n\
         axis_right_x_minus = j\naxis_right_x_plus = l\naxis_right_y_minus = i\naxis_right_y_plus = k\n\n",
    );
    // PS4 button ← the pad button that gives it (the PS4 button's own pad-space name first).
    for (out, logical) in [
        ("cross", "a"),
        ("circle", "b"),
        ("square", "x"),
        ("triangle", "y"),
        ("l1", "l"),
        ("r1", "r"),
        ("l2", "l2"),
        ("r2", "r2"),
        ("options", "start"),
        ("touchpad_center", "select"),
    ] {
        if let Some(pad) = src(logical) {
            t.push_str(&format!("{out} = {}\n", n(pad)));
        }
    }
    t.push_str(
        "l3 = l3\nr3 = r3\npad_up = pad_up\npad_down = pad_down\npad_left = pad_left\npad_right = pad_right\n\
         axis_left_x = axis_left_x\naxis_left_y = axis_left_y\naxis_right_x = axis_right_x\naxis_right_y = axis_right_y\n\
         analog_deadzone = leftjoystick, 5, 127\nanalog_deadzone = rightjoystick, 5, 127\n",
    );
    let dir = data.join("input_config");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().map(|x| x == "ini").unwrap_or(false) && p.file_stem().map(|s| s != "global").unwrap_or(false) {
            crate::paths::write_atomic(&p, &t).map_err(|e| e.to_string())?;
        }
    }
    crate::paths::write_atomic(dir.join("default.ini"), &t).map_err(|e| e.to_string())
}

/// RPCS3's settings of one player (`Player N Input`), every control written: one left out stays
/// unbound (RPCS3's defaults are empty). Names from rpcs3/Input/sdl_pad_handler.cpp; pads are
/// numbered per name ("Xbox Controller 2" for the second of that name).
fn rpcs3_player(slot: usize, p: &PadRef, src: &dyn Fn(&str) -> Option<&'static str>) -> String {
    let n = |b: &str| match b {
        "a" => "South",
        "b" => "East",
        "x" => "West",
        "y" => "North",
        "l" => "LB",
        "r" => "RB",
        "l2" => "LT",
        "r2" => "RT",
        "start" => "Start",
        _ => "Back",
    };
    let b = |logical: &str| format!("\"{}\"", src(logical).map(n).unwrap_or_default());
    format!(
        "Player {} Input:\n  Handler: SDL\n  Device: {} {}\n  Config:\n    Left Stick Left: \"LS X-\"\n    Left Stick Down: \"LS Y-\"\n    Left Stick Right: \"LS X+\"\n    Left Stick Up: \"LS Y+\"\n    Right Stick Left: \"RS X-\"\n    Right Stick Down: \"RS Y-\"\n    Right Stick Right: \"RS X+\"\n    Right Stick Up: \"RS Y+\"\n    Start: {}\n    Select: {}\n    PS Button: \"Guide\"\n    Square: {}\n    Cross: {}\n    Circle: {}\n    Triangle: {}\n    Left: \"Left\"\n    Down: \"Down\"\n    Right: \"Right\"\n    Up: \"Up\"\n    R1: {}\n    R2: {}\n    R3: \"RS\"\n    L1: {}\n    L2: {}\n    L3: \"LS\"\n  Buddy Device: \"\"\n",
        slot + 1,
        p.name,
        p.rank.max(1),
        b("start"),
        b("select"),
        b("x"),
        b("a"),
        b("b"),
        b("y"),
        b("r"),
        b("r2"),
        b("l"),
        b("l2")
    )
}

/// Where a Switch emulator reads updates and DLC without installing them: Eden's external
/// content folders ([UI] Paths\\external_content_dirs, a Qt list), Ryubing's autoload_dirs. Set to
/// this game's folders before each game (Borne owns these emulators' settings).
pub fn switch_content(program: &str, data: &Path, userdir: &Path, dirs: &[PathBuf]) -> Result<(), String> {
    let slash = |d: &PathBuf| d.to_string_lossy().replace('\\', "/");
    match program {
        "eden" | "citron" => {
            let path = if cfg!(target_os = "macos") {
                data.join("config/qt-config.ini")
            } else {
                userdir.join("config").join(program).join("qt-config.ini")
            };
            let keys: Vec<(String, String)> = dirs
                .iter()
                .enumerate()
                .map(|(i, d)| (format!("Paths\\external_content_dirs\\{}\\path", i + 1), format!("\"{}\"", slash(d))))
                .chain(std::iter::once(("Paths\\external_content_dirs\\size".to_string(), dirs.len().to_string())))
                .collect();
            let v: Vec<(&str, &str, &str)> = keys.iter().map(|(k, x)| ("UI", k.as_str(), x.as_str())).collect();
            crate::emulators::ini_set(&path, &v)
        }
        "ryubing" => json_patch(&data.join("Config.json"), &[("autoload_dirs", json!(dirs.iter().map(slash).collect::<Vec<_>>()))]),
        _ => Ok(()),
    }
}

/// Dolphin binds a pad by its name, and its SDL may name it otherwise than Borne (the system's
/// name, SDL's own for a known pad, Steam's virtual pad): every binding names each of the pad's
/// possible names ("`SDL/0/Name:Button S` | `SDL/0/Other:Button S`"), so the pad works whichever
/// name Dolphin sees.
fn dolphin_any_name(pairs: Vec<(String, String)>, index: usize, pad: &str, seen: &[String]) -> Vec<(String, String)> {
    // Qualified device names: Borne's guesses, then the pads Dolphin itself listed last time.
    let mut devices: Vec<String> = crate::pad::sdl_names(pad).iter().map(|n| format!("SDL/{index}/{n}")).collect();
    for d in seen {
        if !devices.contains(d) {
            devices.push(d.clone());
        }
    }
    if devices.len() < 2 {
        return pairs;
    }
    pairs
        .into_iter()
        .map(|(k, v)| {
            let control = v.strip_prefix('`').and_then(|x| x.strip_suffix('`'));
            match control {
                Some(c) if k != "Device" && !c.is_empty() && !c.contains('`') => {
                    let any: Vec<String> = devices.iter().map(|d| format!("`{d}:{c}`")).collect();
                    (k, any.join(" | "))
                }
                _ => (k, v),
            }
        })
        .collect()
}

/// The pads Dolphin found when it last ran ("Added device: SDL/0/Name" in its log, which Borne
/// turns on), as Dolphin names them.
fn dolphin_seen_pads(userdir: &Path) -> Vec<String> {
    let log = std::fs::read_to_string(userdir.join("Logs/dolphin.log")).unwrap_or_default();
    let mut out: Vec<String> = vec![];
    for l in log.lines() {
        if let Some(d) = l.split("Added device: ").nth(1).map(str::trim) {
            if d.starts_with("SDL/") && !out.iter().any(|x| x == d) {
                out.push(d.to_string());
            }
        }
    }
    out
}

/// Dolphin's log of the pads it finds and of the Wii's system memory, read by the next game (`dolphin_seen_pads`) and kept in
/// the diagnostic report.
pub fn dolphin_logging(userdir: &Path) -> Result<(), String> {
    crate::emulators::ini_set(
        &userdir.join("Config/Logger.ini"),
        &[
            ("Options", "Verbosity", "4"),
            ("Options", "WriteToFile", "True"),
            ("Options", "WriteToConsole", "False"),
            ("Logs", "ControllerInterface", "True"),
            // Wii system memory (NAND) and its titles, for the diagnostic report.
            ("Logs", "IOS_FS", "True"),
            ("Logs", "IOS_ES", "True"),
            ("Logs", "BOOT", "True"),
        ],
    )
}

/// One player's pad (`slot`, 0 for player 1) in a standalone emulator's settings.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn player(
    program: &str,
    data: &Path,
    userdir: &Path,
    slot: usize,
    section: usize,
    index: usize,
    pad: Option<&str>,
    guid: Option<&str>,
    src: &dyn Fn(&str) -> Option<&'static str>,
    single: bool,
    device: &str,
) -> Result<(), String> {
    let ini = crate::emulators::ini_set;
    let n1 = slot + 1;
    // A console button bound to the pad button that gives `logical`, in the emulator's own names
    // (`names`: pad-space name → its word); "" when no pad button does.
    let bind = |logical: &str, names: &dyn Fn(&str) -> String| src(logical).map(names).unwrap_or_default();
    match program {
        "dolphin" => {
            if slot == 0 {
                dolphin_logging(userdir)?;
            }
            let Some(pad) = pad else { return Ok(()) };
            let path = userdir.join("Config/GCPadNew.ini");
            let n = |b: &str| {
                format!(
                    "`{}`",
                    match b {
                        "a" => "Button S",
                        "b" => "Button E",
                        "x" => "Button W",
                        "y" => "Button N",
                        "l" => "Shoulder L",
                        "r" => "Shoulder R",
                        "l2" => "Trigger L",
                        "r2" => "Trigger R",
                        "start" => "Start",
                        _ => "Back",
                    }
                )
            };
            let q = |x: &str| format!("`{x}`");
            let pairs: Vec<(String, String)> = vec![
                ("Device".into(), format!("SDL/{index}/{pad}")),
                ("Buttons/A".into(), bind("a", &n)),
                ("Buttons/B".into(), bind("x", &n)),
                ("Buttons/X".into(), bind("b", &n)),
                ("Buttons/Y".into(), bind("y", &n)),
                ("Buttons/Z".into(), bind("r", &n)),
                ("Buttons/Start".into(), bind("start", &n)),
                ("Main Stick/Up".into(), q("Left Y+")),
                ("Main Stick/Down".into(), q("Left Y-")),
                ("Main Stick/Left".into(), q("Left X-")),
                ("Main Stick/Right".into(), q("Left X+")),
                ("C-Stick/Up".into(), q("Right Y+")),
                ("C-Stick/Down".into(), q("Right Y-")),
                ("C-Stick/Left".into(), q("Right X-")),
                ("C-Stick/Right".into(), q("Right X+")),
                ("Triggers/L".into(), bind("l2", &n)),
                ("Triggers/R".into(), bind("r2", &n)),
                ("Triggers/L-Analog".into(), bind("l2", &n)),
                ("Triggers/R-Analog".into(), bind("r2", &n)),
                ("D-Pad/Up".into(), q("Pad N")),
                ("D-Pad/Down".into(), q("Pad S")),
                ("D-Pad/Left".into(), q("Pad W")),
                ("D-Pad/Right".into(), q("Pad E")),
            ];
            // The pads Dolphin listed in its log last time (only for a lone player: with several
            // pads, each player keeps their own).
            let seen = if slot == 0 && single { dolphin_seen_pads(userdir) } else { vec![] };
            let pairs = dolphin_any_name(pairs, index, pad, &seen);
            let section = format!("GCPad{n1}");
            let v: Vec<(&str, &str, &str)> = pairs.iter().map(|(k, x)| (section.as_str(), k.as_str(), x.as_str())).collect();
            ini(&path, &v)?;
            // Wii: an emulated Wii Remote on the same pad, by default with its Nunchuk and the
            // pointer on the right stick (most Wii games need both); held alone, sideways (the
            // games played like a NES pad: 1 and 2 on the bottom and left buttons) or with a
            // Classic Controller when the game's controls say so. The other three remotes off.
            let common: Vec<(String, String)> = vec![
                ("Device".into(), format!("SDL/{index}/{pad}")),
                ("Source".into(), "1".into()),
                ("Buttons/-".into(), bind("select", &n)),
                ("Buttons/+".into(), bind("start", &n)),
                ("Buttons/Home".into(), q("Guide")),
                ("D-Pad/Up".into(), q("Pad N")),
                ("D-Pad/Down".into(), q("Pad S")),
                ("D-Pad/Left".into(), q("Pad W")),
                ("D-Pad/Right".into(), q("Pad E")),
            ];
            let shake =
                |b: &str| -> Vec<(String, String)> { ["X", "Y", "Z"].iter().map(|a| (format!("Shake/{a}"), bind(b, &n))).collect() };
            let pointer: Vec<(String, String)> = vec![
                ("IR/Up".into(), q("Right Y+")),
                ("IR/Down".into(), q("Right Y-")),
                ("IR/Left".into(), q("Right X-")),
                ("IR/Right".into(), q("Right X+")),
            ];
            let mut wii = common;
            match device {
                "sideways" => {
                    wii.extend([
                        ("Extension".into(), "None".into()),
                        ("Options/Sideways Wiimote".into(), "True".into()),
                        ("Buttons/2".into(), bind("a", &n)),
                        ("Buttons/1".into(), bind("x", &n)),
                        ("Buttons/A".into(), bind("b", &n)),
                        ("Buttons/B".into(), bind("y", &n)),
                    ]);
                    wii.extend(shake("r"));
                }
                "remote" => {
                    wii.extend([
                        ("Extension".into(), "None".into()),
                        ("Options/Sideways Wiimote".into(), "False".into()),
                        ("Buttons/A".into(), bind("a", &n)),
                        ("Buttons/B".into(), bind("r2", &n)),
                        ("Buttons/1".into(), bind("x", &n)),
                        ("Buttons/2".into(), bind("y", &n)),
                    ]);
                    wii.extend(pointer);
                    wii.extend(shake("r"));
                }
                "classic" => {
                    // The Classic Controller's buttons by place, as Nintendo's (its a on the right).
                    let stick = |side: &str, axis: &str| -> Vec<(String, String)> {
                        vec![
                            (format!("Classic/{side} Stick/Up"), q(&format!("{axis} Y+"))),
                            (format!("Classic/{side} Stick/Down"), q(&format!("{axis} Y-"))),
                            (format!("Classic/{side} Stick/Left"), q(&format!("{axis} X-"))),
                            (format!("Classic/{side} Stick/Right"), q(&format!("{axis} X+"))),
                        ]
                    };
                    wii.extend([
                        ("Extension".into(), "Classic".into()),
                        ("Options/Sideways Wiimote".into(), "False".into()),
                        ("Buttons/A".into(), bind("a", &n)),
                        ("Buttons/B".into(), bind("r2", &n)),
                        ("Classic/Buttons/A".into(), bind("b", &n)),
                        ("Classic/Buttons/B".into(), bind("a", &n)),
                        ("Classic/Buttons/X".into(), bind("y", &n)),
                        ("Classic/Buttons/Y".into(), bind("x", &n)),
                        ("Classic/Buttons/ZL".into(), bind("l2", &n)),
                        ("Classic/Buttons/ZR".into(), bind("r2", &n)),
                        ("Classic/Buttons/-".into(), bind("select", &n)),
                        ("Classic/Buttons/+".into(), bind("start", &n)),
                        ("Classic/Buttons/Home".into(), q("Guide")),
                        ("Classic/Triggers/L".into(), bind("l", &n)),
                        ("Classic/Triggers/R".into(), bind("r", &n)),
                        ("Classic/D-Pad/Up".into(), q("Pad N")),
                        ("Classic/D-Pad/Down".into(), q("Pad S")),
                        ("Classic/D-Pad/Left".into(), q("Pad W")),
                        ("Classic/D-Pad/Right".into(), q("Pad E")),
                    ]);
                    wii.extend(stick("Left", "Left"));
                    wii.extend(stick("Right", "Right"));
                }
                _ => {
                    wii.extend([
                        ("Extension".into(), "Nunchuk".into()),
                        ("Options/Sideways Wiimote".into(), "False".into()),
                        ("Buttons/A".into(), bind("a", &n)),
                        ("Buttons/B".into(), bind("r2", &n)),
                        ("Buttons/1".into(), bind("x", &n)),
                        ("Buttons/2".into(), bind("y", &n)),
                        ("Nunchuk/Buttons/C".into(), bind("l", &n)),
                        ("Nunchuk/Buttons/Z".into(), bind("l2", &n)),
                        ("Nunchuk/Stick/Up".into(), q("Left Y+")),
                        ("Nunchuk/Stick/Down".into(), q("Left Y-")),
                        ("Nunchuk/Stick/Left".into(), q("Left X-")),
                        ("Nunchuk/Stick/Right".into(), q("Left X+")),
                        ("Nunchuk/Shake/X".into(), bind("r", &n)),
                        ("Nunchuk/Shake/Y".into(), bind("r", &n)),
                        ("Nunchuk/Shake/Z".into(), bind("r", &n)),
                    ]);
                    wii.extend(pointer);
                    wii.extend(shake("b"));
                }
            }
            let wii = dolphin_any_name(wii, index, pad, &seen);
            let section = format!("Wiimote{n1}");
            let mut v: Vec<(&str, &str, &str)> = wii.iter().map(|(k, x)| (section.as_str(), k.as_str(), x.as_str())).collect();
            // Player 1 turns the others off; each further player turns its own on after.
            if slot == 0 {
                v.extend([("Wiimote2", "Source", "0"), ("Wiimote3", "Source", "0"), ("Wiimote4", "Source", "0")]);
            }
            ini(&userdir.join("Config/WiimoteNew.ini"), &v)
        }
        "pcsx2" | "duckstation" => {
            let path = if program == "pcsx2" { data.join("PCSX2/inis/PCSX2.ini") } else { data.join("data/duckstation/settings.ini") };
            let dev = format!("SDL-{index}");
            let n = |b: &str| {
                let w = match b {
                    "a" => "FaceSouth",
                    "b" => "FaceEast",
                    "x" => "FaceWest",
                    "y" => "FaceNorth",
                    "l" => "LeftShoulder",
                    "r" => "RightShoulder",
                    "l2" => "+LeftTrigger",
                    "r2" => "+RightTrigger",
                    "start" => "Start",
                    _ => "Back",
                };
                format!("{dev}/{w}")
            };
            let fixed = |w: &str| format!("{dev}/{w}");
            let kind = if program == "pcsx2" { "DualShock2" } else { "AnalogController" };
            let map: Vec<(&str, String)> = vec![
                ("Type", kind.into()),
                ("Up", fixed("DPadUp")),
                ("Right", fixed("DPadRight")),
                ("Down", fixed("DPadDown")),
                ("Left", fixed("DPadLeft")),
                ("Triangle", bind("y", &n)),
                ("Circle", bind("b", &n)),
                ("Cross", bind("a", &n)),
                ("Square", bind("x", &n)),
                ("Select", bind("select", &n)),
                ("Start", bind("start", &n)),
                ("L1", bind("l", &n)),
                ("L2", bind("l2", &n)),
                ("R1", bind("r", &n)),
                ("R2", bind("r2", &n)),
                ("L3", fixed("LeftStick")),
                ("R3", fixed("RightStick")),
                ("LUp", fixed("-LeftY")),
                ("LRight", fixed("+LeftX")),
                ("LDown", fixed("+LeftY")),
                ("LLeft", fixed("-LeftX")),
                ("RUp", fixed("-RightY")),
                ("RRight", fixed("+RightX")),
                ("RDown", fixed("+RightY")),
                ("RLeft", fixed("-RightX")),
                ("SmallMotor", fixed("SmallMotor")),
                ("LargeMotor", fixed("LargeMotor")),
            ];
            let section = format!("Pad{}", section + 1);
            let mut v: Vec<(&str, &str, &str)> = map.iter().map(|(k, x)| (section.as_str(), *k, x.as_str())).collect();
            v.push(("InputSources", "SDL", "true"));
            // DuckStation: most PS1 games read the D-pad only (digital mode); the left stick moves
            // as the D-pad there.
            if program == "duckstation" {
                v.push((section.as_str(), "AnalogDPadInDigitalMode", "true"));
            }
            ini(&path, &v)
        }
        // Eden / Citron (and Azahar, the same input code): player 1 on the SDL gamepad by its
        // GUID, buttons by position like Nintendo's (their A on the right).
        "eden" | "citron" | "azahar" => {
            let (Some(_), Some(guid)) = (pad, guid) else { return Ok(()) };
            let (path, prefix) = match program {
                "azahar" => (
                    if cfg!(target_os = "macos") {
                        data.join("config/qt-config.ini")
                    } else {
                        userdir.join("config/azahar-emu/qt-config.ini")
                    },
                    "profiles\\1\\",
                ),
                _ => (yuzu_config(program, data, userdir), "player_0_"),
            };
            let player_prefix = format!("player_{slot}_");
            let prefix = if program == "azahar" { prefix } else { player_prefix.as_str() };
            let p = |extra: &str| format!("\"{extra},guid:{guid},port:{index},engine:sdl\"");
            // Azahar reads the controls through SDL's game-controller layer (api:controller): the
            // standard numbers fit every pad. Eden and Citron bind the pad's raw controls, which
            // SDL_GameControllerDB gives per pad; the standard numbers when the pad is not known.
            let azahar = program == "azahar";
            let raw = |control: &str, standard: &str| -> String {
                if azahar {
                    let standard = standard.replace("invert:", "direction:");
                    return p(&format!("{standard},api:controller"));
                }
                match crate::sdldb::bind(guid, control) {
                    Some(crate::sdldb::Bind::Button(n)) => p(&format!("button:{n}")),
                    Some(crate::sdldb::Bind::Axis { index, positive }) => {
                        p(&format!("axis:{index},threshold:0.500000,invert:{}", if positive { "+" } else { "-" }))
                    }
                    Some(crate::sdldb::Bind::Hat { index, mask }) => {
                        let dir = match mask {
                            1 => "up",
                            2 => "right",
                            4 => "down",
                            _ => "left",
                        };
                        p(&format!("hat:{index},direction:{dir}"))
                    }
                    None => p(standard),
                }
            };
            let n = |b: &str| {
                let (control, standard) = match b {
                    "a" => ("a", "button:0"),
                    "b" => ("b", "button:1"),
                    "x" => ("x", "button:2"),
                    "y" => ("y", "button:3"),
                    "l" => ("leftshoulder", "button:9"),
                    "r" => ("rightshoulder", "button:10"),
                    "l2" => ("lefttrigger", "axis:4,threshold:0.500000,invert:+"),
                    "r2" => ("righttrigger", "axis:5,threshold:0.500000,invert:+"),
                    "start" => ("start", "button:6"),
                    _ => ("back", "button:4"),
                };
                raw(control, standard)
            };
            let axis = |c: &str, standard: u32| match crate::sdldb::bind(guid, c) {
                Some(crate::sdldb::Bind::Axis { index, .. }) if !azahar => index,
                _ => standard,
            };
            let stick = |x: &str, y: &str, sx: u32, sy: u32, extra: &str| {
                let api = if azahar { ",api:controller" } else { "" };
                p(&format!("axis_x:{},axis_y:{},deadzone:0.150000{extra}{api}", axis(x, sx), axis(y, sy)))
            };
            let none = "\"[empty]\"".to_string();
            let b = |logical: &str| src(logical).map(n).unwrap_or_else(|| none.clone());
            let (start, select) = if azahar { ("start", "select") } else { ("plus", "minus") };
            let mut pairs: Vec<(String, String)> = vec![
                ("button_a".into(), b("b")),
                ("button_b".into(), b("a")),
                ("button_x".into(), b("y")),
                ("button_y".into(), b("x")),
                ("button_l".into(), b("l")),
                ("button_r".into(), b("r")),
                ("button_zl".into(), b("l2")),
                ("button_zr".into(), b("r2")),
                (format!("button_{start}"), b("start")),
                (format!("button_{select}"), b("select")),
                ("button_dleft".into(), raw("dpleft", "button:13")),
                ("button_dup".into(), raw("dpup", "button:11")),
                ("button_dright".into(), raw("dpright", "button:14")),
                ("button_ddown".into(), raw("dpdown", "button:12")),
            ];
            if program == "azahar" {
                for (k, _) in pairs.iter_mut() {
                    *k = k
                        .replace("button_dleft", "button_left")
                        .replace("button_dup", "button_up")
                        .replace("button_dright", "button_right")
                        .replace("button_ddown", "button_down");
                }
                pairs.push(("circle_pad".into(), stick("leftx", "lefty", 0, 1, "")));
                pairs.push(("c_stick".into(), stick("rightx", "righty", 2, 3, "")));
            } else {
                pairs.push(("button_lstick".into(), raw("leftstick", "button:7")));
                pairs.push(("button_rstick".into(), raw("rightstick", "button:8")));
                pairs.push(("lstick".into(), stick("leftx", "lefty", 0, 1, ",range:1.000000")));
                pairs.push(("rstick".into(), stick("rightx", "righty", 2, 3, ",range:1.000000")));
                // The controller the game sees (yuzu's numbers): Pro Controller, Joy-Con pair, or
                // the console in hand (whose controls are those of player 8, the handheld slot).
                let kind = match device {
                    "dual" => "1",
                    "handheld" => "4",
                    _ => "0",
                };
                pairs.push(("type".into(), kind.into()));
                pairs.push(("connected".into(), "true".into()));
            }
            let mut v: Vec<(String, String)> = vec![];
            // In hand: the same controls on the handheld slot, which is then the one connected.
            let prefixes: Vec<String> = if !azahar && slot == 0 && device == "handheld" {
                vec![prefix.to_string(), "player_8_".to_string()]
            } else {
                vec![prefix.to_string()]
            };
            for prefix in &prefixes {
                for (k, x) in &pairs {
                    v.push((format!("{prefix}{k}\\default"), "false".into()));
                    v.push((format!("{prefix}{k}"), x.clone()));
                }
            }
            if !azahar && slot == 0 && device != "handheld" {
                v.push(("player_8_connected".into(), "false".into()));
            }
            if azahar {
                // A Qt settings array: read only up to its size, else the profile is ignored.
                v.push(("profiles\\size".into(), "1".into()));
            }
            let refs: Vec<(&str, &str, &str)> = v.iter().map(|(k, x)| ("Controls", k.as_str(), x.as_str())).collect();
            ini(&path, &refs)
        }
        // Ryujinx: player 1 as a Pro Controller on the SDL pad, in the Config.json Ryujinx made on
        // its first start.
        "ryubing" => {
            let (Some(_), Some(guid)) = (pad, guid) else { return Ok(()) };
            let path = data.join("Config.json");
            let Ok(text) = std::fs::read_to_string(&path) else { return Ok(()) };
            let Ok(mut cfg) = serde_json::from_str::<serde_json::Value>(&text) else { return Ok(()) };
            let list = cfg["input_config"].as_array().cloned().unwrap_or_default();
            let Some(id) = dotnet_guid(guid) else { return Ok(()) };
            let n = |b: &str| {
                match b {
                    "a" => "A",
                    "b" => "B",
                    "x" => "X",
                    "y" => "Y",
                    "l" => "LeftShoulder",
                    "r" => "RightShoulder",
                    "l2" => "LeftTrigger",
                    "r2" => "RightTrigger",
                    "start" => "Start",
                    _ => "Back",
                }
                .to_string()
            };
            let b = |logical: &str| src(logical).map(n).unwrap_or_else(|| "Unbound".into());
            let kind = match device {
                "dual" => "JoyconPair",
                "handheld" => "Handheld",
                _ => "ProController",
            };
            let me = if device == "handheld" { "Handheld".to_string() } else { format!("Player{n1}") };
            let pad_cfg = serde_json::json!({
                "left_joycon_stick": { "joystick": "Left", "invert_stick_x": false, "invert_stick_y": false, "rotate90_cw": false, "stick_button": "LeftStick" },
                "right_joycon_stick": { "joystick": "Right", "invert_stick_x": false, "invert_stick_y": false, "rotate90_cw": false, "stick_button": "RightStick" },
                "deadzone_left": 0.1, "deadzone_right": 0.1, "range_left": 1.0, "range_right": 1.0, "trigger_threshold": 0.5,
                "motion": { "motion_backend": "GamepadDriver", "sensitivity": 100, "gyro_deadzone": 1, "enable_motion": true },
                "rumble": { "strong_rumble": 1.0, "weak_rumble": 1.0, "enable_rumble": false },
                "left_joycon": { "button_minus": b("select"), "button_l": b("l"), "button_zl": b("l2"), "button_sl": "Unbound", "button_sr": "Unbound",
                                 "dpad_up": "DpadUp", "dpad_down": "DpadDown", "dpad_left": "DpadLeft", "dpad_right": "DpadRight" },
                "right_joycon": { "button_plus": b("start"), "button_r": b("r"), "button_zr": b("r2"), "button_sl": "Unbound", "button_sr": "Unbound",
                                  "button_x": b("y"), "button_b": b("a"), "button_y": b("x"), "button_a": b("b") },
                "version": 1, "backend": "GamepadSDL2", "id": format!("{index}-{id}"), "controller_type": kind, "player_index": me
            });
            // Player 1 in hand takes the handheld slot (and Player1 is left free), else its own.
            let mut rest: Vec<serde_json::Value> = list
                .into_iter()
                .filter(|c| {
                    let at = c["player_index"].as_str();
                    at != Some(me.as_str()) && !(slot == 0 && (at == Some("Handheld") || at == Some("Player1")))
                })
                .collect();
            rest.insert(slot.min(rest.len()), pad_cfg);
            cfg["input_config"] = serde_json::Value::Array(rest);
            crate::paths::write_atomic(&path, serde_json::to_string_pretty(&cfg).unwrap_or_default()).map_err(|e| e.to_string())
        }
        _ => Ok(()),
    }
}

/// An SDL GUID (32 hex digits) as .NET writes a Guid made from those 16 bytes (the first three
/// groups little endian), the form Ryujinx names gamepads with.
fn dotnet_guid(sdl: &str) -> Option<String> {
    if sdl.len() != 32 || !sdl.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let b: Vec<u8> = (0..16).map(|i| u8::from_str_radix(&sdl[2 * i..2 * i + 2], 16).unwrap()).collect();
    let h = |r: &[u8]| r.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let rev = |r: &[u8]| h(&r.iter().rev().cloned().collect::<Vec<u8>>());
    Some(format!("{}-{}-{}-{}-{}", rev(&b[0..4]), rev(&b[4..6]), rev(&b[6..8]), h(&b[8..10]), h(&b[10..16])))
}

#[cfg(test)]
mod tests {
    #[test]
    fn cemu_is_set_on_vulkan() {
        let root = std::env::temp_dir().join(format!("borne-cemu-api-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let d = root.join("cemu/data/Cemu");
        cemu_settings(&d, &[]).unwrap();
        cemu_graphic_api(&d, "1").unwrap();
        let file = cemu_config(&d).join("settings.xml");
        let t = std::fs::read_to_string(&file).unwrap();
        assert!(t.contains("<Graphic>") && t.contains("<api>1</api>"), "{t}");
        // A section of its own kept, its api changed.
        crate::paths::write_atomic(&file, t.replace("<api>1</api>", "<api>0</api><VSync>1</VSync>")).unwrap();
        cemu_graphic_api(&d, "1").unwrap();
        let t = std::fs::read_to_string(&file).unwrap();
        assert!(t.contains("<api>1</api>") && t.contains("<VSync>1</VSync>") && t.matches("<Graphic>").count() == 1, "{t}");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn emu_options_for_retroarch() {
        let mut m = Map::new();
        m.insert("rewind".into(), json!("on"));
        m.insert("runahead".into(), json!("2"));
        let v = emu_retroarch(&m);
        assert!(v.contains(&("rewind_enable".into(), "true".into())));
        assert!(v.contains(&("run_ahead_enabled".into(), "true".into())));
        assert!(v.contains(&("run_ahead_frames".into(), "2".into())));
        assert!(EMU_OPTIONS.iter().all(|o| o.2.contains(&o.3)));
        let mut x = Map::new();
        x.insert("license".into(), json!("full"));
        x.insert("vsync".into(), json!("off"));
        assert_eq!(emu_args("xenia", &x), vec!["--license_mask=1".to_string(), "--vsync=false".to_string()]);
        assert!(emu_args("dolphin", &x).is_empty());
    }

    use super::*;

    #[test]
    fn values_are_checked() {
        assert!(valid("aspect", "16:9") && !valid("aspect", "21:9") && !valid("nope", "1"));
        assert_eq!(default_of("upscale"), Some("2"));
    }

    #[test]
    fn retroarch_values() {
        let mut m = Map::new();
        m.insert("aspect".into(), json!("4:3"));
        m.insert("smooth".into(), json!("smooth"));
        m.insert("integer".into(), json!("on"));
        m.insert("fps".into(), json!("off"));
        let r = retroarch(&m, None);
        assert!(r.contains(&("aspect_ratio_index".into(), "0".into())));
        assert!(r.contains(&("video_smooth".into(), "true".into())));
        assert!(r.contains(&("video_scale_integer".into(), "true".into())));
    }

    #[test]
    fn yaml_values_are_set_in_their_section() {
        let p = std::env::temp_dir().join(format!("borne-yaml-{}.yml", std::process::id()));
        crate::paths::write_atomic(&p, "Core:\n  PPU Decoder: Recompiler\nVideo:\n  Renderer: Vulkan\n  Resolution Scale: 100\n  Vulkan:\n    Adapter: \"\"\nAudio:\n  Renderer: Cubeb\n").unwrap();
        yaml_set(&p, &[("Video", "Resolution Scale", "300"), ("Video", "Aspect ratio", "16:9")]).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(
            t.contains("  Resolution Scale: 300")
                && t.contains("  Aspect ratio: 16:9")
                && t.contains("    Adapter:")
                && t.contains("Audio:\n  Renderer: Cubeb")
        );
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn ryujinx_pad() {
        assert_eq!(dotnet_guid("030000005e0400008e02000014010000").as_deref(), Some("00000003-045e-0000-8e02-000014010000"));
        let d = std::env::temp_dir().join(format!("borne-ryu-pad-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        crate::paths::write_atomic(
            d.join("Config.json"),
            r#"{"version": 50, "input_config": [{"backend": "WindowKeyboard", "player_index": "Player1"}]}"#,
        )
        .unwrap();
        controllers(
            "ryubing",
            &d,
            &d,
            &[PadRef { index: 0, name: "Pad".to_string(), guid: Some("030000005e0400008e02000014010000".to_string()), rank: 1 }],
            &same,
        )
        .unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(d.join("Config.json")).unwrap()).unwrap();
        assert_eq!(v["input_config"][0]["id"], "0-00000003-045e-0000-8e02-000014010000");
        assert_eq!(v["input_config"].as_array().unwrap().len(), 1);
        assert_eq!(v["version"], 50);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn switch_and_ps3_pads() {
        let d = std::env::temp_dir().join(format!("borne-pads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        controllers(
            "eden",
            &d,
            &d,
            &[PadRef { index: 0, name: "Pad".to_string(), guid: Some("030000005e0400008e02000014010000".to_string()), rank: 1 }],
            &same,
        )
        .unwrap();
        let ini = if cfg!(target_os = "macos") { d.join("config/qt-config.ini") } else { d.join("config/eden/qt-config.ini") };
        let t = std::fs::read_to_string(&ini).unwrap();
        assert!(t.contains("player_0_button_a = \"button:1,guid:030000005e0400008e02000014010000,port:0,engine:sdl\""));
        assert!(t.contains("player_0_button_a\\default = false"));
        controllers("rpcs3", &d, &d, &[PadRef { index: 0, name: "Pad".to_string(), guid: None, rank: 1 }], &same).unwrap();
        assert!(std::fs::read_to_string(d.join("input_configs/global/Default.yml")).unwrap().contains("Handler: SDL"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn playstation_multitap_then_two_players() {
        let d = std::env::temp_dir().join(format!("borne-mtap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let pads = |n: usize| -> Vec<PadRef> { (0..n).map(|i| PadRef { index: i, name: "Pad".into(), guid: None, rank: i + 1 }).collect() };
        let ini = d.join("PCSX2/inis/PCSX2.ini");
        let section = |t: &str, name: &str| -> String {
            let start = t.find(&format!("[{name}]")).unwrap_or(t.len());
            let rest = &t[start..];
            rest[..rest[1..].find('[').map(|i| i + 1).unwrap_or(rest.len())].to_string()
        };
        // Four players on the multitap in port 1: pads 1A, 1B, 1C, 1D (sections Pad1, 3, 4, 5).
        controllers_as("pcsx2", &d, &d, &pads(4), &same, "", true).unwrap();
        let t = std::fs::read_to_string(&ini).unwrap();
        assert!(t.contains("MultitapPort1 = true"));
        for (sec, pad) in [("Pad1", 0), ("Pad3", 1), ("Pad4", 2), ("Pad5", 3)] {
            let sct = section(&t, sec);
            assert!(sct.contains("Type = DualShock2") && sct.contains(&format!("SDL-{pad}/FaceSouth")), "{sec}: {sct}");
        }
        assert!(section(&t, "Pad2").contains("Type = None"));
        // Two players next: ports 1 and 2, no multitap, the others unplugged.
        controllers_as("pcsx2", &d, &d, &pads(2), &same, "", false).unwrap();
        let t = std::fs::read_to_string(&ini).unwrap();
        assert!(t.contains("MultitapPort1 = false"));
        assert!(section(&t, "Pad2").contains("Type = DualShock2") && section(&t, "Pad2").contains("SDL-1/"));
        for sec in ["Pad3", "Pad4", "Pad5", "Pad8"] {
            assert!(section(&t, sec).contains("Type = None"), "{sec}");
        }
        // DuckStation: the same pads, its own switch.
        controllers_as("duckstation", &d, &d, &pads(3), &same, "", true).unwrap();
        let t = std::fs::read_to_string(d.join("data/duckstation/settings.ini")).unwrap();
        assert!(t.contains("MultitapMode = Port1Only"));
        assert!(section(&t, "Pad4").contains("Type = AnalogController") && section(&t, "Pad2").contains("Type = None"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn eight_players_on_the_switch_then_two() {
        let d = std::env::temp_dir().join(format!("borne-eight-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let pads = |n: usize| -> Vec<PadRef> {
            (0..n)
                .map(|i| PadRef { index: i, name: "Pad".into(), guid: Some("030000005e0400008e02000014010000".into()), rank: i + 1 })
                .collect()
        };
        let ini = if cfg!(target_os = "macos") { d.join("config/qt-config.ini") } else { d.join("config/eden/qt-config.ini") };
        // Eight pads: eight players connected, each on its pad.
        controllers("eden", &d, &d, &pads(8), &same).unwrap();
        let t = std::fs::read_to_string(&ini).unwrap();
        for n in 0..8 {
            assert!(t.contains(&format!("player_{n}_connected = true")), "player {n}");
            assert!(t.contains(&format!("port:{n},engine:sdl")));
        }
        // Two pads in the next game: the six others are disconnected, not left as ghosts.
        controllers("eden", &d, &d, &pads(2), &same).unwrap();
        let t = std::fs::read_to_string(&ini).unwrap();
        assert!(t.contains("player_1_connected = true"));
        for n in 2..8 {
            assert!(t.contains(&format!("player_{n}_connected = false")), "player {n}");
        }
        // Ryujinx: a player per pad, and the players gone removed from its list.
        crate::paths::write_atomic(d.join("Config.json"), r#"{"input_config": []}"#).unwrap();
        controllers("ryubing", &d, &d, &pads(8), &same).unwrap();
        let count = || {
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(d.join("Config.json")).unwrap()).unwrap();
            v["input_config"].as_array().unwrap().iter().map(|c| c["player_index"].as_str().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(count(), (1..=8).map(|n| format!("Player{n}")).collect::<Vec<_>>());
        controllers("ryubing", &d, &d, &pads(3), &same).unwrap();
        assert_eq!(count(), ["Player1", "Player2", "Player3"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The game's controls as they come: each button gives itself.
    fn same(b: &str) -> Option<&'static str> {
        crate::controls::BUTTONS.iter().find(|x| x.0 == b).map(|x| x.0)
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn eden_and_azahar_get_the_pads_own_controls() {
        let d = std::env::temp_dir().join(format!("borne-raw-{}", std::process::id()));
        let g = "050000005e040000130b000022050000"; // Xbox Series X over Bluetooth
        controllers(
            "eden",
            &d,
            &d,
            &[PadRef { index: 0, name: "Xbox Series X Controller".to_string(), guid: Some(g.to_string()), rank: 1 }],
            &same,
        )
        .unwrap();
        let t = std::fs::read_to_string(d.join("config/eden/qt-config.ini")).unwrap();
        // Switch Y (west) is the pad's X: raw button 3 on this pad; L is raw button 6.
        assert!(t.contains(&format!("player_0_button_y = \"button:3,guid:{g},port:0,engine:sdl\"")), "{t}");
        assert!(t.contains("player_0_button_l = \"button:6,"));
        assert!(t.contains("player_0_button_dup = \"hat:0,direction:up,"));
        controllers(
            "azahar",
            &d,
            &d,
            &[PadRef { index: 0, name: "Xbox Series X Controller".to_string(), guid: Some(g.to_string()), rank: 1 }],
            &same,
        )
        .unwrap();
        let a = std::fs::read_to_string(d.join("config/azahar-emu/qt-config.ini")).unwrap();
        assert!(a.contains("profiles\\size = 1") && a.contains("api:controller"), "{a}");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn shadps4_gets_the_games_controls() {
        let d = std::env::temp_dir().join(format!("borne-ps4-{}", std::process::id()));
        std::fs::create_dir_all(d.join("input_config")).unwrap();
        crate::paths::write_atomic(d.join("input_config/CUSA00001.ini"), "cross = cross\n").unwrap();
        crate::paths::write_atomic(d.join("input_config/global.ini"), "# mine\n").unwrap();
        let swapped = |b: &str| match b {
            "a" => Some("b"),
            "b" => Some("a"),
            x => crate::controls::BUTTONS.iter().find(|y| y.0 == x).map(|y| y.0),
        };
        let pad = [PadRef { index: 0, name: "Pad".into(), guid: None, rank: 1 }];
        controllers("shadps4", &d, &d, &pad, &swapped).unwrap();
        for f in ["default.ini", "CUSA00001.ini"] {
            let t = std::fs::read_to_string(d.join("input_config").join(f)).unwrap();
            assert!(t.contains("cross = circle\n") && t.contains("circle = cross\n") && t.contains("touchpad_center = back"), "{t}");
        }
        assert_eq!(std::fs::read_to_string(d.join("input_config/global.ini")).unwrap(), "# mine\n");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn every_connected_pad_gets_a_player() {
        let d = std::env::temp_dir().join(format!("borne-mp-{}", std::process::id()));
        let pad = |index: usize, rank: usize| PadRef {
            index,
            name: "Xbox Controller".into(),
            guid: Some("030000005e0400008e02000014010000".into()),
            rank,
        };
        let two = [pad(1, 2), pad(0, 1)];
        // Player 1 swaps A and B for this game; player 2 keeps the pad as it is.
        let swapped = |b: &str| match b {
            "a" => Some("b"),
            "b" => Some("a"),
            x => crate::controls::BUTTONS.iter().find(|y| y.0 == x).map(|y| y.0),
        };
        controllers("rpcs3", &d, &d, &two, &swapped).unwrap();
        let y = std::fs::read_to_string(d.join("input_configs/global/Default.yml")).unwrap();
        assert!(y.contains("Player 1 Input:\n  Handler: SDL\n  Device: Xbox Controller 2") && y.contains("Player 2 Input:"));
        assert!(y.contains("Device: Xbox Controller 1"));
        controllers("dolphin", &d, &d, &two, &swapped).unwrap();
        let g = std::fs::read_to_string(d.join("Config/GCPadNew.ini")).unwrap();
        assert!(g.contains("[GCPad1]\nDevice = SDL/1/Xbox Controller") && g.contains("[GCPad2]\nDevice = SDL/0/Xbox Controller"));
        let w = std::fs::read_to_string(d.join("Config/WiimoteNew.ini")).unwrap();
        assert!(w.contains("[Wiimote2]") && !w.contains("[Wiimote2]\nSource = 0"));
        controllers("pcsx2", &d, &d, &two, &swapped).unwrap();
        let p = std::fs::read_to_string(d.join("PCSX2/inis/PCSX2.ini")).unwrap();
        assert!(p.contains("[Pad2]") && p.contains("Cross = SDL-0/FaceSouth") && p.contains("Cross = SDL-1/FaceEast"));
        controllers("eden", &d, &d, &two, &swapped).unwrap();
        let e = std::fs::read_to_string(d.join("config/eden/qt-config.ini")).unwrap();
        assert!(e.contains("player_1_connected = true") && e.contains("port:1"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn switch_update_and_dlc_folders_are_given_to_the_emulator() {
        let d = std::env::temp_dir().join(format!("borne-switch-content-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let dirs = [PathBuf::from("/games/Zelda"), PathBuf::from("/games/Zelda/update")];
        switch_content("eden", &d, &d, &dirs).unwrap();
        let ini = if cfg!(target_os = "macos") { d.join("config/qt-config.ini") } else { d.join("config/eden/qt-config.ini") };
        let t = std::fs::read_to_string(ini).unwrap();
        assert!(t.contains("[UI]"), "{t}");
        assert!(t.contains("Paths\\external_content_dirs\\1\\path = \"/games/Zelda\""), "{t}");
        assert!(t.contains("Paths\\external_content_dirs\\2\\path = \"/games/Zelda/update\""), "{t}");
        assert!(t.contains("Paths\\external_content_dirs\\size = 2"), "{t}");
        crate::paths::write_atomic(d.join("Config.json"), "{\"res_scale\": 2}").unwrap();
        switch_content("ryubing", &d, &d, &dirs[..1]).unwrap();
        let j: Value = serde_json::from_str(&std::fs::read_to_string(d.join("Config.json")).unwrap()).unwrap();
        assert_eq!(j["autoload_dirs"], json!(["/games/Zelda"]));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn dolphin_learns_the_pads_it_listed() {
        let d = std::env::temp_dir().join(format!("borne-dolphin-seen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("Logs")).unwrap();
        crate::paths::write_atomic(
            d.join("Logs/dolphin.log"),
            "12:00:01:000 ControllerInterface.cpp:333 N[ControllerInterface]: Added device: XInput2/0/Virtual core pointer\n\
             12:00:01:001 ControllerInterface.cpp:333 N[ControllerInterface]: Added device: SDL/0/Some SDL Name\n",
        )
        .unwrap();
        controllers("dolphin", &d, &d, &[PadRef { index: 0, name: "Lone Pad".to_string(), guid: None, rank: 1 }], &same).unwrap();
        let t = std::fs::read_to_string(d.join("Config/GCPadNew.ini")).unwrap();
        assert!(t.contains("`SDL/0/Lone Pad:Button S` | `SDL/0/Some SDL Name:Button S`"), "{t}");
        assert!(!t.contains("XInput2"), "{t}");
        let l = std::fs::read_to_string(d.join("Config/Logger.ini")).unwrap();
        assert!(l.contains("ControllerInterface = True") && l.contains("WriteToFile = True"), "{l}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn dolphin_finds_the_pad_under_any_of_its_names() {
        let d = std::env::temp_dir().join(format!("borne-dolphin-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        crate::pad::set_known(vec![("Steam Pad".into(), "Microsoft X-Box 360 pad 0".into(), (0x28de, 0x11ff))]);
        controllers("dolphin", &d, &d, &[PadRef { index: 0, name: "Steam Pad".to_string(), guid: None, rank: 1 }], &same).unwrap();
        let t = std::fs::read_to_string(d.join("Config/GCPadNew.ini")).unwrap();
        assert!(t.contains("Device = SDL/0/Steam Pad"), "{t}");
        assert!(
            t.contains("`SDL/0/Steam Pad:Button S` | `SDL/0/Microsoft X-Box 360 pad 0:Button S` | `SDL/0/Steam Virtual Gamepad:Button S`"),
            "{t}"
        );
        let w = std::fs::read_to_string(d.join("Config/WiimoteNew.ini")).unwrap();
        assert!(w.contains("`SDL/0/Steam Virtual Gamepad:Right Y+`"), "{w}");
        crate::pad::set_known(vec![]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn controllers_follow_the_games_controls() {
        let d = std::env::temp_dir().join(format!("borne-pad-{}", std::process::id()));
        controllers("dolphin", &d, &d, &[PadRef { index: 0, name: "Xbox Series X Controller".to_string(), guid: None, rank: 1 }], &same)
            .unwrap();
        let t = std::fs::read_to_string(d.join("Config/GCPadNew.ini")).unwrap();
        assert!(t.contains("Device = SDL/0/Xbox Series X Controller") && t.contains("Buttons/A = `Button S`"));
        let w = std::fs::read_to_string(d.join("Config/WiimoteNew.ini")).unwrap();
        assert!(
            w.contains("[Wiimote1]")
                && w.contains("Extension = Nunchuk")
                && w.contains("IR/Up = `Right Y+`")
                && w.contains("[Wiimote2]\nSource = 0")
        );
        // A and B swapped for a game; the second pad chosen.
        let swapped = |b: &str| match b {
            "a" => Some("b"),
            "b" => Some("a"),
            other => same(other),
        };
        controllers("dolphin", &d, &d, &[PadRef { index: 1, name: "Other".to_string(), guid: None, rank: 1 }], &swapped).unwrap();
        let t = std::fs::read_to_string(d.join("Config/GCPadNew.ini")).unwrap();
        assert!(t.contains("Device = SDL/0/Other") && t.contains("Buttons/A = `Button E`"));
        controllers("pcsx2", &d, &d, &[PadRef { index: 0, name: "Pad".to_string(), guid: None, rank: 1 }], &swapped).unwrap();
        let t = std::fs::read_to_string(d.join("PCSX2/inis/PCSX2.ini")).unwrap();
        assert!(t.contains("Cross = SDL-0/FaceEast") && t.contains("Circle = SDL-0/FaceSouth"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_console_sees_the_controller_chosen() {
        let d = std::env::temp_dir().join(format!("borne-device-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let pad = [PadRef { index: 0, name: "Pad".to_string(), guid: Some("030000005e040000e002000000000000".into()), rank: 1 }];
        let wii = |dev: &str| {
            controllers_as("dolphin", &d, &d, &pad, &same, dev, false).unwrap();
            std::fs::read_to_string(d.join("Config/WiimoteNew.ini")).unwrap()
        };
        let w = wii("sideways");
        assert!(w.contains("Extension = None") && w.contains("Options/Sideways Wiimote = True") && w.contains("Buttons/2 = `Button S`"));
        let w = wii("classic");
        assert!(
            w.contains("Extension = Classic")
                && w.contains("Classic/Buttons/A = `Button E`")
                && w.contains("Options/Sideways Wiimote = False")
        );
        let w = wii("");
        assert!(w.contains("Extension = Nunchuk") && w.contains("Options/Sideways Wiimote = False"));
        // Eden: the Joy-Con pair; in hand, the handheld slot gets the controls.
        let qt = |dev: &str| {
            controllers_as("eden", &d, &d, &pad, &same, dev, false).unwrap();
            let p = if cfg!(target_os = "macos") { d.join("config/qt-config.ini") } else { d.join("config/eden/qt-config.ini") };
            std::fs::read_to_string(p).unwrap()
        };
        assert!(qt("dual").contains("player_0_type = 1"));
        let t = qt("handheld");
        assert!(t.contains("player_0_type = 4") && t.contains("player_8_connected = true") && t.contains("player_8_button_a = "));
        assert!(qt("").contains("player_0_type = 0") && qt("").contains("player_8_connected = false"));
        // Ryujinx: the handheld slot instead of Player1.
        crate::paths::write_atomic(
            d.join("Config.json"),
            r#"{"input_config": [{"player_index": "Player1", "controller_type": "ProController"}]}"#,
        )
        .unwrap();
        controllers_as("ryubing", &d, &d, &pad, &same, "handheld", false).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(d.join("Config.json")).unwrap()).unwrap();
        let list = v["input_config"].as_array().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["player_index"], "Handheld");
        assert_eq!(list[0]["controller_type"], "Handheld");
        controllers_as("ryubing", &d, &d, &pad, &same, "dual", false).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(d.join("Config.json")).unwrap()).unwrap();
        let list = v["input_config"].as_array().unwrap();
        assert_eq!(
            (list.len(), list[0]["player_index"].as_str(), list[0]["controller_type"].as_str()),
            (1, Some("Player1"), Some("JoyconPair"))
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn dolphin_values_go_to_its_ini() {
        let d = std::env::temp_dir().join(format!("borne-gs-{}", std::process::id()));
        let mut m = Map::new();
        for (k, v) in [("aspect", "16:9"), ("upscale", "3"), ("fps", "on"), ("smooth", "sharp"), ("integer", "off")] {
            m.insert(k.into(), json!(v));
        }
        apply("dolphin", &d, &d, &m).unwrap();
        let gfx = std::fs::read_to_string(d.join("Config/GFX.ini")).unwrap();
        assert!(gfx.contains("InternalResolution = 3") && gfx.contains("AspectRatio = 1"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn first_run_windows_are_skipped() {
        let d = std::env::temp_dir().join(format!("borne-fr-{}", std::process::id()));
        let m = Map::new();
        apply("pcsx2", &d, &d, &m).unwrap();
        apply("duckstation", &d, &d, &m).unwrap();
        apply("rpcs3", &d, &d, &m).unwrap();
        let p = std::fs::read_to_string(d.join("PCSX2/inis/PCSX2.ini")).unwrap();
        assert!(p.contains("SettingsVersion = 1") && p.contains("SetupWizardIncomplete = false"));
        let ds = std::fs::read_to_string(d.join("data/duckstation/settings.ini")).unwrap();
        assert!(ds.contains("SettingsVersion = 3") && ds.contains("SetupWizardIncomplete = false"));
        let r = std::fs::read_to_string(d.join("GuiConfigs/CurrentSettings.ini")).unwrap();
        assert!(r.contains("infoBoxEnabledWelcome = false"));
        let _ = std::fs::remove_dir_all(d);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod cemu_tests {
    use super::*;

    #[test]
    fn cemu_guid_settings_and_profile() {
        // SDL's CRC-16 (as SDL_crc16) of the name in bytes 2-3, the rest kept.
        let g = sdl3_guid("030000005e0400008e02000014010000", "Microsoft X-Box 360 pad");
        assert_eq!(&g[..4], "0300");
        assert_ne!(&g[4..8], "0000");
        assert_eq!(&g[8..], "5e0400008e02000014010000");
        assert_eq!(sdl3_guid("short", "x"), "short");
        let d = std::env::temp_dir().join(format!("borne-cemu-{}", std::process::id()));
        let data = d.join("cemu/data/Cemu");
        cemu_settings(&data, &[("console_language", "2")]).unwrap();
        cemu_settings(&data, &[("console_language", "1")]).unwrap();
        let cfg = d.join("cemu/config/Cemu");
        let text = std::fs::read_to_string(cfg.join("settings.xml")).unwrap();
        assert!(text.contains("<console_language>1</console_language>") && text.matches("<console_language>").count() == 1, "{text}");
        assert!(text.contains("<check_update>false</check_update>"));
        cemu_controller(&data, 0, 1, &g, "Pad", "").unwrap();
        let x = std::fs::read_to_string(cfg.join("controllerProfiles/controller0.xml")).unwrap();
        assert!(x.contains("<type>Wii U GamePad</type>") && x.contains(&format!("<uuid>0_{g}</uuid>")));
        assert!(x.contains("<entry><mapping>1</mapping><button>1</button></entry>"), "A on the east button");
        let _ = std::fs::remove_dir_all(d);
    }
}
