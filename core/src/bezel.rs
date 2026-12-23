//! Console bezels: a decorative frame filling the black bars of 4:3 games on a wide screen, drawn
//! for Borne (one per console, in `ui/consoles/<console>/`, at 1920×1080 and 3840×2160), shown by
//! RetroArch alone — its `input_overlay` is written before each game. The standalone emulators have
//! no reliable equivalent: they are out of scope.
//!
//! The frame is off by itself when the screen is 4:3 (no bars to fill), when a full-screen CRT
//! shader is chosen, or when the picture is stretched or forced wide — the frame would then cover
//! part of it.

use crate::state::Shared;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// Console slugs that share one console's frame (a name RomM gives the same machine).
const ALIASES: &[(&str, &str)] = &[
    ("famicom", "nes"),
    ("fds", "nes"),
    ("sfam", "snes"),
    ("megadrive", "genesis"),
    ("genesis-slash-megadrive", "genesis"),
    ("segacd", "genesis"),
    ("sega32", "genesis"),
    ("tg16", "pc-engine"),
    ("turbografx16--1", "pc-engine"),
    ("neogeoaes", "neogeo"),
    ("neogeomvs", "neogeo"),
    ("neo-geo-cd", "neogeo"),
    ("ngpc", "ngp"),
    ("neo-geo-pocket", "ngp"),
    ("neo-geo-pocket-color", "ngp"),
    ("wonderswan-color", "wonderswan"),
    ("msx2", "msx"),
];

/// Whether a console's slug is one a file name can carry: it comes from the RomM server, and only
/// lower-case letters, digits and dashes ever name a console — nothing like `../`.
fn plain_slug(slug: &str) -> bool {
    !slug.is_empty() && slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The console whose frame a slug gets.
pub fn family(slug: &str) -> &str {
    ALIASES.iter().find(|(a, _)| *a == slug).map(|(_, f)| *f).unwrap_or(slug)
}

/// The screen's shape as the interface reported it (`POST /api/v1/display`), when it did.
pub fn screen(app: &Shared) -> Option<(u32, u32)> {
    let w = app.db.setting("screen.w")?.parse().ok()?;
    let h = app.db.setting("screen.h")?.parse().ok()?;
    Some((w, h))
}

/// Whether a game gets its console's frame: chosen on (the game, its console, all games), no
/// full-screen CRT shader, the picture staying in 4:3 (never stretched nor forced wide — the frame
/// would cover it), and a screen with bars to fill (not 4:3; an unknown shape assumes a wide one).
pub fn enabled(display: &Map<String, Value>, screen: Option<(u32, u32)>, crt: bool) -> bool {
    if display.get("bezel").and_then(Value::as_str) != Some("on") || crt {
        return false;
    }
    match display.get("aspect").and_then(Value::as_str) {
        Some("stretch") | Some("16:9") => return false,
        _ => {}
    }
    match screen {
        // A 4:3 screen fills with the picture: nothing to frame.
        Some((w, h)) if h > 0 => {
            let r = w as f64 / h as f64;
            !(1.25..=1.45).contains(&r)
        }
        _ => true,
    }
}

/// The console's frame picture — the 4K one on a screen that asks for it — when Borne ships one.
pub fn image(app: &Shared, slug: &str, screen: Option<(u32, u32)>) -> Option<PathBuf> {
    if !plain_slug(slug) {
        return None;
    }
    let dir = app.ui.join("consoles").join(family(slug));
    let big = matches!(screen, Some((_, h)) if h >= 2160);
    for name in [if big { "bezel-4k.png" } else { "bezel.png" }, "bezel.png", "bezel-4k.png"] {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// The RetroArch overlay file pointing at the picture, written in the profile's folder.
pub fn write_overlay(app: &Shared, profile: &str, slug: &str, image: &Path) -> Result<PathBuf, String> {
    if !plain_slug(slug) {
        return Err("no frame for this console".into());
    }
    let dir = app.paths.profiles().join(profile).join("overlays");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{}.cfg", family(slug)));
    crate::paths::write_atomic(&path, overlay_cfg(image)).map_err(|_| format!("{} is not writable", path.display()))?;
    Ok(path)
}

/// The overlay file's contents: one full-screen overlay over the picture.
fn overlay_cfg(image: &Path) -> String {
    let q = image.to_string_lossy().replace('"', "");
    // Quoted, as RetroArch writes its own: a path with a space stays whole.
    format!("overlays = 1\noverlay0_overlay = \"{q}\"\noverlay0_full_screen = true\noverlay0_descs = 0\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn display(bezel: &str, aspect: &str) -> Map<String, Value> {
        json!({ "bezel": bezel, "aspect": aspect }).as_object().unwrap().clone()
    }

    #[test]
    fn the_frame_follows_its_rules() {
        // Chosen on a wide screen with the picture in 4:3 (or its own shape): shown.
        assert!(enabled(&display("on", "auto"), Some((1920, 1080)), false));
        assert!(enabled(&display("on", "4:3"), Some((1920, 1080)), false));
        // Off by itself: not chosen, a CRT shader, a stretched or forced-wide picture…
        assert!(!enabled(&display("off", "auto"), Some((1920, 1080)), false));
        assert!(!enabled(&display("on", "auto"), Some((1920, 1080)), true));
        assert!(!enabled(&display("on", "stretch"), Some((1920, 1080)), false));
        assert!(!enabled(&display("on", "16:9"), Some((1920, 1080)), false));
        // …and a 4:3 screen, which has no bars to fill. An unknown shape assumes a wide one.
        assert!(!enabled(&display("on", "auto"), Some((1024, 768)), false));
        assert!(!enabled(&display("on", "auto"), Some((1280, 960)), false));
        assert!(enabled(&display("on", "auto"), None, false));
    }

    #[test]
    fn aliases_of_a_console_share_its_frame() {
        assert_eq!(family("famicom"), "nes");
        assert_eq!(family("fds"), "nes");
        assert_eq!(family("megadrive"), "genesis");
        assert_eq!(family("tg16"), "pc-engine");
        assert_eq!(family("neogeoaes"), "neogeo");
        assert_eq!(family("wonderswan-color"), "wonderswan");
        assert_eq!(family("msx2"), "msx");
        // A console of its own keeps its name.
        assert_eq!(family("snes"), "snes");
        assert_eq!(family("psx"), "psx");
    }

    #[test]
    fn a_slug_never_leaves_the_frames_folder() {
        assert!(plain_slug("nes") && plain_slug("pc-engine") && plain_slug("turbografx16--1"));
        assert!(!plain_slug("../../etc") && !plain_slug("nes/x") && !plain_slug("") && !plain_slug("NES"));
        let dir = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(dir.path(), crate::pad::PadState::default());
        assert!(image(&app, "../..", None).is_none());
        assert!(write_overlay(&app, "p1", "../../x", Path::new("/a b/bezel.png")).is_err());
        // A path with a space is written whole.
        assert!(overlay_cfg(Path::new("/a b/bezel.png")).contains("overlay0_overlay = \"/a b/bezel.png\""));
    }

    #[test]
    fn the_overlay_file_points_at_the_picture() {
        let cfg = overlay_cfg(Path::new("/tmp/borne/ui/consoles/nes/bezel.png"));
        assert_eq!(
            cfg,
            "overlays = 1\noverlay0_overlay = \"/tmp/borne/ui/consoles/nes/bezel.png\"\noverlay0_full_screen = true\noverlay0_descs = 0\n"
        );
    }

    #[test]
    fn the_picture_is_found_for_the_console_and_its_aliases() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(dir.path(), crate::pad::PadState::default());
        std::fs::create_dir_all(app.ui.join("consoles").join("nes")).unwrap();
        std::fs::write(app.ui.join("consoles").join("nes").join("bezel.png"), b"x").unwrap();
        let found = image(&app, "famicom", Some((1920, 1080))).expect("the NES frame");
        assert!(found.ends_with("consoles/nes/bezel.png"));
        // A console without a picture gets no frame (never an error).
        assert!(image(&app, "psx", Some((1920, 1080))).is_none());
    }

    #[test]
    fn the_overlay_is_written_in_the_profile() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(dir.path(), crate::pad::PadState::default());
        std::fs::create_dir_all(app.ui.join("consoles").join("snes")).unwrap();
        let img = app.ui.join("consoles").join("snes").join("bezel.png");
        std::fs::write(&img, b"x").unwrap();
        let cfg = write_overlay(&app, "p1", "sfam", &img).unwrap();
        assert!(cfg.ends_with("profiles/p1/overlays/snes.cfg"));
        let text = std::fs::read_to_string(&cfg).unwrap();
        assert!(text.contains(&img.to_string_lossy().replace('"', "")));
    }
}
