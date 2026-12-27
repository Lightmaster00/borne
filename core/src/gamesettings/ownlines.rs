//! Lines of one's own in an emulator's settings (developer mode): what Borne has no choice for,
//! typed as the emulator's file has it ("Dolphin.ini [Core] MMU = True"), for every game an
//! emulator runs or for one game, and written over Borne's settings just before the game starts.
//!
//! - A line names its file among a fixed list, never a path: it cannot reach another file.
//! - Where games, saves, accounts and folders are stays Borne's (`kept`): a line there would lose
//!   saves or send them elsewhere.
//! - What each line replaced is noted beside the file, and put back before the next game: a line
//!   of one game never stays for another, and a line removed leaves nothing behind.

use super::*;

/// The most lines at one level, and the longest.
const MAX_LINES: usize = 50;
const MAX_LEN: usize = 300;

/// The files an emulator's lines can go to, and an example of a line; none for an emulator whose
/// settings are not lines in sections (JSON, YAML, XML).
fn files(program: &str) -> (&'static [&'static str], &'static str) {
    match program {
        "retroarch" => (&["retroarch.cfg"], "video_frame_delay = 4"),
        "dolphin" => (&["Dolphin.ini", "GFX.ini", "GCPadNew.ini", "WiimoteNew.ini"], "Dolphin.ini [Core] MMU = True"),
        "pcsx2" => (&["PCSX2.ini"], "[EmuCore/Speedhacks] EECycleRate = 1"),
        "duckstation" => (&["settings.ini"], "[CPU] OverclockEnable = true"),
        "eden" | "citron" => (&["qt-config.ini"], "[Renderer] use_vsync = 0"),
        "azahar" => (&["qt-config.ini"], "[Core] cpu_clock_percentage = 200"),
        _ => (&[], ""),
    }
}

fn path_of(program: &str, file: &str, data: &Path, userdir: &Path) -> PathBuf {
    match program {
        "dolphin" => userdir.join("Config").join(file),
        "pcsx2" => data.join("PCSX2/inis/PCSX2.ini"),
        "duckstation" => data.join("data/duckstation/settings.ini"),
        "azahar" if !cfg!(target_os = "macos") => userdir.join("config/azahar-emu/qt-config.ini"),
        _ => yuzu_config(program, data, userdir),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    file: &'static str,
    section: String,
    key: String,
    value: String,
}

impl Line {
    fn text(&self, program: &str) -> String {
        let file = if files(program).0.len() > 1 { format!("{} ", self.file) } else { String::new() };
        let section = if self.section.is_empty() { String::new() } else { format!("[{}] ", self.section) };
        format!("{file}{section}{} = {}", self.key, self.value)
    }
    fn same_key(&self, o: &Line) -> bool {
        self.file == o.file && self.section == o.section && self.key == o.key
    }
}

/// Settings that stay Borne's: the folders, the memory cards, the accounts, what RetroArch
/// listens to and how Borne watches it.
fn kept(program: &str, section: &str, key: &str) -> bool {
    let section = section.to_lowercase();
    let key = key.to_lowercase();
    let word = key.trim_end_matches("\\default");
    if ["path", "paths", "directory", "dir", "dirs", "folder", "token", "password", "username"].iter().any(|e| word.ends_with(e)) {
        return true;
    }
    match program {
        "retroarch" => {
            crate::devmode::RA_KEPT.contains(&word)
                || ["cheevos_", "netplay_", "savestate_auto_", "network_", "stdin_"].iter().any(|p| word.starts_with(p))
        }
        "dolphin" => word.starts_with("slot") || word.starts_with("memcard") || word.starts_with("gcifolder"),
        "pcsx2" | "duckstation" => ["folders", "memorycards", "achievements", "cheevos", "bios", "filenames"].contains(&section.as_str()),
        "eden" | "citron" | "azahar" => ["data%20storage", "data storage", "webservice", "paths"].contains(&section.as_str()),
        _ => false,
    }
}

/// A line as typed, read and checked.
fn parse(program: &str, text: &str) -> Result<Line, String> {
    let (names, _) = files(program);
    let first = *names.first().ok_or("this emulator takes no line of your own")?;
    let text = text.trim();
    // A line break would write a second line, unchecked.
    if text.chars().any(char::is_control) || text.chars().count() > MAX_LEN {
        return Err("this line cannot be read: write it as in the example".into());
    }
    let bad = || "this line cannot be read: write it as in the example".to_string();
    let named = names.iter().find(|n| {
        text.get(..n.len()).is_some_and(|t| t.eq_ignore_ascii_case(n))
            && text[n.len()..].starts_with(|c: char| c.is_whitespace() || c == '[')
    });
    let (file, rest) = match named {
        Some(n) => (*n, text[n.len()..].trim_start()),
        None if names.len() == 1 => (first, text),
        None => return Err("start the line with its file, as in the example".into()),
    };
    let (section, rest) = match rest.strip_prefix('[') {
        Some(r) => {
            let (s, r) = r.split_once(']').ok_or_else(bad)?;
            (s.trim(), r)
        }
        None => ("", rest),
    };
    // RetroArch's file has no sections; the others have nothing outside one.
    if section.is_empty() != (program == "retroarch") || section.contains('[') {
        return Err(bad());
    }
    let (key, value) = rest.split_once('=').ok_or_else(bad)?;
    let (key, value) = (key.trim(), value.trim());
    if key.is_empty() || key.starts_with(['[', '#', ';']) {
        return Err(bad());
    }
    let mut value = value.to_string();
    if program == "retroarch" {
        if key.starts_with("include") || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(bad());
        }
        value = value.trim_matches('"').to_string();
        if value.contains('"') {
            return Err(bad());
        }
    }
    if kept(program, section, key) {
        return Err("this setting stays Borne's: saves, folders and accounts depend on it".into());
    }
    Ok(Line { file, section: section.to_string(), key: key.to_string(), value })
}

fn setting_key(group: &str, program: &str) -> String {
    format!("emuown.{group}.{program}")
}

/// The lines of one level, checked again: a line that is no longer allowed is left out.
fn lines(app: &Shared, program: &str, group: &str) -> Vec<Line> {
    let texts: Vec<String> = app.db.setting(&setting_key(group, program)).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    texts.iter().filter_map(|t| parse(program, t).ok()).collect()
}

/// Lines are the developer mode's, and never a child's profile's to change.
fn allowed(app: &Shared) -> bool {
    crate::devmode::on() && crate::kids::active(app).is_none()
}

/// What the interface shows of a level's lines (null: none can be given here).
pub fn own_view(app: &Shared, program: &str, group: &str) -> Value {
    let (names, example) = files(program);
    if names.is_empty() || !allowed(app) {
        return Value::Null;
    }
    let texts: Vec<String> = lines(app, program, group).iter().map(|l| l.text(program)).collect();
    json!({ "lines": texts, "example": example, "files": names })
}

/// Adds a line (`was` empty), changes one (`was`: as shown) or removes it (`line` empty).
pub fn own_set(app: &Shared, program: &str, group: &str, was: &str, line: &str) -> Result<(), String> {
    if !allowed(app) {
        return Err("developer mode is off".into());
    }
    let mut list = lines(app, program, group);
    let at = list.iter().position(|l| !was.is_empty() && l.text(program) == was);
    if line.trim().is_empty() {
        if let Some(i) = at {
            list.remove(i);
        }
    } else {
        let new = parse(program, line)?;
        match at {
            Some(i) => list[i] = new.clone(),
            None => list.push(new.clone()),
        }
        // One line a setting: the one just given.
        let i = at.unwrap_or(list.len() - 1);
        let mut n = 0;
        list.retain(|l| {
            n += 1;
            n - 1 == i || !l.same_key(&new)
        });
        if list.len() > MAX_LINES {
            return Err("too many lines of your own: remove some first".into());
        }
    }
    let texts: Vec<String> = list.iter().map(|l| l.text(program)).collect();
    app.db.set_setting(&setting_key(group, program), &if texts.is_empty() { String::new() } else { json!(texts).to_string() });
    Ok(())
}

/// The lines in effect for a game: the emulator's for all games, then the game's over them.
/// None with developer mode off (they are kept, and back when it is on again).
pub fn own_lines(app: &Shared, program: &str, group: &str) -> Vec<Line> {
    if !crate::devmode::on() {
        return vec![];
    }
    let mut out = lines(app, program, ALL_GAMES);
    if group != ALL_GAMES {
        for l in lines(app, program, group) {
            out.retain(|o| !o.same_key(&l));
            out.push(l);
        }
    }
    out
}

/// The lines as RetroArch's settings (its configuration is written anew for each game).
pub fn own_retroarch(list: &[Line]) -> Vec<(String, String)> {
    list.iter().map(|l| (l.key.clone(), l.value.clone())).collect()
}

/// Where what the lines of a file replaced is noted.
fn note_of(path: &Path) -> PathBuf {
    let mut n = path.file_name().unwrap_or_default().to_os_string();
    n.push(".borne-own.json");
    path.with_file_name(n)
}

/// The files of a program Borne writes lines into.
fn paths(program: &str, data: &Path, userdir: &Path) -> Vec<(&'static str, PathBuf)> {
    if program == "retroarch" {
        return vec![];
    }
    files(program).0.iter().map(|f| (*f, path_of(program, f, data, userdir))).collect()
}

/// Puts back what the last game's lines replaced (before Borne writes the next one's settings).
pub fn own_restore(program: &str, data: &Path, userdir: &Path) -> Result<(), String> {
    for (_, path) in paths(program, data, userdir) {
        let note = note_of(&path);
        let Ok(text) = std::fs::read_to_string(&note) else { continue };
        let was: Vec<(String, String, Option<String>)> = serde_json::from_str(&text).unwrap_or_default();
        if path.is_file() {
            for (s, k, v) in &was {
                match v {
                    Some(v) => crate::emulators::ini_set(&path, &[(s, k, v)])?,
                    None => crate::emulators::ini_remove(&path, s, k)?,
                }
            }
        }
        std::fs::remove_file(&note).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Writes the lines over the settings of the game about to start, what they replace noted first.
pub fn own_apply(program: &str, data: &Path, userdir: &Path, list: &[Line]) -> Result<(), String> {
    for (file, path) in paths(program, data, userdir) {
        let mut set: Vec<(&str, String, &str)> = vec![];
        for l in list.iter().filter(|l| l.file == file) {
            // Eden, Citron and Azahar read a setting only when it is marked as changed.
            if matches!(program, "eden" | "citron" | "azahar") && !l.key.ends_with("\\default") {
                set.push((&l.section, format!("{}\\default", l.key), "false"));
            }
            set.push((&l.section, l.key.clone(), &l.value));
        }
        if set.is_empty() {
            continue;
        }
        let was: Vec<(&str, &str, Option<String>)> =
            set.iter().map(|(s, k, _)| (*s, k.as_str(), crate::emulators::ini_get(&path, s, k))).collect();
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        crate::paths::write_atomic(note_of(&path), json!(was).to_string()).map_err(|e| e.to_string())?;
        let set: Vec<(&str, &str, &str)> = set.iter().map(|(s, k, v)| (*s, k.as_str(), *v)).collect();
        crate::emulators::ini_set(&path, &set)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_read_as_the_file_has_it() {
        let l = parse("dolphin", " dolphin.ini [Core]  MMU=True ").unwrap();
        assert_eq!(l.text("dolphin"), "Dolphin.ini [Core] MMU = True");
        assert_eq!(parse("dolphin", &l.text("dolphin")).unwrap(), l);
        assert_eq!(parse("pcsx2", "[EmuCore/GS] upscale_multiplier = 3").unwrap().section, "EmuCore/GS");
        assert_eq!(parse("retroarch", "video_frame_delay = \"4\"").unwrap().text("retroarch"), "video_frame_delay = 4");
        // Every example given is one that can be typed.
        for p in ["retroarch", "dolphin", "pcsx2", "duckstation", "eden", "citron", "azahar"] {
            parse(p, files(p).1).unwrap();
        }
    }

    #[test]
    fn a_line_stays_in_its_file_and_out_of_what_borne_keeps() {
        for (p, bad) in [
            ("dolphin", "[Core] MMU = True"),
            ("dolphin", "../Dolphin.ini [Core] MMU = True"),
            ("dolphin", "Dolphin.ini MMU = True"),
            ("dolphin", "Dolphin.ini [Core] MMU = True\n[Core]\nMemcardAPath = /x"),
            ("dolphin", "Dolphin.ini [Core] MemcardAPath = /x"),
            ("dolphin", "Dolphin.ini [Core] SlotA = 8"),
            ("dolphin", "Dolphin.ini [General] ISOPath0 "),
            ("pcsx2", "[MemoryCards] Slot1_Filename = x.ps2"),
            ("pcsx2", "[Achievements] Token = x"),
            ("duckstation", "[Folders] Saves = /x"),
            ("eden", "[Data%20Storage] nand_directory = /x"),
            ("eden", "[Data%20Storage] nand_directory\\default = false"),
            ("retroarch", "savefile_directory = /x"),
            ("retroarch", "network_cmd_enable = true"),
            ("retroarch", "cheevos_password = x"),
            ("retroarch", "#include \"/etc/passwd\" = 1"),
            ("retroarch", "video_x = a\" b"),
            ("rpcs3", "[Video] x = 1"),
            ("dolphin", "Dolphin.ini [Core] é"),
            ("dolphin", ""),
        ] {
            assert!(parse(p, bad).is_err(), "{p}: {bad}");
        }
    }

    #[test]
    fn a_line_leaves_nothing_behind() {
        let d = tempfile::tempdir().unwrap();
        let ini = d.path().join("Config/Dolphin.ini");
        crate::emulators::ini_set(&ini, &[("Core", "CPUThread", "True"), ("Display", "Fullscreen", "True")]).unwrap();
        let before = std::fs::read_to_string(&ini).unwrap();
        let list =
            [parse("dolphin", "Dolphin.ini [Core] CPUThread = False").unwrap(), parse("dolphin", "Dolphin.ini [Core] MMU = True").unwrap()];
        own_apply("dolphin", d.path(), d.path(), &list).unwrap();
        let t = std::fs::read_to_string(&ini).unwrap();
        assert!(t.contains("CPUThread = False") && t.contains("MMU = True"), "{t}");
        own_restore("dolphin", d.path(), d.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), before);
        assert!(!note_of(&ini).exists());
        // Nothing to put back: nothing changes.
        own_restore("dolphin", d.path(), d.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), before);
    }

    #[test]
    fn the_games_lines_go_over_the_emulators() {
        let d = tempfile::tempdir().unwrap();
        let app = crate::state::test_app(d.path(), Default::default());
        let mmu = |v: &str| format!("Dolphin.ini [Core] MMU = {v}");
        assert!(own_set(&app, "dolphin", ALL_GAMES, "", &mmu("True")).is_err(), "developer mode is off");
        assert!(own_view(&app, "dolphin", ALL_GAMES).is_null());
        crate::devmode::set_on(&app, true);
        own_set(&app, "dolphin", ALL_GAMES, "", &mmu("True")).unwrap();
        own_set(&app, "dolphin", "g", "", "Dolphin.ini [Core] SyncGPU = True").unwrap();
        own_set(&app, "dolphin", "g", "", &mmu("False")).unwrap();
        let texts = |g: &str| own_lines(&app, "dolphin", g).iter().map(|l| l.text("dolphin")).collect::<Vec<_>>();
        assert_eq!(texts("other"), [mmu("True")]);
        assert_eq!(texts("g"), ["Dolphin.ini [Core] SyncGPU = True".to_string(), mmu("False")]);
        // Changed into a setting already there: one line is left for it, the one just typed.
        own_set(&app, "dolphin", "g", "Dolphin.ini [Core] SyncGPU = True", &mmu("True")).unwrap();
        assert_eq!(own_view(&app, "dolphin", "g")["lines"], json!([mmu("True")]));
        own_set(&app, "dolphin", "g", &mmu("True"), "").unwrap();
        assert_eq!(own_view(&app, "dolphin", "g")["lines"], json!([]));
        assert!(own_view(&app, "rpcs3", "g").is_null());
        crate::devmode::set_on(&app, false);
        assert!(texts("other").is_empty());
    }

    #[test]
    fn eden_is_told_the_setting_changed() {
        let d = tempfile::tempdir().unwrap();
        own_apply("eden", d.path(), d.path(), &[parse("eden", "[Renderer] use_vsync = 0").unwrap()]).unwrap();
        let t = std::fs::read_to_string(yuzu_config("eden", d.path(), d.path())).unwrap();
        assert!(t.contains("use_vsync\\default = false") && t.contains("use_vsync = 0"), "{t}");
    }
}
