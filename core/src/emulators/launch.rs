use crate::db::GameRow;
use crate::state::Shared;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::catalog::{manifest, program, Program};
use super::choice::{engine, Engine};
use super::content::{switch_content_dirs, vita_content, vita_installed};
use super::discovery::{data_dir, find, xdg_env, Found};
use super::retroarch::retroarch_config;
use super::watch::follow;
use super::{dolphin_language, emulator_log, flatpak_kill, ini_set, playing, session, Session, SESSION};

/// The game's file on this device: downloaded, else linked through the virtual mount.
pub(crate) fn game_file(app: &Shared, g: &GameRow) -> Result<PathBuf, String> {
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
fn renamed_rom(app: &Shared, p: &Program, rom: &Path) -> Result<Option<PathBuf>, String> {
    let ext = rom.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let Some(to) = p.rename_ext.get(&ext) else { return Ok(None) };
    let dir = app.paths.mount().with_file_name("links").join(&p.id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let link = dir.join(rom.with_extension(to).file_name().unwrap_or_default());
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(rom, &link).map_err(|e| format!("could not prepare the game file: {e}"))?;
    Ok(Some(link))
}

/// Checks that a game played from the network can be read before the emulator starts: its first
/// bytes come through the mount from RomM, within a time limit.
pub(crate) fn readable(path: &Path) -> Result<(), String> {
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

/// The command that starts `rom` with the chosen engine.
#[allow(clippy::too_many_arguments)]
pub(crate) fn command(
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
    let display = crate::gamesettings::resolve(app, system, &group);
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
        cheats.extend(crate::gamesettings::retroarch(&display, crt.as_deref()));
        cheats.extend(crate::gamesettings::emu_retroarch(&options));
        cheats.extend(crate::gamesettings::retroarch_language(&language));
        let remaps = app.paths.profiles().join(&profile).join("remaps");
        cheats.extend(crate::controls::retroarch(app, &group, &remaps, e.core.as_deref().unwrap_or(""), &e.name, rom));
        Some(retroarch_config(app, &profile, system, cheats)?)
    } else {
        None
    };
    let userdir = app.paths.profiles().join(&profile).join(&p.id);
    std::fs::create_dir_all(&userdir).map_err(|e| e.to_string())?;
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
    // PCSX2: the chosen cheats from the .pnach given for the game.
    if p.id == "pcsx2" {
        if let Some(g) = app.db.game(rom_id) {
            if let Err(e) = crate::cheats::ps2_settings(app, rom_id, &data_dir(app, &profile, &p.id), rom, &g.group_key) {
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
    crate::gamesettings::controllers_as(&p.id, &data_dir(app, &profile, &p.id), &userdir, &players, &src, &device)?;
    let _ = lang;
    let lang_dolphin = if system == "ngc" { dolphin_language(&language).unwrap_or("") } else { "" };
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
        if let Some(user) = crate::devmode::retroarch_append(app) {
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
            // The sandbox sees the game's folder and Borne's per-profile folders, nothing more.
            if let Some(dir) = rom.parent() {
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
        if let Found::Flatpak(_) = found {
            // The note itself, where the sandbox can read it (its /tmp is its own).
            if let Some(info) = std::env::var_os("SteamVirtualGamepadInfo") {
                let from = PathBuf::from(&info);
                let to = app.paths.profiles().join("steam-virtual-gamepads.txt");
                if std::fs::copy(&from, &to).is_ok() {
                    cmd.env("SteamVirtualGamepadInfo", &to);
                }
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
    Ok(cmd)
}

/// The arguments an emulator opens on its own interface with (no game): only those that point it
/// at Borne's folders for the profile.
fn ui_args(app: &Shared, program: &str, profile: &str) -> Result<Vec<String>, String> {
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
    cmd.stdin(Stdio::null()).stdout(out).stderr(err);
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let bundle =
        Path::new(cmd.get_program()).ancestors().find(|a| a.extension().map(|e| e == "app").unwrap_or(false)).map(Path::to_path_buf);
    let child = cmd.spawn().map_err(|err| format!("{} could not start: {err}", p.name))?;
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
        stopping: false,
        sync: None,
        failure: None,
        paused: false,
        bundle,
        via_open: false,
        flatpak: match &found {
            Found::Flatpak(id) => Some(id.clone()),
            _ => None,
        },
        tool: true,
    });
    let s = session();
    app.emit(json!({ "type": "session", "session": s }));
    let app = app.clone();
    std::thread::spawn(move || follow(app, log, vec![], vec![]));
    Ok(s)
}
