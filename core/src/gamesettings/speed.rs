//! "Speed first", for a game that slows down here: one choice that lowers its resolution and turns
//! on what its emulator has for speed, for this game only. What the player had chosen before is
//! noted, and comes back with it off.

use super::*;

/// What makes a program faster: (a picture setting, or one of its options; key; value).
fn preset(program: &str, threads: usize) -> Vec<(bool, &'static str, &'static str)> {
    let mut v = match program {
        "dolphin" => vec![(true, "upscale", "1"), (false, "overclock", "off")],
        "pcsx2" | "rpcs3" | "xenia" => vec![(true, "upscale", "1")],
        "duckstation" => vec![(true, "upscale", "1"), (false, "pgxp", "off")],
        "eden" | "citron" | "ryubing" => vec![(true, "upscale", "1"), (false, "docked", "off")],
        "shadps4" => vec![(false, "pro", "off")],
        "retroarch" => vec![(false, "rewind", "off"), (false, "runahead", "off")],
        _ => vec![],
    };
    if program == "rpcs3" {
        v.push((false, "colorbuffers", "off"));
    }
    // A second and a third core at work: slower on a processor that has only two.
    if matches!(program, "dolphin" | "pcsx2") && threads >= 4 {
        v.push((false, "threads", "on"));
    }
    v
}

fn noted(group: &str, program: &str) -> String {
    format!("speed.{group}.{program}")
}

/// Whether the choice is on for a game; None: there is nothing to gain, it is not offered.
pub fn speed(app: &Shared, program: &str, console: &str, group: &str) -> Option<bool> {
    if app.db.setting(&noted(group, program)).is_some_and(|n| !n.is_empty()) {
        return Some(true);
    }
    let (picture, options) = (in_effect(app, console, group), emu_options(app, program, group));
    let gain = preset(program, crate::consoles::hardware(app).threads)
        .iter()
        .any(|(p, k, v)| (if *p { &picture } else { &options }).get(*k).is_some_and(|now| now != v));
    gain.then_some(false)
}

/// Turns it on, or off: what the game had of its own is back.
pub fn speed_set(app: &Shared, program: &str, console: &str, group: &str, on: bool) -> Result<(), String> {
    let key = noted(group, program);
    let before = app.db.setting(&key).filter(|n| !n.is_empty());
    if on == before.is_some() {
        return Ok(());
    }
    let put = |picture: bool, k: &str, v: &str| match picture {
        true => set(app, Scope::Game(group), k, v),
        false => emu_set(app, program, group, k, v),
    };
    let Some(before) = before else {
        speed(app, program, console, group).ok_or("nothing to make faster in this emulator's settings")?;
        let list = preset(program, crate::consoles::hardware(app).threads);
        let had: Vec<(bool, &str, String)> = list
            .iter()
            .map(|(picture, k, _)| {
                let v = match picture {
                    true => own(app, &Scope::Game(group), k),
                    false => app.db.setting(&emu_key(group, program, k)).filter(|v| !v.is_empty()),
                };
                (*picture, *k, v.unwrap_or_else(|| "default".into()))
            })
            .collect();
        app.db.set_setting(&key, &json!(had).to_string());
        return list.iter().try_for_each(|(p, k, v)| put(*p, k, v));
    };
    let had: Vec<(bool, String, String)> = serde_json::from_str(&before).unwrap_or_default();
    app.db.set_setting(&key, "");
    had.iter().try_for_each(|(p, k, v)| put(*p, k, v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_first_gives_back_what_was_chosen() {
        let d = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(d.path(), Default::default());
        set(&app, Scope::Game("g"), "upscale", "3").unwrap();
        emu_set(&app, "dolphin", "g", "overclock", "150").unwrap();
        assert_eq!(speed(&app, "dolphin", "wii", "g"), Some(false));
        speed_set(&app, "dolphin", "wii", "g", true).unwrap();
        speed_set(&app, "dolphin", "wii", "g", true).unwrap();
        assert_eq!(speed(&app, "dolphin", "wii", "g"), Some(true));
        let now = |k: &str| emu_options(&app, "dolphin", "g")[k].clone();
        assert_eq!((in_effect(&app, "wii", "g")["upscale"].clone(), now("overclock")), (json!("1"), json!("off")));
        // Another game is not touched.
        assert_ne!(speed(&app, "dolphin", "wii", "other"), Some(true));
        speed_set(&app, "dolphin", "wii", "g", false).unwrap();
        assert_eq!((resolve(&app, "wii", "g")["upscale"].clone(), now("overclock")), (json!("3"), json!("150")));
        assert_eq!(now("threads"), "off");
        // Nothing to gain, nothing offered.
        assert_eq!(speed(&app, "melonds", "nds", "g"), None);
        assert!(speed_set(&app, "melonds", "nds", "g", true).is_err());
    }

    #[test]
    fn every_setting_of_a_preset_exists() {
        for p in ["dolphin", "pcsx2", "rpcs3", "xenia", "duckstation", "eden", "citron", "ryubing", "shadps4", "retroarch"] {
            for (picture, k, v) in preset(p, 8) {
                let there = if picture { valid(k, v) } else { EMU_OPTIONS.iter().any(|o| o.0 == p && o.1 == k && o.2.contains(&v)) };
                assert!(there, "{p}: {k} = {v}");
            }
        }
    }

    #[test]
    fn the_resolution_follows_the_graphics_card() {
        let hw = |gpu: &str| crate::hardware::Hardware { gpu: gpu.into(), ..Default::default() };
        for (gpu, console, want) in [
            ("AMD Radeon RX 6650 XT", "switch", "2"),
            ("AMD Radeon RX 6650 XT", "wii", "2"),
            ("Apple M2", "switch", "1"),
            ("Apple M2", "ps2", "2"),
            ("llvmpipe", "wii", "1"),
            ("A card nobody knows", "wii", "2"),
        ] {
            assert_eq!(upscale_for(console, &hw(gpu)), want, "{gpu}, {console}");
        }
    }
}
