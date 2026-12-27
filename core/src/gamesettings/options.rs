//! Emulator options of one game (overclock, widescreen, renderer…): what each emulator offers,
//! chosen per game, written before it starts.

use super::*;

pub const EMU_OPTIONS: &[(&str, &str, &[&str], &str)] = &[
    ("retroarch", "rewind", &["off", "on"], "off"),
    ("retroarch", "runahead", &["off", "1", "2"], "off"),
    ("dolphin", "widescreen", &["off", "on"], "off"),
    ("dolphin", "overclock", &["off", "150", "200"], "off"),
    // Off, as Dolphin itself now has it on a computer: faster, but some games freeze with it.
    ("dolphin", "threads", &["off", "on"], "off"),
    ("dolphin", "shaders", &["wait", "stand-in", "skip"], "wait"),
    ("dolphin", "fastdisc", &["off", "on"], "off"),
    ("pcsx2", "widescreen", &["off", "on"], "off"),
    ("pcsx2", "renderer", &["auto", "software"], "auto"),
    ("pcsx2", "threads", &["off", "on"], "off"),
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

pub(super) fn emu_key(group: &str, program: &str, key: &str) -> String {
    format!("emuopt.{group}.{program}.{key}")
}

pub(super) fn emu_own(app: &Shared, group: &str, program: &str, key: &str, values: &[&str]) -> Option<String> {
    app.db.setting(&emu_key(group, program, key)).filter(|v| values.contains(&v.as_str()))
}

/// The value a game gets when it has none of its own: the emulator's for all games, else Borne's.
pub(super) fn emu_inherited(app: &Shared, program: &str, key: &str, values: &[&str], default: &str) -> String {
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
    json!({ "program": program, "options": list, "own": own_view(app, program, group) })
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
            // Dolphin's own numbers: 0 waits for each new effect, 2 draws it with a slower general
            // one meanwhile, 3 leaves it out until it is ready.
            let shaders = match s(m, "shaders") {
                "stand-in" => "2",
                "skip" => "3",
                _ => "0",
            };
            ini(
                &userdir.join("Config/GFX.ini"),
                &[
                    ("Settings", "wideScreenHack", if on("widescreen") { "True" } else { "False" }),
                    ("Settings", "ShaderCompilationMode", shaders),
                ],
            )?;
            ini(
                &userdir.join("Config/Dolphin.ini"),
                &[
                    ("Core", "OverclockEnable", if matches!(oc, "150" | "200") { "True" } else { "False" }),
                    ("Core", "Overclock", ratio),
                    ("Core", "CPUThread", if on("threads") { "True" } else { "False" }),
                    ("Core", "FastDiscSpeed", if on("fastdisc") { "True" } else { "False" }),
                ],
            )
        }
        "pcsx2" => ini(
            &data.join("PCSX2/inis/PCSX2.ini"),
            &[
                ("EmuCore", "EnableWideScreenPatches", if on("widescreen") { "true" } else { "false" }),
                ("EmuCore/GS", "Renderer", if s(m, "renderer") == "software" { "13" } else { "-1" }),
                ("EmuCore/Speedhacks", "vuThread", if on("threads") { "true" } else { "false" }),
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
        "shadps4" => {
            shadps4_settings(data, &[("neo_mode", json!(on("pro"))), ("notification_popup_disabled", json!(s(m, "trophies") == "off"))])
        }
        _ => Ok(()),
    }
}
