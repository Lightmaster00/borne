//! Finding an emulator: installed by Borne, at the user's path, on the PATH, as an AppImage or
//! a Flatpak (Linux), in /Applications (macOS), in Program Files or AppData (Windows).

use super::*;

/// How a program was found.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Program(PathBuf),
    Flatpak(String),
}

impl Found {
    pub(super) fn describe(&self) -> String {
        match self {
            Found::Program(p) => p.to_string_lossy().into_owned(),
            Found::Flatpak(id) => format!("Flatpak {id}"),
        }
    }
}

pub(super) fn home() -> PathBuf {
    crate::sys::home()
}

pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    // Windows: `cemu` is `cemu.exe` (or a .cmd/.bat script).
    let names: Vec<String> = if cfg!(windows) && Path::new(name).extension().is_none() {
        ["exe", "cmd", "bat"].iter().map(|x| format!("{name}.{x}")).collect()
    } else {
        vec![name.to_string()]
    };
    std::env::split_paths(&path).flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| is_executable(p))
}

/// Whether this file is a program that can be started.
pub fn is_program(p: &Path) -> bool {
    is_executable(p)
}

pub(super) fn is_executable(p: &Path) -> bool {
    crate::sys::is_executable(p)
}

pub(super) fn flatpak_installed(id: &str) -> bool {
    // Borne in its own Flatpak: the host's applications, asked through flatpak-spawn.
    if in_sandbox() {
        return flatpak_command()
            .args(["info", id])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    }
    let user = home().join(".local/share/flatpak/app").join(id);
    let system = Path::new("/var/lib/flatpak/app").join(id);
    user.join("current").exists() || system.join("current").exists()
}

/// Letters and digits only, lower case: "PCSX2-v2.2.0.AppImage" → "pcsx2v220appimage".
pub(super) fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

/// Where AppImages are usually kept (EmuDeck and most AppImage managers use ~/Applications).
pub(super) fn appimage_dirs() -> Vec<PathBuf> {
    let h = home();
    vec![h.join("Applications"), h.join("AppImages"), h.join(".local/bin"), h.join("Emulation/tools"), h.join("bin")]
}

/// The user's own AppImage of a program, if there is one in the usual folders: its file name
/// starts with the program's name or one of its other names (the newest file when several).
pub fn user_appimage_in(dirs: &[PathBuf], id: &str, names: &[String]) -> Option<PathBuf> {
    let mut want: Vec<String> =
        std::iter::once(id.to_string()).chain(names.iter().cloned()).map(|n| squash(&n)).filter(|n| n.len() >= 3).collect();
    // Other names the AppImages go by.
    match id {
        "ryubing" => want.push("ryujinx".into()),
        "dolphin" => want.push("dolphinemu".into()),
        "citron" => want.push("citron".into()),
        _ => {}
    }
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = vec![];
    for d in dirs {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.to_lowercase().ends_with(".appimage") {
                continue;
            }
            let s = squash(&name);
            if want.iter().any(|w| s.starts_with(w.as_str())) && is_executable(&e.path()) {
                let t = e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                found.push((t, e.path()));
            }
        }
    }
    found.into_iter().max_by_key(|(t, _)| *t).map(|(_, p)| p)
}

pub(super) fn user_appimage(p: &Program) -> Option<PathBuf> {
    let mut names = vec![p.name.clone()];
    names.extend(p.binaries.iter().cloned());
    // "Citron Neo", "Ryubing (Ryujinx)": the first word too.
    if let Some(first) = p.name.split([' ', '(']).next() {
        names.push(first.to_string());
    }
    user_appimage_in(&appimage_dirs(), &p.id, &names)
}

pub(super) fn user_path_key(id: &str) -> String {
    format!("emu_path.{id}")
}

/// Where a program is, if it is available.
pub fn find(app: &Shared, id: &str) -> Option<Found> {
    if let Some(o) = crate::devmode::own_program(id) {
        return program_at(Path::new(&o.exe));
    }
    let p = program(id)?;
    if let Some(v) = crate::emuinstall::installed(app, id) {
        if let Some(exe) = v["exe"].as_str() {
            return Some(Found::Program(PathBuf::from(exe)));
        }
        if let Some(f) = v["flatpak"].as_str() {
            if flatpak_installed(f) {
                return Some(Found::Flatpak(f.to_string()));
            }
        }
    }
    if let Some(path) = app.db.setting(&user_path_key(id)).filter(|s| !s.is_empty()) {
        return program_at(Path::new(&path));
    }
    for b in &p.binaries {
        if let Some(found) = which(b) {
            return Some(Found::Program(found));
        }
    }
    if cfg!(target_os = "linux") {
        if let Some(found) = user_appimage(&p) {
            return Some(Found::Program(found));
        }
    }
    if cfg!(target_os = "linux") {
        if let Some(f) = p.install_spec().and_then(|s| flatpak_id(&s)) {
            if flatpak_installed(&f) && flatpak_available() {
                return Some(Found::Flatpak(f));
            }
        }
    }
    if cfg!(target_os = "macos") {
        for dir in [PathBuf::from("/Applications"), home().join("Applications")] {
            for a in &p.mac_apps {
                let f = dir.join(a);
                if is_executable(&f) {
                    return Some(Found::Program(f));
                }
            }
        }
    }
    if cfg!(windows) {
        if let Some(f) = windows_install(&p) {
            return Some(Found::Program(f));
        }
    }
    None
}

/// Windows: an emulator the user installed themselves, in the usual places (Program Files,
/// AppData, RetroArch's own folder), under its name or id.
pub(super) fn windows_install(p: &Program) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = vec![];
    for var in ["LOCALAPPDATA", "APPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(base) = std::env::var_os(var).map(PathBuf::from) {
            dirs.push(base.join(&p.name));
            dirs.push(base.join(&p.id));
            if let Some(first) = p.name.split([' ', '(']).next().filter(|f| !f.is_empty()) {
                dirs.push(base.join(first));
            }
        }
    }
    dirs.push(PathBuf::from(r"C:\RetroArch-Win64"));
    dirs.iter().flat_map(|d| p.binaries.iter().map(move |b| d.join(crate::sys::exe_name(b)))).find(|f| is_executable(f))
}

/// A program given by its path: the file itself, or a macOS .app's program.
pub(super) fn program_at(path: &Path) -> Option<Found> {
    if path.extension().map(|x| x == "app").unwrap_or(false) {
        let macos = path.join("Contents/MacOS");
        return std::fs::read_dir(&macos).ok()?.flatten().map(|f| f.path()).find(|f| is_executable(f)).map(Found::Program);
    }
    is_executable(path).then(|| Found::Program(path.to_path_buf()))
}

/// Settings view: per console of the library, the choices and the one chosen; per program, what
/// is installed.
pub fn list(app: &Shared) -> Value {
    let hw = crate::consoles::hardware(app);
    let systems: Vec<(String, String)> = app
        .db
        .platforms()
        .into_iter()
        .filter(|p| !crate::consoles::is_hidden(app, &p.slug))
        .map(|p| (p.slug.clone(), p.name.clone()))
        .collect();
    let consoles: Vec<Value> = systems
        .iter()
        .map(|(slug, name)| {
            let choices: Vec<Value> = engines(slug)
                .iter()
                .map(|e| {
                    let core_ok = e.core.as_ref().map(|c| crate::emuinstall::core_path(app, c).is_file()).unwrap_or(true);
                    json!({ "id": e.id, "name": e.name, "program": e.program, "ready": core_ok && find(app, &e.program).is_some() })
                })
                .collect();
            let available = !choices.is_empty() && engines(slug).iter().any(|e| program(&e.program).map(|p| p.install_spec().is_some() || find(app, &p.id).is_some()).unwrap_or(false));
            json!({ "slug": slug, "name": name, "choices": choices, "chosen": chosen(app, slug).map(|e| e.id), "known": manifest().consoles.contains_key(slug), "available": available,
                    "warnings": crate::consoles::warnings(slug, &hw) })
        })
        .collect();
    let programs: Vec<Value> = programs()
        .iter()
        .map(|p| {
            let found = find(app, &p.id);
            let inst = crate::emuinstall::installed(app, &p.id);
            json!({
                "id": p.id,
                "name": p.name,
                "found": found.as_ref().map(|f| f.describe()),
                "managed": inst.is_some(),
                "version": inst.as_ref().and_then(|v| v["version"].as_str().map(String::from)),
                "installable": p.install_spec().is_some(),
                "user_provided": p.user_provided,
                "user_path": app.db.setting(&user_path_key(&p.id)).filter(|s| !s.is_empty()),
            })
        })
        .collect();
    json!({
        "consoles": consoles,
        "programs": programs,
        "task": crate::emuinstall::task(),
        "auto_update": app.db.setting("emu_auto_update").as_deref() != Some("off"),
        "session": session(),
    })
}

pub fn set_path(app: &Shared, id: &str, path: &str) -> Result<(), String> {
    let p = program(id).ok_or("unknown emulator")?;
    let path = path.trim();
    if path.is_empty() {
        app.db.set_setting(&user_path_key(&p.id), "");
        return Ok(());
    }
    let f = Path::new(path);
    if !f.is_absolute() || !(is_executable(f) || (f.extension().map(|x| x == "app").unwrap_or(false) && f.is_dir())) {
        return Err("this path is not a program".into());
    }
    app.db.set_setting(&user_path_key(&p.id), path);
    Ok(())
}

// ---------- Borne in its own Flatpak ----------
//
// Inside Borne's sandbox the emulators installed with Flatpak are the host's: `flatpak` is run on
// the host through `flatpak-spawn --host` (the sandbox may talk to org.freedesktop.Flatpak), with
// the environment given as arguments (flatpak-spawn does not pass Borne's own). Borne's data has
// the same path on the host (~/.var/app/<id>/…), so the folders given to an emulator are its.

/// Whether Borne runs in a Flatpak sandbox.
pub fn in_sandbox() -> bool {
    Path::new("/.flatpak-info").exists()
}

/// `flatpak`, the host's when Borne is in its own sandbox.
pub fn flatpak_command() -> Command {
    if in_sandbox() {
        let mut c = Command::new("flatpak-spawn");
        c.args(["--host", "--watch-bus", "flatpak"]);
        c
    } else {
        Command::new("flatpak")
    }
}

/// The Flatpak application of an installation source: its own, or its fallback's.
pub fn flatpak_id(spec: &Value) -> Option<String> {
    let s = if spec["type"] == "flatpak" { spec } else { &spec["fallback"] };
    (s["type"] == "flatpak").then(|| s["id"].as_str().map(String::from)).flatten()
}

/// Whether Flatpak can be used to install and start emulators.
pub fn flatpak_available() -> bool {
    which(if in_sandbox() { "flatpak-spawn" } else { "flatpak" }).is_some()
}

/// A `flatpak …` command made ready to start from the sandbox: its environment as arguments of
/// flatpak-spawn. Other commands, or outside a sandbox, are left as they are.
pub fn through_host(cmd: Command) -> Command {
    if !in_sandbox() || cmd.get_program() != "flatpak" {
        return cmd;
    }
    host_form(&cmd)
}

fn host_form(cmd: &Command) -> Command {
    let mut c = Command::new("flatpak-spawn");
    c.args(["--host", "--watch-bus"]);
    for (k, v) in cmd.get_envs() {
        if let Some(v) = v {
            c.arg(format!("--env={}={}", k.to_string_lossy(), v.to_string_lossy()));
        }
    }
    c.arg("flatpak").args(cmd.get_args());
    if let Some(d) = cmd.get_current_dir() {
        c.current_dir(d);
    }
    c
}

#[cfg(test)]
mod sandbox_tests {
    use super::*;

    #[test]
    fn a_flatpak_command_goes_to_the_host_with_its_environment() {
        let mut cmd = Command::new("flatpak");
        cmd.args(["run", "--die-with-parent", "org.DolphinEmu.dolphin-emu", "-e", "/games/a b.iso"]).env("SDL_JOYSTICK_HIDAPI", "0");
        let c = host_form(&cmd);
        assert_eq!(c.get_program(), "flatpak-spawn");
        let args: Vec<String> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(
            args,
            [
                "--host",
                "--watch-bus",
                "--env=SDL_JOYSTICK_HIDAPI=0",
                "flatpak",
                "run",
                "--die-with-parent",
                "org.DolphinEmu.dolphin-emu",
                "-e",
                "/games/a b.iso"
            ]
        );
        // Outside a sandbox (the tests), nothing changes.
        assert_eq!(through_host(Command::new("retroarch")).get_program(), "retroarch");
    }
}
