//! Display settings chosen in Borne, for all games and per game, and written into each
//! emulator's Borne-owned configuration before the game starts: the user never opens an emulator
//! to change them.
//!
//! - aspect: auto (the game's own), 4:3, 16:9, stretch
//! - upscale: 1–4 × the console's resolution (3D consoles: Dolphin, PCSX2, DuckStation, RPCS3)
//! - smooth: sharp pixels, smoothed, or an old CRT television look (2D consoles, RetroArch)
//! - integer: whole-number scaling, no uneven pixels (RetroArch)
//! - fps: show the frame rate
//! - bezel: a decorative console frame around 4:3 games on a wide screen (RetroArch only)
//!
//! A game's own value replaces its console's, which replaces the one for all games; "default"
//! removes a game's or a console's own value.

use crate::state::Shared;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

mod cemu;
mod language;
mod options;
mod ownlines;
mod pads;
mod player;
mod speed;
#[cfg(test)]
mod tests;

pub use cemu::*;
pub use language::*;
pub use options::*;
pub use ownlines::*;
pub use pads::*;
use player::*;
pub use speed::*;

pub const KEYS: [(&str, &[&str], &str); 6] = [
    ("aspect", &["auto", "4:3", "16:9", "stretch"], "auto"),
    // "auto": what this machine's graphics card can take (`upscale_for`).
    ("upscale", &["auto", "1", "2", "3", "4"], "auto"),
    ("smooth", &["sharp", "smooth", "crt"], "sharp"),
    ("integer", &["off", "on"], "off"),
    ("fps", &["off", "on"], "off"),
    ("bezel", &["off", "on"], "off"),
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

/// The resolution "auto" stands for, on this machine and for this console: twice the console's own,
/// or its own when the graphics card would not follow (a mini PC's, for a GameCube game; one that
/// is only good, for a Switch, PS3 or Xbox 360 game, already drawn in high definition). A card whose name is
/// not known is trusted.
pub fn upscale_for(console: &str, hw: &crate::hardware::Hardware) -> &'static str {
    let enough = match console {
        "switch" | "switch-2" | "ps3" | "xbox360" => 4,
        "ps2" | "ngc" | "wii" | "3ds" | "n3ds" => 2,
        "psx" | "ps" => 1,
        _ => 2,
    };
    match crate::perf::gpu_class(&hw.gpu, hw.vram_mb) {
        Some(c) if c < enough => "1",
        _ => "2",
    }
}

/// The values a game starts with: "auto" replaced by what it stands for here.
pub fn in_effect(app: &Shared, console: &str, group: &str) -> Map<String, Value> {
    let mut m = resolve(app, console, group);
    if s(&m, "upscale") == "auto" {
        m.insert("upscale".into(), json!(upscale_for(console, &crate::consoles::hardware(app))));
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
        // What "auto" stands for (none for all consoles at once: it differs).
        "auto": if console.is_empty() { Value::Null } else { json!({ "upscale": upscale_for(console, &crate::consoles::hardware(app)) }) },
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

/// shadPS4's general settings, by their names in config.json, which it reads since 0.16; made when
/// missing: it would stop on a question about the older config.toml, still written for the
/// versions before.
fn shadps4_settings(data: &Path, values: &[(&str, Value)]) -> Result<(), String> {
    for (key, v) in values {
        let old = match *key {
            "console_language" => ("Settings", "consoleLanguage"),
            "neo_mode" => ("General", "isPS4Pro"),
            "notification_popup_disabled" => ("General", "isTrophyPopupDisabled"),
            _ => continue,
        };
        crate::emulators::ini_set(&data.join("config.toml"), &[(old.0, old.1, &v.to_string())])?;
    }
    let path = data.join("config.json");
    let mut all = match std::fs::read_to_string(&path) {
        // Not readable as it is: shadPS4's to deal with.
        Ok(t) => match serde_json::from_str::<Value>(&t) {
            Ok(v) if v.is_object() => v,
            _ => return Ok(()),
        },
        Err(_) => json!({}),
    };
    if !all["General"].is_object() {
        all["General"] = json!({});
    }
    for (key, v) in values {
        all["General"][*key] = v.clone();
    }
    crate::paths::write_atomic(&path, serde_json::to_string_pretty(&all).unwrap_or_default()).map_err(|e| e.to_string())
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
                    // Quitting is asked by Borne alone: never (2). "confirmClose" was its name once
                    // and is not read any more: Eden asked "Are you sure you want to close Eden?".
                    ("UI", "confirmStop\\default", "false"),
                    ("UI", "confirmStop", "2"),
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
        // Azahar asks "Would you like to exit now?": Borne has asked already.
        "azahar" => ini(
            &if cfg!(target_os = "macos") { data.join("config/qt-config.ini") } else { userdir.join("config/azahar-emu/qt-config.ini") },
            &[("UI", "confirmClose\\default", "false"), ("UI", "confirmClose", "false")],
        ),
        _ => Ok(()),
    }
}

//
// The system language of the emulated console, set before each game so that a game carrying
// several languages starts in the one chosen (library::play_language). Each console numbers its
// languages its own way; a language it does not have leaves English.

//
// Settings of the emulator itself, chosen for one game (a widescreen hack, docked mode, rewind…):
// (program, key, values, default). Written before every game of that program, the default when
// the game has none, so one game's choice never leaks into the next.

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
