//! The players' pads in the standalone emulators: one player per pad, the multitap, the Switch's
//! slots, shadPS4's and RPCS3's files, Dolphin's pad names.

use super::*;

/// The controller of a standalone emulator, written before each game so that every emulator plays
/// on the gamepad without being set up: player 1 on the chosen pad (`index`, `pad`, `guid` as SDL
/// sees it), each console button on the pad button of the same place, as the game's controls say
/// (`src`: which pad button gives each pad-space button, None when none does; see controls.rs).
/// A connected pad given to a player: its number for SDL (controls::sdl_numbers), its name, its SDL GUID, and its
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
/// multitap in port 1 (`multitap`, controls::multitap: PCSX2 and DuckStation), players 1 to 4 on
/// it.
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
    if program == "vita3k" {
        for path in if players.is_empty() { vec![] } else { vita_configs(data, userdir).to_vec() } {
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let new = vita_controls(&text, src);
            if new != text {
                crate::paths::write_atomic(&path, new).map_err(|e| e.to_string())?;
            }
        }
        return Ok(());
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
                cemu_controller(
                    data,
                    slot,
                    p.rank.max(1),
                    g,
                    &p.name,
                    if slot == 0 { device } else { "" },
                    if slot == 0 { src } else { &same },
                )?;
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
        // The Switch in hand is one player's; the Wii's players all hold the same controller (four
        // Wii Remotes held sideways in New Super Mario Bros.).
        let dev = if slot == 0 || program == "dolphin" { device } else { "" };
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
    // The GameCube's four ports: a controller for each player (6, Dolphin's number for it), nothing
    // in the others. Dolphin's own default plugs the first alone: a second player had no pad.
    if program == "dolphin" && !players.is_empty() {
        let ports: Vec<(String, &str)> = (0..4).map(|n| (format!("SIDevice{n}"), if n < players.len() { "6" } else { "0" })).collect();
        let v: Vec<(&str, &str, &str)> = ports.iter().map(|(k, x)| ("Core", k.as_str(), *x)).collect();
        crate::emulators::ini_set(&userdir.join("Config/Dolphin.ini"), &v)?;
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
pub(super) fn pad_section(slot: usize, multitap: bool) -> usize {
    match (multitap, slot) {
        (true, 0) => 0,
        (true, s @ 1..=3) => s + 1,
        _ => slot,
    }
}

/// PCSX2's and DuckStation's ports: the multitap in port 1 or none, and every pad section no
/// player has set to no controller (an earlier game's players would stay plugged in).
pub(super) fn playstation_ports(program: &str, data: &Path, count: usize, multitap: bool) -> Result<(), String> {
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
pub(super) fn yuzu_config(program: &str, data: &Path, userdir: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        data.join("config/qt-config.ini")
    } else {
        userdir.join("config").join(program).join("qt-config.ini")
    }
}

/// The Switch emulators' player slots from `count` on (eight in all), disconnected: Eden and
/// Citron's `player_N_connected`, Ryujinx's entries for those players in its Config.json.
pub(super) fn switch_disconnect(program: &str, data: &Path, userdir: &Path, count: usize) -> Result<(), String> {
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
pub(super) fn shadps4_controls(data: &Path, src: &dyn Fn(&str) -> Option<&'static str>) -> Result<(), String> {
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

/// Vita3K's `controller-binds` (config.yml): for each button of a standard pad, by SDL's numbers,
/// the pad button that gives it; its triggers are written -4 and -5. Settings it has not made yet,
/// or in another form, are left alone.
pub(super) fn vita_controls(text: &str, src: &dyn Fn(&str) -> Option<&'static str>) -> String {
    let n = |b: &str| match b {
        "a" => 0,
        "b" => 1,
        "x" => 2,
        "y" => 3,
        "select" => 4,
        "start" => 6,
        "l" => 9,
        "r" => 10,
        "l2" => -4,
        _ => -5,
    };
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let Some(at) = lines.iter().position(|l| l.trim_end() == "controller-binds:") else { return text.to_string() };
    let count = lines[at + 1..].iter().take_while(|l| l.trim_start().starts_with("- ")).count();
    if count < 15 {
        return text.to_string();
    }
    for logical in ["a", "b", "x", "y", "select", "start", "l", "r"] {
        // A button given by none keeps its own: Vita3K has no number for "none" that every
        // version takes.
        let Some(pad) = src(logical) else { continue };
        let line = &mut lines[at + 1 + n(logical) as usize];
        let indent = line.len() - line.trim_start().len();
        *line = format!("{}- {}", " ".repeat(indent), n(pad));
    }
    lines.join("\n") + if text.ends_with('\n') { "\n" } else { "" }
}

/// Where Vita3K keeps its settings: macOS, then Linux's per-profile folder.
pub(super) fn vita_configs(data: &Path, userdir: &Path) -> [PathBuf; 3] {
    [data.join("config.yml"), data.with_file_name("config.yml"), userdir.join("config/Vita3K/config.yml")]
}

/// RPCS3's settings of one player (`Player N Input`), every control written: one left out stays
/// unbound (RPCS3's defaults are empty). Names from rpcs3/Input/sdl_pad_handler.cpp; pads are
/// numbered per name ("Xbox Controller 2" for the second of that name).
pub(super) fn rpcs3_player(slot: usize, p: &PadRef, src: &dyn Fn(&str) -> Option<&'static str>) -> String {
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

/// Dolphin binds a pad by its name, and its SDL may name it otherwise than Borne (the system's
/// name, SDL's own for a known pad, Steam's virtual pad): every binding names each of the pad's
/// possible names ("`SDL/0/Name:Button S` | `SDL/0/Other:Button S`"), so the pad works whichever
/// name Dolphin sees.
pub(super) fn dolphin_any_name(pairs: Vec<(String, String)>, index: usize, pad: &str, seen: &[String]) -> Vec<(String, String)> {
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

/// How a Wii Remote is pointed (controls.rs): the stick that does it (the other one is the
/// Nunchuk's); a pointer that stays where it is left, or one that follows the stick and goes back
/// to the middle with it; a wider reach, for the games whose edges it does not touch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pointer {
    pub left: bool,
    pub follow: bool,
    pub wide: bool,
}

/// Each player's pointer and Nunchuk stick in Dolphin's settings. A controller that does not
/// point (sideways, Classic) gets none: the one of the game before would stay on its sticks.
pub fn wii_pointer(userdir: &Path, players: &[PadRef], device: &str, p: Pointer) -> Result<(), String> {
    let points = !matches!(device, "sideways" | "classic");
    let (aim, walk) = if p.left { ("Left", "Right") } else { ("Right", "Left") };
    let axes = [("Up", "Y+"), ("Down", "Y-"), ("Left", "X-"), ("Right", "X+")];
    for (slot, x) in players.iter().take(4).enumerate() {
        let on = |c: String| if points { format!("`{c}`") } else { String::new() };
        let mut v: Vec<(String, String)> = vec![];
        for (name, axis) in axes {
            v.push((format!("IR/{name}"), on(format!("{aim} {axis}"))));
            if !matches!(device, "remote" | "sideways" | "classic") {
                v.push((format!("Nunchuk/Stick/{name}"), format!("`{walk} {axis}`")));
            }
        }
        // Left where it is, the pointer needs a way back to the middle: a press on its stick. And
        // a stick never rests exactly at zero: without a dead zone it would drift.
        v.push(("IR/Recenter".into(), if p.follow { String::new() } else { on(format!("Thumb {}", &aim[..1])) }));
        let seen = if slot == 0 && players.len() == 1 { dolphin_seen_pads(userdir) } else { vec![] };
        let mut v = dolphin_any_name(v, x.rank.max(1) - 1, &x.name, &seen);
        let fixed = [
            ("Relative Input", if p.follow { "False" } else { "True" }),
            ("Dead Zone", if p.follow { "0." } else { "12." }),
            // Dolphin takes a stick's travel for a square: a real one, round, stopped short of the
            // corners of the screen (at seven tenths of the way). One radius all around, a little
            // under the full travel, which a used stick no longer gives.
            ("Calibration", "95.00"),
            ("Total Yaw", if p.wide { "35." } else { "25." }),
            ("Total Pitch", if p.wide { "28." } else { "20." }),
        ];
        v.extend(fixed.map(|(k, x)| (format!("IR/{k}"), x.to_string())));
        let section = format!("Wiimote{}", slot + 1);
        let v: Vec<(&str, &str, &str)> = v.iter().map(|(k, x)| (section.as_str(), k.as_str(), x.as_str())).collect();
        crate::emulators::ini_set(&userdir.join("Config/WiimoteNew.ini"), &v)?;
    }
    Ok(())
}

/// The pads Dolphin found when it last ran ("Added device: SDL/0/Name" in its log, which Borne
/// turns on), as Dolphin names them.
pub(super) fn dolphin_seen_pads(userdir: &Path) -> Vec<String> {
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

/// Dolphin's log of the pads it finds and of the Wii's system memory, read by the next game
/// (`dolphin_seen_pads`) and kept in the diagnostic report.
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
