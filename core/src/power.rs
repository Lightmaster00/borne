//! The computer put to sleep or turned off from Borne, at once or when the downloads are finished.
//!
//! Linux: logind, asked first whether this session may (a couch console's is; a remote one is
//! not). macOS: System Events. Windows: `shutdown` and `SetSuspendState`. Nothing is offered where
//! it cannot be done.

use crate::state::Shared;
use serde_json::{json, Value};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

/// Told on screen this long before the computer turns off by itself.
const WARNING: u64 = 60;
/// The wait for the downloads under way (0: none). A new one replaces it, a cancel ends it.
static WAITING: AtomicU64 = AtomicU64::new(0);
static NEXT: AtomicU64 = AtomicU64::new(1);

fn command(program: &str, args: &[&str]) -> Command {
    let mut c = Command::new(program);
    // The system's programs with the system's libraries, not Borne's.
    c.args(args).stdin(Stdio::null()).stderr(Stdio::null()).env_remove("LD_PRELOAD").env_remove("LD_LIBRARY_PATH");
    c
}

#[cfg(target_os = "linux")]
fn may(method: &str) -> bool {
    let args = ["--system", "call", "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", method];
    command("busctl", &args).output().is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).contains("\"yes\""))
}

/// (sleep, turn off): what this computer lets Borne do. Asked once.
fn can() -> (bool, bool) {
    static CAN: OnceLock<(bool, bool)> = OnceLock::new();
    #[cfg(target_os = "linux")]
    return *CAN.get_or_init(|| (may("CanSuspend"), may("CanPowerOff")));
    #[cfg(not(target_os = "linux"))]
    *CAN.get_or_init(|| (true, true))
}

fn run(off: bool) -> bool {
    #[cfg(target_os = "linux")]
    let mut c = command("systemctl", &[if off { "poweroff" } else { "suspend" }]);
    #[cfg(target_os = "macos")]
    let mut c = command(
        "osascript",
        &["-e", if off { "tell application \"System Events\" to shut down" } else { "tell application \"System Events\" to sleep" }],
    );
    #[cfg(windows)]
    let mut c =
        if off { command("shutdown", &["/s", "/t", "0"]) } else { command("rundll32.exe", &["powrprof.dll,SetSuspendState", "0,1,0"]) };
    c.stdout(Stdio::null()).status().is_ok_and(|s| s.success())
}

pub fn view() -> Value {
    let (sleep, off) = can();
    json!({ "sleep": sleep, "off": off, "after_downloads": WAITING.load(Ordering::SeqCst) != 0 })
}

/// Downloads still moving or about to (a paused or failed one waits for the player).
fn downloading(app: &Shared) -> bool {
    app.db.downloads().iter().any(|d| ["queued", "downloading", "verifying", "extracting"].contains(&d.state.as_str()))
}

/// What the player asks: "sleep", "off", "off_after_downloads", "cancel" (of that wait).
pub fn ask(app: &Shared, action: &str) -> Result<(), String> {
    let (sleep, off) = can();
    WAITING.store(0, Ordering::SeqCst);
    match action {
        "cancel" => {}
        "sleep" | "off" if crate::emulators::playing() => return Err("a game is running: quit it first".into()),
        "sleep" if sleep => {
            app.db.log("power", "the computer goes to sleep");
            if !run(false) {
                return Err("the system refused".into());
            }
        }
        "off" if off => turn_off(app)?,
        "off_after_downloads" if off => {
            let me = NEXT.fetch_add(1, Ordering::SeqCst);
            WAITING.store(me, Ordering::SeqCst);
            let app = app.clone();
            std::thread::spawn(move || wait(&app, me));
        }
        "sleep" | "off" | "off_after_downloads" => return Err("this computer does not let Borne do that".into()),
        _ => return Err("unknown action".into()),
    }
    Ok(())
}

fn turn_off(app: &Shared) -> Result<(), String> {
    app.db.log("power", "the computer turns off");
    if run(true) {
        Ok(())
    } else {
        Err("the system refused".into())
    }
}

fn wait(app: &Shared, me: u64) {
    if until_done(
        me,
        || downloading(app) || crate::emulators::playing(),
        |left| app.emit(json!({ "type": "power", "seconds": left })),
        Duration::from_secs(1),
    ) {
        WAITING.store(0, Ordering::SeqCst);
        if let Err(e) = turn_off(app) {
            app.emit(json!({ "type": "power", "error": e }));
        }
    }
}

/// Waits for the work to end, then warns for a minute; new work puts it back to waiting. False
/// when the player called it off.
fn until_done(me: u64, busy: impl Fn() -> bool, warn: impl Fn(u64), tick: Duration) -> bool {
    let mine = || WAITING.load(Ordering::SeqCst) == me;
    let mut left = WARNING;
    while mine() {
        if busy() {
            if left < WARNING {
                warn(0);
            }
            left = WARNING;
        } else if left == 0 {
            return true;
        } else {
            // On screen at the first second, then the count.
            warn(left);
            left -= 1;
        }
        std::thread::sleep(tick);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[test]
    fn turns_off_after_the_work_and_a_warning_unless_called_off() {
        let turns = Cell::new(0);
        let warned = RefCell::new(vec![]);
        // Busy, idle for a while, busy again (a download added), then idle for good.
        let busy = || {
            turns.set(turns.get() + 1);
            turns.get() < 5 || (10..15).contains(&turns.get())
        };
        WAITING.store(u64::MAX, Ordering::SeqCst);
        assert!(until_done(u64::MAX, busy, |s| warned.borrow_mut().push(s), Duration::ZERO));
        let w = warned.borrow();
        assert_eq!(w[..6], [60, 59, 58, 57, 56, 0], "the warning goes away when work comes back");
        assert_eq!((w[6], w.len()), (60, 66), "then a whole minute");
        // Called off while it waits.
        let calls = Cell::new(0);
        let busy = || {
            calls.set(calls.get() + 1);
            if calls.get() == 3 {
                WAITING.store(0, Ordering::SeqCst);
            }
            false
        };
        assert!(!until_done(u64::MAX, busy, |_| (), Duration::ZERO));
    }
}
