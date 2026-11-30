//! One player's pad in each standalone emulator's own settings (Dolphin, PCSX2, DuckStation, Eden,
//! Citron, Azahar, Ryujinx).

use super::*;

/// One player's pad (`slot`, 0 for player 1) in a standalone emulator's settings.
#[allow(clippy::too_many_arguments)]
pub(super) fn player(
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
                    // The Classic Controller's buttons by place, as Nintendo's (its a on the
                    // right).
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
pub(super) fn dotnet_guid(sdl: &str) -> Option<String> {
    if sdl.len() != 32 || !sdl.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let b: Vec<u8> = (0..16).map(|i| u8::from_str_radix(&sdl[2 * i..2 * i + 2], 16).unwrap()).collect();
    let h = |r: &[u8]| r.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let rev = |r: &[u8]| h(&r.iter().rev().cloned().collect::<Vec<u8>>());
    Some(format!("{}-{}-{}-{}-{}", rev(&b[0..4]), rev(&b[4..6]), rev(&b[6..8]), h(&b[8..10]), h(&b[10..16])))
}
