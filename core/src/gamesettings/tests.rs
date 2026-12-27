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
    assert_eq!(default_of("upscale"), Some("auto"));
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

/// Borne asks before quitting; Eden and Azahar must not ask again (their own settings' names).
#[test]
fn quitting_is_asked_once() {
    let d = std::env::temp_dir().join(format!("borne-quit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for (program, folder, line) in [("eden", "eden", "confirmStop = 2"), ("azahar", "azahar-emu", "confirmClose = false")] {
        let ini =
            if cfg!(target_os = "macos") { d.join("config/qt-config.ini") } else { d.join("config").join(folder).join("qt-config.ini") };
        // As the emulator leaves it: its default, asking.
        let key = line.split(' ').next().unwrap();
        std::fs::create_dir_all(ini.parent().unwrap()).unwrap();
        std::fs::write(&ini, format!("[UI]\n{key}\\default=true\n{key}=0\n")).unwrap();
        apply(program, &d, &d, &Default::default()).unwrap();
        let t = std::fs::read_to_string(&ini).unwrap();
        assert!(t.contains(line) && t.contains(&format!("{key}\\default = false")), "{t}");
        assert_eq!(t.matches(&format!("{key}\\default")).count(), 1, "{t}");
    }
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
    let ep = if cfg!(target_os = "macos") { d.join("config/qt-config.ini") } else { d.join("config/eden/qt-config.ini") };
    let e = std::fs::read_to_string(ep).unwrap();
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
fn dolphin_plugs_a_gamecube_controller_for_each_player() {
    let d = tempfile::tempdir().unwrap();
    let pad = |i: usize| PadRef { index: i, name: "Pad".to_string(), guid: None, rank: i + 1 };
    let same = |b: &str| crate::controls::BUTTONS.iter().find(|x| x.0 == b).map(|x| x.0);
    let ports = || {
        let t = std::fs::read_to_string(d.path().join("Config/Dolphin.ini")).unwrap();
        (0..4)
            .map(|n| t.lines().find_map(|l| l.strip_prefix(&format!("SIDevice{n}"))).unwrap().trim_matches([' ', '=']).to_string())
            .collect::<Vec<_>>()
            .join("")
    };
    controllers("dolphin", d.path(), d.path(), &[pad(0), pad(1), pad(2)], &same).unwrap();
    assert_eq!(ports(), "6660");
    // Alone again: the others are unplugged.
    controllers("dolphin", d.path(), d.path(), &[pad(0)], &same).unwrap();
    assert_eq!(ports(), "6000");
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
    assert!(w.contains("`SDL/0/Steam Virtual Gamepad:Back`"), "{w}");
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
            && w.contains("Extension = Nunchuk")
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
        w.contains("Extension = Classic") && w.contains("Classic/Buttons/A = `Button E`") && w.contains("Options/Sideways Wiimote = False")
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

/// PCSX2 reads every line of a button ("Cross = …" twice is two bindings): one left from before,
/// the player's own in PCSX2, kept its button whatever was chosen in Borne.
#[test]
fn ps2_buttons_chosen_replace_every_older_binding() {
    let d = std::env::temp_dir().join(format!("borne-ps2-twice-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let ini = d.join("PCSX2/inis/PCSX2.ini");
    std::fs::create_dir_all(ini.parent().unwrap()).unwrap();
    std::fs::write(
        &ini,
        "[Pad1]\nType = DualShock2\nCross = Keyboard/K\nCross = SDL-0/FaceSouth\nCircle = Keyboard/L\nCircle = SDL-0/FaceEast\n\n\
         [GameList]\nRecursivePaths = /a\nRecursivePaths = /b\n\n[Pad2]\nCross = SDL-1/FaceSouth\n",
    )
    .unwrap();
    let pad = [PadRef { index: 0, name: "Pad".into(), guid: None, rank: 1 }];
    controllers("pcsx2", &d, &d, &pad, &swapped).unwrap();
    let t = std::fs::read_to_string(&ini).unwrap();
    let one = &t[..t.find("[GameList]").unwrap()];
    assert_eq!(one.matches("Cross = ").count(), 1, "{t}");
    assert!(one.contains("Cross = SDL-0/FaceEast\n") && one.contains("Circle = SDL-0/FaceSouth\n"), "{t}");
    assert_eq!(t.matches("RecursivePaths").count(), 2, "what Borne does not set is kept: {t}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn cemu_gets_the_games_controls() {
    let d = std::env::temp_dir().join(format!("borne-cemu-src-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let data = d.join("cemu/data/Cemu");
    let pad = [PadRef { index: 0, name: "Pad".into(), guid: Some("030000005e0400008e02000014010000".into()), rank: 1 }];
    let read = || std::fs::read_to_string(cemu_config(&data).join("controllerProfiles/controller0.xml")).unwrap();
    let entry = |m: u32, b: u32| format!("<mapping>{m}</mapping><button>{b}</button>");
    controllers("cemu", &data, &d, &pad, &same).unwrap();
    assert!(read().contains(&entry(1, 1)) && read().contains(&entry(2, 0)) && read().contains(&entry(7, 42)));
    controllers("cemu", &data, &d, &pad, &swapped).unwrap();
    assert!(read().contains(&entry(1, 0)) && read().contains(&entry(2, 1)), "{}", read());
    let _ = std::fs::remove_dir_all(&d);
}

/// Vita3K keeps one number per button of a standard pad, in its own settings.
#[test]
fn vita3k_gets_the_games_controls() {
    let text = "pref-path: x\ncontroller-binds:\n  - 0\n  - 1\n  - 2\n  - 3\n  - 4\n  - 5\n  - 6\n  - 7\n  - 8\n  - 9\n  - 10\n  - 11\n  - 12\n  - 13\n  - 14\nlog-level: 0\n";
    assert_eq!(vita_controls(text, &same), text);
    let t = vita_controls(text, &swapped);
    assert!(t.starts_with("pref-path: x\ncontroller-binds:\n  - 1\n  - 0\n  - 2\n") && t.ends_with("  - 14\nlog-level: 0\n"), "{t}");
    // Settings not made yet, or in a form not known: left alone.
    assert_eq!(vita_controls("controller-binds: []\n", &swapped), "controller-binds: []\n");
}

fn swapped(b: &str) -> Option<&'static str> {
    match b {
        "a" => Some("b"),
        "b" => Some("a"),
        x => same(x),
    }
}

#[test]
fn the_wii_pointer_reaches_the_corners_and_stays_where_it_is_left() {
    let d = tempfile::tempdir().unwrap();
    let pad = |i: usize| PadRef { index: i, name: "Pad".to_string(), guid: None, rank: i + 1 };
    let ini = |players: &[PadRef], dev: &str, p: Pointer| {
        controllers_as("dolphin", d.path(), d.path(), players, &same, dev, false).unwrap();
        wii_pointer(d.path(), players, dev, p).unwrap();
    };
    let read = |s: &str, k: &str| crate::emulators::ini_get(&d.path().join("Config/WiimoteNew.ini"), s, k).unwrap_or_default();
    ini(&[pad(0)], "nunchuk", Pointer::default());
    assert_eq!(read("Wiimote1", "IR/Up"), "`Right Y+`");
    assert_eq!(read("Wiimote1", "IR/Recenter"), "`Thumb R`");
    assert_eq!(read("Wiimote1", "IR/Relative Input"), "True");
    assert_eq!(read("Wiimote1", "IR/Calibration"), "95.00");
    assert_eq!(read("Wiimote1", "Nunchuk/Stick/Left"), "`Left X-`");
    // On the left stick, following it, further: the Nunchuk goes to the other stick.
    ini(&[pad(0)], "nunchuk", Pointer { left: true, follow: true, wide: true });
    assert_eq!(read("Wiimote1", "IR/Up"), "`Left Y+`");
    assert_eq!(read("Wiimote1", "IR/Recenter"), "");
    assert_eq!(read("Wiimote1", "IR/Relative Input"), "False");
    assert_eq!(read("Wiimote1", "IR/Total Yaw"), "35.");
    assert_eq!(read("Wiimote1", "Nunchuk/Stick/Left"), "`Right X-`");
    // Held sideways: no pointer left from the game before, and every player holds it so.
    ini(&[pad(0), pad(1)], "sideways", Pointer::default());
    assert_eq!(read("Wiimote1", "IR/Up"), "");
    assert_eq!(read("Wiimote2", "Options/Sideways Wiimote"), "True");
    assert_eq!(read("Wiimote2", "Extension"), "None");
}

#[test]
fn dolphin_and_pcsx2_get_the_speed_options() {
    let d = tempfile::tempdir().unwrap();
    let get = |f: &str, s: &str, k: &str| crate::emulators::ini_get(&d.path().join(f), s, k).unwrap_or_default();
    let m = |v: Value| v.as_object().unwrap().clone();
    emu_apply("dolphin", d.path(), d.path(), &m(json!({"threads": "on", "shaders": "stand-in", "fastdisc": "on", "overclock": "off"})))
        .unwrap();
    assert_eq!(get("Config/Dolphin.ini", "Core", "CPUThread"), "True");
    assert_eq!(get("Config/Dolphin.ini", "Core", "FastDiscSpeed"), "True");
    assert_eq!(get("Config/GFX.ini", "Settings", "ShaderCompilationMode"), "2");
    emu_apply("dolphin", d.path(), d.path(), &m(json!({}))).unwrap();
    assert_eq!(get("Config/Dolphin.ini", "Core", "CPUThread"), "False");
    assert_eq!(get("Config/Dolphin.ini", "Core", "OverclockEnable"), "False");
    emu_apply("pcsx2", d.path(), d.path(), &m(json!({"threads": "on"}))).unwrap();
    assert_eq!(get("PCSX2/inis/PCSX2.ini", "EmuCore/Speedhacks", "vuThread"), "true");
}
