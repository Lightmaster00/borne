//! A game's video in high definition, when the player asks for it (Settings → Library → Videos in
//! HD; off by default): RomM knows the YouTube address of many games' trailers (IGDB's), and
//! ScreenScraper's captures are often 360 to 480 lines, coarse on a television.
//!
//! YouTube's terms do not allow downloading its videos: the setting says so, and nothing here runs
//! until the player turns it on.
//!
//! The work is yt-dlp's, with Deno (it solves the page's scripts) and the system's FFmpeg (picture
//! and sound come apart). Both programs are taken from their GitHub releases, checked against the
//! checksums published with them, and kept in `tools/video/` of the data folder.
//!
//! A page never waits: the video known so far plays, the better one is fetched behind it (one at a
//! time, never during a game) and announced by a `video` event. A video that has 720 lines or more
//! already is kept: nothing is fetched for its game.

use crate::state::Shared;
use serde_json::{json, Value};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

/// The lines from which a video is good enough on a television.
const GOOD: u32 = 720;
/// The videos kept on disk when these are on (about 60 MB each), the oldest removed past it.
const KEEP: u64 = 6 * 1024 * 1024 * 1024;

const DAY: i64 = 86_400;

pub fn enabled(app: &Shared) -> bool {
    app.db.setting("hd_videos").as_deref() == Some("on") && unavailable().is_none()
}

/// The programs' release files for this computer: (yt-dlp's, Deno's).
fn files() -> Option<(&'static str, &'static str)> {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some(("yt-dlp_linux", "deno-x86_64-unknown-linux-gnu.zip"))
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some(("yt-dlp_macos", "deno-aarch64-apple-darwin.zip"))
    } else if cfg!(all(windows, target_arch = "x86_64")) {
        Some(("yt-dlp.exe", "deno-x86_64-pc-windows-msvc.zip"))
    } else {
        None
    }
}

/// Why this computer cannot have them.
pub fn unavailable() -> Option<&'static str> {
    if files().is_none() {
        return Some("not available for this computer");
    }
    crate::emulators::which("ffmpeg").is_none().then_some("FFmpeg is not installed on this computer")
}

static STATE: Mutex<String> = Mutex::new(String::new());

fn set_state(app: &Shared, s: &str) {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = s.into();
    app.emit(json!({ "type": "emulators" })); // the settings read again
}

/// For the settings: {on, error, state} (state: "", "preparing", or why it failed).
pub fn view(app: &Shared) -> Value {
    json!({ "on": app.db.setting("hd_videos").as_deref() == Some("on"), "error": unavailable(),
            "state": *STATE.lock().unwrap_or_else(|e| e.into_inner()) })
}

pub fn set(app: &Shared, on: bool) {
    app.db.set_setting("hd_videos", if on { "on" } else { "off" });
    if on && enabled(app) {
        let app = app.clone();
        std::thread::spawn(move || {
            let _ = tools(&app, false);
        });
    }
}

struct Tools {
    ytdlp: PathBuf,
    deno: PathBuf,
}

/// The checksum of `file` in a published list ("<sha256>  <file>" lines, or one alone).
fn checksum(list: &str, file: &str) -> Option<String> {
    let hex = |w: &&str| w.len() == 64 && w.bytes().all(|b| b.is_ascii_hexdigit());
    list.lines()
        .find(|l| l.split_whitespace().any(|w| w.trim_start_matches('*') == file))
        .and_then(|l| l.split_whitespace().find(hex))
        .map(str::to_lowercase)
}

/// Downloads `url` to `dest` unless what is there already matches the published checksum.
/// Returns whether it was replaced.
fn checked(url: &str, sums: &str, name: &str, dest: &Path, note: &Path) -> Result<bool, String> {
    let list = dest.with_extension("sums");
    crate::emuinstall::fetch_file(sums, &list)?;
    let text = std::fs::read_to_string(&list).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&list);
    let want = checksum(&text?, name).ok_or("the download does not match its published checksum")?;
    if std::fs::read_to_string(note).is_ok_and(|n| n.trim() == want) {
        return Ok(false);
    }
    crate::emuinstall::fetch_file(url, dest)?;
    let got = crate::emuinstall::sha256_bytes(&std::fs::read(dest).map_err(|e| e.to_string())?);
    if got != want {
        let _ = std::fs::remove_file(dest);
        return Err("the download does not match its published checksum".into());
    }
    std::fs::write(note, want).map_err(|e| e.to_string())?;
    Ok(true)
}

/// The two programs, fetched the first time and looked at again each week (`now`: at once, for a
/// download that failed: YouTube changes, yt-dlp follows).
fn tools(app: &Shared, now: bool) -> Result<Tools, String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (yt, dn) = files().ok_or("not available for this computer")?;
    let dir = app.paths.root.join("tools/video");
    let exe = |n: &str| dir.join(crate::sys::exe_name(n));
    let t = Tools { ytdlp: exe("yt-dlp"), deno: exe("deno") };
    let there = t.ytdlp.is_file() && t.deno.is_file();
    let checked_at: i64 = app.db.setting("hd_videos_checked").and_then(|s| s.parse().ok()).unwrap_or(0);
    let age = crate::db::now() - checked_at;
    if there && age < if now { DAY } else { 7 * DAY } {
        return Ok(t);
    }
    if !there {
        set_state(app, "preparing");
    }
    let r = (|| -> Result<(), String> {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let base = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";
        let new = dir.join("yt-dlp.new");
        if !t.ytdlp.is_file() {
            let _ = std::fs::remove_file(dir.join("yt-dlp.sha256"));
        }
        if checked(&format!("{base}/{yt}"), &format!("{base}/SHA2-256SUMS"), yt, &new, &dir.join("yt-dlp.sha256"))? {
            crate::sys::make_executable(&new);
            std::fs::rename(&new, &t.ytdlp).map_err(|e| e.to_string())?;
        }
        let base = format!("https://github.com/denoland/deno/releases/latest/download/{dn}");
        let zip = dir.join("deno.zip");
        if !t.deno.is_file() {
            let _ = std::fs::remove_file(dir.join("deno.sha256"));
        }
        if checked(&base, &format!("{base}.sha256sum"), dn, &zip, &dir.join("deno.sha256"))? {
            let r = take_deno(&zip, &t.deno);
            let _ = std::fs::remove_file(&zip);
            if r.is_err() {
                let _ = std::fs::remove_file(dir.join("deno.sha256"));
            }
            r?;
        }
        Ok(())
    })();
    if let Err(e) = &r {
        app.db.log("video", &format!("yt-dlp and Deno: {e}"));
        if !there {
            set_state(app, e);
            return Err(e.clone());
        }
    }
    app.db.set_setting("hd_videos_checked", &crate::db::now().to_string());
    if !there {
        app.db.log("video", "yt-dlp and Deno ready");
        set_state(app, "");
    }
    Ok(t)
}

/// Deno's release holds one file: the program.
fn take_deno(zip: &Path, dest: &Path) -> Result<(), String> {
    let f = std::fs::File::open(zip).map_err(|e| e.to_string())?;
    let mut a = zip::ZipArchive::new(f).map_err(|e| format!("unreadable archive: {e}"))?;
    let mut e = a.by_name(&crate::sys::exe_name("deno")).map_err(|e| e.to_string())?;
    let new = dest.with_extension("new");
    let mut w = std::fs::File::create(&new).map_err(|e| e.to_string())?;
    std::io::copy(&mut e, &mut w).map_err(|e| e.to_string())?;
    drop(w);
    crate::sys::make_executable(&new);
    std::fs::rename(&new, dest).map_err(|e| e.to_string())
}

/// A YouTube video's id: eleven letters, figures, dashes or underscores.
pub fn valid_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The YouTube video RomM knows for this game (any version's).
fn id_of(app: &Shared, rom_id: i64) -> Option<String> {
    let g = app.db.game(rom_id)?;
    std::iter::once(g.rom_id).chain(app.db.group(&g.group_key).into_iter().map(|v| v.rom_id)).find_map(|r| {
        let extra: Value = serde_json::from_str(&app.db.game_extra(r)?).ok()?;
        extra["youtube"].as_str().filter(|i| valid_id(i)).map(String::from)
    })
}

/// The lines of an .mp4 (the height its video track says), without a decoder. None: not told.
pub fn lines(path: &Path) -> Option<u32> {
    let mut f = std::fs::File::open(path).ok()?;
    let end = f.metadata().ok()?.len();
    /// The boxes from `at` to `end`: (type, start of the content, end).
    fn boxes(f: &mut std::fs::File, mut at: u64, end: u64) -> Vec<([u8; 4], u64, u64)> {
        let mut out = vec![];
        while at + 8 <= end && out.len() < 1000 {
            let mut h = [0u8; 16];
            if f.seek(SeekFrom::Start(at)).is_err() || f.read_exact(&mut h[..8]).is_err() {
                break;
            }
            let (mut size, mut head) = (u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64, 8);
            if size == 1 {
                if f.read_exact(&mut h[8..]).is_err() {
                    break;
                }
                size = u64::from_be_bytes(h[8..].try_into().unwrap());
                head = 16;
            } else if size == 0 {
                size = end - at;
            }
            let Some(stop) = at.checked_add(size).filter(|s| size >= head && *s <= end) else { break };
            out.push(([h[4], h[5], h[6], h[7]], at + head, stop));
            at = stop;
        }
        out
    }
    let (_, a, b) = boxes(&mut f, 0, end).into_iter().find(|x| &x.0 == b"moov")?;
    let mut best = 0;
    for (_, a, b) in boxes(&mut f, a, b).into_iter().filter(|x| &x.0 == b"trak") {
        for (_, _, b) in boxes(&mut f, a, b).into_iter().filter(|x| &x.0 == b"tkhd") {
            // Its last eight bytes: width and height, 16.16.
            let mut h = [0u8; 4];
            if f.seek(SeekFrom::Start(b.checked_sub(4)?)).is_ok() && f.read_exact(&mut h).is_ok() {
                best = best.max(u32::from_be_bytes(h) >> 16);
            }
        }
    }
    (best > 0).then_some(best)
}

/// What yt-dlp is asked: 1080 lines at most, 720 at least, H.264 first (every card decodes it).
fn arguments(t: &Tools, ffmpeg: &Path, cache: &Path, out: &Path, id: &str) -> Vec<String> {
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let mut a: Vec<String> =
        ["--ignore-config", "--no-playlist", "--no-progress", "--quiet", "--no-warnings", "--no-mtime"].map(String::from).into();
    a.extend(["--js-runtimes".into(), format!("deno:{}", s(&t.deno))]);
    a.extend(["--ffmpeg-location".into(), s(ffmpeg)]);
    a.extend(["--cache-dir".into(), s(cache)]);
    a.extend(["--socket-timeout".into(), "20".into(), "--retries".into(), "3".into()]);
    a.extend(["--max-filesize".into(), "400M".into()]);
    a.extend(["--match-filters".into(), "!is_live & duration<?900".into()]);
    a.extend([
        "--format".into(),
        "bv[height<=1080][height>=720][vcodec^=avc1]+ba[ext=m4a]/bv[height<=1080][height>=720][vcodec^=avc1]+ba/bv[height<=1080][height>=720]+ba"
            .into(),
    ]);
    a.extend(["--merge-output-format".into(), "mp4".into(), "--output".into(), s(out)]);
    // The address after "--": an id may begin with a dash.
    a.extend(["--".into(), format!("https://www.youtube.com/watch?v={id}")]);
    a
}

fn fetch(app: &Shared, id: &str, dest: &Path) -> Result<(), String> {
    let mut last = String::new();
    // Once more with yt-dlp looked for again: an old one is the usual reason.
    for again in [false, true] {
        let t = tools(app, again)?;
        let ffmpeg = crate::emulators::which("ffmpeg").ok_or("FFmpeg is not installed on this computer")?;
        let dir = dest.parent().ok_or("no folder")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let part = dir.join(format!("yt-{id}.part.mp4"));
        let mut child = Command::new(&t.ytdlp)
            .args(arguments(&t, &ffmpeg, &app.paths.root.join("tools/video/cache"), &part, id))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .env_remove("LD_PRELOAD")
            .env_remove("LD_LIBRARY_PATH")
            .spawn()
            .map_err(|e| format!("yt-dlp: {e}"))?;
        let mut err = child.stderr.take();
        let said = std::thread::spawn(move || {
            let mut s = String::new();
            if let Some(e) = err.as_mut() {
                let _ = e.take(1 << 16).read_to_string(&mut s);
            }
            s
        });
        let start = std::time::Instant::now();
        let mut stopped = None;
        let status = loop {
            if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
                break Some(s);
            }
            // A game starts: the network and the disk are its own.
            if crate::emulators::playing() {
                stopped = Some("stopped: a game is running");
            } else if !enabled(app) {
                stopped = Some("stopped: turned off");
            } else if start.elapsed() > Duration::from_secs(900) {
                stopped = Some("stopped: too long");
            }
            if stopped.is_some() {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(300));
        };
        if let Some(why) = stopped {
            clean(dir, id);
            return Err(why.into());
        }
        let said = said.join().unwrap_or_default();
        if status.is_some_and(|s| s.success()) && part.is_file() {
            std::fs::rename(&part, dest).map_err(|e| e.to_string())?;
            clean(dir, id);
            return Ok(());
        }
        clean(dir, id);
        last = said
            .lines()
            .rev()
            .find(|l| l.contains("ERROR"))
            .or(said.lines().last())
            .unwrap_or("no video of 720 lines or more")
            .trim()
            .to_string();
        // No such quality, a private or removed video: a newer yt-dlp would say the same.
        if last.contains("Requested format") || last.contains("unavailable") || last.contains("Private") || said.is_empty() {
            break;
        }
    }
    Err(last)
}

/// Its partial files (picture and sound come apart).
fn clean(dir: &Path, id: &str) {
    let start = format!("yt-{id}.");
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.starts_with(&start) && n != format!("yt-{id}.mp4") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// The video to show for a game: the HD one when it is here, else `known`; on the game's page
/// (`page`), a better one is then fetched behind.
pub fn best(app: &Shared, rom_id: i64, known: Result<PathBuf, String>, page: bool) -> Result<PathBuf, String> {
    if !enabled(app) {
        return known;
    }
    if known.as_ref().is_ok_and(|p| lines(p).is_some_and(|l| l >= GOOD)) {
        return known;
    }
    let Some(id) = id_of(app, rom_id) else { return known };
    let dest = app.paths.videos().join(format!("yt-{id}.mp4"));
    if dest.is_file() {
        return Ok(dest);
    }
    if page && due(app, &id) {
        queue(app, rom_id, id, dest);
    }
    known
}

/// The space the videos kept may take.
pub fn keep(app: &Shared) -> u64 {
    if enabled(app) {
        KEEP
    } else {
        2 * 1024 * 1024 * 1024
    }
}

/// Removes the oldest videos past `max`.
pub fn prune(dir: &Path, max: u64) {
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort();
    for (_, len, p) in files {
        if total <= max {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total -= len;
        }
    }
}

/// Whether a video that failed may be asked again.
fn due(app: &Shared, id: &str) -> bool {
    app.db.setting(&format!("hd_video.{id}")).and_then(|s| s.parse::<i64>().ok()).is_none_or(|t| crate::db::now() >= t)
}

/// One at a time; of the pages opened meanwhile, only the last one's is fetched next.
fn queue(app: &Shared, rom_id: i64, id: String, dest: PathBuf) {
    type Wanted = (i64, String, PathBuf);
    static NEXT: Mutex<(bool, Option<Wanted>)> = Mutex::new((false, None));
    {
        let mut n = NEXT.lock().unwrap_or_else(|e| e.into_inner());
        n.1 = Some((rom_id, id, dest));
        if n.0 {
            return;
        }
        n.0 = true;
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        let (rom_id, id, dest) = {
            let mut n = NEXT.lock().unwrap_or_else(|e| e.into_inner());
            match n.1.take() {
                Some(w) => w,
                None => {
                    n.0 = false;
                    return;
                }
            }
        };
        if dest.is_file() || crate::emulators::playing() || !due(&app, &id) {
            continue;
        }
        match fetch(&app, &id, &dest) {
            Ok(()) => {
                app.db.log("video", &format!("game {rom_id}: HD video received ({} lines)", lines(&dest).unwrap_or(0)));
                prune(&app.paths.videos(), keep(&app));
                app.emit(json!({ "type": "video", "rom_id": rom_id, "path": dest }));
            }
            Err(e) => {
                app.db.log("video", &format!("game {rom_id}: no HD video ({e})"));
                if !e.starts_with("stopped") {
                    // The network or YouTube refusing for a while: in an hour; else in a month.
                    let gone =
                        ["Requested format", "unavailable", "Private", "no video of", "confirm your age"].iter().any(|w| e.contains(w));
                    app.db.set_setting(&format!("hd_video.{id}"), &(crate::db::now() + if gone { 30 * DAY } else { 3600 }).to_string());
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_are_read_from_both_lists() {
        let sum = "57fb976d662123be366065e364f0f4a8924007c2988c7b1ca3b309201333cc7a";
        let list = format!("{}  yt-dlp\n{sum}  yt-dlp_linux\n{}  yt-dlp_linux.zip\n", "a".repeat(64), "b".repeat(64));
        assert_eq!(checksum(&list, "yt-dlp_linux").as_deref(), Some(sum));
        assert_eq!(checksum(&list, "yt-dlp_macos"), None);
        assert_eq!(checksum(&format!("{sum} *deno.zip"), "deno.zip").as_deref(), Some(sum));
    }

    #[test]
    fn ids_and_arguments() {
        assert!(valid_id("-dQw4w9WgXc") && valid_id("dQw4w9WgXcQ"));
        assert!(!valid_id("dQw4w9WgXc") && !valid_id("dQw4w9 gXcQ") && !valid_id("../../../ab"));
        let t = Tools { ytdlp: "/t/yt-dlp".into(), deno: "/t/deno".into() };
        let a = arguments(&t, Path::new("/usr/bin/ffmpeg"), Path::new("/c"), Path::new("/v/x.mp4"), "-dQw4w9WgXc");
        assert_eq!(a[a.len() - 2..], ["--", "https://www.youtube.com/watch?v=-dQw4w9WgXc"]);
        assert!(a.iter().any(|x| x == "deno:/t/deno"));
    }

    /// An .mp4 with only what its size is read from.
    fn mp4(height: u16) -> Vec<u8> {
        let make = |t: &[u8], c: &[u8]| [&((c.len() + 8) as u32).to_be_bytes()[..], t, c].concat();
        let mut head = vec![0u8; 84];
        head[76..78].copy_from_slice(&1280u16.to_be_bytes());
        head[80..82].copy_from_slice(&height.to_be_bytes());
        let sound = make(b"trak", &make(b"tkhd", &[0u8; 84]));
        [
            make(b"ftyp", b"isom"),
            make(b"mdat", &[7; 50]),
            make(b"moov", &[make(b"mvhd", &[0; 100]), sound, make(b"trak", &make(b"tkhd", &head))].concat()),
        ]
        .concat()
    }

    #[test]
    fn a_videos_lines_are_read_in_its_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("v.mp4");
        std::fs::write(&p, mp4(412)).unwrap();
        assert_eq!(lines(&p), Some(412));
        std::fs::write(&p, b"not a video at all").unwrap();
        assert_eq!(lines(&p), None);
        std::fs::write(&p, &mp4(412)[..100]).unwrap();
        assert_eq!(lines(&p), None);
    }

    /// The whole way with stand-ins for yt-dlp and Deno.
    #[cfg(unix)]
    #[test]
    fn a_coarse_video_is_replaced_once_and_only_when_asked() {
        if unavailable().is_some() {
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(root.path(), Default::default());
        app.paths.ensure().unwrap();
        std::fs::create_dir_all(app.paths.videos()).unwrap();
        let game = |id: i64, yt: &str| {
            let v = json!({ "id": id, "name": format!("Game {id}"), "fs_name": format!("g{id}.nsp"), "platform_slug": "switch", "platform_id": 1, "youtube_video_id": yt });
            crate::catalog::map_rom(&v).unwrap()
        };
        app.db.upsert_games(&[game(1, "dQw4w9WgXcQ"), game(2, "")], 1);
        let tools = app.paths.root.join("tools/video");
        std::fs::create_dir_all(&tools).unwrap();
        std::fs::write(root.path().join("hd.mp4"), mp4(1080)).unwrap();
        let script = format!(
            "#!/bin/sh\nwhile [ \"$1\" != --output ]; do shift; done\necho x >> {0}/calls\ncp {0}/hd.mp4 \"$2\"\n",
            root.path().display()
        );
        for n in ["yt-dlp", "deno"] {
            std::fs::write(tools.join(n), &script).unwrap();
            crate::sys::make_executable(&tools.join(n));
        }
        app.db.set_setting("hd_videos_checked", &crate::db::now().to_string());
        let coarse = app.paths.videos().join("ss-a.mp4");
        std::fs::write(&coarse, mp4(360)).unwrap();
        let calls = || std::fs::read_to_string(root.path().join("calls")).unwrap_or_default().lines().count();
        let hd = app.paths.videos().join("yt-dQw4w9WgXcQ.mp4");
        // Off (by default): nothing changes.
        assert_eq!(best(&app, 1, Ok(coarse.clone()), true), Ok(coarse.clone()));
        app.db.set_setting("hd_videos", "on");
        // From the library, or for a game without a YouTube video: nothing is fetched.
        assert_eq!(best(&app, 1, Ok(coarse.clone()), false), Ok(coarse.clone()));
        assert_eq!(best(&app, 2, Ok(coarse.clone()), true), Ok(coarse.clone()));
        // A video already good is kept.
        let good = app.paths.videos().join("ss-b.mp4");
        std::fs::write(&good, mp4(720)).unwrap();
        assert_eq!(best(&app, 1, Ok(good.clone()), true), Ok(good));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(calls(), 0);
        // On its page: the coarse one at once, the better one behind, then used.
        assert_eq!(best(&app, 1, Ok(coarse.clone()), true), Ok(coarse.clone()));
        for _ in 0..100 {
            if hd.is_file() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(best(&app, 1, Ok(coarse), true), Ok(hd.clone()));
        assert_eq!(best(&app, 1, Err("none".into()), false), Ok(hd));
        assert_eq!(calls(), 1);
    }
}
