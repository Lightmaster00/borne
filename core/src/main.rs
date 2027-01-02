// Windows: a windowed program (no console opens with it); `sys::attach_console` gives the
// command-line options their terminal back.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! Borne — core.
//!
//! Single entry point: the core opens its database, starts its local API (HTTP + WebSocket)
//! and its background tasks (gamepads, downloads, sync), then launches the QML UI
//! as a separate process and supervises it:
//!   - normal UI exit (code 0) -> the core stops;
//!   - crash -> restart; 2 crashes within a minute -> safe mode; 4 -> give up.
//!
//! Options:
//!   --no-ui           core only (prints the addresses; development and tests)
//!   --background     waits in the background and downloads while Borne is closed (background.rs)
//!   --add-to-steam    adds Borne to Steam as a non-Steam game (steam.rs) and exits
//!   --ui <binary>     path to the UI (default: <package>/bin/borne-ui)
//!   --version         prints the version, build and commit
//!   --part-hashes <package>   prints the hash of each part of a package (updates; CI checks)
//! Variables: BORNE_DATA_DIR (data root), BORNE_DEBUG_INPUT=1 (test route).

mod achievements;
mod api;
mod background;
mod backup;
mod bezel;
mod catalog;
mod cheats;
mod compat;
mod consoles;
mod controls;
mod criteria;
mod db;
mod devmode;
mod diag;
mod discover;
mod discs;
mod downloads;
mod editions;
mod elsewhere;
mod emuinstall;
mod emulators;
mod equipment;
mod events;
mod friends;
mod gamesettings;
mod hacks;
mod hardware;
mod hdvideo;
mod hygiene;
mod kids;
mod library;
mod logfile;
mod media;
mod mine;
mod models3d;
mod netplay;
mod nsz;
mod pad;
mod pairing;
mod paths;
mod perf;
mod playlog;
mod power;
mod ps2;
mod quitkey;
mod romm;
mod savecheck;
mod savecopies;
mod savesync;
mod screenscraper;
mod sdldb;
mod secrets;
mod state;
mod stats;
mod steam;
mod stream;
mod switchcheck;
mod sys;
mod systemfiles;
mod update;
mod wake;

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Locations inside the package.
///   Linux: <package>/bin/{borne,borne-ui}, <package>/resources, <package>/ui
///   macOS: Borne.app/Contents/MacOS/{borne,borne-ui}, Contents/Resources/resources, …/ui
struct Layout {
    ui_bin: PathBuf,
    resources: PathBuf,
    /// The interface's folder: its pictures (the consoles' bezels, `bezel.rs`) are read from here.
    ui: PathBuf,
}

fn layout() -> Layout {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok())
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    if exe_dir.file_name().map(|n| n == "MacOS").unwrap_or(false) {
        let res = exe_dir.parent().unwrap_or(&exe_dir).join("Resources");
        return Layout { ui_bin: exe_dir.join("borne-ui"), resources: res.join("resources"), ui: res.join("ui") };
    }
    let root = exe_dir.parent().map(PathBuf::from).unwrap_or_else(|| exe_dir.clone());
    Layout { ui_bin: root.join("bin").join(sys::exe_name("borne-ui")), resources: root.join("resources"), ui: root.join("ui") }
}

/// The package's `lib/spare`: the small X11 libraries Qt needs and a bare system does not have
/// (without libxkbcommon-x11 the interface does not start). Taken all together, and only when one
/// is missing here: the system's own, newer, are better where they are. Returns the interface's
/// LD_LIBRARY_PATH.
#[cfg(target_os = "linux")]
fn spare_libraries(ui_bin: &std::path::Path) -> Option<std::ffi::OsString> {
    let dir = ui_bin.parent()?.parent()?.join("lib/spare");
    let names: Vec<_> = std::fs::read_dir(&dir).ok()?.flatten().map(|f| f.file_name()).collect();
    let missing = names.iter().find(|n| !system_library(n))?;
    logfile::write("main", &format!("{} is not on this system: the package's own is used", missing.to_string_lossy()));
    let before = std::env::var_os("LD_LIBRARY_PATH").filter(|v| !v.is_empty());
    std::env::join_paths(std::iter::once(dir).chain(before.iter().flat_map(std::env::split_paths))).ok()
}

#[cfg(target_os = "linux")]
fn system_library(name: &std::ffi::OsStr) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(name) = std::ffi::CString::new(name.as_bytes()) else { return false };
    // SAFETY: a valid C string; these libraries do nothing when loaded, and are closed at once.
    unsafe {
        let library = libc::dlopen(name.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
        !library.is_null() && {
            libc::dlclose(library);
            true
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod spare_tests {
    use super::*;

    #[test]
    fn spare_libraries_only_when_one_is_missing() {
        let root = std::env::temp_dir().join(format!("borne-spare-{}", std::process::id()));
        let (ui, spare) = (root.join("bin/borne-ui"), root.join("lib/spare"));
        assert!(spare_libraries(&ui).is_none(), "a package without any");
        std::fs::create_dir_all(&spare).unwrap();
        std::fs::write(spare.join("libc.so.6"), "").unwrap();
        assert!(spare_libraries(&ui).is_none(), "the system has it");
        std::fs::write(spare.join("libborne-nowhere.so.1"), "").unwrap();
        let path = spare_libraries(&ui).unwrap();
        assert_eq!(std::env::split_paths(&path).next().unwrap(), spare);
        std::fs::remove_dir_all(&root).unwrap();
    }
}

fn random_token() -> String {
    use rand::RngExt;
    let mut rng = rand::rng();
    (0..32).map(|_| format!("{:x}", rng.random_range(0..16u8))).collect()
}

fn main() {
    state::mark_start();
    let args: Vec<String> = std::env::args().collect();
    // Windows: the update's second half, run from a copy of the new core once this one has quit
    // (its files are locked while it runs).
    #[cfg(windows)]
    if args.iter().any(|a| a == "--apply-update") {
        update::finish_windows_swap(&args);
        return;
    }
    if args.iter().skip(1).any(|a| a.starts_with("--")) {
        sys::attach_console();
    }
    if args.iter().any(|a| a == "--version") {
        println!("Borne {} (build {}, {})", update::VERSION, update::build(), update::COMMIT);
        return;
    }
    if let Some(pkg) = args.iter().position(|a| a == "--part-hashes").and_then(|i| args.get(i + 1)) {
        match update::tree_hashes(std::path::Path::new(pkg)) {
            Ok(h) => println!("{}", serde_json::to_string(&h).unwrap_or_default()),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let no_ui = args.iter().any(|a| a == "--no-ui");
    let layout = layout();
    // Adds Borne to Steam as a non-Steam game (install.sh runs it).
    if args.iter().any(|a| a == "--add-to-steam") {
        match steam::add(&layout.resources) {
            Ok(how) if how == "chimera" => {
                println!("Borne is added to Steam through Chimera: it shows after the next Steam session start.")
            }
            Ok(_) => println!("Borne is added to Steam: it shows the next time Steam starts."),
            Err(e) => {
                eprintln!("Borne was not added to Steam: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let ui_bin =
        args.iter().position(|a| a == "--ui").and_then(|i| args.get(i + 1)).map(PathBuf::from).unwrap_or_else(|| layout.ui_bin.clone());

    let paths = paths::Paths::from_env();
    if let Err(e) = paths.ensure() {
        crate::logfile::write("main", &format!("cannot create {}: {e}", paths.root.display()));
        std::process::exit(1);
    }
    // Before the log file: this process stays for days, the log is Borne's.
    if args.iter().any(|a| a == "--background") {
        background::resident(&paths);
        return;
    }
    let background_worker = args.iter().any(|a| a == "--background-worker");
    // The queue is one process's at a time: Borne's, or the background's while Borne is closed.
    let _queue = if background_worker {
        match background::guard(&paths) {
            Some(l) => Some(l),
            None => return,
        }
    } else {
        background::take_over(&paths)
    };
    logfile::init(paths.root.join("logs"));
    romm::load_certificate(&paths);
    // A panic anywhere (an API request, a background task) goes to the log file too, so that a
    // diagnostic report says what failed instead of only "core unreachable".
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        logfile::write("panic", &format!("thread {thread}: {info}"));
        default_hook(info);
    }));
    logfile::write(
        "start",
        &format!("Borne {} (build {}) on {} {}", update::VERSION, update::build(), std::env::consts::OS, std::env::consts::ARCH),
    );
    // A damaged database must not keep Borne from starting: it is set aside (kept for a bug
    // report) and a new one is made; the catalog comes back with the next sync.
    // One that is only out of reach (a full disk) is left as it is, for the next start.
    let db = db::Db::open(&paths.db()).or_else(|e| {
        if db::will_pass(&e) {
            return Err(std::io::Error::other(e.to_string()));
        }
        crate::logfile::write("main", &format!("unreadable local database: {e}; starting a new one"));
        let aside = paths.db().with_extension(format!("broken-{}", db::now()));
        std::fs::rename(paths.db(), &aside)?;
        for ext in ["db-wal", "db-shm"] {
            let _ = std::fs::remove_file(paths.db().with_extension(ext));
        }
        db::Db::open(&paths.db()).map_err(|e| std::io::Error::other(e.to_string()))
    });
    let db = db.unwrap_or_else(|e| {
        crate::logfile::write("main", &format!("no local database: {e}"));
        std::process::exit(1);
    });

    let app: state::Shared = Arc::new(state::App {
        paths,
        db,
        hub: events::Broadcaster::default(),
        pads: Arc::new(Mutex::new(pad::PadState::default())),
        resources: layout.resources.clone(),
        ui: layout.ui.clone(),
        pairing: Mutex::new(None),
        pairing_gen: AtomicU64::new(0),
        sync: Mutex::new(state::SyncState::default()),
        dl_cancel: Mutex::new(Default::default()),
        dl_pause: Mutex::new(Default::default()),
        dl_wake: (Mutex::new(false), Condvar::new()),
        online: AtomicBool::new(false),
        debug_input: std::env::var("BORNE_DEBUG_INPUT").as_deref() == Ok("1"),
    });

    if background_worker {
        background::worker(&app);
    }

    {
        let hub = app.hub.clone();
        let on_quit = app.clone();
        pad::spawn(
            move |json| hub.send(json),
            app.pads.clone(),
            move || {
                if emulators::playing() {
                    logfile::write("play", "quit chord: asking whether to quit");
                    emulators::ask_quit(&on_quit);
                }
            },
        );
    }

    // Escape during a game: Borne's question, not the emulator's menu.
    quitkey::spawn(app.clone());

    // Profiles named before names took a capital: given one.
    for p in app.db.profiles() {
        let c = api::capitalized(&p.name);
        if c != p.name {
            app.db.rename_profile(&p.id, &c);
        }
    }

    // ChimeraOS: Borne's Steam shortcut kept pointing at this copy.
    steam::keep_up_to_date(&app, &layout.resources);

    // Pick up the state left by the previous session.
    downloads::verify_local(&app);
    let requeued = app.db.requeue_interrupted();
    if requeued > 0 {
        app.db.log("download", &format!("{requeued} interrupted download(s) resumed"));
    }
    downloads::spawn_worker(app.clone());
    // The weekly configuration copy (the four last ones), never blocking the start.
    background(&app, "backup-weekly", |app| backup::weekly(app));
    stream::start(&app);
    update::start(&app);
    wake::watch(&app);
    // The save of a game that closed with Borne, and those RomM was not there for.
    background(&app, "savesync-resume", |app| savesync::resume(app));
    elsewhere::watch(&app);
    background(&app, "screenscraper-mend", |app| {
        screenscraper::cut_stored_hinges(app);
        screenscraper::trim_stored_spines(app);
        screenscraper::recut_cd_fronts(app);
    });
    emuinstall::set_http_cache(app.paths.root.join("cache/releases"));
    devmode::load(&app);
    emulators::migrate(&app);
    emuinstall::start_updates(&app);
    if app.client().is_some() {
        catalog::start_sync(&app);
    }

    let token = random_token();
    let http_port = api::start(app.clone(), token.clone()).expect("starting the HTTP API");
    let ws_port = events::start(token.clone(), app.hub.clone()).expect("starting the WebSocket");
    let api_url = format!("http://127.0.0.1:{http_port}/{token}");
    let ws_url = format!("ws://127.0.0.1:{ws_port}/{token}");
    crate::logfile::write("main", &format!("data {}", app.paths.root.display()));
    // The URLs carry the session token: they go to stderr (read by whoever launched the core,
    // e.g. tests) but never to the log file.
    eprintln!("[borne] API {api_url}");
    eprintln!("[borne] events {ws_url}");
    logfile::write("start", &format!("API on port {http_port}, events on port {ws_port}"));

    // A profile with friends listens from the start: a friend may invite at any time, and requests
    // still waiting are sent again. A profile without friends opens nothing on the network.
    background(&app, "netplay-serve", |app| {
        if let Some(p) = app.active_profile() {
            if !app.db.friends_of(&p.id).is_empty() {
                let _ = netplay::serve(app, &p.id);
            }
        }
    });

    if !no_ui {
        background(&app, "background-apply", |app| background::apply(app));
    }

    if no_ui {
        loop {
            std::thread::sleep(Duration::from_millis(500));
            if update::RESTART.load(std::sync::atomic::Ordering::SeqCst) {
                stream::stop();
                update::exec_new_core();
            }
        }
    }

    // A handheld (Steam Deck, ROG Ally…): the interface fills its screen even outside Game Mode
    // (the Deck's desktop), as gamescope makes it there.
    let handheld = matches!(hardware::detect(&[], &[]).machine.as_str(), "steamdeck" | "handheld");
    #[cfg(target_os = "linux")]
    let spare = spare_libraries(&ui_bin);
    let mut crashes: Vec<Instant> = vec![];
    loop {
        let safe_mode = crashes.iter().filter(|t| t.elapsed() < Duration::from_secs(60)).count() >= 2;
        if safe_mode {
            logfile::write("main", "safe mode: default theme");
        }
        let mut ui = Command::new(&ui_bin);
        #[cfg(target_os = "linux")]
        if let Some(path) = &spare {
            ui.env("LD_LIBRARY_PATH", path);
        }
        let status = ui
            .env("BORNE_API", &api_url)
            .env("BORNE_WS", &ws_url)
            .env("BORNE_SAFE_MODE", if safe_mode { "1" } else { "0" })
            .env("BORNE_UI_RESTARTS", crashes.len().to_string())
            .env("BORNE_HANDHELD", if handheld { "1" } else { "0" })
            .spawn()
            .and_then(|mut ui| wait_ui(&mut ui));
        match status {
            // Closed by the system (Steam's "Exit game", a log-out): Borne quits with it, never
            // starting its interface again behind the one closing it.
            Ok(s) if s.success() || stopped_by_system(&s) => {
                if !s.success() {
                    logfile::write("main", &format!("closed by the system ({s})"));
                }
                emulators::stop_and_save(Duration::from_secs(12));
                stop_stream_quickly();
                if update::RESTART.load(std::sync::atomic::Ordering::SeqCst) {
                    update::exec_new_core();
                }
                break;
            }
            Ok(s) => {
                logfile::write("ui", &format!("the UI stopped ({s}): restarting"));
                crashes.push(Instant::now());
            }
            Err(e) => {
                logfile::write("ui", &format!("cannot launch the UI {}: {e}", ui_bin.display()));
                std::process::exit(1);
            }
        }
        crashes.retain(|t| t.elapsed() < Duration::from_secs(60));
        if crashes.len() >= 4 {
            logfile::write("ui", "too many UI crashes: giving up");
            stream::stop();
            std::process::exit(1);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Waits for the interface; when the system asks Borne to quit meanwhile, the interface is closed
/// (it is given two seconds, then stopped) and its end returned.
fn wait_ui(ui: &mut std::process::Child) -> std::io::Result<std::process::ExitStatus> {
    sys::watch_quit_requests();
    let mut asked_at: Option<Instant> = None;
    loop {
        if let Some(s) = ui.try_wait()? {
            return Ok(s);
        }
        if sys::quit_asked() {
            match asked_at {
                None => {
                    asked_at = Some(Instant::now());
                    sys::ask_to_end(ui);
                }
                Some(t) if t.elapsed() > Duration::from_secs(2) => {
                    let _ = ui.kill();
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The interface ended by the system's request (to quit), not by a crash.
fn stopped_by_system(s: &std::process::ExitStatus) -> bool {
    sys::quit_asked() || sys::ended_by_signal(s)
}

/// A background thread: a panic in one of them (a database mid-migration, a file that moved)
/// ends that task and is written to the log, never takes Borne down with it.
fn background(app: &state::Shared, name: &'static str, f: impl FnOnce(&state::Shared) + Send + 'static) {
    let app = app.clone();
    if std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&app))).is_err() {
                logfile::write(name, "a background task failed (caught: Borne keeps running)");
            }
        })
        .is_err()
    {
        logfile::write(name, "the thread could not be started");
    }
}

/// The virtual mount stopped, without waiting more than two seconds for a read still under way
/// (a busy mount is left to the system, which drops it with the process).
fn stop_stream_quickly() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        stream::stop();
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(Duration::from_secs(2));
}
