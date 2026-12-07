use crate::state::Shared;
use std::path::{Path, PathBuf};

use super::catalog::{program, Program};

/// How a program was found.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Program(PathBuf),
    Flatpak(String),
}

impl Found {
    pub(crate) fn describe(&self) -> String {
        match self {
            Found::Program(p) => p.to_string_lossy().into_owned(),
            Found::Flatpak(id) => format!("Flatpak {id}"),
        }
    }
}

pub(crate) fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| is_executable(p))
}

/// Whether this file is a program that can be started.
pub fn is_program(p: &Path) -> bool {
    is_executable(p)
}

pub(crate) fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.is_file() && p.metadata().map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

fn flatpak_installed(id: &str) -> bool {
    let user = home().join(".local/share/flatpak/app").join(id);
    let system = Path::new("/var/lib/flatpak/app").join(id);
    user.join("current").exists() || system.join("current").exists()
}

/// Letters and digits only, lower case: "PCSX2-v2.2.0.AppImage" → "pcsx2v220appimage".
fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

/// Where AppImages are usually kept (EmuDeck and most AppImage managers use ~/Applications).
fn appimage_dirs() -> Vec<PathBuf> {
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

fn user_appimage(p: &Program) -> Option<PathBuf> {
    let mut names = vec![p.name.clone()];
    names.extend(p.binaries.iter().cloned());
    // "Citron Neo", "Ryubing (Ryujinx)": the first word too.
    if let Some(first) = p.name.split([' ', '(']).next() {
        names.push(first.to_string());
    }
    user_appimage_in(&appimage_dirs(), &p.id, &names)
}

pub(crate) fn user_path_key(id: &str) -> String {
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
        if let Some(f) = p.install_spec().filter(|s| s["type"] == "flatpak").and_then(|s| s["id"].as_str().map(String::from)) {
            if flatpak_installed(&f) && which("flatpak").is_some() {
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
    None
}

/// A program given by its path: the file itself, or a macOS .app's program.
fn program_at(path: &Path) -> Option<Found> {
    if path.extension().map(|x| x == "app").unwrap_or(false) {
        let macos = path.join("Contents/MacOS");
        return std::fs::read_dir(&macos).ok()?.flatten().map(|f| f.path()).find(|f| is_executable(f)).map(Found::Program);
    }
    is_executable(path).then(|| Found::Program(path.to_path_buf()))
}

/// Where an emulator keeps its configuration, saves and system files for a profile. On Linux it is
/// Borne's own per-profile folder (the XDG variables point there, see `xdg_env`); on macOS,
/// where those variables are not read, the emulator's usual folder.
pub fn data_dir(app: &Shared, profile: &str, program: &str) -> PathBuf {
    let base = app.paths.profiles().join(profile).join(program);
    let (xdg_data, xdg_config) = (base.join("data"), base.join("config"));
    let mac = home().join("Library/Application Support");
    let mac_os = cfg!(target_os = "macos");
    match program {
        "eden" => {
            if mac_os {
                mac.join("eden")
            } else {
                xdg_data.join("eden")
            }
        }
        "citron" => {
            if mac_os {
                mac.join("citron")
            } else {
                xdg_data.join("citron")
            }
        }
        "ryubing" => {
            if mac_os {
                mac.join("Ryujinx")
            } else {
                xdg_config.join("Ryujinx")
            }
        }
        "rpcs3" => {
            if mac_os {
                mac.join("rpcs3")
            } else {
                xdg_config.join("rpcs3")
            }
        }
        "pcsx2" => {
            if mac_os {
                mac
            } else {
                xdg_config
            }
        }
        "shadps4" => {
            if mac_os {
                mac.join("shadPS4")
            } else {
                xdg_data.join("shadPS4")
            }
        }
        "xenia" => xdg_data.join("Xenia"),
        // Cemu: its user data (keys.txt, mlc01); its settings are in the config folder next to it.
        "cemu" => {
            if mac_os {
                mac.join("Cemu")
            } else {
                xdg_data.join("Cemu")
            }
        }
        // Its PS Vita file system (ux0, vs0…).
        "vita3k" => {
            if mac_os {
                mac.join("Vita3K/Vita3K/fs")
            } else {
                xdg_data.join("Vita3K/Vita3K")
            }
        }
        "azahar" => {
            if mac_os {
                mac.join("Azahar")
            } else {
                xdg_data.join("azahar-emu")
            }
        }
        _ => base,
    }
}

/// Linux: the emulator's data and configuration in Borne's per-profile folder.
pub fn xdg_env(app: &Shared, profile: &str, program: &str) -> Vec<(String, String)> {
    if cfg!(target_os = "macos") || program == "retroarch" || program == "dolphin" {
        return vec![];
    }
    let base = app.paths.profiles().join(profile).join(program);
    vec![
        ("XDG_DATA_HOME".into(), base.join("data").to_string_lossy().into_owned()),
        ("XDG_CONFIG_HOME".into(), base.join("config").to_string_lossy().into_owned()),
        ("XDG_CACHE_HOME".into(), base.join("cache").to_string_lossy().into_owned()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_own_appimages_are_found() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("borne-appimg-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for f in ["pcsx2-Qt.AppImage", "Ryujinx.AppImage", "rpcs3-v0.0.34.AppImage", "duckstation-notes.txt", "Cemu.AppImage"] {
            std::fs::write(d.join(f), b"x").unwrap();
            std::fs::set_permissions(d.join(f), std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let dirs = [d.clone()];
        let n = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(user_appimage_in(&dirs, "pcsx2", &n(&["PCSX2"])), Some(d.join("pcsx2-Qt.AppImage")));
        assert_eq!(user_appimage_in(&dirs, "ryubing", &n(&["Ryujinx (Ryujinx)", "Ryubing"])), Some(d.join("Ryujinx.AppImage")));
        assert_eq!(user_appimage_in(&dirs, "rpcs3", &n(&["RPCS3"])), Some(d.join("rpcs3-v0.0.34.AppImage")));
        assert_eq!(user_appimage_in(&dirs, "duckstation", &n(&["DuckStation"])), None, "not an AppImage");
        assert_eq!(user_appimage_in(&dirs, "dolphin", &n(&["Dolphin"])), None);
        let _ = std::fs::remove_dir_all(d);
    }
}
