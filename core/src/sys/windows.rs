//! Windows.
//!
//! Types are written as their plain values (`i32` for BOOL, `isize` for LPARAM, raw pointers for
//! handles) so that they do not depend on where a windows-sys version files them.

use super::Signal;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::io::Write;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, INVALID_HANDLE_VALUE};

fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

// ---------- the machine ----------

/// Free space (bytes) on the volume containing `path`.
pub fn free_space(path: &Path) -> Option<u64> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let w = wide(path.as_os_str());
    let mut free = 0u64;
    let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(free)
}

/// The machine's name (shown in RomM's device list).
pub fn hostname() -> String {
    use windows_sys::Win32::System::SystemInformation::{ComputerNameDnsHostname, GetComputerNameExW};
    let mut len = 0u32;
    unsafe { GetComputerNameExW(ComputerNameDnsHostname, std::ptr::null_mut(), &mut len) };
    if len > 0 {
        let mut buf = vec![0u16; len as usize];
        if unsafe { GetComputerNameExW(ComputerNameDnsHostname, buf.as_mut_ptr(), &mut len) } != 0 {
            let name = String::from_utf16_lossy(&buf[..len as usize]).trim().to_string();
            if !name.is_empty() {
                return name;
            }
        }
    }
    std::env::var("COMPUTERNAME").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "computer".into())
}

/// A path without the `\\?\` prefix `canonicalize` adds (Steam and shortcuts do not take it).
pub fn plain_path(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => p.to_path_buf(),
    }
}

// ---------- files ----------

/// No Unix modes here: a user's files are already theirs.
pub fn set_mode(_path: &Path, _mode: u32) -> std::io::Result<()> {
    Ok(())
}

pub fn apply_archive_mode(_path: &Path, _mode: Option<u32>) {}

pub fn make_executable(_path: &Path) {}

/// A program is known by its extension.
pub fn is_executable(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| ["exe", "cmd", "bat", "com"].iter().any(|x| e.eq_ignore_ascii_case(x)))
            .unwrap_or(false)
}

/// No executable bit in a Windows package (`scripts/release/parts.py` writes "-" too).
pub fn exec_bit(_meta: &std::fs::Metadata) -> bool {
    false
}

/// A symbolic link; needs the developer mode or administrator rights, so callers expect it to fail.
pub fn symlink(target: &Path, link: &Path) -> std::io::Result<()> {
    let resolved = link.parent().map(|p| p.join(target)).unwrap_or_else(|| target.to_path_buf());
    if resolved.is_dir() {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    }
}

/// `dst` reads as `src`: a hard link (same volume), else a symbolic link, else a copy.
pub fn link_or_copy(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::hard_link(src, dst).or_else(|_| std::os::windows::fs::symlink_file(src, dst)).or_else(|_| std::fs::copy(src, dst).map(|_| ()))
}

/// A file only this user can read: encrypted for their account (DPAPI), written atomically.
pub fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let ok = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let sealed = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe { LocalFree(out.pbData as *mut c_void) };
    // A name of its own: two writes at once would otherwise share one temp file.
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("secret");
    let tmp = path.with_file_name(format!("{stem}.{}.{}.tmp", std::process::id(), rand::random::<u32>()));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&sealed)?;
        f.sync_all()?;
    }
    std::fs::rename(tmp, path)
}

/// What `write_private` wrote, decrypted (only for the account that wrote it).
pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
    if data.is_empty() {
        return None;
    }
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    };
    if ok == 0 {
        return None;
    }
    let plain = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe { LocalFree(out.pbData as *mut c_void) };
    Some(plain)
}

/// The system's file chooser.
pub fn choose_file(title: &str) -> Result<String, String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let mut buf = vec![0u16; 4096];
    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.lpstrTitle = title_w.as_ptr();
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    if unsafe { GetOpenFileNameW(&mut ofn) } == 0 {
        return Err("no file chosen".into());
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let path = std::ffi::OsString::from_wide(&buf[..end]).to_string_lossy().into_owned();
    if path.is_empty() {
        Err("no file chosen".into())
    } else {
        Ok(path)
    }
}

/// A text value of the current user's registry (`Software\Valve\Steam`, `SteamPath`).
pub fn user_registry_string(key: &str, value: &str) -> Option<String> {
    registry_string(windows_sys::Win32::System::Registry::HKEY_CURRENT_USER, key, value)
}

/// A text value of the machine's registry (HKEY_LOCAL_MACHINE): the processor's name, a
/// graphics card's.
pub fn machine_registry_string(key: &str, value: &str) -> Option<String> {
    registry_string(windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE, key, value)
}

fn registry_string(root: windows_sys::Win32::System::Registry::HKEY, key: &str, value: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_SZ};
    let (k, v) = (wide(key.as_ref()), wide(value.as_ref()));
    let mut len = 0u32;
    let rc = unsafe { RegGetValueW(root, k.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut len) };
    if rc != 0 || len < 2 {
        return None;
    }
    let mut buf = vec![0u16; len as usize / 2];
    let rc = unsafe {
        RegGetValueW(root, k.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as *mut c_void, &mut len)
    };
    if rc != 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

/// A number of the machine's registry, stored as a DWORD, a QWORD or 4 to 8 bytes (a graphics
/// card's memory is kept either way, by driver).
pub fn machine_registry_u64(key: &str, value: &str) -> Option<u64> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_ANY};
    let (k, v) = (wide(key.as_ref()), wide(value.as_ref()));
    let mut buf = [0u8; 8];
    let mut len = buf.len() as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            k.as_ptr(),
            v.as_ptr(),
            RRF_RT_ANY,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut c_void,
            &mut len,
        )
    };
    if rc != 0 || !(4..=8).contains(&len) {
        return None;
    }
    Some(u64::from_le_bytes(buf))
}

// ---------- processes ----------

/// Every process now running: (pid, parent pid, lower-case program name).
fn processes() -> Vec<(u32, u32, String)> {
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    let mut out = vec![];
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let end = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
                out.push((pe.th32ProcessID, pe.th32ParentProcessID, String::from_utf16_lossy(&pe.szExeFile[..end]).to_ascii_lowercase()));
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    out
}

/// Whether a program of one of these names runs (`steam.exe`…).
pub fn is_running(names: &[&str]) -> bool {
    processes().iter().any(|(_, _, n)| names.iter().any(|x| n.eq_ignore_ascii_case(x)))
}

/// A process and every one it started, and they started.
pub fn process_tree(root: u32) -> HashSet<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for (pid, parent, _) in processes() {
        children.entry(parent).or_default().push(pid);
    }
    let mut out = HashSet::from([root]);
    let mut stack = vec![root];
    while let Some(p) = stack.pop() {
        for &c in children.get(&p).map(Vec::as_slice).unwrap_or(&[]) {
            if out.insert(c) {
                stack.push(c);
            }
        }
    }
    out
}

/// Every thread of these processes frozen, or running again.
fn suspend(pids: &HashSet<u32>, on: bool) {
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
    };
    use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, SuspendThread, THREAD_SUSPEND_RESUME};
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE {
            return;
        }
        let mut te: THREADENTRY32 = std::mem::zeroed();
        te.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        if Thread32First(snap, &mut te) != 0 {
            loop {
                if pids.contains(&te.th32OwnerProcessID) {
                    let th = OpenThread(THREAD_SUSPEND_RESUME, 0, te.th32ThreadID);
                    if !th.is_null() {
                        if on {
                            SuspendThread(th);
                        } else {
                            ResumeThread(th);
                        }
                        CloseHandle(th);
                    }
                }
                if Thread32Next(snap, &mut te) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
}

/// The top-level windows of these processes.
pub fn windows_of(pids: &HashSet<u32>) -> Vec<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId};
    struct Ctx<'a> {
        pids: &'a HashSet<u32>,
        found: Vec<isize>,
    }
    unsafe extern "system" fn each(hwnd: *mut c_void, lparam: isize) -> i32 {
        let ctx = unsafe { &mut *(lparam as *mut Ctx) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd as _, &mut pid) };
        if ctx.pids.contains(&pid) {
            ctx.found.push(hwnd as isize);
        }
        1
    }
    let mut ctx = Ctx { pids, found: vec![] };
    unsafe { EnumWindows(Some(each), &mut ctx as *mut Ctx as isize) };
    ctx.found
}

/// These processes' windows asked to close (as their close button would).
fn close_windows(pids: &HashSet<u32>) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    for w in windows_of(pids) {
        unsafe { PostMessageW(w as _, WM_CLOSE, 0, 0) };
    }
}

fn terminate(pids: &HashSet<u32>) {
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    for &pid in pids {
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !h.is_null() {
                TerminateProcess(h, 1);
                CloseHandle(h);
            }
        }
    }
}

fn apply(pids: &HashSet<u32>, s: Signal) {
    match s {
        Signal::Pause => suspend(pids, true),
        Signal::Resume => suspend(pids, false),
        Signal::Close => close_windows(pids),
        Signal::Kill => terminate(pids),
    }
}

/// Nothing to set before the start: the job is made just after (`Group::adopt`).
pub fn isolate(_cmd: &mut Command) {}

/// The processes of a game: a job object holding the emulator and what it starts (closed with
/// Borne: `KILL_ON_JOB_CLOSE`), else the tree of processes under it.
pub struct Group {
    root: u32,
    job: HANDLE,
}

// The job handle is only used by the session that owns it, under its lock.
unsafe impl Send for Group {}

impl Group {
    pub fn adopt(child: &Child) -> Self {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        let root = child.id();
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Group { root, job: std::ptr::null_mut() };
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE) == 0 {
                CloseHandle(job);
                return Group { root, job: std::ptr::null_mut() };
            }
            Group { root, job }
        }
    }

    /// The job's processes (a launcher may have left, its game still runs), else the tree.
    fn pids(&self) -> HashSet<u32> {
        use windows_sys::Win32::System::JobObjects::{JobObjectBasicProcessIdList, QueryInformationJobObject};
        if self.job.is_null() {
            return process_tree(self.root);
        }
        // JOBOBJECT_BASIC_PROCESS_ID_LIST: two u32 counts, then the ids (one machine word each).
        let mut buf = vec![0usize; 2 + 1024];
        let ok = unsafe {
            QueryInformationJobObject(
                self.job,
                JobObjectBasicProcessIdList,
                buf.as_mut_ptr() as *mut c_void,
                (buf.len() * std::mem::size_of::<usize>()) as u32,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return process_tree(self.root);
        }
        // 64 bits: the two counts share one word (the second in its upper half) and the ids
        // follow it. 32 bits: each count has its own word, and the ids follow those two.
        let (listed, ids) = if cfg!(target_pointer_width = "64") {
            let listed = ((buf[0] as u64 >> 32) as usize).min(1024);
            (listed, &buf[1..1 + listed][..])
        } else {
            let listed = (buf[1] as usize).min(1024);
            (listed, &buf[2..2 + listed][..])
        };
        ids.iter().map(|&p| p as u32).collect()
    }

    pub fn signal(&self, s: Signal) {
        if s == Signal::Kill && !self.job.is_null() {
            unsafe { windows_sys::Win32::System::JobObjects::TerminateJobObject(self.job, 1) };
            return;
        }
        apply(&self.pids(), s);
    }

    /// Whether a process of the game still runs.
    pub fn alive(&self) -> bool {
        use windows_sys::Win32::System::JobObjects::{
            JobObjectBasicAccountingInformation, QueryInformationJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        };
        if self.job.is_null() {
            return processes().iter().any(|(pid, _, _)| *pid == self.root);
        }
        let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            QueryInformationJobObject(
                self.job,
                JobObjectBasicAccountingInformation,
                &mut info as *mut _ as *mut c_void,
                std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                std::ptr::null_mut(),
            )
        };
        ok != 0 && info.ActiveProcesses > 0
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if !self.job.is_null() {
            unsafe { CloseHandle(self.job) };
        }
    }
}

/// One process and those it started.
/// A function key pressed and released as the keyboard would, for the window in front (the Guide
/// menu's save, load and screenshot in RetroArch, whose Windows builds read no command on their input).
/// (Unix only: here the game's job ends with Borne.)
pub fn group_alive(_pid: u32) -> bool {
    false
}

pub fn press_key(name: &str) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_F2, VK_F4, VK_F8,
    };
    let vk = match name {
        "F2" => VK_F2,
        "F4" => VK_F4,
        "F8" => VK_F8,
        _ => return,
    };
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    };
    let inputs = [key(0), key(KEYEVENTF_KEYUP)];
    // SAFETY: two well-formed keyboard inputs, their size given.
    unsafe {
        SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn signal_pid(pid: u32, s: Signal) {
    apply(&process_tree(pid), s);
}

/// Ended by an exception of its own (access violation 0xC0000005…), not asked to.
pub fn crash(status: &ExitStatus) -> Option<String> {
    const CONTROL_C_EXIT: u32 = 0xC000_013A;
    let code = status.code()? as u32;
    (code & 0xF000_0000 == 0xC000_0000 && code != CONTROL_C_EXIT).then(|| format!("exception 0x{code:08X}"))
}

// ---------- Borne's own end ----------

static QUIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

unsafe extern "system" fn on_console_ctrl(_: u32) -> i32 {
    QUIT.store(true, std::sync::atomic::Ordering::SeqCst);
    1
}

/// From now on, Ctrl+C, closing the console and the session's end are noted (see `quit_asked`).
pub fn watch_quit_requests() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        windows_sys::Win32::System::Console::SetConsoleCtrlHandler(Some(on_console_ctrl), 1);
    });
}

pub fn quit_asked() -> bool {
    QUIT.load(std::sync::atomic::Ordering::SeqCst)
}

/// Asks the interface to close: its window gets the close request (it saves its settings).
pub fn ask_to_end(child: &Child) {
    close_windows(&HashSet::from([child.id()]));
}

/// No signals here: an end the system asked for is only known by `quit_asked`.
pub fn ended_by_signal(_status: &ExitStatus) -> bool {
    false
}

/// Borne is a windowed program; started from a console (`--version`, `--no-ui`), it writes there.
pub fn attach_console() {
    unsafe { windows_sys::Win32::System::Console::AttachConsole(windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS) };
}

/// The user's home (`USERPROFILE`; `HOME` is often unset here).
pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from(r"C:\"))
}

/// Days from the civil date, and back (Howard Hinnant's algorithms): the zone's own conversion
/// below needs them to read an epoch's UTC fields without going through the zone.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { 0 } else { 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + i64::from(m <= 2), m as u32, d as u32)
}

/// The epoch of local midnight on the day `epoch` falls on. The zone's own history is consulted
/// (a daylight saving change makes a plain "now, minus today's hours" off by an hour, and
/// SQLite's own conversions know only the offset in force now).
pub fn local_midnight(epoch: i64) -> i64 {
    use windows_sys::Win32::System::Time::{
        SystemTimeToTzSpecificLocalTime, TzSpecificLocalTimeToSystemTime, SYSTEMTIME,
    };
    // The offset in force at an instant: its UTC fields to the zone's local time, and back.
    let off_at = |e: i64| -> Option<i64> {
        let days = e.div_euclid(86_400);
        let secs = e.rem_euclid(86_400);
        let (y, m, d) = civil_from_days(days);
        let utc = SYSTEMTIME {
            wYear: y as u16,
            wMonth: m as u16,
            wDay: d as u16,
            wHour: (secs / 3600) as u16,
            wMinute: (secs % 3600 / 60) as u16,
            wSecond: (secs % 60) as u16,
            ..Default::default()
        };
        unsafe {
            let mut local = SYSTEMTIME::default();
            if SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) == 0 {
                return None;
            }
            let mut back = SYSTEMTIME::default();
            if TzSpecificLocalTimeToSystemTime(std::ptr::null(), &local, &mut back) == 0 {
                return None;
            }
            let back_days = days_from_civil(back.wYear as i64, back.wMonth as u32, back.wDay as u32);
            let back_epoch = back_days * 86_400 + back.wHour as i64 * 3600 + back.wMinute as i64 * 60 + back.wSecond as i64;
            Some(back_epoch - e)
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
