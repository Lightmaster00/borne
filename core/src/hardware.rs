//! What Borne runs on, as far as the games care: a touch screen, a mouse, pads with motion
//! sensors, a Wii Remote, Bluetooth, the kind of machine (desktop, laptop, handheld, Steam Deck),
//! its processor, graphics card and memory. Read from the system (Linux: /proc, /sys; macOS:
//! sysctl, system_profiler; Windows: the registry), never asked. Used to warn before a console
//! whose games need what is missing (consoles.rs) or more than this machine has (perf.rs).

use serde_json::{json, Value};

/// Pads with motion sensors (vendor, product): Switch Pro and Joy-Con, DualShock 4, DualSense,
/// the Steam Deck's controls and the Steam Controller.
const MOTION_PADS: &[(u16, u16)] = &[
    (0x057e, 0x2009),
    (0x057e, 0x2006),
    (0x057e, 0x2007),
    (0x057e, 0x200e),
    (0x054c, 0x05c4),
    (0x054c, 0x09cc),
    (0x054c, 0x0ce6),
    (0x054c, 0x0df2),
    (0x28de, 0x1205),
    (0x28de, 0x1102),
    (0x28de, 0x1142),
];

/// Wii Remotes (and a DolphinBar, which shows them as such).
const WIIMOTES: &[(u16, u16)] = &[(0x057e, 0x0306), (0x057e, 0x0330)];

/// Rhythm game guitars (and drum kits, which play the same games): Guitar Hero and Rock Band for
/// PlayStation 3, Wii and Xbox 360 (their dongles), by maker; their names say the rest.
const GUITARS: &[(u16, u16)] = &[
    (0x12ba, 0x0100),
    (0x12ba, 0x0120),
    (0x12ba, 0x0200),
    (0x12ba, 0x0210),
    (0x1bad, 0x0002),
    (0x1bad, 0x0003),
    (0x1bad, 0x0004),
    (0x1bad, 0x0005),
    (0x1bad, 0x3010),
    (0x1bad, 0x3110),
    (0x1430, 0x4748),
    (0x1430, 0x474b),
    (0x1430, 0x474c),
];
const TURNTABLES: &[(u16, u16)] = &[(0x12ba, 0x0140), (0x1430, 0x4734)];

/// What a device's name says it is: a guitar or drum kit, a DJ turntable.
fn by_name(names: &[String]) -> (bool, bool) {
    let has = |words: &[&str]| {
        names.iter().any(|n| {
            let n = n.to_lowercase();
            words.iter().any(|w| n.contains(w))
        })
    };
    (has(&["guitar", "drum", "rock band", "rockband"]), has(&["turntable", "dj hero"]))
}

#[derive(Default, Debug, Clone)]
pub struct Hardware {
    pub touchscreen: bool,
    pub mouse: bool,
    pub motion_pad: bool,
    pub wiimote: bool,
    /// A rhythm game guitar or drum kit.
    pub guitar: bool,
    /// A DJ Hero turntable.
    pub turntable: bool,
    /// Something to sing into (a sound card's input).
    pub microphone: bool,
    pub bluetooth: bool,
    /// "desktop" | "laptop" | "handheld" | "steamdeck" | "unknown"
    pub machine: String,
    pub threads: usize,
    pub ram_gb: u64,
    /// The processor's name, as the system gives it ("AMD Ryzen 7 7840U w/ Radeon 780M Graphics").
    pub cpu: String,
    /// x86 processors: AVX and AVX2, which some emulators need or run much faster with.
    pub avx: bool,
    pub avx2: bool,
    /// The graphics card games are drawn with (the strongest when there are several).
    pub gpu: String,
    /// Its own memory, in MB (0: shared with the system, or unknown).
    pub vram_mb: u64,
}

/// The processor and graphics card, which do not change while Borne runs: read once (macOS asks
/// system_profiler, which takes a moment).
#[derive(Default, Debug, Clone)]
struct Chips {
    cpu: String,
    avx: bool,
    avx2: bool,
    gpu: String,
    vram_mb: u64,
}

fn chips() -> &'static Chips {
    static CHIPS: std::sync::OnceLock<Chips> = std::sync::OnceLock::new();
    CHIPS.get_or_init(|| {
        let (gpu, vram_mb) = best_gpu(gpus());
        #[cfg(target_arch = "x86_64")]
        let (avx, avx2) = (std::arch::is_x86_feature_detected!("avx"), std::arch::is_x86_feature_detected!("avx2"));
        #[cfg(not(target_arch = "x86_64"))]
        let (avx, avx2) = (false, false);
        Chips { cpu: cpu_name(), avx, avx2, gpu, vram_mb }
    })
}

/// The processor, graphics card and memory, filled into what `detect` found.
fn with_chips(mut h: Hardware) -> Hardware {
    let c = chips();
    h.cpu = c.cpu.clone();
    h.avx = c.avx;
    h.avx2 = c.avx2;
    h.gpu = c.gpu.clone();
    h.vram_mb = c.vram_mb;
    h
}

/// Of several graphics cards (a laptop's built-in one and its own), the one rated highest, else
/// the one with the most memory.
fn best_gpu(list: Vec<(String, u64)>) -> (String, u64) {
    list.into_iter().max_by_key(|(name, vram)| (crate::perf::gpu_class(name, *vram).unwrap_or(0), *vram)).unwrap_or_default()
}

#[cfg(target_os = "linux")]
fn cpu_name() -> String {
    let info = read("/proc/cpuinfo");
    let field = |k: &str| info.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_once(':')).map(|(_, v)| v.trim().to_string());
    field("model name")
        .or_else(|| field("Hardware"))
        .unwrap_or_else(|| read("/sys/firmware/devicetree/base/model").trim_end_matches('\0').to_string())
}

/// The graphics cards: their name (the NVIDIA driver's, else the PCI ids database's) and memory.
#[cfg(target_os = "linux")]
fn gpus() -> Vec<(String, u64)> {
    let ids =
        ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids", "/usr/share/pci.ids"].iter().map(|p| read(p)).find(|t| !t.is_empty());
    let nvidia: Vec<String> = std::fs::read_dir("/proc/driver/nvidia/gpus")
        .map(|d| {
            d.flatten()
                .filter_map(|e| {
                    read(&e.path().join("information").to_string_lossy())
                        .lines()
                        .find_map(|l| l.strip_prefix("Model:").map(|m| m.trim().to_string()))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut out = vec![];
    let Ok(cards) = std::fs::read_dir("/sys/class/drm") else { return out };
    for card in cards.flatten() {
        let name = card.file_name().to_string_lossy().to_string();
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let dev = card.path().join("device");
        let hex = |f: &str| u16::from_str_radix(read(&dev.join(f).to_string_lossy()).trim_start_matches("0x"), 16).ok();
        let (Some(vendor), Some(device)) = (hex("vendor"), hex("device")) else { continue };
        let vram_mb = read(&dev.join("mem_info_vram_total").to_string_lossy()).parse::<u64>().map(|b| b / 1_048_576).unwrap_or(0);
        let label = if vendor == 0x10de && !nvidia.is_empty() {
            nvidia[0].clone()
        } else {
            ids.as_deref().and_then(|t| pci_name(t, vendor, device)).unwrap_or_else(|| vendor_name(vendor).to_string())
        };
        out.push((label, vram_mb));
    }
    out
}

/// A device's name in the PCI ids database: its marketing name between brackets when given
/// ("GA106 [GeForce RTX 3060]" → "GeForce RTX 3060"), with the maker's.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn pci_name(ids: &str, vendor: u16, device: u16) -> Option<String> {
    let v = format!("{vendor:04x}  ");
    let d = format!("\t{device:04x}  ");
    let mut lines = ids.lines().skip_while(|l| !l.starts_with(&v));
    let maker = lines.next()?[6..].trim().to_string();
    let line = lines.take_while(|l| l.starts_with('\t') || l.starts_with('#')).find(|l| l.starts_with(&d))?;
    let full = line[d.len()..].trim();
    let name = match (full.find('['), full.rfind(']')) {
        (Some(a), Some(b)) if b > a => &full[a + 1..b],
        _ => full,
    };
    let short = match vendor_name(vendor) {
        "" => maker.split([' ', ',']).next().unwrap_or("").to_string(),
        v => v.to_string(),
    };
    Some(if name.starts_with(&short) { name.to_string() } else { format!("{short} {name}").trim().to_string() })
}

#[cfg(any(target_os = "linux", test))]
fn vendor_name(vendor: u16) -> &'static str {
    match vendor {
        0x10de => "NVIDIA",
        0x1002 => "AMD",
        0x8086 => "Intel",
        _ => "",
    }
}

#[cfg(target_os = "macos")]
fn cpu_name() -> String {
    sysctl("machdep.cpu.brand_string").unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn sysctl(k: &str) -> Option<String> {
    std::process::Command::new("sysctl").arg("-n").arg(k).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Apple chips draw with their own graphics, named after them; an Intel Mac's cards are listed
/// by system_profiler.
#[cfg(target_os = "macos")]
fn gpus() -> Vec<(String, u64)> {
    let cpu = cpu_name();
    if cpu.starts_with("Apple") {
        return vec![(cpu, 0)];
    }
    let out = std::process::Command::new("system_profiler").args(["SPDisplaysDataType", "-json"]).output().ok();
    let v: Value = out.and_then(|o| serde_json::from_slice(&o.stdout).ok()).unwrap_or_default();
    v["SPDisplaysDataType"]
        .as_array()
        .map(|cards| {
            cards
                .iter()
                .map(|c| {
                    let vram = c["spdisplays_vram"].as_str().or(c["spdisplays_vram_shared"].as_str()).unwrap_or("");
                    let n: u64 = vram.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0);
                    let mb = if vram.contains("GB") { n * 1024 } else { n };
                    (c["sppci_model"].as_str().unwrap_or("").to_string(), mb)
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(windows)]
fn cpu_name() -> String {
    crate::sys::machine_registry_string("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0", "ProcessorNameString")
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// The display adapters Windows knows (its display class in the registry), but its own
/// stand-ins (basic display, remote desktop) and virtual screens.
#[cfg(windows)]
fn gpus() -> Vec<(String, u64)> {
    const CLASS: &str = "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}";
    (0..16)
        .filter_map(|i| {
            let key = format!("{CLASS}\\{i:04}");
            let name = crate::sys::machine_registry_string(&key, "DriverDesc")?;
            let lower = name.to_lowercase();
            if lower.contains("microsoft") || lower.contains("virtual") || lower.contains("remote") {
                return None;
            }
            let bytes = crate::sys::machine_registry_u64(&key, "HardwareInformation.qwMemorySize")
                .or_else(|| crate::sys::machine_registry_u64(&key, "HardwareInformation.MemorySize"))
                .unwrap_or(0);
            Some((name, bytes / 1_048_576))
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn read(p: &str) -> String {
    std::fs::read_to_string(p).unwrap_or_default().trim().to_string()
}

/// A bit of a /sys capabilities line (words of the machine's size, highest first).
#[cfg(target_os = "linux")]
fn has_bit(words: &str, bit: usize) -> bool {
    let words: Vec<u64> = words.split_whitespace().rev().map(|w| u64::from_str_radix(w, 16).unwrap_or(0)).collect();
    words.get(bit / 64).map(|w| w & (1 << (bit % 64)) != 0).unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn input_devices() -> (bool, bool, Vec<(u16, u16)>, Vec<String>) {
    let (mut touch, mut mouse, mut ids, mut names) = (false, false, vec![], vec![]);
    for e in std::fs::read_dir("/sys/class/input").into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.starts_with("input") {
            continue;
        }
        let p = e.path().to_string_lossy().into_owned();
        let props = read(&format!("{p}/properties"));
        let abs = read(&format!("{p}/capabilities/abs"));
        let rel = read(&format!("{p}/capabilities/rel"));
        let key = read(&format!("{p}/capabilities/key"));
        // A touch screen: "direct" input (INPUT_PROP_DIRECT) with multi-touch positions
        // (ABS_MT_POSITION_X = 0x35).
        if has_bit(&props, 1) && has_bit(&abs, 0x35) {
            touch = true;
        }
        // A mouse: relative X and Y, and a left button (BTN_LEFT = 0x110).
        if has_bit(&rel, 0) && has_bit(&rel, 1) && has_bit(&key, 0x110) {
            mouse = true;
        }
        let hex = |f: &str| u16::from_str_radix(&read(&format!("{p}/id/{f}")), 16).unwrap_or(0);
        ids.push((hex("vendor"), hex("product")));
        names.push(read(&format!("{p}/name")));
    }
    (touch, mouse, ids, names)
}

/// A sound card that records (ALSA lists its capture devices).
#[cfg(target_os = "linux")]
fn microphone() -> bool {
    read("/proc/asound/pcm").lines().any(|l| l.contains("capture"))
}

#[cfg(target_os = "linux")]
pub fn detect(pads: &[(u16, u16)], pad_names: &[String]) -> Hardware {
    let (touchscreen, mouse, mut ids, mut names) = input_devices();
    ids.extend_from_slice(pads);
    names.extend_from_slice(pad_names);
    let (guitar_named, turntable_named) = by_name(&names);
    let product = read("/sys/class/dmi/id/product_name").to_lowercase();
    let chassis: u32 = read("/sys/class/dmi/id/chassis_type").parse().unwrap_or(0);
    let machine = if product.contains("jupiter") || product.contains("galileo") {
        "steamdeck"
    } else if ["ally", "legion go", "claw", "gpd win", "ayaneo", "onexplayer"].iter().any(|h| product.contains(h)) {
        "handheld"
    } else {
        match chassis {
            3..=7 | 13 | 15 | 16 | 17 | 23 | 24 | 35 | 36 => "desktop",
            8..=10 | 14 | 30 | 31 | 32 => "laptop",
            _ => "unknown",
        }
    };
    let ram_kb: u64 = read("/proc/meminfo")
        .lines()
        .find(|l| l.starts_with("MemTotal:"))
        .and_then(|l| l.split_whitespace().nth(1).and_then(|n| n.parse().ok()))
        .unwrap_or(0);
    with_chips(Hardware {
        touchscreen,
        mouse,
        motion_pad: ids.iter().any(|i| MOTION_PADS.contains(i)) || machine == "steamdeck",
        wiimote: ids.iter().any(|i| WIIMOTES.contains(i)),
        guitar: guitar_named || ids.iter().any(|i| GUITARS.contains(i)),
        turntable: turntable_named || ids.iter().any(|i| TURNTABLES.contains(i)),
        microphone: microphone(),
        bluetooth: std::fs::read_dir("/sys/class/bluetooth").map(|d| d.count() > 0).unwrap_or(false),
        machine: machine.into(),
        threads: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
        ram_gb: (ram_kb + 512 * 1024) / (1024 * 1024),
        ..Default::default()
    })
}

#[cfg(target_os = "macos")]
pub fn detect(pads: &[(u16, u16)], pad_names: &[String]) -> Hardware {
    let (guitar_named, turntable_named) = by_name(pad_names);
    let sysctl = |k: &str| {
        std::process::Command::new("sysctl").arg("-n").arg(k).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let model = sysctl("hw.model").unwrap_or_default().to_lowercase();
    let mem: u64 = sysctl("hw.memsize").and_then(|m| m.parse().ok()).unwrap_or(0);
    with_chips(Hardware {
        touchscreen: false,
        // A Mac has a trackpad or a mouse.
        mouse: true,
        motion_pad: pads.iter().any(|i| MOTION_PADS.contains(i)),
        wiimote: pads.iter().any(|i| WIIMOTES.contains(i)),
        guitar: guitar_named || pads.iter().any(|i| GUITARS.contains(i)),
        turntable: turntable_named || pads.iter().any(|i| TURNTABLES.contains(i)),
        // Every Mac records sound (built in, or the headset's).
        microphone: true,
        bluetooth: true,
        machine: if model.contains("book") { "laptop".into() } else { "desktop".into() },
        threads: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
        ram_gb: (mem + (1 << 29)) >> 30,
        ..Default::default()
    })
}

#[cfg(windows)]
pub fn detect(pads: &[(u16, u16)], pad_names: &[String]) -> Hardware {
    use windows_sys::Win32::Devices::Bluetooth::{BluetoothFindFirstRadio, BluetoothFindRadioClose, BLUETOOTH_FIND_RADIO_PARAMS};
    use windows_sys::Win32::Media::Audio::waveInGetNumDevs;
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_DIGITIZER, SM_MOUSEPRESENT};
    let (guitar_named, turntable_named) = by_name(pad_names);
    let mut mem: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    mem.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    let total = if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 { mem.ullTotalPhys } else { 0 };
    let bluetooth = unsafe {
        let params = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
        let mut radio = std::ptr::null_mut();
        let find = BluetoothFindFirstRadio(&params, &mut radio);
        if !radio.is_null() {
            windows_sys::Win32::Foundation::CloseHandle(radio);
        }
        if !find.is_null() {
            BluetoothFindRadioClose(find);
        }
        !find.is_null()
    };
    // A battery (bit 128: none) makes it a laptop.
    let mut power: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    let battery = unsafe { GetSystemPowerStatus(&mut power) } != 0 && power.BatteryFlag & 128 == 0;
    with_chips(Hardware {
        // NID_INTEGRATED_TOUCH | NID_EXTERNAL_TOUCH
        touchscreen: unsafe { GetSystemMetrics(SM_DIGITIZER) } & 0x03 != 0,
        mouse: unsafe { GetSystemMetrics(SM_MOUSEPRESENT) } != 0,
        motion_pad: pads.iter().any(|i| MOTION_PADS.contains(i)),
        wiimote: pads.iter().any(|i| WIIMOTES.contains(i)),
        guitar: guitar_named || pads.iter().any(|i| GUITARS.contains(i)),
        turntable: turntable_named || pads.iter().any(|i| TURNTABLES.contains(i)),
        microphone: unsafe { waveInGetNumDevs() } > 0,
        bluetooth,
        machine: if battery { "laptop".into() } else { "desktop".into() },
        threads: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
        ram_gb: (total + (1 << 29)) >> 30,
        ..Default::default()
    })
}

pub fn to_json(h: &Hardware) -> Value {
    json!({
        "touchscreen": h.touchscreen, "mouse": h.mouse, "motion_pad": h.motion_pad, "wiimote": h.wiimote,
        "guitar": h.guitar, "turntable": h.turntable, "microphone": h.microphone,
        "bluetooth": h.bluetooth, "machine": h.machine, "threads": h.threads, "ram_gb": h.ram_gb,
        "cpu": h.cpu, "avx": h.avx, "avx2": h.avx2, "gpu": h.gpu, "vram_mb": h.vram_mb,
    })
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn capability_bits() {
        // INPUT_PROP_DIRECT (bit 1); ABS_MT_POSITION_X (0x35) in the first word of 64 bits.
        assert!(super::has_bit("2", 1));
        assert!(super::has_bit("660000000000003", 0x35));
        assert!(!super::has_bit("3", 0x35));
        // Several words: the last one is the lowest.
        assert!(super::has_bit("1 0", 64));
    }
}
