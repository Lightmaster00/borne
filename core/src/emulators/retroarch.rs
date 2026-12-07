use crate::state::Shared;
use std::path::{Path, PathBuf};

/// RetroArch's whole configuration for Borne (given with --config, so the user's own is never
/// read): fullscreen, no menu, no messages, no hotkeys, the profile's saves and states, Borne's
/// cores and BIOS folders. Written before each game from Borne's settings.
pub(crate) fn retroarch_config(app: &Shared, profile: &str, system: &str, cheats: Vec<(String, String)>) -> Result<PathBuf, String> {
    let base = app.paths.profiles().join(profile);
    let saves = base.join("saves").join(system);
    let states = base.join("states").join(system);
    for d in [&saves, &states] {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let q = |p: &Path| p.to_string_lossy().replace('"', "");
    let mut lines: Vec<(String, String)> = vec![
        ("video_fullscreen".into(), "true".into()),
        ("video_windowed_fullscreen".into(), "true".into()),
        ("libretro_directory".into(), q(&crate::emuinstall::cores_dir(app))),
        ("system_directory".into(), q(&crate::systemfiles::bios_dir(app))),
        ("savefile_directory".into(), q(&saves)),
        ("savestate_directory".into(), q(&states)),
        ("sort_savefiles_enable".into(), "false".into()),
        ("sort_savestates_enable".into(), "false".into()),
        ("config_save_on_exit".into(), "false".into()),
        ("pause_nonactive".into(), "false".into()),
        // No RetroArch interface: no menu, no on-screen messages, no hotkeys but Escape pressed
        // twice on the keyboard; on the pad, Borne's own quit chord asks first (pad.rs).
        ("menu_enable_widgets".into(), "false".into()),
        ("video_font_enable".into(), "false".into()),
        ("notification_show_autoconfig".into(), "false".into()),
        ("notification_show_cheats_applied".into(), "false".into()),
        ("notification_show_config_override_load".into(), "false".into()),
        ("notification_show_remap_load".into(), "false".into()),
        ("notification_show_fast_forward".into(), "false".into()),
        ("notification_show_patch_applied".into(), "false".into()),
        ("notification_show_refresh_rate".into(), "false".into()),
        ("notification_show_set_initial_disk".into(), "false".into()),
        ("notification_show_save_state".into(), "false".into()),
        ("notification_show_screenshot".into(), "false".into()),
        ("menu_show_load_content_animation".into(), "false".into()),
        ("input_menu_toggle_gamepad_combo".into(), "0".into()),
        ("input_quit_gamepad_combo".into(), "0".into()),
        ("input_menu_toggle".into(), "nul".into()),
        ("input_exit_emulator".into(), "escape".into()),
        ("input_enable_hotkey".into(), "nul".into()),
        ("input_hotkey_block_delay".into(), "0".into()),
        ("quit_press_twice".into(), "true".into()),
        ("confirm_quit".into(), "false".into()),
        ("input_autodetect_enable".into(), "true".into()),
        ("auto_overrides_enable".into(), "false".into()),
        ("auto_remaps_enable".into(), "false".into()),
        ("game_specific_options".into(), "false".into()),
        ("network_cmd_enable".into(), "false".into()),
        ("check_firmware_before_loading".into(), "true".into()),
        // Errors in the output, so that a game that does not load closes RetroArch (fails).
        ("log_verbosity".into(), "true".into()),
        ("frontend_log_level".into(), "3".into()),
        ("libretro_log_level".into(), "3".into()),
    ];
    // Linux: the pads' profiles where RetroArch looks for them (an extracted RetroArch has none
    // of its own): one per connected pad, from SDL_GameControllerDB, and those it ships.
    if cfg!(target_os = "linux") {
        if let Ok(dir) = retroarch_autoconfig(app, &base) {
            lines.push(("joypad_autoconfig_dir".into(), q(&dir)));
            lines.push(("input_joypad_driver".into(), "udev".into()));
        }
    }
    // Per-console and per-game settings chosen in Borne come on top (see game_settings).
    for (k, v) in crate::emulators::extra_retroarch(app, system).into_iter().chain(cheats) {
        lines.retain(|(key, _)| key != &k);
        lines.push((k, v));
    }
    let text: String = lines.iter().map(|(k, v)| format!("{k} = \"{v}\"\n")).collect();
    let path = base.join("retroarch.cfg");
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}

/// RetroArch's profile of a pad (udev driver) from its SDL mapping: each RetroPad control on the
/// pad's raw button, axis or hat. None when SDL_GameControllerDB does not know the pad.
pub fn retroarch_pad_profile(name: &str, guid: &str, vendor: u16, product: u16) -> Option<String> {
    use crate::sdldb::{bind, Bind};
    bind(guid, "a")?;
    let mut out = format!(
        "input_driver = \"udev\"\ninput_device = \"{}\"\ninput_vendor_id = \"{vendor}\"\ninput_product_id = \"{product}\"\n",
        name.replace('"', "")
    );
    let hat = |m: u32| match m {
        1 => "up",
        2 => "right",
        4 => "down",
        _ => "left",
    };
    // (RetroArch's control, SDL's) — RetroArch's B is the bottom face button, as SDL's A.
    let pairs = [
        ("b", "a"),
        ("a", "b"),
        ("y", "x"),
        ("x", "y"),
        ("select", "back"),
        ("start", "start"),
        ("up", "dpup"),
        ("down", "dpdown"),
        ("left", "dpleft"),
        ("right", "dpright"),
        ("l", "leftshoulder"),
        ("r", "rightshoulder"),
        ("l2", "lefttrigger"),
        ("r2", "righttrigger"),
        ("l3", "leftstick"),
        ("r3", "rightstick"),
    ];
    for (ra, sdl) in pairs {
        match bind(guid, sdl) {
            Some(Bind::Button(n)) => out.push_str(&format!("input_{ra}_btn = \"{n}\"\n")),
            Some(Bind::Hat { index, mask }) => out.push_str(&format!("input_{ra}_btn = \"h{index}{}\"\n", hat(mask))),
            Some(Bind::Axis { index, positive }) => {
                out.push_str(&format!("input_{ra}_axis = \"{}{index}\"\n", if positive { '+' } else { '-' }))
            }
            None => {}
        }
    }
    for (ra, sdl) in [("l_x", "leftx"), ("l_y", "lefty"), ("r_x", "rightx"), ("r_y", "righty")] {
        if let Some(Bind::Axis { index, .. }) = bind(guid, sdl) {
            out.push_str(&format!("input_{ra}_plus_axis = \"+{index}\"\ninput_{ra}_minus_axis = \"-{index}\"\n"));
        }
    }
    Some(out)
}

/// The folder of RetroArch's pad profiles: those RetroArch ships (copied once), then one per
/// connected pad.
fn retroarch_autoconfig(app: &Shared, base: &Path) -> Result<PathBuf, String> {
    let dir = base.join("autoconfig");
    let udev = dir.join("udev");
    std::fs::create_dir_all(&udev).map_err(|e| e.to_string())?;
    if !dir.join(".shipped").exists() {
        let mut stack = vec![(crate::emuinstall::program_dir(app, "retroarch"), 0)];
        while let Some((d, depth)) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if !p.is_dir() {
                    continue;
                }
                if e.file_name() == "autoconfig" && p.join("udev").is_dir() {
                    for f in std::fs::read_dir(p.join("udev")).into_iter().flatten().flatten() {
                        let _ = std::fs::copy(f.path(), udev.join(f.file_name()));
                    }
                } else if depth < 6 {
                    stack.push((p, depth + 1));
                }
            }
        }
        let _ = std::fs::write(dir.join(".shipped"), "");
    }
    let s = app.pads.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for (i, name) in s.pads.iter().enumerate() {
        let (Some(guid), Some((v, p))) = (s.guids.get(i), s.ids.get(i)) else { continue };
        if let Some(text) = retroarch_pad_profile(name, guid, *v, *p) {
            let file: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
            std::fs::write(udev.join(format!("borne-{file}.cfg")), text).map_err(|e| e.to_string())?;
        }
    }
    Ok(dir)
}

/// Settings for RetroArch set in Borne (none yet beyond the defaults above).
pub fn extra_retroarch(_app: &Shared, _system: &str) -> Vec<(String, String)> {
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retroarch_profile_of_a_pad_from_sdl() {
        if cfg!(target_os = "macos") {
            return;
        }
        // Xbox Series X over Bluetooth (SDL_GameControllerDB): X on button 3, triggers on axes.
        let t = retroarch_pad_profile("Xbox Wireless Controller", "050000005e040000130b000022050000", 0x045e, 0x0b13).unwrap();
        assert!(t.contains("input_device = \"Xbox Wireless Controller\""), "{t}");
        assert!(t.contains("input_vendor_id = \"1118\""));
        assert!(t.contains("input_b_btn = \"0\""), "RetroArch's B is SDL's A (bottom)");
        assert!(t.contains("input_y_btn = \"3\""), "{t}");
        assert!(t.contains("input_up_btn = \"h0up\""), "{t}");
        assert!(t.contains("input_r2_axis = \"+4\""), "{t}");
        assert!(t.contains("input_l_x_plus_axis = \"+0\""));
        assert!(retroarch_pad_profile("?", "0300000000000000ffff000000000000", 0, 0).is_none());
    }
}
