//! Starting a game: the file to give, the emulator's command and configuration (RetroArch's
//! own), the game waiting for its download, an emulator's own window.

use super::*;

/// The game's file on this device: downloaded, else linked through the virtual mount.
pub(super) fn game_file(app: &Shared, g: &GameRow) -> Result<PathBuf, String> {
    if g.local_state == "local" {
        if let Some(m) = &g.local_main {
            let p = PathBuf::from(m);
            // Downloaded compressed by an earlier Borne: downloaded again, now extracted.
            // Once only: an archive that is still there after the download again (several files,
            // extraction not needed) is given as it is rather than downloaded in a loop.
            let again = format!("redownloaded.{}", g.rom_id);
            if p.is_file()
                && crate::downloads::extractable(&p)
                && !crate::downloads::keeps_archive(&g.platform_slug, &p)
                && app.db.setting(&again).is_none()
            {
                app.db.set_setting(&again, "1");
                crate::downloads::delete_local(app, g.rom_id)?;
                return Err(crate::stream::COMPRESSED.into());
            }
            if p.is_file() {
                return Ok(p);
            }
        }
        return Err("the downloaded copy is missing: download the game again".into());
    }
    if g.linked {
        let path = crate::stream::link(app, g.rom_id)?;
        readable(&path)?;
        return Ok(path);
    }
    Err("download the game or play it from the network first".into())
}

/// A link to `rom` with the extension the program takes, when it does not take the file's own
/// (see `rename_ext`); None when the file can be given as it is.
pub(super) fn renamed_rom(app: &Shared, p: &Program, rom: &Path) -> Result<Option<PathBuf>, String> {
    let ext = rom.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let Some(to) = p.rename_ext.get(&ext) else { return Ok(None) };
    let dir = app.paths.mount().with_file_name("links").join(&p.id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let link = dir.join(rom.with_extension(to).file_name().unwrap_or_default());
    let _ = std::fs::remove_file(&link);
    crate::sys::link_or_copy(rom, &link).map_err(|e| format!("could not prepare the game file: {e}"))?;
    Ok(Some(link))
}

/// Checks that a game played from the network can be read before the emulator starts: its first
/// bytes come through the mount from RomM, within a time limit.
pub(super) fn readable(path: &Path) -> Result<(), String> {
    let p = path.to_path_buf();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let r = (|| {
            let mut f = std::fs::File::open(&p)?;
            let mut buf = [0u8; 16];
            std::io::Read::read(&mut f, &mut buf)
        })();
        let _ = tx.send(r);
    });
    match rx.recv_timeout(Duration::from_secs(30)) {
        Ok(Ok(n)) if n > 0 => Ok(()),
        Ok(Ok(_)) => Err("the game's file on RomM is empty".into()),
        Ok(Err(e)) => Err(format!("the game's file cannot be read from RomM ({e})")),
        Err(_) => Err("RomM does not answer: the game cannot be played from the network now".into()),
    }
}

/// The folders a game's files are in, for an emulator in a sandbox: its own, that of the file it
/// links to, and for a playlist its discs' (Borne keeps some playlists apart from the discs).
fn game_dirs(rom: &Path) -> Vec<PathBuf> {
    let mut files = vec![rom.to_path_buf()];
    files.extend(rom.canonicalize());
    if rom.extension().is_some_and(|e| e.eq_ignore_ascii_case("m3u")) {
        files.extend(crate::discs::read_playlist(rom));
    }
    let mut out: Vec<PathBuf> = vec![];
    for dir in files.iter().filter_map(|f| f.parent()) {
        if !out.iter().any(|d| d == dir) {
            out.push(dir.to_path_buf());
        }
    }
    out
}

/// The command that starts `rom` with the chosen engine.
#[allow(clippy::too_many_arguments)]
pub(super) fn command(
    resume: bool,
    app: &Shared,
    p: &Program,
    e: &Engine,
    found: &Found,
    system: &str,
    rom: &Path,
    lang: &str,
    rom_id: i64,
) -> Result<Command, String> {
    let core = match &e.core {
        Some(c) => {
            let path = crate::emuinstall::core_path(app, c);
            if !path.is_file() {
                return Err(format!("the {} core is missing", e.name));
            }
            Some(path)
        }
        None => None,
    };
    let profile = app.active_profile().map(|p| p.id).unwrap_or_else(|| "default".into());
    let group = app.db.game(rom_id).map(|g| g.group_key).unwrap_or_default();
    let display = crate::gamesettings::in_effect(app, system, &group);
    let mut options = crate::gamesettings::emu_options(app, &p.id, &group);
    // A Switch game shown the handheld console runs undocked: docked, the handheld controller is
    // not connected and the game waits for one.
    if matches!(p.id.as_str(), "eden" | "citron" | "ryubing") && crate::controls::device(app, &group) == "handheld" {
        options.insert("docked".into(), serde_json::json!("off"));
    }
    // The console's language: the game's choice, else the interface's when the version has it.
    let language = {
        let chosen = app.active_profile().and_then(|pr| app.db.game_prefs(&pr.id).get(&group).and_then(|x| x.1.clone()));
        let ui = app.db.setting("ui.lang").filter(|l| !l.is_empty()).unwrap_or_else(|| "en".into());
        app.db.game(rom_id).map(|g| crate::library::play_language(&g, chosen.as_deref(), &ui)).unwrap_or(ui)
    };
    let config = if p.id == "retroarch" {
        let mut cheats = crate::cheats::retroarch_settings(app, rom_id, &e.name, rom);
        let crt = crate::emuinstall::crt_shader(app);
        // The console's frame around the picture, when chosen and the screen has bars to fill
        // (bezel.rs: off by itself on a 4:3 screen, under a CRT shader or a stretched picture).
        let screen = crate::bezel::screen(app);
        if crate::bezel::enabled(&display, screen, crt.is_some()) {
            if let Some(img) = crate::bezel::image(app, system, screen) {
                match crate::bezel::write_overlay(app, &profile, system, &img) {
                    Ok(cfg) => cheats.push(("input_overlay".into(), cfg.to_string_lossy().into_owned())),
                    Err(e) => app.db.log("play", &format!("the console's frame could not be written: {e}")),
                }
            }
        }
        cheats.extend(crate::gamesettings::retroarch(&display, crt.as_deref()));
        cheats.extend(crate::gamesettings::emu_retroarch(&options));
        cheats.extend(crate::gamesettings::retroarch_language(&language));
        let remaps = app.paths.profiles().join(&profile).join("remaps");
        cheats.extend(crate::controls::retroarch(app, &group, &remaps, e.core.as_deref().unwrap_or(""), &e.name, rom, &language));
        // Where the player left off: written when the game ends (with its picture), loaded only
        // when asked (Continue on the game's page, see play_from).
        cheats.push(("savestate_auto_save".into(), "true".into()));
        cheats.push(("savestate_auto_load".into(), resume.to_string()));
        cheats.push(("savestate_thumbnail_enable".into(), "true".into()));
        Some(retroarch_config(app, &profile, system, cheats)?)
    } else {
        None
    };
    let userdir = app.paths.profiles().join(&profile).join(&p.id);
    std::fs::create_dir_all(&userdir).map_err(|e| e.to_string())?;
    // The lines of the player's own (developer mode): those of the last game put back first, this
    // one's written last, over Borne's settings.
    let mut own = crate::gamesettings::own_lines(app, &p.id, &group);
    if let Err(e) = crate::gamesettings::own_restore(&p.id, &data_dir(app, &profile, &p.id), &userdir) {
        app.db.log("developer", &format!("{}: the last game's own lines could not be put back ({e})", p.id));
        own.clear();
    }
    crate::gamesettings::apply(&p.id, &data_dir(app, &profile, &p.id), &userdir, &display)?;
    crate::gamesettings::emu_apply(&p.id, &data_dir(app, &profile, &p.id), &userdir, &options)?;
    crate::gamesettings::language_apply(&p.id, &data_dir(app, &profile, &p.id), &userdir, &language)?;
    app.db.log("play", &format!("game {rom_id} played in {language}"));
    if system == "switch" {
        // The game's update and DLC, wherever they are: beside it, in its folders, or stored by
        // RomM as games of their own in its group. The base game is what starts; the emulator
        // reads the others from these folders without installing them.
        let dirs = switch_content_dirs(app, rom_id, rom);
        if !dirs.is_empty() {
            app.db.log("play", &format!("update and DLC read from {} folder(s)", dirs.len()));
        }
        crate::gamesettings::switch_content(&p.id, &data_dir(app, &profile, &p.id), &userdir, &dirs)?;
    }
    if p.id == "melonds" {
        if let Err(e) = crate::cheats::melonds_settings(app, rom_id, &data_dir(app, &profile, &p.id), rom) {
            app.db.log("cheats", &format!("melonDS: {e}"));
        }
    }
    // PCSX2: the chosen cheats from the .pnach given for the game, and its language if it is locked.
    if p.id == "pcsx2" {
        if let Some(g) = app.db.game(rom_id) {
            if let Err(e) = crate::cheats::ps2_settings(app, rom_id, &data_dir(app, &profile, &p.id), rom, &g.group_key, &language) {
                app.db.log("cheats", &format!("PCSX2: {e}"));
            }
        }
    }
    // Switch emulators: the chosen cheats in their mod folder.
    if matches!(p.id.as_str(), "eden" | "citron" | "ryubing") {
        if let Err(e) = crate::cheats::switch_settings(app, rom_id, &p.id, &data_dir(app, &profile, &p.id), rom) {
            app.db.log("cheats", &format!("{}: {e}", p.name));
        }
    }
    // Dolphin: the cheats chosen in Borne, from Dolphin's own code list.
    if p.id == "dolphin" {
        if let Err(e) = crate::cheats::dolphin_settings(app, rom_id, &userdir, rom) {
            app.db.log("cheats", &format!("Dolphin: {e}"));
        }
    }
    // Each game its own memory card, so its saves can follow it on RomM.
    if p.id == "dolphin" {
        let card = crate::savesync::dolphin_card(app, &profile, rom);
        let _ = std::fs::create_dir_all(card.parent().unwrap());
        ini_set(&userdir.join("Config/Dolphin.ini"), &[("Core", "SlotA", "1"), ("Core", "MemcardAPath", &card.to_string_lossy())])?;
    }
    if p.id == "pcsx2" {
        let name = format!("{}.ps2", rom.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
        let data = data_dir(app, &profile, &p.id);
        let _ = std::fs::create_dir_all(data.join("PCSX2/memcards"));
        ini_set(&data.join("PCSX2/inis/PCSX2.ini"), &[("MemoryCards", "Slot1_Enable", "true"), ("MemoryCards", "Slot1_Filename", &name)])?;
    }
    if p.id == "duckstation" {
        ini_set(
            &data_dir(app, &profile, &p.id).join("data/duckstation/settings.ini"),
            &[("MemoryCards", "Card1Type", "PerGameFileTitle")],
        )?;
    }
    let players = crate::controls::players(app, &group);
    // Which pad each player has, in the log (the diagnostic report shows it).
    let hidden = crate::pad::steam_hidden();
    app.db.log(
        "pads",
        &format!(
            "{}: {}{}",
            p.id,
            if players.is_empty() {
                "no pad".to_string()
            } else {
                players
                    .iter()
                    .enumerate()
                    .map(|(n, x)| format!("P{} {} #{} {}", n + 1, x.name, x.index, x.guid.as_deref().unwrap_or("?")))
                    .collect::<Vec<_>>()
                    .join(", ")
            },
            if hidden.is_empty() { String::new() } else { format!(" (Steam hides {} pad(s) from games)", hidden.len()) }
        ),
    );
    let sources = crate::controls::sources(app, &group);
    let src = |logical: &str| sources.iter().find(|(l, _)| *l == logical).and_then(|(_, p)| *p);
    // Cemu reads pads with SDL 3, whose GUIDs also carry the CRC of the pad's system name.
    let players: Vec<crate::gamesettings::PadRef> = if p.id == "cemu" {
        let st = app.pads.lock().unwrap_or_else(|e| e.into_inner()).clone();
        players
            .into_iter()
            .map(|mut x| {
                if let Some(g) = x.guid.clone() {
                    let i = (0..st.pads.len()).find(|i| st.pads[*i] == x.name && st.guids.get(*i) == Some(&g));
                    if let Some(os) = i.and_then(|i| st.os_names.get(i)) {
                        x.guid = Some(crate::gamesettings::sdl3_guid(&g, os));
                    }
                }
                x
            })
            .collect()
    } else {
        players
    };
    let device = crate::controls::device(app, &group);
    let multitap = matches!(crate::controls::multitap(app, &group, players.len()), Some("psx" | "ps2"));
    crate::gamesettings::controllers_as(&p.id, &data_dir(app, &profile, &p.id), &userdir, &players, &src, &device, multitap)?;
    if p.id == "dolphin" && system == "wii" {
        crate::gamesettings::wii_pointer(&userdir, &players, &device, crate::controls::pointer(app, &group))?;
    }
    if !own.is_empty() {
        crate::gamesettings::own_apply(&p.id, &data_dir(app, &profile, &p.id), &userdir, &own)?;
        app.db.log("developer", &format!("{}: {} line(s) of your own", p.id, own.len()));
    }
    let _ = lang;
    let lang_dolphin = if system == "ngc" { dolphin_language(&language).unwrap_or("") } else { "" };
    let lang_wii = if system == "wii" { wii_language(&language) } else { "" };
    let renamed = renamed_rom(app, p, rom)?;
    let rom = renamed.as_deref().unwrap_or(rom);
    let mut args: Vec<String> = vec![];
    // Vita3K installs a .vpk and starts it; once installed, the game starts by its title ID
    // (no second installation).
    // A game dumped as a folder (sce_sys/param.sfo, eboot.bin…) is given as that folder: Vita3K
    // installs a folder as it does a .vpk, not one of its files.
    let vita_dir = if p.id == "vita3k" { vita_content(rom) } else { None };
    let rom = vita_dir.as_deref().unwrap_or(rom);
    let vita = if p.id == "vita3k" { vita_installed(&data_dir(app, &profile, &p.id), rom) } else { None };
    for a in &p.args {
        // Cemu on macOS: no fullscreen at start (see gamesettings::cemu_settings's caller).
        if cfg!(target_os = "macos") && p.id == "cemu" && a == "-f" {
            continue;
        }
        if a == "{rom}" {
            if let Some(tid) = &vita {
                args.extend(["-r".to_string(), tid.clone()]);
                continue;
            }
        }
        let v = a
            .replace("{rom}", &rom.to_string_lossy())
            .replace("{core}", &core.as_ref().map(|c| c.to_string_lossy().into_owned()).unwrap_or_default())
            .replace("{config}", &config.as_ref().map(|c| c.to_string_lossy().into_owned()).unwrap_or_default())
            .replace("{userdir}", &userdir.to_string_lossy())
            .replace("{data}", &data_dir(app, &profile, &p.id).to_string_lossy())
            .replace("{lang_dolphin}", lang_dolphin)
            .replace("{lang_wii}", lang_wii)
            .replace(
                "{upscale3}",
                &display.get("upscale").and_then(|v| v.as_str()).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1).min(3).to_string(),
            );
        // An option left without its value (no language chosen…) goes with its flag.
        if v.ends_with('=') || v.is_empty() {
            if args.last().map(|l| l.starts_with('-')).unwrap_or(false) {
                args.pop();
            }
            continue;
        }
        args.push(v);
    }
    // A game's own emulator options given as flags go before the game; in developer mode, the
    // player's own arguments for the emulator, and RetroArch's settings of their own.
    let mut extra = crate::gamesettings::emu_args(&p.id, &options);
    if p.id == "retroarch" {
        // A netplay session: RetroArch hosts on its port (the inviter's side) or joins the tunnel
        // at a local one (the acceptor's), armed by netplay.rs before the start.
        extra.extend(crate::netplay::take_launch(rom_id));
        if let Some(user) = crate::devmode::retroarch_append(app, &crate::gamesettings::own_retroarch(&own)) {
            extra.extend(["--appendconfig".to_string(), user.to_string_lossy().into_owned()]);
        }
    }
    extra.extend(crate::devmode::extra_args(app, &p.id));
    // An emulator of one's own given no {rom}: the game last.
    if crate::devmode::own_program(&p.id).is_some() && !p.args.iter().any(|a| a.contains("{rom}")) {
        args.push(rom.to_string_lossy().into_owned());
    }
    if !extra.is_empty() {
        let at = args.len().saturating_sub(1);
        args.splice(at..at, extra);
    }
    let mut cmd = match found {
        Found::Program(exe) => {
            let mut c = Command::new(exe);
            c.args(&args);
            c
        }
        Found::Flatpak(id) => {
            // One of this emulator's sandboxes left from before (killing `flatpak run` does not
            // end its sandbox): ended, so that no old game plays on behind the new one.
            flatpak_kill(id);
            let mut c = Command::new("flatpak");
            c.arg("run");
            // The sandbox ends with the `flatpak run` Borne started and stops.
            c.arg("--die-with-parent");
            // The sandbox sees the game's folders and Borne's per-profile folders, nothing more.
            for dir in game_dirs(rom) {
                c.arg(format!("--filesystem={}:ro", dir.to_string_lossy()));
            }
            c.arg(format!("--filesystem={}", app.paths.profiles().to_string_lossy()));
            c.arg(id).args(&args);
            c
        }
    };
    // AppImages extracted by Borne find their own libraries this way.
    cmd.env("APPIMAGE_EXTRACT_AND_RUN", "1");
    // Linux: the pads as the kernel gives them (evdev), as Borne sees them, rather than SDL's own
    // drivers (HIDAPI) that name a Switch Pro or a DualSense pad differently: the pad Borne set up
    // is the one the emulator finds (same SDL GUID). Unless the user asked otherwise.
    if cfg!(target_os = "linux") && std::env::var_os("SDL_JOYSTICK_HIDAPI").is_none() {
        cmd.env("SDL_JOYSTICK_HIDAPI", "0");
    }
    // Under Steam, SDL shows Steam's virtual pad only when it can read Steam's note about it (a
    // file in /tmp), which a Flatpak's sandbox cannot: the emulator then saw no pad at all (the
    // real ones hidden by Steam). The virtual pad is shown whatever.
    if std::env::var_os("SteamVirtualGamepadInfo").is_some() || std::env::var_os("SDL_GAMECONTROLLER_IGNORE_DEVICES").is_some() {
        cmd.env("SDL_GAMECONTROLLER_ALLOW_STEAM_VIRTUAL_GAMEPAD", "1");
        // The note itself, where a sandbox can read it too (its /tmp is its own), and neutral.
        cmd.env_remove("SteamVirtualGamepadInfo");
        let note = std::env::var_os("SteamVirtualGamepadInfo").and_then(|f| std::fs::read_to_string(f).ok());
        if let Some(note) = note {
            let to = app.paths.profiles().join("steam-virtual-gamepads.txt");
            if crate::paths::write_atomic(&to, neutral_note(&note)).is_ok() {
                cmd.env("SteamVirtualGamepadInfo", &to);
            }
        }
    }
    // Linux: the emulator as an X11 client (Xwayland on a Wayland desktop), where Borne catches
    // Escape before it (quitkey.rs). Under gamescope they already are.
    if cfg!(target_os = "linux") && std::env::var_os("DISPLAY").is_some() {
        cmd.env_remove("WAYLAND_DISPLAY");
        for var in ["QT_QPA_PLATFORM", "SDL_VIDEODRIVER", "GDK_BACKEND"] {
            if std::env::var(var).map(|v| v.to_lowercase().contains("wayland")).unwrap_or(false) {
                cmd.env_remove(var);
            }
        }
    }
    cmd.envs(xdg_env(app, &profile, &p.id));
    // BIOS, keys and firmware where this emulator reads them.
    let exe = match found {
        Found::Program(x) => Some(x.as_path()),
        Found::Flatpak(_) => None,
    };
    crate::systemfiles::prepare(app, system, &p.id, &data_dir(app, &profile, &p.id), exe, &xdg_env(app, &profile, &p.id))?;
    // The PlayStation 2 keeps its language beside its BIOS.
    if p.id == "pcsx2" {
        let regions = app.db.game(rom_id).and_then(|g| g.regions).unwrap_or_default();
        crate::ps2::console(app, &data_dir(app, &profile, &p.id), &regions, &language)?;
    }
    Ok(cmd)
}

/// A game on this device played with RetroArch: (console, core, file).
pub fn retroarch_game(app: &Shared, rom_id: i64) -> Option<(String, String, PathBuf)> {
    let g = app.db.game(rom_id)?;
    let e = chosen_for_game(app, &g.platform_slug, &g.group_key).filter(|e| e.program == "retroarch")?;
    let rom = game_file(app, &g).ok()?;
    Some((g.platform_slug, e.core?, rom))
}

/// The game's save states on this device (RetroArch's, the game played with it): newest first,
/// [{name, slot: "auto" | number, modified (s), picture}]. Where the player left off is "auto".
pub fn states(app: &Shared, rom_id: i64) -> Vec<Value> {
    let Some(g) = app.db.game(rom_id) else { return vec![] };
    let Some(e) = chosen_for_game(app, &g.platform_slug, &g.group_key) else { return vec![] };
    if e.program != "retroarch" {
        return vec![];
    }
    let Ok(rom) = game_file(app, &g) else { return vec![] };
    let profile = app.active_profile().map(|p| p.id).unwrap_or_else(|| "default".into());
    let prefix = format!("{}.state", crate::savesync::stem(&rom));
    let mut out: Vec<(u64, Value)> = crate::savesync::retroarch_states(app, &profile, &g.platform_slug, &rom)
        .into_iter()
        .filter_map(|f| {
            let name = f.file_name()?.to_string_lossy().into_owned();
            let slot = match name.strip_prefix(&prefix)? {
                ".auto" => json!("auto"),
                "" => json!(0),
                n => json!(n.parse::<u32>().ok()?),
            };
            let modified = f.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
            let picture = Path::new(&format!("{}.png", f.display())).is_file();
            // Where it was left off, when that is not here (null: here; "": a device RomM does not name).
            let device = crate::savesync::left_on(app, &profile, rom_id, &name, modified as i64);
            Some((modified, json!({ "name": name, "slot": slot, "modified": modified, "picture": picture, "device": device })))
        })
        .collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.0));
    out.into_iter().map(|(_, v)| v).collect()
}

/// A save state's picture, when the state is this game's (`states`).
pub fn state_picture(app: &Shared, rom_id: i64, name: &str) -> Option<PathBuf> {
    states(app, rom_id).iter().find(|s| s["name"] == name && s["picture"] == true)?;
    let g = app.db.game(rom_id)?;
    let rom = game_file(app, &g).ok()?;
    let profile = app.active_profile().map(|p| p.id).unwrap_or_else(|| "default".into());
    crate::savesync::retroarch_states(app, &profile, &g.platform_slug, &rom)
        .into_iter()
        .find(|f| f.file_name().map(|n| n.to_string_lossy() == name).unwrap_or(false))
        .map(|f| PathBuf::from(format!("{}.png", f.display())))
}

/// Continue from a save state: it becomes the one RetroArch loads at start (`<game>.state.auto`,
/// with its picture). True when one is to be loaded.
pub(super) fn resume_from(app: &Shared, profile: &str, system: &str, rom: &Path, state: Option<&str>) -> Result<bool, String> {
    let Some(name) = state else { return Ok(false) };
    let files = crate::savesync::retroarch_states(app, profile, system, rom);
    resume_into(&files, &crate::savesync::stem(rom), name)?;
    Ok(true)
}

/// The state `name` (one of `files`) copied over `<stem>.state.auto`, its picture with it (or the
/// old picture removed).
pub(super) fn resume_into(files: &[PathBuf], stem: &str, name: &str) -> Result<(), String> {
    let src =
        files.iter().find(|f| f.file_name().map(|n| n.to_string_lossy() == name).unwrap_or(false)).ok_or("this save state is gone")?;
    let auto = src.with_file_name(format!("{stem}.state.auto"));
    if *src == auto {
        return Ok(());
    }
    std::fs::copy(src, &auto).map_err(|e| format!("cannot prepare the save state: {e}"))?;
    let picture = PathBuf::from(format!("{}.png", src.display()));
    let auto_picture = PathBuf::from(format!("{}.png", auto.display()));
    if picture.is_file() {
        let _ = std::fs::copy(picture, auto_picture);
    } else {
        let _ = std::fs::remove_file(auto_picture);
    }
    Ok(())
}

/// RetroArch's whole configuration for Borne (given with --config, so the user's own is never
/// read): fullscreen, no menu, no messages, no hotkeys, the profile's saves and states, Borne's
/// cores and BIOS folders. Written before each game from Borne's settings.
pub(super) fn retroarch_config(app: &Shared, profile: &str, system: &str, cheats: Vec<(String, String)>) -> Result<PathBuf, String> {
    let base = app.paths.profiles().join(profile);
    let saves = base.join("saves").join(system);
    let states = base.join("states").join(system);
    let shots = retroarch_screenshots(app, profile);
    for d in [&saves, &states, &shots] {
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
        // Screenshots (the Guide menu's) where Borne finds them to send to RomM.
        ("screenshot_directory".into(), q(&shots)),
        ("sort_screenshots_by_content_enable".into(), "false".into()),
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
        // Said in the game when the Guide menu saves or loads where the player is.
        ("notification_show_save_state".into(), "true".into()),
        ("notification_show_screenshot".into(), "true".into()),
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
        // The Guide menu's commands come on the standard input (Unix), never from the network.
        ("stdin_cmd_enable".into(), if cfg!(unix) { "true" } else { "false" }.into()),
        // Windows: the Guide menu's save, load and screenshot press these keys (RetroArch's own).
        ("input_save_state".into(), "f2".into()),
        ("input_load_state".into(), "f4".into()),
        ("input_screenshot".into(), "f8".into()),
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
    // Netplay hardening: never announce Borne sessions in RetroArch's public lobby, never open
    // UPnP/NAT ports or MITM relays, and require a session password — Borne carries netplay over
    // its own authenticated tunnel.
    let netplay_pw =
        crate::netplay::session_password().unwrap_or_else(|| format!("{:016x}{:016x}", rand::random::<u64>(), rand::random::<u64>()));
    lines.push(("netplay_public_announce".into(), "false".into()));
    lines.push(("netplay_use_mitm_server".into(), "false".into()));
    lines.push(("netplay_nat_traversal".into(), "false".into()));
    lines.push(("netplay_allow_slaves".into(), "false".into()));
    lines.push(("netplay_password".into(), netplay_pw.clone()));
    lines.push(("netplay_spectate_password".into(), netplay_pw));
    // The profile's RetroAchievements account (achievements.rs), then per-console and per-game
    // settings chosen in Borne on top (see game_settings).
    lines.extend(crate::achievements::retroarch_lines(app, profile));
    for (k, v) in crate::emulators::extra_retroarch(app, system).into_iter().chain(cheats) {
        lines.retain(|(key, _)| key != &k);
        lines.push((k, v));
    }
    let text: String = lines
        .iter()
        .map(|(k, v)| {
            let safe_v = v.replace(['\r', '\n'], " ").replace('"', "");
            format!("{k} = \"{safe_v}\"\n")
        })
        .collect();
    let path = base.join("retroarch.cfg");
    #[cfg(unix)]
    crate::sys::write_private(&path, text.as_bytes()).map_err(|e| e.to_string())?;
    #[cfg(not(unix))]
    crate::paths::write_atomic(&path, text).map_err(|e| e.to_string())?;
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
pub(super) fn retroarch_autoconfig(app: &Shared, base: &Path) -> Result<PathBuf, String> {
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
        let _ = crate::paths::write_atomic(dir.join(".shipped"), "");
    }
    let s = app.pads.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for (i, name) in s.pads.iter().enumerate() {
        let (Some(guid), Some((v, p))) = (s.guids.get(i), s.ids.get(i)) else { continue };
        if let Some(text) = retroarch_pad_profile(name, guid, *v, *p) {
            let file: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
            crate::paths::write_atomic(udev.join(format!("borne-{file}.cfg")), text).map_err(|e| e.to_string())?;
        }
    }
    Ok(dir)
}

/// Settings for RetroArch set in Borne (none yet beyond the defaults above).
pub fn extra_retroarch(_app: &Shared, _system: &str) -> Vec<(String, String)> {
    vec![]
}

/// The one game waiting to start once its file is downloaded or its emulator installed: the last
/// game the player pressed Play on. Any other Play, a game starting, or three hours, forget it, so
/// that a game never starts by itself long after it was asked, or instead of another.
pub(super) static WAITING: Mutex<Option<(i64, Instant)>> = Mutex::new(None);

pub(super) const WAIT_FOR: Duration = Duration::from_secs(3 * 3600);

pub(super) fn wait_for(rom_id: i64) {
    *WAITING.lock().unwrap_or_else(|e| e.into_inner()) = Some((rom_id, Instant::now()));
}

/// The game waiting to start, when it is `rom_id` (or any, with None) and still wanted: taken.
pub fn take_waiting(rom_id: Option<i64>) -> Option<i64> {
    let mut w = WAITING.lock().unwrap_or_else(|e| e.into_inner());
    match *w {
        Some((id, at)) if rom_id.map(|r| r == id).unwrap_or(true) => {
            *w = None;
            (at.elapsed() < WAIT_FOR && !playing()).then_some(id)
        }
        _ => None,
    }
}

/// Forgets the game waiting to start (the player changed their mind: B on the launch screen).
pub fn forget_waiting() {
    *WAITING.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The emulator the waiting game needed could not be installed: a console with a stand-in
/// (Switch: Eden ↔ Ryubing) starts it there instead; true when it did.
pub fn install_failed(app: &Shared, program_id: &str) -> bool {
    let Some((id, _)) = *WAITING.lock().unwrap_or_else(|e| e.into_inner()) else { return false };
    let Some(g) = app.db.game(id) else { return false };
    let others = partners(&g.platform_slug, program_id);
    if others.iter().all(|o| failed_on(app, &g.group_key, &o.program)) {
        return false;
    }
    app.db.set_setting(&failed_key(&g.group_key, program_id), "1");
    app.db.log("play", &format!("{}: {program_id} could not be installed; started on {} instead", g.name, others[0].name));
    play_waiting(app, Some(id));
    true
}

/// Starts the game that was waiting (its download or its emulator's installation over). Its
/// failure is told as a notice, never as the end of a session: a game may be running.
pub fn play_waiting(app: &Shared, rom_id: Option<i64>) {
    let Some(id) = take_waiting(rom_id) else { return };
    match play(app, id) {
        Err(e) => app.emit(json!({ "type": "play_failed", "rom_id": id, "error": e })),
        // A save changed here and elsewhere: the player chooses, then starts it again.
        Ok(v) if v["conflicts"].is_array() => {
            app.emit(json!({ "type": "saves", "rom_id": id, "conflicts": v["conflicts"], "before_play": true }))
        }
        Ok(_) => {}
    }
}

/// Held while a finished game's save is sent to RomM.
pub(super) static SAVING: Mutex<()> = Mutex::new(());

/// A game is being started (saves pulled, emulator spawned): a second A press must not start
/// another one before the session exists.
pub(super) static STARTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Starts the game. Returns when the emulator is running; the session is then followed in the
/// background and its end announced with a "session" event.
pub fn play(app: &Shared, rom_id: i64) -> Result<Value, String> {
    play_from(app, rom_id, None, &Value::Null)
}

/// Starts a game; with `state` (one of its save states, by name: see `states`), from there.
/// `saves` answers the saves changed both here and on RomM ({name: "here" or "there"}); one not
/// answered stops the start: the answer is then `{conflicts}`, for the player to choose.
pub fn play_from(app: &Shared, rom_id: i64, state: Option<&str>, saves: &Value) -> Result<Value, String> {
    if SESSION.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return Err("a game is already running".into());
    }
    if STARTING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err("a game is already running".into());
    }
    struct Started;
    impl Drop for Started {
        fn drop(&mut self) {
            STARTING.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let _started = Started;
    forget_waiting();
    let rom_id = switch_base_version(app, rom_id);
    if !crate::kids::may_play(app, rom_id) {
        return Err("this game is not for this profile".into());
    }
    let g = app.db.game(rom_id).ok_or("unknown game")?;
    // A child profile's daily time, used up: no game until tomorrow.
    let budget = app.active_profile().and_then(|p| crate::kids::time_left(app, &p.id));
    if budget == Some(0) {
        return Err(crate::kids::TIME_UP.into());
    }
    let system = g.platform_slug.clone();
    let e = chosen_for_game(app, &system, &g.group_key).ok_or_else(|| {
        if manifest().consoles.contains_key(&system) {
            format!("Borne has no emulator for {} games: add yours in Settings › Consoles", g.platform_name)
        } else {
            format!("Borne cannot run {} games yet", g.platform_name)
        }
    })?;
    let p = program(&e.program).ok_or("unknown emulator")?;
    crate::systemfiles::check(app, &system)?;
    // The game's file first. A game being downloaded, or compressed on RomM (downloaded and
    // extracted first), starts by itself once it is ready.
    let downloading = || {
        app.db
            .downloads()
            .iter()
            .any(|d| d.rom_id == rom_id && ["queued", "downloading", "verifying", "extracting"].contains(&d.state.as_str()))
    };
    let rom = match game_file(app, &g) {
        Err(e) if e == crate::stream::COMPRESSED || (g.local_state != "local" && downloading()) => {
            wait_for(rom_id);
            if !downloading() {
                // Refused: the game must not start by itself at a later download.
                crate::downloads::enqueue(app, rom_id).inspect_err(|_| forget_waiting())?;
            }
            return Ok(json!({ "running": false, "downloading": g.name }));
        }
        r => r,
    };
    if crate::stream::is_temporary(app, rom_id) {
        crate::stream::mark_temporary(app, rom_id); // used now: kept longest
    }
    let found = find(app, &p.id);
    let core_missing = e.core.as_ref().map(|c| !crate::emuinstall::core_path(app, c).is_file()).unwrap_or(false);
    if found.is_none() || core_missing {
        if found.is_none() && p.install_spec().is_none() {
            return Err(format!("{} is not available for this computer: choose its program in Settings → Updates", p.name));
        }
        // Installed first; the game starts by itself once it is ready.
        rom?;
        wait_for(rom_id);
        crate::emuinstall::want(Some(&p.id));
        if !crate::emuinstall::busy() {
            crate::emuinstall::start(app, &p.id, e.core.clone().into_iter().collect()).inspect_err(|_| forget_waiting())?;
        }
        // Another emulator being installed (for the library) goes first: said, so the player
        // knows why nothing seems to happen.
        let task = crate::emuinstall::task();
        let after = task["id"].as_str().filter(|id| task["running"] == true && *id != p.id).and_then(program).map(|o| o.name);
        return Ok(json!({ "running": false, "installing": p.name, "after": after }));
    }
    let found = found.unwrap();
    let mut rom = rom?;
    if system == "switch" {
        // Packages compressed with nsz are unpacked to .nsp first (once, in the background):
        // no emulator reads an .nsz's NCZ files.
        let dirs = switch_content_dirs_raw(app, rom_id, &rom);
        if switch_needs_unpack(app, &rom, &dirs) {
            wait_for(rom_id);
            let (app2, rom2) = (app.clone(), rom.clone());
            std::thread::spawn(move || match switch_unpack(&app2, &rom2, &dirs) {
                Ok(()) => play_waiting(&app2, Some(rom_id)),
                Err(e) => {
                    let _ = take_waiting(Some(rom_id));
                    app2.db.log("play", &format!("game {rom_id}: {e}"));
                    app2.emit(json!({ "type": "play_failed", "rom_id": rom_id, "error": e }));
                }
            });
            return Ok(json!({ "running": false, "preparing": g.name }));
        }
        rom = switch_unpacked(app, &rom);
        rom = switch_base(&rom)?;
        // The package read with the player's keys first: what the emulator would only call
        // "missing a Program-type NCA" is said here by its cause.
        if let Some(keys) = crate::systemfiles::first_file(app, "switch", "prod-keys").and_then(|k| std::fs::read_to_string(k).ok()) {
            app.db.log("play", &format!("{}: {}", g.name, crate::switchcheck::describe(&rom, &keys)));
            if let Some(problem) = crate::switchcheck::problem(&rom, &keys) {
                return Err(problem);
            }
        }
    }
    // Ryujinx writes its Config.json at its first start only: until then Borne has nowhere to
    // put the pad, fullscreen and the game folders, and the pad would do nothing. Started once
    // without a game, for that file, then closed.
    if p.id == "ryubing" {
        if let Found::Program(exe) = &found {
            let profile = app.active_profile().map(|p| p.id).unwrap_or_else(|| "default".into());
            let config = data_dir(app, &profile, "ryubing").join("Config.json");
            if !config.is_file() {
                app.db.log("play", "Ryujinx: first start, for its Config.json");
                if let Ok(mut child) = Command::new(exe).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
                    let t = Instant::now();
                    while !config.is_file() && t.elapsed() < Duration::from_secs(30) {
                        std::thread::sleep(Duration::from_millis(300));
                    }
                    std::thread::sleep(Duration::from_millis(800));
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
    }
    // A PS Vita game sold on the store comes as a .pkg (in a zip): Vita3K installs it only with
    // its license (zRIF), then it starts as an installed game.
    if p.id == "vita3k" {
        // Vita3K's Discord presence crashes it on quitting (macOS shows "quit unexpectedly"):
        // turned off in its config.yml once it has one.
        let profile = app.active_profile().map(|p| p.id).unwrap_or_else(|| "default".into());
        let data = data_dir(app, &profile, "vita3k");
        for cfg in [data.join("config.yml"), data.parent().map(|d| d.join("config.yml")).unwrap_or_default()] {
            if let Ok(text) = std::fs::read_to_string(&cfg) {
                if text.contains("discord-rich-presence: true") {
                    let _ = crate::paths::write_atomic(&cfg, text.replace("discord-rich-presence: true", "discord-rich-presence: false"));
                }
            }
        }
        if let Some(dir) = vita_pkg_installed(app, &found, &rom)? {
            rom = dir;
        } else if vita_zip_to_extract(&rom) && g.local_state == "local" {
            // A zip of the dumped game: Vita3K's own zip reader fails on large ones ("failed
            // finding central directory" past 4 GB): extracted once, in the background, and
            // the folder given from then on.
            wait_for(rom_id);
            let (app2, rom2) = (app.clone(), rom.clone());
            std::thread::spawn(move || match vita_extract(&app2, rom_id, &rom2) {
                Ok(()) => play_waiting(&app2, Some(rom_id)),
                Err(e) => {
                    let _ = take_waiting(Some(rom_id));
                    app2.db.log("play", &format!("game {rom_id}: {e}"));
                    app2.emit(json!({ "type": "play_failed", "rom_id": rom_id, "error": e }));
                }
            });
            return Ok(json!({ "running": false, "preparing": g.name }));
        }
    }
    if p.id == "cemu" {
        cemu_disc_keys(&data_dir(app, &app.active_profile().map(|p| p.id).unwrap_or_else(|| "default".into()), "cemu"), &rom);
    }
    // An encrypted 3DS dump stops Azahar at once on a "3DS error": said before, by its cause.
    if p.id == "azahar" && n3ds_encrypted(&rom) {
        return Err(
            "this 3DS game file is encrypted: Azahar plays decrypted game files only. Put a decrypted copy of the game on RomM".into()
        );
    }
    // A .cia is installed into Azahar once, then its installed program is what starts.
    if p.id == "azahar" && rom.extension().map(|x| x.eq_ignore_ascii_case("cia")).unwrap_or(false) {
        let profile = app.active_profile().map(|p| p.id).unwrap_or_else(|| "default".into());
        // (On a Mac, the card it is installed on is the profile's own first.)
        crate::savesync::claim(app, &profile, &p.id)?;
        rom = cia_installed(app, &profile, &found, &rom)?;
    }
    // A game on several discs: its playlist for an emulator that reads one, disc 1 for another
    // (`discs.rs`). Named after disc 1, so its saves keep their names.
    rom = crate::discs::for_launch(app, &g, &rom, crate::discs::reads_playlist(&p.id, e.core.as_deref()));
    let discs = crate::discs::count(&rom);
    let lang = app
        .active_profile()
        .and_then(|p| app.db.game_prefs(&p.id).get(&g.group_key).and_then(|(_, l)| l.clone()))
        .unwrap_or_else(|| "auto".into());
    // Saves and states from RomM when they are newer, and what is still waiting to go.
    let profile = app.active_profile().map(|p| p.id).unwrap_or_else(|| "default".into());
    let emu_name = e.core.clone().unwrap_or_else(|| p.id.clone());
    let sync = Some((profile.clone(), system.clone(), p.id.clone(), rom.clone(), emu_name));
    // The previous game's save on its way to RomM first (the same game may be played again).
    drop(SAVING.lock().unwrap_or_else(|e| e.into_inner()));
    crate::savesync::claim(app, &profile, &p.id)?;
    crate::savesync::retry_pending(app);
    {
        let app = app.clone();
        std::thread::spawn(move || crate::playlog::flush(&app));
    }
    let pulled = crate::savesync::pull(app, &profile, rom_id, &system, &p.id, &rom, e.core.as_deref().unwrap_or(&p.id), saves);
    let online = pulled.is_ok();
    match pulled {
        Ok(pulled) => {
            for n in pulled.notes {
                app.db.log("saves", &format!("{}: {n}", g.name));
            }
            if !pulled.conflicts.is_empty() {
                app.db.log("saves", &format!("{}: a save changed here and on RomM: asking which to keep", g.name));
                return Ok(json!({ "running": false, "rom_id": rom_id, "game": g.name, "conflicts": pulled.conflicts }));
            }
            // Only once RomM has answered: it may hold a save of this very version.
            if let Some(from) = crate::hacks::carry_save(app, &profile, rom_id, &system, &p.id, &rom) {
                app.db.log("saves", &format!("{}: goes on from the save of {from}", g.name));
            }
        }
        Err(err) => app.db.log("saves", &format!("{}: no sync before playing ({err})", g.name)),
    }
    // A save cut off the last time (Borne was gone, the power cut) first, then the save as it is
    // before this game: what to go back to if the game breaks it.
    crate::savecopies::mend(app, &profile, rom_id, &system, &p.id, &rom);
    // The game's last save, whichever version wrote it (RomM out of reach: from this computer).
    let given =
        crate::editions::before(app, &profile, rom_id, &system, &p.id, &rom, e.core.as_deref().unwrap_or(&p.id), state, online, saves);
    let given = match given {
        Ok(given) => given,
        Err(conflicts) => {
            app.db.log("saves", &format!("{}: another version's save changed here and on RomM: asking which to keep", g.name));
            return Ok(json!({ "running": false, "rom_id": rom_id, "game": g.name, "conflicts": conflicts }));
        }
    };
    if let Err(err) = crate::savecopies::keep(app, &profile, rom_id, &system, &p.id, &rom, e.core.as_deref().unwrap_or(&p.id)) {
        app.db.log("saves", &format!("{}: no copy kept before playing ({err})", g.name));
    }
    // (A state from before that save would bring the old one back with it.)
    let resume = p.id == "retroarch" && !given && resume_from(app, &profile, &system, &rom, state)?;
    let mut cmd = command(resume, app, &p, &e, &found, &system, &rom, &lang, rom_id)?;
    // Azahar on macOS warns with a window to close by hand (a mouse, no pad) when its parent is
    // not launchd: started through `open -W`, which waits for it to end. Its own processes are
    // then outside the group, so they are signalled by their bundle (`via_open`).
    let mut via_open = false;
    if cfg!(target_os = "macos") && p.id == "azahar" {
        if let Some(app_dir) = Path::new(cmd.get_program()).ancestors().find(|a| a.extension().map(|e| e == "app").unwrap_or(false)) {
            let mut o = Command::new("/usr/bin/open");
            o.args(["-W", "-n", "-a"]).arg(app_dir);
            for (k, v) in cmd.get_envs() {
                if let Some(v) = v {
                    o.arg("--env").arg(format!("{}={}", k.to_string_lossy(), v.to_string_lossy()));
                }
            }
            o.arg("--args").args(cmd.get_args());
            cmd = o;
            via_open = true;
        }
    }
    let log = emulator_log(app);
    let _ = std::fs::create_dir_all(log.parent().unwrap());
    let out = std::fs::File::create(&log).map_err(|e| e.to_string())?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    // RetroArch reads the Guide menu's commands (save, load a state) on its standard input (Unix:
    // its Windows builds have no such input).
    let commands = p.id == "retroarch" && cfg!(unix);
    // (From Borne's own Flatpak, a Flatpak emulator starts on the host.)
    let mut cmd = through_host(cmd);
    cmd.stdin(if commands { Stdio::piped() } else { Stdio::null() }).stdout(out).stderr(err);
    // Its own process group, so that stopping the game also stops what the emulator started
    // (Flatpak's sandbox, helper processes).
    crate::sys::isolate(&mut cmd);
    let bundle = if via_open {
        cmd.get_args().nth(3).map(PathBuf::from)
    } else {
        Path::new(cmd.get_program()).ancestors().find(|a| a.extension().map(|e| e == "app").unwrap_or(false)).map(Path::to_path_buf)
    };
    let mut child = cmd.spawn().map_err(|err| format!("{} could not start: {err}", p.name))?;
    let group = crate::sys::Group::adopt(&child);
    let commands = child.stdin.take();
    let manual = app.db.group(&g.group_key).iter().any(|v| {
        app.db.game_extra(v.rom_id).and_then(|e| serde_json::from_str::<Value>(&e).ok()).map(|x| x["manual"].is_string()).unwrap_or(false)
    });
    app.db.log("play", &format!("{} with {} ({})", g.name, e.name, found.describe()));
    if let Some((profile, system, program, rom, emu)) = &sync {
        crate::savesync::playing(app, profile, rom_id, system, program, rom, emu, child.id());
    }
    let watched = sync.clone();
    *SESSION.lock().unwrap_or_else(|e| e.into_inner()) = Some(Session {
        rom_id,
        name: g.name.clone(),
        emulator: e.name.clone(),
        program: p.id.clone(),
        group_key: g.group_key.clone(),
        system: system.clone(),
        started: Instant::now(),
        child,
        group,
        stopping: false,
        asked: None,
        sync,
        failure: None,
        paused: false,
        held: Instant::now(),
        commands,
        manual,
        discs,
        disc: 0,
        budget: budget.map(|b| Duration::from_secs(b as u64)),
        time_notice: None,
        pads: app.pads.lock().unwrap_or_else(|e| e.into_inner()).guids.clone(),
        pads_changed: false,
        bundle,
        via_open,
        flatpak: match &found {
            Found::Flatpak(id) => Some(id.clone()),
            _ => None,
        },
        tool: false,
        app: app.clone(),
    });
    // A copy of the save each time the game has saved.
    if let (Some((profile, system, program, rom, emu)), Some(pid)) = (watched, session_pid()) {
        let app = app.clone();
        std::thread::spawn(move || {
            crate::savecopies::watch(&app, &profile, rom_id, (system, program, rom, emu), || session_pid() == Some(pid));
        });
    }
    // A child profile's daily time, watched while the game runs.
    if let Some(b) = budget {
        let pid = SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.child.id() as i32);
        if let Some(pid) = pid {
            watch_time(app, pid, Duration::from_secs(b as u64));
        }
    }
    let s = session();
    app.emit(json!({ "type": "session", "session": s }));
    let fails: Vec<String> = p.fails.iter().map(|f| f.to_lowercase()).collect();
    // Its log where Borne points it, and where it may write anyway: the usual folders of the
    // user, and a Flatpak's own (Flatpak sets the XDG variables itself).
    let data = data_dir(app, &profile, &p.id);
    let base = app.paths.profiles().join(&profile).join(&p.id);
    let mut dirs = vec![data.clone()];
    for (from, to) in [("data", ".local/share"), ("config", ".config")] {
        if let Ok(rel) = data.strip_prefix(base.join(from)) {
            dirs.push(home().join(to).join(rel));
            if let Found::Flatpak(id) = &found {
                dirs.push(home().join(".var/app").join(id).join(from).join(rel));
            }
        }
    }
    let own: Vec<PathBuf> = dirs.iter().flat_map(|d| p.logs.iter().map(move |l| d.join(l))).collect();
    let app = app.clone();
    // (PCSX2's is only kept: it names errors that stop nothing, not to be taken for a failed start.)
    let kept: Vec<PathBuf> = own.iter().cloned().chain((p.id == "pcsx2").then(|| data.join("PCSX2/logs/emulog.txt"))).collect();
    std::thread::spawn(move || follow(app, log, own, kept, fails));
    Ok(s)
}

/// The arguments an emulator opens on its own interface with (no game): only those that point it
/// at Borne's folders for the profile.
pub(super) fn ui_args(app: &Shared, program: &str, profile: &str) -> Result<Vec<String>, String> {
    let userdir = app.paths.profiles().join(profile).join(program);
    Ok(match program {
        "retroarch" => {
            let game_cfg = retroarch_config(app, profile, "_open", vec![])?;
            let cfg = crate::devmode::retroarch_prepare_open(app, &game_cfg)?;
            vec!["--config".into(), cfg.to_string_lossy().into_owned()]
        }
        "dolphin" => vec!["-u".into(), userdir.to_string_lossy().into_owned()],
        "xenia" => vec![format!("--content_root={}/content", data_dir(app, profile, program).to_string_lossy())],
        _ => vec![],
    })
}

/// Developer mode: opens an emulator on its own interface, with Borne's setup for the active
/// profile (its folders, BIOS and keys), for the player to change what they like. Its settings
/// are copied aside first (devmode::undo). Borne steps aside as for a game until it is closed.
pub fn open_ui(app: &Shared, id: &str) -> Result<Value, String> {
    if !crate::devmode::on() {
        return Err("developer mode is off".into());
    }
    if playing() {
        return Err("a game is running: quit it first".into());
    }
    let p = program(id).ok_or("unknown emulator")?;
    let found = find(app, &p.id).ok_or_else(|| format!("{} is not installed", p.name))?;
    let profile = app.active_profile().map(|p| p.id).unwrap_or_else(|| "default".into());
    // Opened on Borne's settings, without the lines of the last game.
    let userdir = app.paths.profiles().join(&profile).join(&p.id);
    if let Err(e) = crate::gamesettings::own_restore(&p.id, &data_dir(app, &profile, &p.id), &userdir) {
        app.db.log("developer", &format!("{}: the last game's own lines could not be put back ({e})", p.id));
    }
    if let Err(e) = crate::devmode::snapshot(app, &p.id) {
        app.db.log("developer", &format!("{}: no copy of its settings ({e})", p.id));
    }
    let mut args = ui_args(app, &p.id, &profile)?;
    args.extend(crate::devmode::extra_args(app, &p.id).into_iter().filter(|a| !a.contains("{rom}")));
    let mut cmd = match &found {
        Found::Program(exe) => {
            let mut c = Command::new(exe);
            c.args(&args);
            c
        }
        Found::Flatpak(fid) => {
            flatpak_kill(fid);
            let mut c = Command::new("flatpak");
            c.args(["run", "--die-with-parent"]);
            c.arg(format!("--filesystem={}", app.paths.profiles().to_string_lossy()));
            c.arg(fid).args(&args);
            c
        }
    };
    cmd.env("APPIMAGE_EXTRACT_AND_RUN", "1");
    if cfg!(target_os = "linux") && std::env::var_os("SDL_JOYSTICK_HIDAPI").is_none() {
        cmd.env("SDL_JOYSTICK_HIDAPI", "0");
    }
    cmd.envs(xdg_env(app, &profile, &p.id));
    // Its BIOS and keys where it reads them, for each console it plays.
    let exe = match &found {
        Found::Program(x) => Some(x.as_path()),
        Found::Flatpak(_) => None,
    };
    // (The consoles of the library it plays; one still missing a file is left as it is.)
    let library: Vec<String> = app.db.platforms().into_iter().map(|p| p.slug).collect();
    let consoles: Vec<String> = manifest()
        .consoles
        .iter()
        .filter(|(k, v)| library.contains(k) && v.iter().any(|(e, _)| engine(e, "").program == p.id))
        .map(|(k, _)| k.clone())
        .collect();
    for c in consoles {
        let _ = crate::systemfiles::prepare(app, &c, &p.id, &data_dir(app, &profile, &p.id), exe, &xdg_env(app, &profile, &p.id));
    }
    let log = emulator_log(app);
    let _ = std::fs::create_dir_all(log.parent().unwrap());
    let out = std::fs::File::create(&log).map_err(|e| e.to_string())?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let mut cmd = through_host(cmd);
    cmd.stdin(Stdio::null()).stdout(out).stderr(err);
    crate::sys::isolate(&mut cmd);
    let bundle =
        Path::new(cmd.get_program()).ancestors().find(|a| a.extension().map(|e| e == "app").unwrap_or(false)).map(Path::to_path_buf);
    let child = cmd.spawn().map_err(|err| format!("{} could not start: {err}", p.name))?;
    let group = crate::sys::Group::adopt(&child);
    app.db.log("developer", &format!("{} opened on its own interface ({})", p.name, found.describe()));
    *SESSION.lock().unwrap_or_else(|e| e.into_inner()) = Some(Session {
        rom_id: 0,
        name: p.name.clone(),
        emulator: p.name.clone(),
        program: p.id.clone(),
        group_key: String::new(),
        system: String::new(),
        started: Instant::now(),
        child,
        group,
        stopping: false,
        asked: None,
        sync: None,
        failure: None,
        paused: false,
        held: Instant::now(),
        commands: None,
        manual: false,
        discs: 1,
        disc: 0,
        budget: None,
        time_notice: None,
        pads: vec![],
        pads_changed: false,
        bundle,
        via_open: false,
        flatpak: match &found {
            Found::Flatpak(id) => Some(id.clone()),
            _ => None,
        },
        tool: true,
        app: app.clone(),
    });
    let s = session();
    app.emit(json!({ "type": "session", "session": s }));
    let app = app.clone();
    std::thread::spawn(move || follow(app, log, vec![], vec![], vec![]));
    Ok(s)
}

#[cfg(all(test, unix))]
mod sandbox_tests {
    #[test]
    fn a_sandbox_sees_the_discs_of_a_playlist_kept_apart_and_a_links_file() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        for f in ["one/Game (Disc 1).iso", "two/Game (Disc 2).iso", "lists/x", "links/x"] {
            std::fs::create_dir_all(root.join(f).parent().unwrap()).unwrap();
            std::fs::write(root.join(f), b"x").unwrap();
        }
        let discs = [root.join("one/Game (Disc 1).iso"), root.join("two/Game (Disc 2).iso")];
        let m3u = crate::discs::write_playlist(&root.join("lists"), &discs).unwrap();
        assert_eq!(super::game_dirs(&m3u), vec![root.join("lists"), root.join("one"), root.join("two")]);
        let link = root.join("links/Game.cci");
        std::os::unix::fs::symlink(&discs[0], &link).unwrap();
        assert_eq!(super::game_dirs(&link), vec![root.join("links"), root.join("one")]);
    }
}
/// Steam's note about its virtual pads, a Switch controller said to be an ordinary one. Told it is
/// Nintendo's, SDL (3.2.10 and later) swaps A and B, X and Y back to their places by itself, and
/// SDL before that does not: which buttons an emulator heard depended on the SDL it was built with,
/// and Borne, which puts them in their places, put them wrong again. As it is, no SDL swaps.
fn neutral_note(note: &str) -> String {
    let line = |l: &str| match l.trim_end().split_once('=') {
        Some(("type", t)) if t.starts_with("switch") || t.starts_with("joycon") => "type=xbox360".to_string(),
        _ => l.to_string(),
    };
    note.lines().map(line).collect::<Vec<_>>().join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    /// SDL, told of a Switch controller behind Steam, would swap its buttons once more.
    #[test]
    fn steams_note_names_no_switch_controller() {
        let note = "[slot 0]\nname=Nintendo Switch Pro Controller\nVID=0x057e\nPID=0x2009\ntype=switchpro\nhandle=1\n[slot 1]\nname=DualSense\ntype=ps5\n[slot 2]\ntype=joyconpair\n";
        let to = super::neutral_note(note);
        assert_eq!(to, note.replace("switchpro", "xbox360").replace("joyconpair", "xbox360"));
    }
}
