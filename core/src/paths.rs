//! Data locations (XDG).
//!
//!   ~/.local/share/borne/
//!     state.db          local database (catalog, profiles, downloads)
//!     library/<platform>/<rom_id>/   downloaded games (shared between profiles)
//!     media/covers/     cached covers
//!     secrets/          RomM tokens (0600), never in the database
//!     profiles/<id>/    per-profile saves and states (stage 2)
//!     mount/            Borne virtual mount: linked games read from RomM on demand (Linux)
//!     cache/stream/     blocks of linked games already read (bounded)
//!
//! BORNE_DATA_DIR overrides the root (tests, portable installs).

use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn from_env() -> Self {
        let root = std::env::var_os("BORNE_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("borne"));
        Self { root }
    }

    pub fn db(&self) -> PathBuf {
        self.root.join("state.db")
    }
    pub fn library(&self) -> PathBuf {
        self.root.join("library")
    }
    pub fn covers(&self) -> PathBuf {
        self.root.join("media").join("covers")
    }
    /// Game screenshots, fetched from RomM when a game page shows them.
    pub fn screenshots(&self) -> PathBuf {
        self.root.join("media").join("screenshots")
    }
    /// Trailers fetched from RomM (with the profile's token), played from here.
    pub fn videos(&self) -> PathBuf {
        self.root.join("media").join("videos")
    }
    /// Box scans and artwork fetched from RomM (spine, back, fanart, logo, cartridge).
    pub fn art(&self) -> PathBuf {
        self.root.join("media").join("art")
    }
    pub fn secrets(&self) -> PathBuf {
        self.root.join("secrets")
    }
    pub fn profiles(&self) -> PathBuf {
        self.root.join("profiles")
    }
    /// Borne virtual mount: linked games, read from RomM on demand.
    pub fn mount(&self) -> PathBuf {
        self.root.join("mount")
    }
    /// Blocks of linked games already read (bounded cache).
    pub fn stream_cache(&self) -> PathBuf {
        self.root.join("cache").join("stream")
    }
    pub fn reports(&self) -> PathBuf {
        self.root.join("reports")
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        for d in [
            self.root.clone(),
            self.library(),
            self.covers(),
            self.screenshots(),
            self.art(),
            self.videos(),
            self.profiles(),
            self.reports(),
            self.stream_cache(),
        ] {
            std::fs::create_dir_all(d)?;
        }
        std::fs::create_dir_all(self.secrets())?;
        set_mode(&self.secrets(), 0o700)
    }
}

/// Writes a file whole or not at all: into a temporary file beside it, flushed to the disk, then
/// renamed over it. A crash or a power cut never leaves an emulator's configuration, a save or a
/// setting half written. A link is followed: its target is written, the link stays.
pub fn write_atomic(path: impl AsRef<std::path::Path>, contents: impl AsRef<[u8]>) -> std::io::Result<()> {
    use std::io::Write;
    let path = path.as_ref();
    let target = match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => std::fs::canonicalize(path)?,
        _ => path.to_path_buf(),
    };
    let name = target.file_name().ok_or_else(|| std::io::Error::other("not a file path"))?;
    let tmp = target.with_file_name(format!(".{}.{}.tmp", name.to_string_lossy(), std::process::id()));
    let written = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(contents.as_ref())?;
        f.sync_all()?;
        // Keeps the permissions of the file it replaces (a script stays executable).
        if let Ok(m) = std::fs::metadata(&target) {
            let _ = std::fs::set_permissions(&tmp, m.permissions());
        }
        std::fs::rename(&tmp, &target)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

pub fn set_mode(path: &std::path::Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

/// Free space (bytes) on the filesystem containing `path`.
pub fn free_space(path: &std::path::Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` is a valid C string and `st` a correctly sized struct.
    let rc = unsafe { libc::statvfs(c.as_ptr(), &mut st) };
    #[allow(clippy::unnecessary_cast)] // types differ between Linux and macOS
    let free = st.f_bavail as u64 * st.f_frsize as u64;
    (rc == 0).then_some(free)
}

/// Stable machine identifier (for the RomM device identifier).
/// Linux: machine-id. Elsewhere (macOS): a random identifier created once and kept
/// in the data directory.
pub fn machine_id(paths: &Paths) -> String {
    for p in ["/etc/machine-id", "/var/lib/dbus/machine-id"] {
        if let Ok(s) = std::fs::read_to_string(p) {
            let s = s.trim();
            if !s.is_empty() {
                return s.to_string();
            }
        }
    }
    let file = paths.root.join("device-id");
    if let Ok(s) = std::fs::read_to_string(&file) {
        if !s.trim().is_empty() {
            return s.trim().to_string();
        }
    }
    use rand::RngExt;
    let mut rng = rand::rng();
    let id: String = (0..32).map(|_| format!("{:x}", rng.random_range(0..16u8))).collect();
    let _ = std::fs::write(&file, &id);
    id
}

/// Machine name (shown in RomM's device list).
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

#[cfg(test)]
mod tests {
    #[test]
    fn writes_atomically() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("retroarch.cfg");
        super::write_atomic(&f, "a = 1\n").unwrap();
        super::write_atomic(&f, "a = 2\n").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "a = 2\n");
        // Through a link: the target changes, the link stays.
        let l = d.path().join("link.cfg");
        std::os::unix::fs::symlink(&f, &l).unwrap();
        super::write_atomic(&l, "a = 3\n").unwrap();
        assert!(std::fs::symlink_metadata(&l).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "a = 3\n");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2, "no temporary file left");
    }
}
