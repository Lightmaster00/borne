//! What Borne asks of the operating system, in one place: free space and the machine's name,
//! file modes and links, private files, the game's processes (started apart, paused, closed,
//! stopped), a crash told from an ordinary end, and the request to quit.
//!
//! The same functions on every system: `unix.rs` (Linux, macOS) and `windows.rs`. The rest of
//! the core holds no system call of its own (but the Linux-only mount and pads, and the macOS
//! bundle handling, which only exist there).

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

/// What is asked of the game's processes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// Frozen while the player is asked whether to quit.
    Pause,
    /// Running again.
    Resume,
    /// Asked to quit (the emulator saves and closes).
    Close,
    /// Ended at once.
    Kill,
}

/// A program's file name on this system: `borne-ui` here, `borne-ui.exe` on Windows.
pub fn exe_name(name: &str) -> String {
    if cfg!(windows) && !name.to_ascii_lowercase().ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_named_for_the_system() {
        if cfg!(windows) {
            assert_eq!(exe_name("borne-ui"), "borne-ui.exe");
            assert_eq!(exe_name("Cemu.exe"), "Cemu.exe");
        } else {
            assert_eq!(exe_name("borne-ui"), "borne-ui");
        }
    }

    #[test]
    fn a_private_file_is_written_and_read_back() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("secret");
        write_private(&p, b"rmm_secret").unwrap();
        assert!(!std::fs::read(&p).unwrap().is_empty());
        assert_eq!(unprotect(&std::fs::read(&p).unwrap()).as_deref(), Some(&b"rmm_secret"[..]));
    }

    #[test]
    fn free_space_and_name_are_known() {
        assert!(free_space(&std::env::temp_dir()).unwrap_or(0) > 0);
        assert!(!hostname().is_empty());
    }

    #[test]
    fn a_link_reads_as_its_file() {
        let d = tempfile::tempdir().unwrap();
        let (f, l) = (d.path().join("game.iso"), d.path().join("game.bin"));
        std::fs::write(&f, b"data").unwrap();
        link_or_copy(&f, &l).unwrap();
        assert_eq!(std::fs::read(&l).unwrap(), b"data");
    }

    #[test]
    fn a_games_processes_are_paused_and_ended_together() {
        let mut cmd = if cfg!(windows) {
            let mut c = std::process::Command::new("ping");
            c.args(["-n", "60", "127.0.0.1"]);
            c
        } else {
            let mut c = std::process::Command::new("sh");
            // A launcher that hands the game to a child of its own.
            c.args(["-c", "sleep 60 & wait"]);
            c
        };
        cmd.stdout(std::process::Stdio::null());
        isolate(&mut cmd);
        let mut child = cmd.spawn().unwrap();
        let group = Group::adopt(&child);
        assert!(group.alive());
        group.signal(Signal::Pause);
        group.signal(Signal::Resume);
        group.signal(Signal::Kill);
        let _ = child.wait();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while group.alive() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(!group.alive(), "every process of the game ended");
    }
}
