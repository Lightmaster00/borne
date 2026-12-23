//! Emulators: the choice per console, finding the program, starting a game, following the session.
//!
//! `emulators.json` lists the programs (where they come from, how they start) and, per console, the
//! choices offered in Settings → Consoles: a RetroArch core by name, or `!program` for a
//! standalone emulator. The user picks one per console; Borne installs it (emuinstall.rs),
//! configures it and starts it. A program is used, in this order: as installed by Borne, at the
//! path the user chose, on the PATH, as a Flatpak (Linux) or in /Applications (macOS).
//!
//! RetroArch runs with Borne's own configuration (`--config`), written from Borne's settings
//! before each game: fullscreen, no menu, no on-screen messages, no hotkeys, the profile's saves
//! and states. The user's own RetroArch settings are never read nor changed, and the user never
//! has to open RetroArch. Dolphin gets its own user folder per profile.
//!
//! One game runs at a time, as a child process of the core in its own process group. The session's
//! output goes to `reports/emulator.log`; an emulator that quits with an error within seconds is
//! reported with the end of that log.

use crate::db::GameRow;
use crate::state::Shared;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

mod data;
mod find;
mod formats;
mod launch;
mod session;

pub use data::*;
pub use find::*;
pub use formats::*;
pub use launch::*;
pub use session::*;

#[derive(Deserialize, Clone)]
pub struct Program {
    pub id: String,
    pub name: String,
    pub args: Vec<String>,
    #[serde(default)]
    install: BTreeMap<String, Value>,
    #[serde(default)]
    cores: BTreeMap<String, String>,
    #[serde(default)]
    binaries: Vec<String>,
    #[serde(default)]
    mac_apps: Vec<String>,
    #[serde(default)]
    pub user_provided: bool,
    /// Lines in the emulator's output that mean the game did not start (case ignored): the
    /// emulator is then closed instead of staying on its own screen with no game.
    #[serde(default)]
    fails: Vec<String>,
    /// File extensions the program does not take, and the one to give it instead (Azahar reads
    /// a .3ds image only as .cci): the game is handed over through a link with that name.
    #[serde(default)]
    rename_ext: BTreeMap<String, String>,
    /// The emulator's own log files, inside its data folder (a folder: its newest file). Many
    /// write their errors there rather than to their output; watched like the output.
    #[serde(default)]
    pub logs: Vec<String>,
}

impl Program {
    pub fn install_spec(&self) -> Option<Value> {
        self.install.get(crate::emuinstall::os()).cloned()
    }
    pub fn cores_url(&self) -> Option<String> {
        self.cores.get(crate::emuinstall::os()).cloned()
    }
}

#[derive(Deserialize)]
struct Manifest {
    programs: Vec<Program>,
    consoles: BTreeMap<String, Vec<(String, String)>>,
}

/// The catalog, parsed once: it never changes while Borne runs, and it is read on every listing,
/// choice and launch.
fn manifest() -> &'static Manifest {
    static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
    MANIFEST.get_or_init(|| serde_json::from_str(include_str!("../emulators.json")).expect("emulators.json"))
}

pub fn programs() -> Vec<Program> {
    manifest().programs.clone()
}

pub fn program(id: &str) -> Option<Program> {
    if let Some(o) = crate::devmode::own_program(id) {
        return Some(Program {
            id: o.id,
            name: o.name,
            args: crate::devmode::split_args(&o.args).unwrap_or_default(),
            install: BTreeMap::new(),
            cores: BTreeMap::new(),
            binaries: vec![],
            mac_apps: vec![],
            user_provided: true,
            fails: vec![],
            rename_ext: BTreeMap::new(),
            logs: vec![],
        });
    }
    manifest().programs.iter().find(|p| p.id == id).cloned()
}

/// One choice for a console: a RetroArch core, or a standalone program.
#[derive(Clone, Debug, PartialEq)]
pub struct Engine {
    pub id: String,
    pub name: String,
    pub program: String,
    pub core: Option<String>,
}

fn engine(id: &str, name: &str) -> Engine {
    match id.strip_prefix('!') {
        Some(p) => Engine { id: id.into(), name: name.into(), program: p.into(), core: None },
        None => Engine { id: id.into(), name: name.into(), program: "retroarch".into(), core: Some(id.into()) },
    }
}

/// A console Borne knows, even with no emulator of its own for it (Switch 2, PS5…): its games can
/// be played with one of the player's.
pub fn console_known(slug: &str) -> bool {
    manifest().consoles.contains_key(slug)
}

/// The consoles Borne plays (an emulator in its list).
pub fn known_consoles() -> Vec<String> {
    let mut v: Vec<String> = manifest().consoles.iter().filter(|(_, v)| !v.is_empty()).map(|(k, _)| k.clone()).collect();
    // Consoles played by an emulator of the player's own (developer mode).
    for o in crate::devmode::own() {
        for c in o.consoles {
            if !v.contains(&c) {
                v.push(c);
            }
        }
    }
    v
}

pub fn engines(system: &str) -> Vec<Engine> {
    let mut list: Vec<Engine> = manifest().consoles.get(system).map(|v| v.iter().map(|(i, n)| engine(i, n)).collect()).unwrap_or_default();
    // On a Mac, Ryujinx (Ryubing) comes first for the Switch: Eden's ARM64 recompiler crashes
    // there in the middle of games (Dynarmic, freed memory), Ryujinx runs natively.
    if system == "switch" && cfg!(target_os = "macos") {
        if let Some(i) = list.iter().position(|e| e.program == "ryubing") {
            let r = list.remove(i);
            list.insert(0, r);
        }
    }
    // The player's own emulators for this console (developer mode), after Borne's.
    for o in crate::devmode::own() {
        if o.consoles.iter().any(|c| c == system) {
            list.push(Engine { id: format!("!{}", o.id), name: o.name.clone(), program: o.id.clone(), core: None });
        }
    }
    list
}

/// Changes made once to the player's choices when a default proved wrong.
pub fn migrate(app: &Shared) {
    // On a Mac, Eden crashes in the middle of Switch games (its ARM64 recompiler): a console
    // left on Eden moves to Ryujinx (Ryubing) once. A choice made after that stays.
    if cfg!(target_os = "macos") && app.db.setting("migrated.mac_switch_ryubing").is_none() {
        if app.db.setting("emu_for.switch").as_deref().is_some_and(|e| e == "!eden" || e == "!citron") {
            app.db.set_setting("emu_for.switch", "!ryubing");
            app.db.log("emulators", "Switch: Eden replaced by Ryubing on this Mac (Eden crashes there)");
        }
        app.db.set_setting("migrated.mac_switch_ryubing", "1");
    }
}

/// The engine chosen for a console (the user's choice, else the first one).
pub fn chosen(app: &Shared, system: &str) -> Option<Engine> {
    let list = engines(system);
    let pref = app.db.setting(&format!("emu_for.{system}"));
    list.iter().find(|e| Some(&e.id) == pref.as_ref()).cloned().or_else(|| list.into_iter().next())
}

/// The engine for one game: its own choice (game settings), else its console's.
pub fn chosen_for_game(app: &Shared, system: &str, group_key: &str) -> Option<Engine> {
    let own = app.db.setting(&format!("emu_for_game.{group_key}"));
    let mut first = engines(system).into_iter().find(|e| Some(&e.id) == own.as_ref()).or_else(|| chosen(app, system))?;
    // One Borne can neither find nor install any more (Citron, taken down): the console's next one.
    let usable = |e: &Engine| find(app, &e.program).is_some() || program(&e.program).map(|p| p.install_spec().is_some()).unwrap_or(false);
    if !usable(&first) {
        if let Some(other) = engines(system).into_iter().find(|e| usable(e)) {
            first = other;
        }
    }
    // A game that did not run on it goes to its partner (Eden ↔ Ryubing), without a word: the
    // player keeps the preferred one for every other game.
    if failed_on(app, group_key, &first.program) {
        if let Some(other) = partners(system, &first.program).into_iter().find(|o| !failed_on(app, group_key, &o.program)) {
            return Some(other);
        }
    }
    // An emulator that failed on several games of this computer, and more than its partner, is
    // not tried first on a new game any more: its crash would be seen before every game.
    let fails = |program: &str| failed_games(app, program);
    if own.is_none() && fails(&first.program) >= 2 {
        if let Some(other) = partners(system, &first.program)
            .into_iter()
            .find(|o| fails(&o.program) < fails(&first.program) && !failed_on(app, group_key, &o.program))
        {
            return Some(other);
        }
    }
    Some(first)
}

/// How many games failed on this emulator on this computer.
fn failed_games(app: &Shared, program: &str) -> usize {
    let suffix = format!(".{program}");
    app.db.settings_with_prefix("emu_failed.").iter().filter(|(k, _)| k.ends_with(&suffix)).count()
}

/// Emulators that can stand in for each other, per console: a game that crashes or does not start
/// on one is started on the other.
const PARTNERS: &[(&str, &[&str])] = &[("switch", &["eden", "ryubing"])];

/// The engines that stand in for `program` on `system` (available on this computer).
pub fn partners(system: &str, program: &str) -> Vec<Engine> {
    let Some((_, group)) = PARTNERS.iter().find(|(s, _)| *s == system) else { return vec![] };
    if !group.contains(&program) {
        return vec![];
    }
    engines(system)
        .into_iter()
        .filter(|e| e.program != program && group.contains(&e.program.as_str()))
        .filter(|e| self::program(&e.program).map(|p| p.install_spec().is_some()).unwrap_or(false))
        .collect()
}

fn failed_key(group_key: &str, program: &str) -> String {
    format!("emu_failed.{group_key}.{program}")
}

/// Whether this game already failed on this emulator (it crashed or did not start).
fn failed_on(app: &Shared, group_key: &str, program: &str) -> bool {
    app.db.setting(&failed_key(group_key, program)).is_some()
}

/// How long a game must run before a crash no longer counts as "this game does not run here".
const RUNS_AFTER: Duration = Duration::from_secs(180);

/// Sets (or, with None, clears) the engine of one game; installed at once like a console's.
pub fn choose_for_game(app: &Shared, system: &str, group_key: &str, engine_id: Option<&str>) -> Result<(), String> {
    let key = format!("emu_for_game.{group_key}");
    let Some(id) = engine_id else {
        app.db.delete_setting(&key);
        return Ok(());
    };
    let e = engines(system).into_iter().find(|e| e.id == id).ok_or("unknown emulator for this console")?;
    app.db.set_setting(&key, &e.id);
    if find(app, &e.program).is_none() || e.core.as_ref().map(|c| !crate::emuinstall::core_path(app, c).is_file()).unwrap_or(false) {
        let _ = crate::emuinstall::start(app, &e.program, e.core.into_iter().collect());
    }
    Ok(())
}

pub fn choose(app: &Shared, system: &str, engine_id: &str) -> Result<(), String> {
    let e = engines(system).into_iter().find(|e| e.id == engine_id).ok_or("unknown emulator for this console")?;
    app.db.set_setting(&format!("emu_for.{system}"), &e.id);
    // Installed at once, so the first game starts without waiting.
    if program(&e.program).map(|p| p.install_spec().is_some()).unwrap_or(false) || e.core.is_some() {
        let missing_program = find(app, &e.program).is_none();
        let missing_core = e.core.as_ref().map(|c| !crate::emuinstall::core_path(app, c).is_file()).unwrap_or(false);
        if missing_program || missing_core {
            let _ = crate::emuinstall::start(app, &e.program, e.core.into_iter().collect());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_wii_u_discs_key_goes_into_cemus_keys() {
        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("game");
        std::fs::create_dir_all(&game).unwrap();
        crate::paths::write_atomic(game.join("Game.wud"), b"x").unwrap();
        crate::paths::write_atomic(game.join("Game.key"), [0xabu8; 16]).unwrap();
        let data = d.path().join("cemu");
        super::cemu_disc_keys(&data, &game.join("Game.wud"));
        super::cemu_disc_keys(&data, &game.join("Game.wud"));
        let t = std::fs::read_to_string(data.join("keys.txt")).unwrap();
        assert_eq!(t.matches("abababababababababababababababab").count(), 1, "{t}");
    }

    #[test]
    fn a_save_state_becomes_the_one_to_continue_from() {
        let d = tempfile::tempdir().unwrap();
        let f = |n: &str| d.path().join(n);
        std::fs::write(f("Game.state1"), b"slot one").unwrap();
        std::fs::write(f("Game.state.auto"), b"left off").unwrap();
        std::fs::write(f("Game.state.auto.png"), b"old picture").unwrap();
        let files = vec![f("Game.state1"), f("Game.state.auto")];
        super::resume_into(&files, "Game", "Game.state1").unwrap();
        assert_eq!(std::fs::read(f("Game.state.auto")).unwrap(), b"slot one");
        assert!(!f("Game.state.auto.png").exists(), "no picture of another state left");
        assert_eq!(std::fs::read(f("Game.state1")).unwrap(), b"slot one", "the slot itself stays");
        // Where the player left off: nothing to copy.
        super::resume_into(&files, "Game", "Game.state.auto").unwrap();
        assert!(super::resume_into(&files, "Game", "../secret").is_err(), "only the game's own states");
    }

    #[test]
    fn a_waiting_game_starts_once_and_only_itself() {
        super::wait_for(5);
        assert_eq!(super::take_waiting(Some(6)), None, "another game's download does not start it");
        assert_eq!(super::take_waiting(Some(5)), Some(5));
        assert_eq!(super::take_waiting(Some(5)), None, "started once");
        super::wait_for(7);
        super::forget_waiting();
        assert_eq!(super::take_waiting(None), None, "forgotten by another Play");
    }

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

    #[cfg(unix)]
    #[test]
    fn the_users_own_appimages_are_found() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("borne-appimg-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for f in ["pcsx2-Qt.AppImage", "Ryujinx.AppImage", "rpcs3-v0.0.34.AppImage", "duckstation-notes.txt", "Cemu.AppImage"] {
            crate::paths::write_atomic(d.join(f), b"x").unwrap();
            std::fs::set_permissions(d.join(f), std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let dirs = [d.clone()];
        let n = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(user_appimage_in(&dirs, "pcsx2", &n(&["PCSX2"])), Some(d.join("pcsx2-Qt.AppImage")));
        assert_eq!(user_appimage_in(&dirs, "ryubing", &n(&["Ryubing (Ryujinx)", "Ryubing"])), Some(d.join("Ryujinx.AppImage")));
        assert_eq!(user_appimage_in(&dirs, "rpcs3", &n(&["RPCS3"])), Some(d.join("rpcs3-v0.0.34.AppImage")));
        assert_eq!(user_appimage_in(&dirs, "duckstation", &n(&["DuckStation"])), None, "not an AppImage");
        assert_eq!(user_appimage_in(&dirs, "dolphin", &n(&["Dolphin"])), None);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_program_is_never_taken_for_a_retroarch_core() {
        // "vita3k" without its "!" made PS Vita games wait for a RetroArch core that does not
        // exist (404) instead of starting Vita3K.
        let programs: Vec<String> = programs().into_iter().map(|p| p.id).collect();
        for (console, list) in &manifest().consoles {
            for (id, _) in list {
                assert!(!programs.contains(id), "{console}: {id} is a program, written without its '!'");
            }
        }
    }

    #[test]
    fn a_vita_pkg_in_a_zip_is_found_with_its_license() {
        use std::io::Write;
        let d = std::env::temp_dir().join(format!("borne-vpkg-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut head = vec![0u8; 0x100];
        head[..4].copy_from_slice(b"\x7fPKG");
        head[0x30..0x54].copy_from_slice(b"EP1024-PCSB01061_00-COLLARMALICE0000");
        let make = |name: &str, zrif: Option<&str>| {
            let p = d.join(name);
            let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("EP1024-PCSB01061_00-COLLARMALICE0000.pkg", o).unwrap();
            z.write_all(&head).unwrap();
            if let Some(k) = zrif {
                z.start_file("license.txt", o).unwrap();
                z.write_all(format!("zRIF: {k}\n").as_bytes()).unwrap();
            }
            z.finish().unwrap();
            p
        };
        let key = "KO5ifR1dQ+eHBlGnZWTTRRpeS0xIUnFj8tJRqlMaRgcdQY0lBXVNqTI2AAAA";
        let (pkg, tid, zrif) = vita_pkg_of(&make("a.zip", Some(key))).unwrap();
        assert_eq!((pkg.as_str(), tid.as_str(), zrif.as_deref()), ("EP1024-PCSB01061_00-COLLARMALICE0000.pkg", "PCSB01061", Some(key)));
        assert_eq!(vita_pkg_of(&make("b.zip", None)).unwrap().2, None);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_vita_dump_without_its_license_is_told() {
        let root = std::env::temp_dir().join(format!("borne-vita-note-{}", std::process::id()));
        let game = root.join("PCSB00001");
        std::fs::create_dir_all(game.join("sce_sys/package")).unwrap();
        crate::paths::write_atomic(game.join("sce_sys/param.sfo"), b"\0PSF").unwrap();
        crate::paths::write_atomic(game.join("eboot.bin"), b"SCE\0rest").unwrap();
        let sfo = game.join("sce_sys/param.sfo");
        assert_eq!(vita_license_note(&sfo).unwrap()["ok"], json!(false));
        crate::paths::write_atomic(game.join("sce_sys/package/work.bin"), b"license").unwrap();
        assert_eq!(vita_license_note(&sfo).unwrap()["ok"], json!(true));
        std::fs::remove_file(game.join("sce_sys/package/work.bin")).unwrap();
        crate::paths::write_atomic(game.join("eboot.bin"), b"\x7fELFrest").unwrap();
        assert_eq!(vita_license_note(&sfo).unwrap()["ok"], json!(true));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn encrypted_3ds_files_are_told() {
        let d = std::env::temp_dir().join(format!("borne-3ds-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let image = |flags7: u8| {
            let mut v = vec![0u8; 0x4200];
            v[0x100..0x104].copy_from_slice(b"NCSD");
            v[0x120..0x124].copy_from_slice(&0x20u32.to_le_bytes()); // partition 0 at 0x4000
            v[0x4100..0x4104].copy_from_slice(b"NCCH");
            v[0x418F] = flags7;
            v
        };
        crate::paths::write_atomic(d.join("enc.3ds"), image(0)).unwrap();
        crate::paths::write_atomic(d.join("dec.cci"), image(4)).unwrap();
        assert!(n3ds_encrypted(&d.join("enc.3ds")));
        assert!(!n3ds_encrypted(&d.join("dec.cci")));
        assert!(!n3ds_encrypted(&d.join("missing.3ds")));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn vita_games_start_by_title_once_installed() {
        let d = std::env::temp_dir().join(format!("borne-vita-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut sfo = b"\0PSF".to_vec();
        for v in [1u32, 36, 48, 1] {
            sfo.extend(v.to_le_bytes());
        }
        sfo.extend(0u16.to_le_bytes());
        sfo.extend(0x0204u16.to_le_bytes());
        for v in [10u32, 12, 0] {
            sfo.extend(v.to_le_bytes());
        }
        sfo.extend(b"TITLE_ID\0\0\0\0PCSE00001\0\0\0");
        let vpk = d.join("Game.vpk");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&vpk).unwrap());
        z.start_file("sce_sys/param.sfo", zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut z, &sfo).unwrap();
        z.finish().unwrap();
        assert_eq!(vita_installed(&d, &vpk), None); // not installed: the .vpk is given
        std::fs::create_dir_all(d.join("ux0/app/PCSE00001")).unwrap();
        assert_eq!(vita_installed(&d, &vpk).as_deref(), Some("PCSE00001"));
        // A folder dump: the folder, whichever of its files was picked.
        let dump = d.join("Game (Europe)/PCSE00001");
        std::fs::create_dir_all(dump.join("sce_sys")).unwrap();
        std::fs::create_dir_all(dump.join("sce_module")).unwrap();
        crate::paths::write_atomic(dump.join("sce_sys/param.sfo"), &sfo).unwrap();
        crate::paths::write_atomic(dump.join("eboot.bin"), b"x").unwrap();
        crate::paths::write_atomic(dump.join("sce_module/libc.suprx"), b"x").unwrap();
        assert_eq!(vita_content(&dump.join("eboot.bin")).as_deref(), Some(dump.as_path()));
        assert_eq!(vita_content(&dump.join("sce_module/libc.suprx")).as_deref(), Some(dump.as_path()));
        assert_eq!(vita_content(&d.join("Game (Europe)/x.bin")).as_deref(), Some(dump.as_path()), "found below");
        assert_eq!(vita_content(&vpk), None);
        assert_eq!(vita_installed(&d, &dump).as_deref(), Some("PCSE00001"), "installed folder dump");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn cia_title_id_is_read_from_its_tmd() {
        let mut b = vec![0u8; 0x2040]; // header 0x2020, aligned
        b[0..4].copy_from_slice(&0x2020u32.to_le_bytes());
        b[8..12].copy_from_slice(&0xa00u32.to_le_bytes());
        b[0x0c..0x10].copy_from_slice(&0x350u32.to_le_bytes());
        b.extend(vec![0u8; 0xa00 + 0x380]); // certificates, ticket (aligned)
        let mut tmd = 0x10004u32.to_be_bytes().to_vec();
        tmd.extend(vec![0u8; 0x13c + 0x4c]);
        tmd.extend(0x0004_0000_0019_3a00u64.to_be_bytes());
        b.extend(tmd);
        let p = std::env::temp_dir().join(format!("borne-cia-{}.cia", std::process::id()));
        crate::paths::write_atomic(&p, &b).unwrap();
        assert_eq!(cia_title_id(&p), Some(0x0004_0000_0019_3a00));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn switch_emulators_stand_in_for_each_other() {
        let names = |v: Vec<Engine>| v.into_iter().map(|e| e.program).collect::<Vec<_>>();
        assert_eq!(names(partners("switch", "eden")), ["ryubing"]);
        assert_eq!(names(partners("switch", "ryubing")), ["eden"]);
        assert!(partners("switch", "citron").is_empty());
        assert!(partners("gc", "dolphin").is_empty());
    }

    #[test]
    fn harmless_warnings_never_stop_a_game() {
        // Azahar loads its own replacements for these: the game goes on (stopping it there
        // killed Pokémon X a few seconds in).
        let fails: Vec<String> = program("azahar").unwrap().fails.iter().map(|f| f.to_lowercase()).collect();
        for line in [
            "[   2.700898] Service.FS <Warning> core/file_sys/archive_ncch.cpp:OpenFile:187: Shared Font file missing. Loading open source replacement from memory",
            "[   3.219994] Service.FS <Warning> core/file_sys/archive_ncch.cpp:OpenFile:200: Bad Word List file missing. Loading open source replacement from memory",
            "[   4.221461] Service.FS <Warning> core/file_sys/archive_ncch.cpp:OpenFile:181: Country list file missing. Loading open source replacement from memory",
        ] {
            assert_eq!(failure_line(line, &fails), None, "{line}");
        }
    }

    #[test]
    fn failure_lines_read_plainly() {
        let fails = vec!["failed to load rom".to_string()];
        let l = failure_line("[   0.679377] Core <Critical> core/core.cpp:308:Load: Failed to load ROM (Error 52)!\n", &fails);
        assert_eq!(l.as_deref(), Some("Failed to load ROM (Error 52)!"));
        let d = std::env::temp_dir().join(format!("borne-tail-{}", std::process::id()));
        crate::paths::write_atomic(&d, "[INFO] =====\n[libretro ERROR] [BOOT] Unknown game\n[ERROR] [Content] Failed to load content.\n")
            .unwrap();
        assert_eq!(log_tail(&d), "Unknown game · Failed to load content.");
        let _ = std::fs::remove_file(&d);
    }

    #[test]
    fn manifest_reads_and_offers_choices_for_the_v1_consoles() {
        for sys in ["nes", "genesis", "ngc", "ps2", "switch", "nds", "ps3", "ps4", "xbox360"] {
            let e = engines(sys);
            assert!(!e.is_empty(), "{sys}");
            for x in &e {
                assert!(program(&x.program).is_some(), "{sys}: {}", x.program);
            }
        }
        assert_eq!(engines("nes")[0].core.as_deref(), Some("mesen"));
        assert_eq!(engines("ps2")[0].program, "pcsx2");
        assert!(engines("xboxone").is_empty());
        // Known, with no emulator of Borne's: only the player's own can run them.
        for sys in ["switch-2", "ps5", "series-x-s"] {
            assert!(manifest().consoles.contains_key(sys) && engines(sys).is_empty(), "{sys}");
        }
        assert!(program("eden").unwrap().install_spec().is_some());
        for p in programs() {
            assert!(p.args.iter().any(|a| a.contains("{rom}")), "{}", p.id);
        }
    }

    #[test]
    fn ini_values_are_set_in_place() {
        let p = std::env::temp_dir().join(format!("borne-ini-{}.ini", std::process::id()));
        crate::paths::write_atomic(&p, "[UI]\nTheme = dark\nSetupWizardIncomplete = true\n\n[Other]\nA = 1\n").unwrap();
        ini_set(&p, &[("UI", "SetupWizardIncomplete", "false"), ("Folders", "Bios", "/x")]).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(
            t.contains("Theme = dark")
                && t.contains("SetupWizardIncomplete = false")
                && t.contains("[Folders]\nBios = /x")
                && t.contains("A = 1")
        );
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn dolphin_language_numbers() {
        assert_eq!(dolphin_language("fr"), Some("2"));
        assert_eq!(dolphin_language("ja"), None);
        assert_eq!((wii_language("fr"), wii_language("pt")), ("3", "1"));
    }
}
