//! Linux and macOS.

use super::Signal;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};

// ---------- the machine ----------

/// Free space (bytes) on the filesystem containing `path`.
pub fn free_space(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` is a valid C string and `st` a correctly sized struct.
    let rc = unsafe { libc::statvfs(c.as_ptr(), &mut st) };
    #[allow(clippy::unnecessary_cast)] // types differ between Linux and macOS
    let free = st.f_bavail as u64 * st.f_frsize as u64;
    (rc == 0).then_some(free)
}

/// The machine's name (shown in RomM's device list).
pub fn hostname() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: valid 256-byte buffer; gethostname writes a NUL-terminated string.
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
    if rc == 0 {
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        let name = String::from_utf8_lossy(&buf[..end]).trim().trim_end_matches(".local").to_string();
        if !name.is_empty() {
            return name;
        }
    }
    "computer".into()
}

/// A path as people write it (nothing to change here).
pub fn plain_path(p: &Path) -> PathBuf {
    p.to_path_buf()
}

// ---------- files ----------

pub fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

/// The mode an archive gives a file (a program stays a program).
pub fn apply_archive_mode(path: &Path, mode: Option<u32>) {
    let mode = mode.unwrap_or(0o644);
    let _ = set_mode(path, mode & 0o777 | 0o600);
}

pub fn make_executable(path: &Path) {
    let _ = set_mode(path, 0o755);
}

/// Whether this file is a program that can be started.
pub fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.is_file() && path.metadata().map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

/// The executable bit a package's file carries in its part hash (`update::tree_hashes`).
pub fn exec_bit(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

/// A symbolic link (an archive's own links, a game file under another name).
pub fn symlink(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

/// `dst` reads as `src`: a symbolic link here.
pub fn link_or_copy(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(src, dst)
}

/// A file only this user can read (0600, its folder 0700 is the caller's), written atomically.
pub fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    // A name of its own: two writes at once (a save's token, a friend key) would otherwise
    // share one temp file, and a file already there would be truncated before being written.
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("secret");
    let tmp = path.with_file_name(format!("{stem}.{}.{}.tmp", std::process::id(), rand::random::<u32>()));
    {
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    set_mode(&tmp, 0o600)?;
    std::fs::rename(tmp, path)
}

/// What `write_private` wrote, as it was given (the file's mode is its protection here).
pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    Some(data.to_vec())
}

/// The system's file chooser (macOS: AppleScript; Linux: zenity or kdialog).
pub fn choose_file(title: &str) -> Result<String, String> {
    let out = if cfg!(target_os = "macos") {
        // The title goes inside an AppleScript string: its quotes and backslashes escaped.
        let quoted = title.replace('\\', "\\\\").replace('"', "\\\"");
        Command::new("osascript").arg("-e").arg(format!("POSIX path of (choose file with prompt \"{quoted}\")")).output()
    } else if crate::emulators::which("zenity").is_some() {
        Command::new("zenity").args(["--file-selection", "--title", title]).output()
    } else if crate::emulators::which("kdialog").is_some() {
        Command::new("kdialog").args(["--getopenfilename", ".", "--title", title]).output()
    } else {
        return Err("no file chooser on this system: type the file's path".into());
    };
    let out = out.map_err(|e| e.to_string())?;
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() || path.is_empty() {
        return Err("no file chosen".into());
    }
    Ok(path)
}

/// Whether a program of one of these names runs (Linux: `/proc`; macOS: never asked).
pub fn is_running(names: &[&str]) -> bool {
    let Ok(dir) = std::fs::read_dir("/proc") else { return false };
    dir.flatten().any(|e| std::fs::read_to_string(e.path().join("comm")).map(|c| names.contains(&c.trim())).unwrap_or(false))
}

// ---------- the game's processes ----------

/// Started in its own process group: stopping the game also stops what the emulator started
/// (Flatpak's sandbox, helper processes).
pub fn isolate(cmd: &mut Command) {
    std::os::unix::process::CommandExt::process_group(cmd, 0);
}

/// The processes of a game started with `isolate`: its process group.
pub struct Group {
    pgid: i32,
}

impl Group {
    pub fn adopt(child: &Child) -> Self {
        Group { pgid: child.id() as i32 }
    }

    pub fn signal(&self, s: Signal) {
        unsafe { libc::kill(-self.pgid, number(s)) };
    }

    /// Whether a process of the group still runs (a launcher may have handed the game on).
    pub fn alive(&self) -> bool {
        unsafe { libc::kill(-self.pgid, 0) == 0 }
    }
}

/// The same for a game started by an earlier run of Borne, by its first process.
pub fn group_alive(pid: u32) -> bool {
    pid > 1 && unsafe { libc::kill(-(pid as i32), 0) == 0 }
}

/// One process (macOS: the emulator `open` started, outside the group).
/// (Windows only: Linux and macOS give RetroArch its commands on its input.)
pub fn press_key(_name: &str) {}

pub fn signal_pid(pid: u32, s: Signal) {
    unsafe { libc::kill(pid as i32, number(s)) };
}

fn number(s: Signal) -> i32 {
    match s {
        Signal::Pause => libc::SIGSTOP,
        Signal::Resume => libc::SIGCONT,
        Signal::Close => libc::SIGTERM,
        Signal::Kill => libc::SIGKILL,
    }
}

/// Ended by a fault of its own (abort, segmentation fault…), not asked to: "signal 11".
pub fn crash(status: &ExitStatus) -> Option<String> {
    use std::os::unix::process::ExitStatusExt;
    status
        .signal()
        .filter(|n| [libc::SIGABRT, libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGFPE, libc::SIGTRAP].contains(n))
        .map(|n| format!("signal {n}"))
}

// ---------- Borne's own end ----------

static QUIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

extern "C" fn on_quit_signal(_: libc::c_int) {
    QUIT.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// From now on, the system's request to quit (SIGTERM, SIGINT, SIGHUP) is noted, not obeyed at
/// once: Borne closes its interface first (see `quit_asked`).
pub fn watch_quit_requests() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            unsafe { libc::signal(sig, on_quit_signal as *const () as libc::sighandler_t) };
        }
    });
}

pub fn quit_asked() -> bool {
    QUIT.load(std::sync::atomic::Ordering::SeqCst)
}

/// Nothing to do: a console program writes to its terminal.
pub fn attach_console() {}

/// The user's home.
pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// Asks the interface to close (it saves its settings); `Child::kill` ends it.
pub fn ask_to_end(child: &Child) {
    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
}

/// The interface ended by a signal to quit (the system's), not by a crash.
pub fn ended_by_signal(status: &ExitStatus) -> bool {
    use std::os::unix::process::ExitStatusExt;
    matches!(status.signal(), Some(libc::SIGTERM) | Some(libc::SIGINT) | Some(libc::SIGHUP) | Some(libc::SIGKILL))
}

/// The epoch of local midnight on the day `epoch` falls on. The zone's own history is consulted
/// (a daylight saving change makes a plain "now, minus today's hours" off by an hour, and
/// SQLite's own conversions know only the offset in force now).
pub fn local_midnight(epoch: i64) -> i64 {
    let off_at = |e: i64| -> Option<i64> {
        unsafe {
            let mut lt: libc::tm = std::mem::zeroed();
            (!libc::localtime_r(&(e as libc::time_t), &mut lt).is_null()).then_some(lt.tm_gmtoff as i64)
        }
    };
    let Some(off) = off_at(epoch) else { return 0 };
    let mut m = epoch + off;
    m -= m.rem_euclid(86_400);
    // The offset at that midnight may not be the one at `epoch` (the clocks changed since, at
    // two in the morning most years): a few steps settle on the true midnight.
    for _ in 0..4 {
        let Some(o) = off_at(m) else { break };
        let shift = (m + o).rem_euclid(86_400);
        if shift == 0 {
            return m;
        }
        m -= shift;
    }
    m
}
