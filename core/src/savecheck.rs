//! Whether a save was cut off while the game wrote it: compared with an earlier copy of the same
//! save, a file that held something and now holds nothing. PlayStation 2 games empty the old save
//! before they write the new one: a crash in between leaves a card that looks whole, with a save
//! of 0 bytes in it.

use std::collections::{BTreeMap, HashMap};

/// `now` is what is left of `before` after a write cut short (a file's bytes, by its name).
pub fn cut_off(name: &str, before: &[u8], now: &[u8]) -> bool {
    if blank(before) {
        return false;
    }
    if blank(now) {
        return true;
    }
    if name.to_lowercase().ends_with(".ps2") {
        // A card that cannot be read, once it could.
        let Some(old) = ps2_files(before) else { return false };
        let Some(new) = ps2_files(now) else { return true };
        // A save the player deleted has gone whole: only one still listed counts.
        return old.iter().any(|(f, whole)| *whole && new.get(f) == Some(&false));
    }
    false
}

/// Nothing in it: empty, or only the filling of a new file.
pub fn blank(b: &[u8]) -> bool {
    b.iter().all(|x| *x == 0) || b.iter().all(|x| *x == 0xff)
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
}

/// The memory card's own layout (its first page says it), read as the console does.
struct Card<'a> {
    raw: &'a [u8],
    page: usize,
    /// A page and its error-correcting bytes, when the file holds them.
    step: usize,
    pages: usize,
    first: usize,
    fat: Vec<u32>,
}

impl<'a> Card<'a> {
    fn read(raw: &'a [u8]) -> Option<Self> {
        if !raw.starts_with(b"Sony PS2 Memory Card Format ") {
            return None;
        }
        let u16_at = |at: usize| raw.get(at..at + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as usize);
        let (page, pages) = (u16_at(0x28)?, u16_at(0x2A)?);
        let clusters = u32_at(raw, 0x30)? as usize;
        if page != 512 || !(1..=16).contains(&pages) || clusters == 0 || clusters > 1 << 20 {
            return None;
        }
        let total = clusters * pages;
        let step = if raw.len() >= total * (page + 16) { page + 16 } else { page };
        let mut c = Card { raw, page, step, pages, first: u32_at(raw, 0x34)? as usize, fat: vec![] };
        // The table of the clusters' chains, itself found through two levels of lists.
        for i in 0..32 {
            let list = u32_at(raw, 0x50 + 4 * i)? as usize;
            if list == 0 || list >= clusters {
                continue;
            }
            for part in words(&c.cluster(list)?) {
                if (part as usize) < clusters && c.fat.len() < clusters {
                    c.fat.extend(words(&c.cluster(part as usize)?));
                }
            }
        }
        Some(c)
    }

    fn cluster(&self, n: usize) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(self.page * self.pages);
        for p in 0..self.pages {
            let at = n.checked_mul(self.pages)?.checked_add(p)?.checked_mul(self.step)?;
            out.extend_from_slice(self.raw.get(at..at.checked_add(self.page)?)?);
        }
        Some(out)
    }

    /// What a chain of clusters holds, `len` bytes of it; None: the chain is broken or too short.
    fn chain(&self, start: u32, len: usize) -> Option<Vec<u8>> {
        let (mut at, mut out) = (start as usize, vec![]);
        while out.len() < len {
            let next = *self.fat.get(at)?;
            // Not in use, though a file leads to it.
            if next & 0x8000_0000 == 0 || out.len() > self.raw.len() {
                return None;
            }
            out.extend(self.cluster(self.first.checked_add(at)?)?);
            at = (next & 0x7FFF_FFFF) as usize;
        }
        out.truncate(len);
        Some(out)
    }

    /// Where each page of a chain is in the card's file.
    fn pages_of(&self, start: u32, count: usize) -> Option<Vec<usize>> {
        let (mut at, mut out) = (start as usize, vec![]);
        while out.len() < count {
            let next = *self.fat.get(at)?;
            if next & 0x8000_0000 == 0 {
                return None;
            }
            let first = self.first.checked_add(at)?.checked_mul(self.pages)?;
            out.extend((0..self.pages).map(|p| (first + p) * self.step));
            at = (next & 0x7FFF_FFFF) as usize;
        }
        out.truncate(count);
        Some(out)
    }

    /// A folder's entries: (name, is a folder, length, first cluster), those deleted left out.
    fn folder(&self, start: u32, count: usize) -> Option<Vec<(String, bool, usize, u32)>> {
        let data = self.chain(start, count.min(4096) * 512)?;
        let mut out = vec![];
        for e in data.as_chunks::<512>().0 {
            let mode = u16::from_le_bytes([e[0], e[1]]);
            let name: Vec<u8> = e[64..96].iter().copied().take_while(|c| *c != 0).collect();
            if mode & 0x8000 != 0 && name != b"." && name != b".." {
                out.push((String::from_utf8_lossy(&name).into_owned(), mode & 0x20 != 0, u32_at(e, 4)? as usize, u32_at(e, 16)?));
            }
        }
        Some(out)
    }
}

fn words(b: &[u8]) -> Vec<u32> {
    b.as_chunks::<4>().0.iter().map(|x| u32::from_le_bytes(*x)).collect()
}

/// The files of a PlayStation 2 card's saves, and whether each holds something that can be read.
/// None: not a card that can be read.
fn ps2_files(raw: &[u8]) -> Option<HashMap<String, bool>> {
    let c = Card::read(raw)?;
    let root = u32_at(raw, 0x3C)?;
    // The first entry of the root is itself: its length is the number of entries.
    let count = u32_at(&c.chain(root, 512)?, 4)? as usize;
    let mut out = HashMap::new();
    for (save, is_folder, count, first) in c.folder(root, count)? {
        if !is_folder {
            continue;
        }
        let Some(files) = c.folder(first, count) else {
            out.insert(format!("{save}/"), false);
            continue;
        };
        out.insert(format!("{save}/"), true);
        for (f, is_folder, len, first) in files {
            if !is_folder {
                out.insert(format!("{save}/{f}"), len > 0 && c.chain(first, len).is_some());
            }
        }
    }
    Some(out)
}

/// The files of a card's saves and what they hold, by "folder/file" (PlayStation 2: every file in
/// use; PlayStation: the save's own name). None: not a card, or one that cannot be read whole.
pub fn card_files(raw: &[u8]) -> Option<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    if ps1(raw) {
        for (n, e) in ps1_entries(raw) {
            // The blocks the save is in, each saying the next.
            let (mut block, mut data) = (n, vec![]);
            for _ in 0..15 {
                data.extend_from_slice(raw.get(block * 8192..(block + 1) * 8192)?);
                let f = &raw[block * 128..block * 128 + 128];
                block = match u16::from_le_bytes([f[8], f[9]]) {
                    0xffff => break,
                    next if next < 15 => next as usize + 1,
                    _ => return None,
                };
            }
            out.insert(e, data);
        }
        return Some(out);
    }
    let c = Card::read(raw)?;
    let root = u32_at(raw, 0x3C)?;
    let count = u32_at(&c.chain(root, 512)?, 4)? as usize;
    for (save, _, count, first) in c.folder(root, count)?.into_iter().filter(|e| e.1) {
        for (f, _, len, first) in c.folder(first, count)?.into_iter().filter(|e| !e.1) {
            out.insert(format!("{save}/{f}"), if len == 0 { vec![] } else { c.chain(first, len)? });
        }
    }
    Some(out)
}

/// The same card, each save and file whose name starts with `old` starting with `new` (of the same
/// length: a product code for another).
pub fn card_renamed(raw: &[u8], old: &str, new: &str) -> Option<Vec<u8>> {
    if old.len() != new.len() || old.is_empty() {
        return None;
    }
    let mut out = raw.to_vec();
    if ps1(raw) {
        for (n, _) in ps1_entries(raw).into_iter().filter(|(_, e)| e.starts_with(old)) {
            let f = &mut out[n * 128..n * 128 + 128];
            f[10..10 + new.len()].copy_from_slice(new.as_bytes());
            f[127] = f[..127].iter().fold(0, |a, b| a ^ b);
        }
        return Some(out);
    }
    let c = Card::read(raw)?;
    // A block the console was replacing when it was cut off: it puts its own copy back at the next
    // start, the old names with it.
    let block = u16::from_le_bytes([*raw.get(0x2C)?, *raw.get(0x2D)?]) as usize;
    let spare = u32_at(raw, 0x44)?;
    if spare != 0 && spare != u32::MAX && u32_at(raw, (spare as usize).checked_mul(block * c.step)?) != Some(u32::MAX) {
        return None;
    }
    let root = u32_at(raw, 0x3C)?;
    let count = u32_at(&c.chain(root, 512)?, 4)? as usize;
    let mut folders = vec![(root, count)];
    folders.extend(c.folder(root, count)?.into_iter().filter(|e| e.1).map(|e| (e.3, e.2)));
    for at in folders.into_iter().map(|(first, count)| c.pages_of(first, count.min(4096))).collect::<Option<Vec<_>>>()?.concat() {
        let page = out.get_mut(at..at + c.page)?;
        if page[64..].starts_with(old.as_bytes()) {
            page[64..64 + new.len()].copy_from_slice(new.as_bytes());
            let codes: Vec<u8> = page.as_chunks::<128>().0.iter().flat_map(correcting).collect();
            if c.step > c.page {
                out.get_mut(at + c.page..at + c.page + codes.len())?.copy_from_slice(&codes);
            }
        }
    }
    Some(out)
}

/// The three error-correcting bytes the console keeps for 128 bytes of a card.
fn correcting(chunk: &[u8; 128]) -> [u8; 3] {
    let odd = |x: u8| (x.count_ones() & 1) as u8;
    let (mut col, mut a, mut b) = (0x77u8, 0x7fu8, 0x7fu8);
    for (i, x) in chunk.iter().enumerate() {
        for (bit, mask) in [(0, 0x55u8), (1, 0x33), (2, 0x0f), (4, 0xaa), (5, 0xcc), (6, 0xf0)] {
            col ^= odd(x & mask) << bit;
        }
        if odd(*x) == 1 {
            a ^= !(i as u8) & 0x7f;
            b ^= i as u8;
        }
    }
    [col, a, b]
}

/// A PlayStation memory card as emulators keep it.
fn ps1(raw: &[u8]) -> bool {
    raw.len() == 128 * 1024 && raw.starts_with(b"MC")
}

/// The first block of each save in use, and its name.
fn ps1_entries(raw: &[u8]) -> Vec<(usize, String)> {
    let entry = |n: usize| {
        let f = &raw[n * 128..n * 128 + 128];
        let name: Vec<u8> = f[10..31].iter().copied().take_while(|c| *c != 0).collect();
        (f[0] == 0x51).then(|| (n, String::from_utf8_lossy(&name).into_owned()))
    };
    (1..=15).filter_map(entry).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A small card without error-correcting bytes: one save folder with one file of `len` bytes.
    pub fn card(len: usize) -> Vec<u8> {
        const C: usize = 1024;
        let mut b = vec![0xffu8; 64 * C];
        let mut put = |at: usize, d: &[u8]| b[at..at + d.len()].copy_from_slice(d);
        put(0, &[0; 1024]);
        put(0, b"Sony PS2 Memory Card Format 1.2.0.0");
        put(0x28, &512u16.to_le_bytes());
        put(0x2A, &2u16.to_le_bytes());
        for (at, v) in [(0x30, 64u32), (0x34, 4), (0x38, 60), (0x3C, 0), (0x50, 1)] {
            put(at, &v.to_le_bytes());
        }
        put(C, &2u32.to_le_bytes());
        // Root in clusters 0-1, the save's folder in 2-3, its file in 4-5.
        let used = |n: u32| 0x8000_0000 | n;
        let end = 0xffff_ffffu32;
        let file = if len > 0 { [used(5), end] } else { [5, 0x7fff_ffff] };
        for (i, v) in [used(1), end, used(3), end, file[0], file[1]].iter().enumerate() {
            put(2 * C + 4 * i, &v.to_le_bytes());
        }
        let mut entry = |at: usize, mode: u16, n: u32, first: u32, name: &str| {
            let mut e = [0u8; 512];
            e[..2].copy_from_slice(&mode.to_le_bytes());
            e[4..8].copy_from_slice(&n.to_le_bytes());
            e[16..20].copy_from_slice(&first.to_le_bytes());
            e[64..64 + name.len()].copy_from_slice(name.as_bytes());
            put(4 * C + at, &e);
        };
        entry(0, 0x8427, 3, 0, ".");
        entry(512, 0x8427, 0, 0, "..");
        entry(1024, 0x8427, 3, 2, "BESLES-1");
        entry(2048, 0x8427, 0, 0, ".");
        entry(2560, 0x8427, 0, 0, "..");
        entry(3072, 0x8497, len as u32, if len > 0 { 4 } else { end }, "BESLES-1");
        put(8 * C, &vec![7; 2 * C]);
        b
    }

    #[test]
    fn a_save_emptied_and_never_written_is_seen() {
        let (whole, cut) = (card(1500), card(0));
        assert!(ps2_files(&whole).unwrap()["BESLES-1/BESLES-1"]);
        assert!(cut_off("Game.ps2", &whole, &cut));
        assert!(!cut_off("Game.ps2", &whole, &whole) && !cut_off("Game.ps2", &cut, &whole));
        // Empty from the start: a game's own way, not a cut.
        assert!(!cut_off("Game.ps2", &cut, &cut));
        // A file whose chain leads nowhere, a card half written, one that is no card any more.
        let mut lost = whole.clone();
        lost[2 * 1024 + 16..2 * 1024 + 20].copy_from_slice(&5u32.to_le_bytes());
        assert!(cut_off("Game.ps2", &whole, &lost));
        assert!(cut_off("Game.ps2", &whole, &whole[..5000]));
        assert!(cut_off("Game.ps2", &whole, &vec![0xff; whole.len()]));
        // Deleted by the player: gone whole, nothing cut.
        let mut deleted = whole.clone();
        deleted[4 * 1024 + 1024..4 * 1024 + 1026].copy_from_slice(&0x0427u16.to_le_bytes());
        assert!(!cut_off("Game.ps2", &whole, &deleted));
    }

    #[test]
    fn a_card_takes_another_code() {
        let from = card(1500);
        let made = card_renamed(&from, "BESLES", "BASLUS").unwrap();
        let (a, b) = (card_files(&from).unwrap(), card_files(&made).unwrap());
        assert_eq!(b.keys().collect::<Vec<_>>(), ["BASLUS-1/BASLUS-1"]);
        assert!(a.values().eq(b.values()), "what the saves hold is the same");
        assert_eq!(card_renamed(&made, "BASLUS", "BESLES").unwrap(), from, "nothing else has changed");
        assert_eq!(card_renamed(&from, "BESLES", "BE"), None);
        // The console was replacing a block when it was cut off: left alone.
        let mut cut = from.clone();
        cut[0x2C..0x2E].copy_from_slice(&16u16.to_le_bytes());
        cut[0x44..0x48].copy_from_slice(&7u32.to_le_bytes());
        assert!(card_renamed(&cut, "BESLES", "BASLUS").is_some(), "its spare block is blank");
        cut[7 * 16 * 512..7 * 16 * 512 + 4].copy_from_slice(&3u32.to_le_bytes());
        assert_eq!(card_renamed(&cut, "BESLES", "BASLUS"), None);
        // As the console computes them.
        assert_eq!(correcting(&[0; 128]), [0x77, 0x7f, 0x7f]);
    }

    #[test]
    fn any_other_save_is_cut_when_nothing_is_left() {
        assert!(cut_off("Game.srm", b"abc", b""));
        assert!(cut_off("Game.srm", b"abc", &[0; 3]));
        assert!(!cut_off("Game.srm", b"abc", b"x"));
        assert!(!cut_off("Game.srm", &[0xff; 3], b""), "never held anything");
    }

    #[test]
    fn a_damaged_card_is_never_a_crash_of_borne() {
        let whole = card(1500);
        for at in (0..whole.len()).step_by(7) {
            let mut b = whole.clone();
            for v in [0u8, 0x7f, 0xff] {
                b[at] = v;
                let _ = cut_off("Game.ps2", &whole, &b);
                let _ = cut_off("Game.ps2", &b, &whole);
            }
        }
    }
}
