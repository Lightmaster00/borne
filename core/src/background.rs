//! Downloads that go on with Borne closed, from the computer's start (Settings → Games & saves,
//! on by default).
//!
//! Three processes, never two at the same download:
//!   - Borne itself, which holds `run/borne.lock` for as long as it runs;
//!   - `borne --background`, started with the session: it only waits (no database, no network, a
//!     few MB) and, each time Borne is closed, starts the third;
//!   - `borne --background-worker`: the download queue alone, no interface, no pads, no API. It
//!     ends when nothing is left to download, and at once when Borne starts: Borne then takes the
//!     queue back where it stopped (a transfer resumes by range, as after a crash).
//!
//! The locks are the system's (released however the process ends). `run/stop` asks the background
//! process to end: the setting turned off, or an update about to replace its program (Windows).
//!
//! Started with the session by what the system has: a systemd user service on Linux (outside
//! Steam's own process tree, which would otherwise show Borne as still running), else a desktop
//! autostart entry; a LaunchAgent on macOS; the user's Run key on Windows.

use crate::paths::Paths;
use crate::state::Shared;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

const TICK: Duration = Duration::from_millis(500);
/// The worker's exit code when nothing is left to download.
const NOTHING_LEFT: i32 = 10;
/// The wait before asking again for downloads the network cut: from a minute (the computer just
/// started, its Wi-Fi not up yet) to half an hour.
const RETRY_FIRST: Duration = Duration::from_secs(60);
const RETRY_MAX: Duration = Duration::from_secs(1800);

// ---------- the locks ----------

fn run_dir(paths: &Paths) -> PathBuf {
    paths.root.join("run")
}

fn lock_file(paths: &Paths, name: &str) -> Option<File> {
    let dir = run_dir(paths);
    std::fs::create_dir_all(&dir).ok()?;
    File::options().read(true).write(true).create(true).truncate(false).open(dir.join(name)).ok()
}

/// The lock taken within `wait`, or None (another process holds it).
fn take(paths: &Paths, name: &str, wait: Duration) -> Option<File> {
    let f = lock_file(paths, name)?;
    let start = Instant::now();
    loop {
        match f.try_lock() {
            Ok(()) => return Some(f),
            Err(TryLockError::WouldBlock) if start.elapsed() < wait => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return None,
        }
    }
}

/// Whether a process holds this lock.
fn held(paths: &Paths, name: &str) -> bool {
    lock_file(paths, name).is_some_and(|f| matches!(f.try_lock_shared(), Err(TryLockError::WouldBlock)))
}

/// Borne starts: it takes the queue, the background worker ending first. Kept until Borne ends.
pub fn take_over(paths: &Paths) -> Option<File> {
    let mine = take(paths, "borne.lock", Duration::from_secs(2));
    if let Some(f) = &mine {
        // Seen by the background process even when Borne is closed again within its tick.
        let _ = f.set_modified(SystemTime::now());
    }
    if held(paths, "worker.lock") && take(paths, "worker.lock", Duration::from_secs(8)).is_none() {
        crate::logfile::write("background", "the background download did not end in time");
    }
    mine
}

fn last_start(paths: &Paths) -> Option<SystemTime> {
    std::fs::metadata(run_dir(paths).join("borne.lock")).and_then(|m| m.modified()).ok()
}

fn stop_asked(paths: &Paths) -> bool {
    run_dir(paths).join("stop").exists()
}

// ---------- `borne --background` ----------

/// Waits for Borne to be closed, and downloads what it left. Returns when asked to stop.
pub fn resident(paths: &Paths) {
    // Its own place, read now: an update puts another program there later.
    let Ok(exe) = std::env::current_exe().and_then(|p| p.canonicalize()) else { return };
    // Never in the package's folder, which an update renames.
    let _ = std::env::set_current_dir(crate::sys::home());
    let Some(_mine) = take(paths, "resident.lock", Duration::from_secs(2)) else { return };
    crate::sys::watch_quit_requests();
    let mut seen = None;
    let mut wait_until = Instant::now();
    loop {
        if stop_asked(paths) || crate::sys::quit_asked() {
            return;
        }
        // Something may be left at the first turn, then each time Borne has run since.
        if !held(paths, "borne.lock") && Instant::now() >= wait_until {
            let start = last_start(paths);
            if seen != Some(start) {
                match work(paths, &exe) {
                    Some(NOTHING_LEFT) => seen = Some(start),
                    // Borne took the queue back.
                    Some(0) => {}
                    // It failed (the program being replaced, a full disk…): not again at once.
                    _ => wait_until = Instant::now() + Duration::from_secs(60),
                }
            }
        }
        std::thread::sleep(TICK);
    }
}

/// Runs the worker to its end (stopped with this process); its exit code.
fn work(paths: &Paths, exe: &Path) -> Option<i32> {
    let mut child = Command::new(exe).arg("--background-worker").stdin(Stdio::null()).spawn().ok()?;
    loop {
        if let Ok(Some(s)) = child.try_wait() {
            return s.code();
        }
        if stop_asked(paths) || crate::sys::quit_asked() {
            let _ = child.kill();
            let _ = child.wait();
            return Some(0);
        }
        std::thread::sleep(TICK);
    }
}

// ---------- `borne --background-worker` ----------

/// Ends this process as soon as Borne wants the queue, or its background process is gone. None:
/// another worker runs. Before the database is opened.
pub fn guard(paths: &Paths) -> Option<File> {
    let mine = take(paths, "worker.lock", Duration::from_secs(1))?;
    let wanted = |p: &Paths| held(p, "borne.lock") || stop_asked(p) || !held(p, "resident.lock");
    if wanted(paths) {
        return None;
    }
    let paths = paths.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(200));
        if wanted(&paths) {
            // As a crash would: the partial files stay, the queue is taken back from them.
            std::process::exit(0);
        }
    });
    Some(mine)
}

/// The download queue to its end; downloads the network cut are asked again.
pub fn worker(app: &Shared) -> ! {
    let resumed = app.db.requeue_interrupted();
    if resumed > 0 {
        app.db.log("download", &format!("{resumed} download(s) go on with Borne closed"));
    }
    crate::downloads::spawn_worker(app.clone());
    // The save of a game closed with Borne, too.
    let saves = {
        let app = app.clone();
        std::thread::spawn(move || crate::savesync::resume(&app))
    };
    let mut wait = RETRY_FIRST;
    let mut next = Instant::now();
    loop {
        let list = app.db.downloads();
        let moving = list.iter().any(|d| matches!(d.state.as_str(), "queued" | "downloading" | "verifying" | "extracting"));
        let cut: Vec<i64> = list
            .iter()
            .filter(|d| d.state == "failed" && d.error.as_deref().is_some_and(crate::wake::cut_by_network))
            .map(|d| d.id)
            .collect();
        if !moving && cut.is_empty() && saves.is_finished() {
            std::process::exit(NOTHING_LEFT);
        }
        if !moving && Instant::now() >= next {
            if app.client().is_some_and(|c| c.heartbeat().is_ok()) {
                cut.iter().for_each(|id| {
                    crate::downloads::resume(app, *id);
                });
            }
            next = Instant::now() + wait;
            wait = (wait * 2).min(RETRY_MAX);
        } else if list.iter().any(|d| d.state == "downloading" && d.received > 0) {
            wait = RETRY_FIRST;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

// ---------- the setting ----------

pub fn enabled(app: &Shared) -> bool {
    app.db.setting("background").as_deref() != Some("off")
}

/// Why this copy cannot start with the computer, if it cannot.
pub fn unavailable() -> Option<&'static str> {
    if std::env::var_os("FLATPAK_ID").is_some() {
        return Some("not available in the Flatpak version yet");
    }
    // Tests and portable copies: nothing written in the session.
    if std::env::var_os("BORNE_DATA_DIR").is_some() || crate::update::build() == 0 {
        return Some("not available in this copy of Borne");
    }
    None
}

/// The setting applied: at each start of Borne (its place may have changed), and when changed.
pub fn apply(app: &Shared) {
    if unavailable().is_some() {
        return;
    }
    let (paths, on) = (app.paths.clone(), enabled(app));
    let result = if on {
        let _ = std::fs::remove_file(run_dir(&paths).join("stop"));
        autostart::install(&crate::steam::launcher(), held(&paths, "resident.lock"))
    } else {
        stop(&paths);
        autostart::remove()
    };
    if let Err(e) = result {
        app.db.log("background", &format!("start with the computer: {e}"));
    }
}

/// The background process ended (at most five seconds), until `apply` starts it again.
pub fn stop(paths: &Paths) {
    if held(paths, "resident.lock") {
        let _ = std::fs::write(run_dir(paths).join("stop"), b"");
        let _ = take(paths, "resident.lock", Duration::from_secs(5));
    }
}

// ---------- started with the session ----------

/// Linux: a systemd user service, else a desktop entry in the autostart folder.
#[cfg(all(unix, not(target_os = "macos")))]
mod autostart {
    use super::*;

    const UNIT: &str = "borne-background.service";

    fn config_home() -> PathBuf {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| crate::sys::home().join(".config"))
    }
    fn unit_file() -> PathBuf {
        config_home().join("systemd/user").join(UNIT)
    }
    fn desktop_file() -> PathBuf {
        config_home().join("autostart/borne-background.desktop")
    }

    /// `systemctl --user`, without what Steam puts in its games' environment.
    fn systemctl(args: &[&str]) -> bool {
        let mut c = Command::new("systemctl");
        c.arg("--user").args(args).env_remove("LD_PRELOAD").env_remove("LD_LIBRARY_PATH");
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        c.status().is_ok_and(|s| s.success())
    }

    /// Written only when it changes; whether it did.
    fn write(path: &Path, text: &str) -> Result<bool, String> {
        if std::fs::read_to_string(path).is_ok_and(|t| t == text) {
            return Ok(false);
        }
        std::fs::create_dir_all(path.parent().unwrap_or(path)).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())?;
        Ok(true)
    }

    /// A word of an ExecStart line: quoted, its specifiers and variables taken as they are.
    pub(super) fn unit_word(s: &str) -> String {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%").replace('$', "$$"))
    }

    pub(super) fn unit(program: &Path) -> String {
        format!(
            "[Unit]\nDescription=Borne: downloads with Borne closed\n\n[Service]\nExecStart={} --background\nNice=10\nRestart=on-failure\nRestartSec=30\n\n[Install]\nWantedBy=default.target\n",
            unit_word(&program.to_string_lossy())
        )
    }

    pub(super) fn desktop(program: &Path) -> String {
        // The desktop entry's own quoting, its field codes (%) doubled.
        let p = program.to_string_lossy().replace('\\', "\\\\\\\\").replace('"', "\\\\\"").replace('`', "\\\\`").replace('$', "\\\\$");
        format!(
            "[Desktop Entry]\nType=Application\nName=Borne (downloads)\nExec=\"{}\" --background\nNoDisplay=true\n",
            p.replace('%', "%%")
        )
    }

    pub fn install(program: &Path, running: bool) -> Result<(), String> {
        if systemctl(&["show-environment"]) {
            let _ = std::fs::remove_file(desktop_file());
            if write(&unit_file(), &unit(program))? {
                systemctl(&["daemon-reload"]);
                if !systemctl(&["enable", UNIT]) {
                    return Err("systemd refused the service".into());
                }
            }
            if !running && !systemctl(&["start", UNIT]) {
                return Err("systemd did not start the service".into());
            }
            return Ok(());
        }
        write(&desktop_file(), &desktop(program))?;
        // Under Steam, a process left behind would show Borne as still running: it starts with
        // the next session.
        if !running && std::env::var_os("SteamGameId").is_none() {
            let mut c = Command::new(program);
            c.arg("--background").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            crate::sys::isolate(&mut c);
            c.spawn().map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn remove() -> Result<(), String> {
        let _ = std::fs::remove_file(desktop_file());
        if unit_file().exists() {
            systemctl(&["disable", "--now", UNIT]);
            std::fs::remove_file(unit_file()).map_err(|e| e.to_string())?;
            systemctl(&["daemon-reload"]);
        }
        Ok(())
    }
}

/// macOS: a LaunchAgent.
#[cfg(target_os = "macos")]
mod autostart {
    use super::*;

    const LABEL: &str = "io.github.lightmaster00.borne.background";

    fn file() -> PathBuf {
        crate::sys::home().join("Library/LaunchAgents").join(format!("{LABEL}.plist"))
    }
    fn domain() -> String {
        format!("gui/{}", unsafe { libc::getuid() })
    }
    fn launchctl(args: &[&str]) -> bool {
        Command::new("launchctl").args(args).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
    }

    pub fn install(program: &Path, running: bool) -> Result<(), String> {
        let p = program.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let text = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>{LABEL}</string>\n<key>ProgramArguments</key><array><string>{p}</string><string>--background</string></array>\n<key>RunAtLoad</key><true/>\n<key>ProcessType</key><string>Background</string>\n</dict></plist>\n"
        );
        let path = file();
        let service = format!("{}/{LABEL}", domain());
        if std::fs::read_to_string(&path).map_or(true, |t| t != text) {
            std::fs::create_dir_all(path.parent().unwrap_or(&path)).map_err(|e| e.to_string())?;
            std::fs::write(&path, text).map_err(|e| e.to_string())?;
            launchctl(&["bootout", &service]);
        } else if running {
            return Ok(());
        }
        // Loaded (it starts then), or loaded already and ended: started again.
        if launchctl(&["bootstrap", &domain(), &path.to_string_lossy()]) || launchctl(&["kickstart", &service]) {
            return Ok(());
        }
        Err("launchd did not start it".into())
    }

    pub fn remove() -> Result<(), String> {
        if file().exists() {
            launchctl(&["bootout", &format!("{}/{LABEL}", domain())]);
            std::fs::remove_file(file()).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

/// Windows: the user's Run key.
#[cfg(windows)]
mod autostart {
    use super::*;
    use std::os::windows::process::CommandExt;

    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "BorneBackground";
    const NO_WINDOW: u32 = 0x0800_0000;

    fn reg(args: &[&str]) -> bool {
        Command::new("reg")
            .args(args)
            .creation_flags(NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    pub fn install(program: &Path, running: bool) -> Result<(), String> {
        let line = format!("\"{}\" --background", program.display());
        let now = crate::sys::user_registry_string(r"Software\Microsoft\Windows\CurrentVersion\Run", NAME);
        // Quoted by the standard library as one argument, its quotes escaped.
        if now.as_deref() != Some(line.as_str()) && !reg(&["add", KEY, "/v", NAME, "/t", "REG_SZ", "/d", &line, "/f"]) {
            return Err("the registry refused it".into());
        }
        if !running {
            Command::new(program)
                .arg("--background")
                .creation_flags(NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn remove() -> Result<(), String> {
        reg(&["delete", KEY, "/v", NAME, "/f"]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths() -> (tempfile::TempDir, Paths) {
        let d = tempfile::tempdir().unwrap();
        let p = Paths { root: d.path().to_path_buf() };
        (d, p)
    }

    #[test]
    fn a_lock_is_seen_while_held_and_free_after() {
        let (_d, p) = paths();
        assert!(!held(&p, "borne.lock"));
        let l = take_over(&p).expect("Borne alone");
        assert!(held(&p, "borne.lock"));
        assert!(take(&p, "borne.lock", Duration::ZERO).is_none(), "a second one waits");
        drop(l);
        assert!(!held(&p, "borne.lock"));
    }

    #[test]
    fn a_worker_never_starts_beside_borne_or_alone() {
        let (_d, p) = paths();
        assert!(guard(&p).is_none(), "no background process");
        let resident = take(&p, "resident.lock", Duration::ZERO).unwrap();
        let borne = take_over(&p).unwrap();
        assert!(guard(&p).is_none(), "Borne runs");
        drop((resident, borne));
    }

    #[test]
    fn each_start_of_borne_is_noticed() {
        let (_d, p) = paths();
        assert_eq!(last_start(&p), None);
        drop(take_over(&p));
        let first = last_start(&p);
        std::thread::sleep(Duration::from_millis(30));
        drop(take_over(&p));
        assert!(first.is_some() && last_start(&p) > first);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn the_program_is_quoted_in_the_service() {
        let u = autostart::unit(Path::new("/home/a b/50% $x/Borne/borne"));
        assert!(u.contains("ExecStart=\"/home/a b/50%% $$x/Borne/borne\" --background\n"), "{u}");
        assert!(autostart::desktop(Path::new("/home/a b/borne")).contains("Exec=\"/home/a b/borne\" --background\n"));
    }
}
