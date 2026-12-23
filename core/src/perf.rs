//! Whether this machine can run a console's games well: its processor and graphics card rated
//! from their names, its threads and memory, against what each heavy console's emulator needs.
//! Told on a game's page (a warning, never a lock: a game may run well enough).
//!
//! A class is a rough step of power, the same for processors and graphics cards:
//! 1 old or very weak, 2 modest, 3 good, 4 strong, 5 (processors only) the newest.
//! Graphics: 0 is no real graphics card (a software renderer).
//!
//! The names say a lot: an Intel Core's generation, a Ryzen's series, an Apple chip, a GeForce's
//! or Radeon's number. A name not known is not judged (only threads and memory then).

use crate::hardware::Hardware;
use serde_json::{json, Value};

/// The digits of a model number right after `prefix` (`"i5-"` in "Core(TM) i5-8250U" → "8250").
fn number_after(s: &str, prefix: &str) -> Option<String> {
    let at = s.find(prefix)? + prefix.len();
    let digits: String = s[at..].chars().skip_while(|c| *c == ' ').take_while(|c| c.is_ascii_digit()).collect();
    (!digits.is_empty()).then_some(digits)
}

/// The class of a processor, from its name (see the module's notes).
pub fn cpu_class(name: &str) -> Option<u8> {
    let n = name.to_lowercase().replace("(r)", "").replace("(tm)", "").replace(" cpu ", " ");
    // Apple: the M1 and M2 as a recent Core i7, from the M3 on stronger still.
    if let Some(gen) = number_after(&n, "apple m") {
        return Some(if gen.parse::<u32>().unwrap_or(1) >= 3 { 5 } else { 4 });
    }
    if n.contains("intel") {
        if n.contains("core ultra") {
            return Some(5);
        }
        // Core 3 / 5 / 7 100U, 120U, 150U… (2024): a 13th generation made lighter.
        if ["core 3 ", "core 5 ", "core 7 "].iter().any(|c| n.contains(c)) {
            return Some(4);
        }
        for p in ["i3-", "i5-", "i7-", "i9-", "i3 ", "i5 ", "i7 ", "i9 "] {
            if let Some(model) = number_after(&n, p) {
                // 2nd to 9th generation: 4 digits, the first; from the 10th: 5 digits, or 4
                // starting with 1 in laptops (i5-1135G7), the first two; the first generation
                // had 3 (i7 920).
                let gen: u32 = match model.len() {
                    5.. => model[..2].parse().unwrap_or(0),
                    4 if model.starts_with('1') => model[..2].parse().unwrap_or(0),
                    4 => model[..1].parse().unwrap_or(0),
                    _ => 1,
                };
                return Some(match gen {
                    0..=3 => 1,
                    4..=7 => 2,
                    8..=10 => 3,
                    11 | 12 => 4,
                    _ => 5,
                });
            }
        }
        // The small N cores (N100, N200, N305) are as fast as a 7th generation Core, one at a time.
        if [" n50", " n95", " n97", " n100", " n150", " n200", " n250", " n300", " n305", " n355"].iter().any(|m| n.contains(m)) {
            return Some(2);
        }
        if ["core2", "core 2", "pentium", "celeron", "atom"].iter().any(|m| n.contains(m)) {
            return Some(1);
        }
        return None;
    }
    if n.contains("amd") {
        // The Steam Deck's (Zen 2, 4 cores).
        if n.contains("custom apu") {
            return Some(3);
        }
        if n.contains("ryzen ai") || n.contains("ryzen z1") || n.contains("ryzen z2") {
            return Some(5);
        }
        if n.contains("threadripper") {
            return None;
        }
        if n.contains("ryzen") {
            // "Ryzen 7 7840U": the series (7), and in the 7000 laptops the third digit tells
            // the design: 2 Zen 2, 3 Zen 3, 4 or 5 Zen 4.
            let model = [" 3 ", " 5 ", " 7 ", " 9 "].iter().find_map(|t| number_after(&n, &format!("ryzen{t}")))?;
            let d: Vec<u32> = model.chars().filter_map(|c| c.to_digit(10)).collect();
            if d.len() < 4 {
                return None;
            }
            let laptop = n.contains(&format!("{model}u")) || n.contains(&format!("{model}h")) || n.contains(&format!("{model}hs"));
            return Some(match d[0] {
                1 | 2 => 2,
                // The 3000 laptops are the older design (Zen+).
                3 if laptop => 2,
                3 | 4 => 3,
                5 | 6 => 4,
                7 if d[2] == 2 => 3,
                7 if d[2] == 3 => 4,
                _ => 5,
            });
        }
        if ["athlon", "phenom", "sempron", "fx-", " a4-", " a6-", " a8-", " a9-", " a10-", " a12-", " e1-", " e2-"]
            .iter()
            .any(|m| n.contains(m))
        {
            return Some(1);
        }
    }
    None
}

/// The class of a graphics card, from its name, else its own memory (see the module's notes).
pub fn gpu_class(name: &str, vram_mb: u64) -> Option<u8> {
    let n = name.to_lowercase().replace("(r)", "").replace("(tm)", "");
    if ["llvmpipe", "softpipe", "swiftshader", "basic render", "basic display"].iter().any(|m| n.contains(m)) {
        return Some(0);
    }
    if n.contains("apple m") {
        return Some(if n.contains("pro") || n.contains("max") || n.contains("ultra") { 4 } else { 3 });
    }
    let num = |p: &str| number_after(&n, p).and_then(|d| d.parse::<u32>().ok());
    // NVIDIA: an RTX x050 is a good card, from the x060 up a strong one.
    if n.contains("titan") {
        return Some(4);
    }
    if let Some(m) = num("rtx ") {
        if m >= 2000 {
            return Some(if m % 100 >= 60 { 4 } else { 3 });
        }
    }
    if let Some(m) = num("gtx ") {
        return Some(match m {
            1600..=1699 => 3,
            1060..=1099 => 3,
            1000..=1059 => 2,
            970..=999 => 3,
            950..=969 => 2,
            _ => 1,
        });
    }
    if let Some(m) = num("mx") {
        return Some(if m >= 400 { 2 } else { 1 });
    }
    if n.contains("geforce gt ") || n.contains("geforce 9") || n.contains("geforce 8") {
        return Some(1);
    }
    // AMD Radeon RX: the 470 to 590 and 5500 good, 6600 and up strong.
    if let Some(m) = num("rx ") {
        return Some(match m {
            470..=599 => 3,
            400..=469 => 2,
            5500..=5599 => 3,
            5600..=5999 => 4,
            6400..=6599 => 2,
            6600..=6999 => 4,
            7600.. => 4,
            _ => 2,
        });
    }
    if n.contains("radeon vii") || n.contains("rx vega") || n.contains("vega 56") || n.contains("vega 64") {
        return Some(if n.contains("vii") { 4 } else { 3 });
    }
    // AMD built into the processor: the 680M and up (and the 8050S / 8060S) good; the Steam
    // Deck's, the older Vega and plain "Radeon Graphics" modest.
    for (m, c) in
        [("890m", 3), ("880m", 3), ("8060s", 4), ("8050s", 3), ("780m", 3), ("760m", 3), ("740m", 2), ("680m", 3), ("660m", 2), ("610m", 2)]
    {
        if n.contains(m) {
            return Some(c);
        }
    }
    // Their design's name, when the PCI database gives no other: Phoenix and later as a 780M,
    // Rembrandt a 680M; the Vega of the earlier ones; the desktop Ryzen 7000 and 9000's two
    // cores of graphics, for the screen only.
    for (m, c) in [("phoenix", 3), ("hawk point", 3), ("strix", 3), ("rembrandt", 3), ("raphael", 1), ("granite ridge", 1)] {
        if n.contains(m) {
            return Some(c);
        }
    }
    for m in ["renoir", "cezanne", "lucienne", "barcelo", "raven", "picasso", "dali", "mendocino"] {
        if n.contains(m) {
            return Some(2);
        }
    }
    if n.contains("custom gpu") || n.contains("vangogh") || n.contains("van gogh") {
        return Some(2);
    }
    if n.contains("radeon r") && !n.contains("rx") {
        return Some(1);
    }
    if n.contains("vega") || n.contains("radeon graphics") || n.contains("radeon(tm) graphics") {
        return Some(2);
    }
    // Intel: Arc cards; Arc and Iris Xe built in; the older HD and UHD.
    if n.contains("arc") {
        if n.contains("arc a3") {
            return Some(3);
        }
        if n.contains("arc a") || n.contains("arc b") {
            return Some(4);
        }
        return Some(3);
    }
    if n.contains("iris xe") {
        return Some(2);
    }
    if n.contains("intel") && (n.contains("uhd") || n.contains("hd graphics") || n.contains("iris")) {
        return Some(1);
    }
    // Otherwise its own memory tells something of a card.
    match vram_mb {
        7000.. => Some(4),
        3500.. => Some(3),
        1800.. => Some(2),
        _ => None,
    }
}

/// What a console's emulator needs: processor and graphics classes, threads, memory (GB), and
/// whether AVX (or AVX2) is required.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Needs {
    pub cpu: u8,
    pub gpu: u8,
    pub threads: usize,
    pub ram_gb: u64,
    pub avx: bool,
    pub avx2: bool,
}

const fn needs(cpu: u8, gpu: u8, threads: usize, ram_gb: u64) -> Needs {
    Needs { cpu, gpu, threads, ram_gb, avx: false, avx2: false }
}

/// A console's least (most games run, some slowly) and recommended (the heavy games run well).
/// Consoles not listed run on any machine Borne runs on.
pub fn console_needs(slug: &str) -> Option<(Needs, Needs)> {
    Some(match slug {
        "ps2" | "ngc" | "wii" | "3ds" | "n3ds" => (needs(2, 1, 2, 4), needs(3, 2, 4, 8)),
        "psvita" => (needs(2, 2, 4, 4), needs(3, 2, 4, 8)),
        "wiiu" => (needs(3, 2, 4, 8), needs(4, 3, 6, 16)),
        // (What the Switch emulators themselves recommend: a Ryzen 5 3600 or a Core i5-10400.)
        "switch" => (needs(3, 2, 4, 8), needs(3, 3, 6, 16)),
        "ps3" => (needs(3, 2, 4, 8), Needs { avx2: true, ..needs(5, 3, 8, 16) }),
        "ps4" => (needs(3, 3, 6, 8), needs(5, 4, 8, 16)),
        // Xenia needs AVX.
        "xbox360" => (Needs { avx: true, ..needs(4, 3, 4, 8) }, Needs { avx: true, avx2: true, ..needs(5, 4, 8, 16) }),
        _ => return None,
    })
}

/// The parts of this machine below `n`: [{part, have, need}] (processor, graphics, threads,
/// memory, AVX). A processor or card whose name is not known is not counted.
fn short_of(hw: &Hardware, n: &Needs) -> Vec<Value> {
    let mut out = vec![];
    let x86 = cfg!(target_arch = "x86_64");
    if let Some(c) = cpu_class(&hw.cpu) {
        if c < n.cpu {
            out.push(json!({ "part": "cpu", "name": tidy(&hw.cpu), "have": c, "need": n.cpu }));
        }
    }
    if hw.threads < n.threads {
        out.push(json!({ "part": "threads", "have": hw.threads, "need": n.threads }));
    }
    if let Some(c) = gpu_class(&hw.gpu, hw.vram_mb) {
        if c < n.gpu {
            out.push(json!({ "part": "gpu", "name": tidy(&hw.gpu), "have": c, "need": n.gpu }));
        }
    }
    if hw.ram_gb > 0 && hw.ram_gb < n.ram_gb {
        out.push(json!({ "part": "ram", "have": hw.ram_gb, "need": n.ram_gb }));
    }
    if x86 && n.avx && !hw.avx {
        out.push(json!({ "part": "avx" }));
    } else if x86 && n.avx2 && !hw.avx2 {
        out.push(json!({ "part": "avx2" }));
    }
    out
}

/// How this machine fares with a console's games: {level, parts} where level is "below" (under
/// the least: the game may run too slowly or not start), "short" (under the recommended: the
/// heaviest games may slow down) or "ok"; parts are what falls short at that level. None for a
/// console that asks little.
pub fn verdict(slug: &str, hw: &Hardware) -> Option<Value> {
    let (least, recommended) = console_needs(slug)?;
    let below = short_of(hw, &least);
    if !below.is_empty() {
        return Some(json!({ "level": "below", "parts": below }));
    }
    let short = short_of(hw, &recommended);
    Some(json!({ "level": if short.is_empty() { "ok" } else { "short" }, "parts": short }))
}

/// A processor's or graphics card's name as a player reads it: without the marks, the clock
/// speed, the core count and the graphics a processor comes with ("13th Gen Intel(R) Core(TM)
/// i7-13700K" → "Intel Core i7-13700K").
pub fn tidy(name: &str) -> String {
    let mut n = name.replace("(R)", "").replace("(r)", "").replace("(TM)", "").replace("(tm)", "");
    for cut in ["@", " w/ ", " with ", " CPU", " Processor"] {
        if let Some(at) = n.find(cut) {
            n.truncate(at);
        }
    }
    let mut words: Vec<&str> = n.split_whitespace().collect();
    // "13th Gen Intel …", "8-Core" (before "Processor", already cut).
    if words.len() > 2 && words[1] == "Gen" {
        words.drain(..2);
    }
    words.retain(|w| !w.ends_with("-Core"));
    words.join(" ")
}

/// The disk space a download needs beside the game's size (an archive is extracted beside
/// itself, as downloads.rs counts), and whether `free` is enough.
pub fn space(size: u64, free: Option<u64>) -> Option<Value> {
    let free = free?;
    let need = size.saturating_mul(2) + 64 * 1_048_576;
    (free < need).then(|| json!({ "need": need, "free": free }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processors_by_name() {
        let c = |n: &str| cpu_class(n);
        assert_eq!(c("Intel(R) Core(TM) i5-4590 CPU @ 3.30GHz"), Some(2));
        assert_eq!(c("Intel(R) Core(TM) i7-8550U CPU @ 1.80GHz"), Some(3));
        assert_eq!(c("11th Gen Intel(R) Core(TM) i5-1135G7 @ 2.40GHz"), Some(4));
        assert_eq!(c("13th Gen Intel(R) Core(TM) i7-13700K"), Some(5));
        assert_eq!(c("12th Gen Intel(R) Core(TM) i7-1260P"), Some(4));
        assert_eq!(c("Intel(R) Core(TM) i5-10210U CPU @ 1.60GHz"), Some(3));
        assert_eq!(c("Intel(R) Core(TM) i7 CPU 920 @ 2.67GHz"), Some(1));
        assert_eq!(c("Intel(R) Core(TM) i5-2500K CPU @ 3.30GHz"), Some(1));
        assert_eq!(c("Intel(R) Core(TM) Ultra 7 155H"), Some(5));
        assert_eq!(c("Intel(R) N100"), Some(2));
        assert_eq!(c("Intel(R) Celeron(R) N4020 CPU @ 1.10GHz"), Some(1));
        assert_eq!(c("AMD Ryzen 7 7840U w/ Radeon 780M Graphics"), Some(5));
        assert_eq!(c("AMD Ryzen 5 7520U with Radeon Graphics"), Some(3));
        assert_eq!(c("AMD Ryzen 5 3500U with Radeon Vega Mobile Gfx"), Some(2));
        assert_eq!(c("AMD Ryzen 5 3600 6-Core Processor"), Some(3));
        assert_eq!(c("AMD Ryzen 7 5800X 8-Core Processor"), Some(4));
        assert_eq!(c("AMD Ryzen 9 9950X 16-Core Processor"), Some(5));
        assert_eq!(c("AMD Ryzen AI 9 HX 370 w/ Radeon 890M"), Some(5));
        assert_eq!(c("AMD Ryzen Z1 Extreme"), Some(5));
        assert_eq!(c("AMD Custom APU 0405"), Some(3));
        assert_eq!(c("AMD FX(tm)-8350 Eight-Core Processor"), Some(1));
        assert_eq!(c("Apple M1"), Some(4));
        assert_eq!(c("Apple M3 Pro"), Some(5));
        assert_eq!(c("Intel(R) Xeon(R) Processor @ 2.10GHz"), None);
        assert_eq!(c(""), None);
    }

    #[test]
    fn graphics_by_name() {
        let g = |n: &str, v| gpu_class(n, v);
        assert_eq!(g("llvmpipe (LLVM 17.0.6, 256 bits)", 0), Some(0));
        assert_eq!(g("Microsoft Basic Render Driver", 0), Some(0));
        assert_eq!(g("NVIDIA GeForce RTX 3060", 12288), Some(4));
        assert_eq!(g("NVIDIA GeForce RTX 3050 Laptop GPU", 4096), Some(3));
        assert_eq!(g("NVIDIA GeForce GTX 1050 Ti", 4096), Some(2));
        assert_eq!(g("NVIDIA GeForce GTX 1660 SUPER", 6144), Some(3));
        assert_eq!(g("NVIDIA GeForce GT 730", 2048), Some(1));
        assert_eq!(g("NVIDIA GeForce MX150", 2048), Some(1));
        assert_eq!(g("AMD Radeon RX 580 Series", 8192), Some(3));
        assert_eq!(g("AMD Radeon RX 6700 XT", 12288), Some(4));
        assert_eq!(g("AMD Radeon RX 6500 XT", 4096), Some(2));
        assert_eq!(g("AMD Radeon 780M", 512), Some(3));
        assert_eq!(g("AMD Rembrandt [Radeon 680M]", 512), Some(3));
        assert_eq!(g("AMD Custom GPU 0405", 1024), Some(2));
        assert_eq!(g("AMD Phoenix1", 512), Some(3));
        assert_eq!(g("AMD Raphael", 512), Some(1));
        assert_eq!(g("AMD Radeon(TM) Graphics", 512), Some(2));
        assert_eq!(g("Intel(R) Iris(R) Xe Graphics", 0), Some(2));
        assert_eq!(g("Intel(R) UHD Graphics 620", 0), Some(1));
        assert_eq!(g("Intel(R) Arc(TM) A770 Graphics", 16384), Some(4));
        assert_eq!(g("Intel(R) Arc(TM) Graphics", 0), Some(3));
        assert_eq!(g("Apple M2", 0), Some(3));
        assert_eq!(g("Apple M1 Max", 0), Some(4));
        assert_eq!(g("Some Card", 8192), Some(4));
        assert_eq!(g("", 0), None);
    }

    fn machine(cpu: &str, gpu: &str, threads: usize, ram_gb: u64) -> Hardware {
        Hardware { cpu: cpu.into(), gpu: gpu.into(), threads, ram_gb, avx: true, avx2: true, ..Default::default() }
    }

    #[test]
    fn heavy_consoles_on_three_machines() {
        let old = machine("Intel(R) Core(TM) i5-4590 CPU @ 3.30GHz", "Intel(R) HD Graphics 4600", 4, 8);
        let deck = machine("AMD Custom APU 0405", "AMD Custom GPU 0405", 8, 16);
        let gamer = machine("AMD Ryzen 7 7800X3D 8-Core Processor", "NVIDIA GeForce RTX 4070", 16, 32);
        let level = |s, h: &Hardware| verdict(s, h).unwrap()["level"].as_str().unwrap().to_string();
        assert_eq!(level("ps4", &old), "below");
        assert_eq!(level("switch", &old), "below");
        assert_eq!(level("ps2", &old), "short");
        assert_eq!(level("switch", &deck), "short");
        assert_eq!(level("ps4", &deck), "below");
        for s in ["ps2", "switch", "wiiu", "ps3", "ps4", "xbox360"] {
            assert_eq!(level(s, &gamer), "ok", "{s}");
        }
        // A console like the author's: nothing to say about its Switch games.
        let mine = machine("AMD Ryzen 9 3900X 12-Core Processor", "AMD Radeon RX 6650 XT", 24, 16);
        assert_eq!(level("switch", &mine), "ok");
        assert!(verdict("snes", &old).is_none());
        // What falls short is named: the processor, the card, the memory.
        let v = verdict("ps4", &old).unwrap();
        let parts: Vec<&str> = v["parts"].as_array().unwrap().iter().map(|p| p["part"].as_str().unwrap()).collect();
        assert_eq!(parts, ["cpu", "threads", "gpu"]);
        // Unknown names are not judged: threads and memory only.
        let vm = machine("Intel(R) Xeon(R) Processor @ 2.10GHz", "", 2, 4);
        let v = verdict("switch", &vm).unwrap();
        let parts: Vec<&str> = v["parts"].as_array().unwrap().iter().map(|p| p["part"].as_str().unwrap()).collect();
        assert_eq!(parts, ["threads", "ram"]);
    }

    #[test]
    fn names_tidied() {
        assert_eq!(tidy("13th Gen Intel(R) Core(TM) i7-13700K"), "Intel Core i7-13700K");
        assert_eq!(tidy("Intel(R) Core(TM) i5-4590 CPU @ 3.30GHz"), "Intel Core i5-4590");
        assert_eq!(tidy("AMD Ryzen 7 7840U w/ Radeon 780M Graphics"), "AMD Ryzen 7 7840U");
        assert_eq!(tidy("AMD Ryzen 5 3600 6-Core Processor"), "AMD Ryzen 5 3600");
        assert_eq!(tidy("Intel(R) UHD Graphics 620"), "Intel UHD Graphics 620");
        assert_eq!(tidy("NVIDIA GeForce RTX 3060"), "NVIDIA GeForce RTX 3060");
    }

    #[test]
    fn room_for_a_download() {
        let gb = 1u64 << 30;
        assert!(space(10 * gb, Some(100 * gb)).is_none());
        let v = space(10 * gb, Some(15 * gb)).unwrap();
        assert_eq!(v["free"], 15 * gb);
        assert!(space(10 * gb, None).is_none());
    }

    #[test]
    fn names_from_the_pci_database() {
        let ids = "10de  NVIDIA Corporation\n\t2504  GA106 [GeForce RTX 3060 Lite Hash Rate]\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t15bf  Phoenix1\n\t163f  VanGogh [AMD Custom GPU 0405]\n";
        assert_eq!(crate::hardware::pci_name(ids, 0x10de, 0x2504).as_deref(), Some("NVIDIA GeForce RTX 3060 Lite Hash Rate"));
        assert_eq!(crate::hardware::pci_name(ids, 0x1002, 0x163f).as_deref(), Some("AMD Custom GPU 0405"));
        assert_eq!(crate::hardware::pci_name(ids, 0x1002, 0x15bf).as_deref(), Some("AMD Phoenix1"));
        assert_eq!(crate::hardware::pci_name(ids, 0x1002, 0x9999), None);
    }
}
