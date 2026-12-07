use crate::state::Shared;
use std::time::Duration;

use super::catalog::{manifest, program};
use super::discovery::find;

/// One choice for a console: a RetroArch core, or a standalone program.
#[derive(Clone, Debug, PartialEq)]
pub struct Engine {
    pub id: String,
    pub name: String,
    pub program: String,
    pub core: Option<String>,
}

pub(crate) fn engine(id: &str, name: &str) -> Engine {
    match id.strip_prefix('!') {
        Some(p) => Engine { id: id.into(), name: name.into(), program: p.into(), core: None },
        None => Engine { id: id.into(), name: name.into(), program: "retroarch".into(), core: Some(id.into()) },
    }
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

/// What is said when an emulator crashed (killed by a signal it raised).
pub(crate) fn crash_message(emulator: &str, program: &str, signal: i32) -> String {
    let hint = match program {
        "eden" | "citron" if cfg!(target_os = "macos") => {
            ": a known problem of this emulator on Mac. Choose Ryubing for this game or for the Switch (Game settings → Emulator)"
        }
        "cemu" => ": its log is in the diagnostic report (Settings → Help)",
        _ => "",
    };
    format!("{emulator} crashed (signal {signal}){hint}")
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

pub(crate) fn failed_key(group_key: &str, program: &str) -> String {
    format!("emu_failed.{group_key}.{program}")
}

/// Whether this game already failed on this emulator (it crashed or did not start).
pub(crate) fn failed_on(app: &Shared, group_key: &str, program: &str) -> bool {
    app.db.setting(&failed_key(group_key, program)).is_some()
}

/// How long a game must run before a crash no longer counts as "this game does not run here".
pub(crate) const RUNS_AFTER: Duration = Duration::from_secs(180);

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
