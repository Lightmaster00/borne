//! Gamepad input on the Rust side (gilrs / evdev).
//!
//! Qt 6 no longer has a gamepad module, so the core is the single source:
//! events are relayed to the QML UI over the WebSocket.

use gilrs::{Axis, Button, EventType, Gilrs};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Serialize, Clone)]
struct PadEvent {
    #[serde(rename = "type")]
    kind: &'static str,
    action: &'static str,
    pad: String,
    /// The pad's place in the list of pads (PadState.pads), to tell apart two pads of the same
    /// kind (the "Who's playing?" screen); none for a held press repeated.
    place: Option<usize>,
    repeat: bool,
}

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct PadPower {
    /// "wired" | "charging" | "discharging" | "charged" | "unknown": the interface shows no icon
    /// for "unknown" (some pads — 8BitDo adapters in X-input, Joy-Con through some drivers — do
    /// not report their level).
    pub kind: &'static str,
    /// The battery's percent, when the pad tells one.
    pub percent: Option<u8>,
}

impl Default for PadPower {
    fn default() -> Self {
        Self { kind: "unknown", percent: None }
    }
}

/// gilrs's power state as Borne shows it. Pure, so it is tested without a pad.
pub fn power_view(info: &gilrs::PowerInfo) -> PadPower {
    match *info {
        gilrs::PowerInfo::Wired => PadPower { kind: "wired", percent: None },
        gilrs::PowerInfo::Charging(p) => PadPower { kind: "charging", percent: Some(p) },
        gilrs::PowerInfo::Discharging(p) => PadPower { kind: "discharging", percent: Some(p) },
        gilrs::PowerInfo::Charged => PadPower { kind: "charged", percent: None },
        gilrs::PowerInfo::Unknown => PadPower::default(),
    }
}

#[derive(Default, Clone, Serialize)]
pub struct PadState {
    pub available: bool,
    pub error: Option<String>,
    pub pads: Vec<String>,
    /// The battery of each pad (same order as `pads`), read again while Borne runs.
    pub power: Vec<PadPower>,
    /// SDL-style GUID of each pad (same order), for emulators that bind a device by it.
    pub guids: Vec<String>,
    /// USB vendor and product of each pad (same order; 0 when unknown).
    pub ids: Vec<(u16, u16)>,
    /// The name the system gives each pad (same order), which SDL 3 hashes into its GUID.
    pub os_names: Vec<String>,
    /// The pad that last pressed a button (its place in `pads`): the one in the player's hands,
    /// given to the game when no pad was chosen for it.
    pub last: Option<usize>,
    /// Pads (their places) that only repeat another one: the same controller seen twice, itself
    /// and as Steam's virtual pad. One player, not two.
    pub mirrors: Vec<usize>,
}

pub type SharedPadState = Arc<Mutex<PadState>>;

/// Set while the controls settings wait for a button ("press the button for…"): the next button
/// pressed is sent as a "capture" event, by its place on the pad as the emulators see it (the
/// bottom one is "a"), instead of moving in Borne.
static CAPTURE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn capture(on: bool) {
    CAPTURE.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// A pad button by its place, in the controls' names (controls::BUTTONS).
fn place_name(b: Button) -> Option<&'static str> {
    Some(match b {
        Button::South => "a",
        Button::East => "b",
        Button::West => "x",
        Button::North => "y",
        Button::LeftTrigger => "l",
        Button::RightTrigger => "r",
        Button::LeftTrigger2 => "l2",
        Button::RightTrigger2 => "r2",
        Button::Start => "start",
        Button::Select => "select",
        _ => return None,
    })
}

/// Each connected pad: its name (gilrs, from SDL_GameControllerDB), the system's name, its ids.
/// (name, system name, (vendor, product)).
type Known = (String, String, (u16, u16));
static KNOWN: Mutex<Vec<Known>> = Mutex::new(Vec::new());

/// The names an emulator built on SDL may give the pad Borne calls `name`: Borne's, the system's,
/// and SDL's own for well-known pads (SDL names those by their ids, whatever the system says).
/// Emulators that bind a pad by its name (Dolphin) are given every one.
pub fn sdl_names(name: &str) -> Vec<String> {
    let known = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut out = vec![name.to_string()];
    if let Some((_, os, ids)) = known.iter().find(|(n, _, _)| n == name) {
        out.push(os.clone());
        out.extend(sdl_known_name(*ids).map(String::from));
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|n| !n.is_empty() && seen.insert(n.clone()));
    out
}

#[cfg(test)]
pub fn set_known(pads: Vec<Known>) {
    *KNOWN.lock().unwrap_or_else(|e| e.into_inner()) = pads;
}

/// SDL's own names of well-known pads (SDL's controller list), by USB vendor and product.
fn sdl_known_name(ids: (u16, u16)) -> Option<&'static str> {
    Some(match ids {
        (0x28de, 0x11ff) => "Steam Virtual Gamepad",
        (0x28de, 0x1205) => "Steam Deck",
        (0x057e, 0x2009) => "Nintendo Switch Pro Controller",
        (0x057e, 0x2006) => "Nintendo Switch Joy-Con (L)",
        (0x057e, 0x2007) => "Nintendo Switch Joy-Con (R)",
        (0x054c, 0x05c4) | (0x054c, 0x09cc) | (0x054c, 0x0ba0) => "PS4 Controller",
        (0x054c, 0x0ce6) | (0x054c, 0x0df2) => "PS5 Controller",
        (0x054c, 0x0268) => "PS3 Controller",
        (0x045e, 0x028e) | (0x045e, 0x028f) => "Xbox 360 Controller",
        (0x045e, 0x02d1) | (0x045e, 0x02dd) | (0x045e, 0x02e3) | (0x045e, 0x02ea) | (0x045e, 0x02fd) => "Xbox One Controller",
        (0x045e, 0x0b12) | (0x045e, 0x0b13) => "Xbox Series X Controller",
        _ => return None,
    })
}

const FIRST_REPEAT: Duration = Duration::from_millis(380);
const NEXT_REPEAT: Duration = Duration::from_millis(85);
const STICK_THRESHOLD: f32 = 0.6;
/// Below this, a stick pushed past STICK_THRESHOLD counts as released.
const STICK_RELEASE: f32 = 0.35;
/// Select and Start pressed together, or one within this time of the other, quit the game.
const QUIT_CHORD: Duration = Duration::from_millis(700);

/// The pads Steam hides from the games it starts (Steam Input: SDL_GAMECONTROLLER_IGNORE_DEVICES,
/// "0x057e/0x2009,…"), which then play through Steam's virtual pad instead. Inherited by the
/// emulators when Borne is started from Steam.
pub fn steam_hidden() -> Vec<(u16, u16)> {
    let list = std::env::var("SDL_GAMECONTROLLER_IGNORE_DEVICES").unwrap_or_default();
    list.split(',')
        .filter_map(|e| {
            let (v, p) = e.trim().split_once('/')?;
            let hex = |x: &str| u16::from_str_radix(x.trim().trim_start_matches("0x").trim_start_matches("0X"), 16).ok();
            Some((hex(v)?, hex(p)?))
        })
        .collect()
}

/// How Steam lays out a Nintendo pad's A and B on its virtual pad: by their letters, unless the
/// presses show otherwise.
static STEAM_BY_PLACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn steam_by_letters() -> bool {
    !STEAM_BY_PLACE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether it was seen (a press heard on both pads), not supposed.
static STEAM_SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn steam_layout_seen() -> bool {
    STEAM_SEEN.load(std::sync::atomic::Ordering::Relaxed)
}

/// The same press heard on the real pad and on Steam's virtual one, whichever comes first.
#[derive(Default)]
struct SteamLayout {
    real: Option<(Button, Instant)>,
    virt: Option<(Button, Instant)>,
}

impl SteamLayout {
    /// Two presses closer than this are the same one.
    const SAME: Duration = Duration::from_millis(60);

    /// A press of A or B (their places); Some(by place) once heard on both pads.
    fn heard(&mut self, real: bool, b: Button, at: Instant) -> Option<bool> {
        if !matches!(b, Button::South | Button::East) {
            return None;
        }
        // A second press on the same pad before the other pad's: too quick to tell them apart.
        let slot = if real { &mut self.real } else { &mut self.virt };
        let doubtful = slot.is_some_and(|(_, t)| at.duration_since(t) < Self::SAME);
        *slot = if doubtful { None } else { Some((b, at)) };
        let (Some((r, tr)), Some((v, tv))) = (self.real, self.virt) else { return None };
        let gap = if tr > tv { tr - tv } else { tv - tr };
        if gap > Self::SAME {
            return None;
        }
        (self.real, self.virt) = (None, None);
        Some(r == v)
    }
}

/// Which pads are one controller seen twice, from their presses: each press of one heard on the
/// other at the same moment.
#[derive(Default)]
struct Twins {
    /// Each pad's last press, and whether another pad had it too.
    last: HashMap<usize, (Instant, Option<usize>)>,
    /// Presses in a row two pads had together, the smaller id first.
    together: HashMap<(usize, usize), u32>,
}

impl Twins {
    const SAME: Duration = Duration::from_millis(40);
    /// Two players may press together once, not three times in a row and never apart.
    const SURE: u32 = 3;

    /// A press on `pad`; true when what is known of the pairs changed.
    fn heard(&mut self, pad: usize, at: Instant) -> bool {
        let before = self.pairs();
        // Its press before, alone: not a pad that repeats another.
        if let Some((_, None)) = self.last.get(&pad) {
            self.together.retain(|(a, b), _| *a != pad && *b != pad);
        }
        let twin =
            self.last.iter().find(|(p, (t, with))| **p != pad && with.is_none() && at.duration_since(*t) <= Self::SAME).map(|(p, _)| *p);
        if let Some(t) = twin {
            *self.together.entry((pad.min(t), pad.max(t))).or_default() += 1;
            self.last.insert(t, (at, Some(pad)));
        }
        self.last.insert(pad, (at, twin));
        before != self.pairs()
    }

    fn pairs(&self) -> Vec<(usize, usize)> {
        let mut v: Vec<_> = self.together.iter().filter(|(_, n)| **n >= Self::SURE).map(|(p, _)| *p).collect();
        v.sort();
        v
    }
}

/// A Nintendo pad's face buttons by their letters: A is on the right (East), B at the bottom,
/// X on top, Y on the left.
fn by_label(b: Button) -> Button {
    match b {
        Button::South => Button::East,
        Button::East => Button::South,
        Button::North => Button::West,
        Button::West => Button::North,
        other => other,
    }
}

fn map_button(b: Button) -> Option<&'static str> {
    Some(match b {
        Button::DPadUp => "up",
        Button::DPadDown => "down",
        Button::DPadLeft => "left",
        Button::DPadRight => "right",
        Button::South => "a",
        Button::East => "b",
        Button::West => "x",
        Button::North => "y",
        Button::Start => "start",
        Button::Select => "select",
        Button::LeftTrigger => "lb",
        Button::RightTrigger => "rb",
        Button::LeftTrigger2 => "lt",
        Button::RightTrigger2 => "rt",
        Button::RightThumb => "r3",
        Button::LeftThumb => "l3",
        _ => return None,
    })
}

fn repeatable(action: &str) -> bool {
    matches!(action, "up" | "down" | "left" | "right" | "lb" | "rb" | "lt" | "rt")
}

/// `emit` receives each event serialized as JSON (relayed to WebSocket clients).
/// Reads the gamepads. `on_quit` is called on the quit chord (Select and Start together), here in
/// the core so it works whatever the emulator does with the pad and whether the UI is awake.
pub fn spawn(emit_json: impl Fn(String) + Send + 'static, state: SharedPadState, on_quit: impl Fn() + Send + 'static) {
    std::thread::Builder::new()
        .name("borne-pad".into())
        .spawn(move || {
            let mut gilrs = match Gilrs::new() {
                Ok(g) => g,
                Err(e) => {
                    let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
                    s.error = Some(e.to_string());
                    return;
                }
            };
            state.lock().unwrap_or_else(|e| e.into_inner()).available = true;

            // held action -> (time of the next repeat, gamepad name)
            let mut held: HashMap<&'static str, (Instant, String)> = HashMap::new();
            // Each pad's stick directions (several pads must not undo each other's).
            let mut stick: HashMap<(usize, &'static str), bool> = HashMap::new();
            // Right stick: turns the selected game box (continuous, not actions).
            let (mut rx, mut ry) = (0.0f32, 0.0f32);
            // When Select and Start were last pressed, for the quit chord.
            let (mut select_at, mut start_at): (Option<Instant>, Option<Instant>) = (None, None);
            let emit_stick = |x: f32, y: f32| {
                emit_json(format!(r#"{{"type":"stick","x":{x:.2},"y":{y:.2}}}"#));
            };
            let emit = |action: &'static str, pad: &str, place: Option<usize>, repeat: bool| {
                let ev = PadEvent { kind: "pad", action, pad: pad.to_string(), place, repeat };
                if let Ok(s) = serde_json::to_string(&ev) {
                    emit_json(s);
                }
            };

            // Started from Steam with Steam Input: the pads Steam hides from games also send
            // their presses here, besides Steam's virtual pad; only the virtual pad is heard,
            // or every press would count twice. (Steam's list is set once, at start.)
            let hidden = steam_hidden();
            // The pads' list is read again only when one comes or goes.
            let mut pads_changed = true;
            let mut steam_pad = false;
            let mut layout = SteamLayout::default();
            let mut twins = Twins::default();
            // The pads that repeat another (their gilrs ids): the real one when the other is
            // Steam's, else the later one.
            let mirrors = |gilrs: &Gilrs, twins: &Twins| -> Vec<usize> {
                let steam = |id: usize| gilrs.gamepads().any(|(i, g)| usize::from(i) == id && g.vendor_id() == Some(0x28de));
                twins.pairs().into_iter().map(|(a, b)| if steam(b) && !steam(a) { a } else { b }).collect()
            };
            let mut mirrored: Vec<usize> = vec![];
            loop {
                if pads_changed {
                    pads_changed = false;
                    steam_pad = gilrs.gamepads().any(|(_, g)| g.vendor_id() == Some(0x28de));
                    let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
                    s.pads = gilrs.gamepads().map(|(_, g)| g.name().to_string()).collect();
                    s.guids = gilrs.gamepads().map(|(_, g)| g.uuid().iter().map(|b| format!("{b:02x}")).collect()).collect();
                    s.ids = gilrs.gamepads().map(|(_, g)| (g.vendor_id().unwrap_or(0), g.product_id().unwrap_or(0))).collect();
                    twins = Twins::default();
                    mirrored.clear();
                    s.mirrors.clear();
                    s.os_names = gilrs.gamepads().map(|(_, g)| g.os_name().to_string()).collect();
                    *KNOWN.lock().unwrap_or_else(|e| e.into_inner()) =
                        s.pads.iter().zip(&s.os_names).zip(&s.ids).map(|((n, o), i)| (n.clone(), o.clone(), *i)).collect();
                }
                // Waits for the pads (no polling): until something happens, or until a held
                // direction's next repeat is due.
                let wait = {
                    let now = Instant::now();
                    held.values().map(|(next, _)| next.saturating_duration_since(now)).min().unwrap_or(Duration::from_millis(500))
                };
                let mut events = Vec::new();
                if let Some(first) = gilrs.next_event_blocking(Some(wait)) {
                    events.push(first);
                    while let Some(ev) = gilrs.next_event() {
                        events.push(ev);
                    }
                }
                for ev in events {
                    if matches!(ev.event, EventType::Connected | EventType::Disconnected) {
                        pads_changed = true;
                    }
                    let gp = gilrs.gamepad(ev.id);
                    let ids = (gp.vendor_id().unwrap_or(0), gp.product_id().unwrap_or(0));
                    if let EventType::ButtonPressed(b, _) = ev.event {
                        let real = ids.0 == 0x057e;
                        if steam_pad && (real || ids.0 == 0x28de) {
                            if let Some(by_place) = layout.heard(real, b, Instant::now()) {
                                STEAM_BY_PLACE.store(by_place, std::sync::atomic::Ordering::Relaxed);
                                STEAM_SEEN.store(true, std::sync::atomic::Ordering::Relaxed);
                            }
                        }
                    }
                    if steam_pad && hidden.contains(&ids) {
                        continue;
                    }
                    // A button waited for (the controls): as the games hear it, on Steam's pad.
                    if steam_pad && ids.0 == 0x057e && CAPTURE.load(std::sync::atomic::Ordering::SeqCst) {
                        continue;
                    }
                    if matches!(ev.event, EventType::ButtonPressed(..)) && twins.heard(usize::from(ev.id), Instant::now()) {
                        mirrored = mirrors(&gilrs, &twins);
                        let places = gilrs
                            .gamepads()
                            .enumerate()
                            .filter(|(_, (id, _))| mirrored.contains(&usize::from(*id)))
                            .map(|(i, _)| i)
                            .collect();
                        state.lock().unwrap_or_else(|e| e.into_inner()).mirrors = places;
                    }
                    // Its presses would count twice.
                    if mirrored.contains(&usize::from(ev.id)) {
                        continue;
                    }
                    // A Nintendo pad (Switch Pro, Joy-Con) heard directly: its buttons by their
                    // letters, as its owner reads them (A on the right confirms), not by place.
                    let nintendo = ids.0 == 0x057e;
                    let pad = gp.name().to_string();
                    let pad_key = usize::from(ev.id);
                    let place = gilrs.gamepads().position(|(id, _)| id == ev.id);
                    match ev.event {
                        EventType::ButtonPressed(b, _) if place_name(b).is_some() && CAPTURE.load(std::sync::atomic::Ordering::SeqCst) => {
                            CAPTURE.store(false, std::sync::atomic::Ordering::SeqCst);
                            let ev = serde_json::json!({ "type": "capture", "button": place_name(b), "pad": pad, "vendor": ids.0 });
                            emit_json(ev.to_string());
                        }
                        EventType::ButtonPressed(b, _) => {
                            let now = Instant::now();
                            state.lock().unwrap_or_else(|e| e.into_inner()).last = place;
                            match b {
                                Button::Select => select_at = Some(now),
                                Button::Start => start_at = Some(now),
                                _ => {}
                            }
                            if matches!(b, Button::Select | Button::Start) {
                                if let (Some(a), Some(b)) = (select_at, start_at) {
                                    let gap = if a > b { a - b } else { b - a };
                                    if gap <= QUIT_CHORD {
                                        select_at = None;
                                        start_at = None;
                                        on_quit();
                                    }
                                }
                            }
                            if let Some(a) = map_button(if nintendo { by_label(b) } else { b }) {
                                emit(a, &pad, place, false);
                                if repeatable(a) {
                                    held.insert(a, (Instant::now() + FIRST_REPEAT, pad));
                                }
                            }
                        }
                        EventType::ButtonReleased(b, _) => {
                            if let Some(a) = map_button(if nintendo { by_label(b) } else { b }) {
                                held.remove(a);
                            }
                        }
                        EventType::AxisChanged(axis @ (Axis::RightStickX | Axis::RightStickY), v, _) => {
                            // Dead zone (wide enough for a worn stick that drifts), then the rest
                            // of the travel rescaled from 0 (no jump at its edge), in steps of 0.02
                            // so small jitter sends nothing; the interface smooths the angle
                            // (Main.qml).
                            const DEAD: f32 = 0.22;
                            let q = if v.abs() < DEAD { 0.0 } else { (v.signum() * (v.abs() - DEAD) / (1.0 - DEAD) * 50.0).round() / 50.0 };
                            let (nx, ny) = if axis == Axis::RightStickX { (q, ry) } else { (rx, -q) };
                            if (nx, ny) != (rx, ry) {
                                rx = nx;
                                ry = ny;
                                emit_stick(rx, ry);
                            }
                        }
                        EventType::AxisChanged(axis, v, _) => {
                            let dirs: Option<(&'static str, &'static str)> = match axis {
                                Axis::LeftStickX => Some(("left", "right")),
                                // gilrs: positive Y = up
                                Axis::LeftStickY => Some(("down", "up")),
                                _ => None,
                            };
                            if let Some((neg, pos)) = dirs {
                                for (dir, past, sign) in [(neg, v < -STICK_THRESHOLD, -1.0f32), (pos, v > STICK_THRESHOLD, 1.0)] {
                                    let was = *stick.get(&(pad_key, dir)).unwrap_or(&false);
                                    // Held until the stick comes well back (below 0.35): a stick
                                    // resting near the threshold never sends a stream of moves.
                                    let active = past || (was && v * sign > STICK_RELEASE);
                                    if active && !was {
                                        emit(dir, &pad, place, false);
                                        held.insert(dir, (Instant::now() + FIRST_REPEAT, pad.clone()));
                                    } else if !active && was {
                                        held.remove(dir);
                                    }
                                    stick.insert((pad_key, dir), active);
                                }
                            }
                        }
                        EventType::Disconnected => {
                            held.clear();
                            // Its sticks let go with it: a case turned by it would turn for ever, and
                            // its first push once back would do nothing.
                            stick.retain(|(p, _), _| *p != pad_key);
                            if (rx, ry) != (0.0, 0.0) {
                                (rx, ry) = (0.0, 0.0);
                                emit_stick(rx, ry);
                            }
                        }
                        _ => {}
                    }
                }
                // A pad's battery changes without any event: it is read again at every pass (the
                // loop wakes at most twice a second) and the interface told when one moved.
                {
                    let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
                    let power: Vec<PadPower> = gilrs.gamepads().map(|(_, g)| power_view(&g.power_info())).collect();
                    if power != s.power {
                        s.power = power;
                        drop(s);
                        emit_json(serde_json::json!({ "type": "pads" }).to_string());
                    }
                }
                let now = Instant::now();
                for (action, (next, pad)) in held.iter_mut() {
                    if now >= *next {
                        emit(action, pad, None, true);
                        *next = now + NEXT_REPEAT;
                    }
                }
            }
        })
        .expect("gamepad thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_controller_seen_twice_is_one_player() {
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        let mut w = Twins::default();
        for i in 0..3u64 {
            assert!(w.pairs().is_empty());
            w.heard(4, ms(i * 500));
            w.heard(1, ms(i * 500 + 9));
        }
        assert_eq!(w.pairs(), [(1, 4)]);
        // One pressed alone twice: two players after all.
        w.heard(4, ms(5000));
        w.heard(4, ms(5500));
        assert!(w.pairs().is_empty());
        // Two players who press apart never become one.
        let mut w = Twins::default();
        for i in 0..20u64 {
            w.heard((i % 2) as usize, ms(i * 100));
        }
        assert!(w.pairs().is_empty());
    }

    #[test]
    fn steam_layout_is_seen_from_a_press() {
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        let mut l = SteamLayout::default();
        // The Nintendo A (right) comes out as the virtual A (bottom): by the letters.
        assert_eq!(l.heard(true, Button::East, ms(0)), None);
        assert_eq!(l.heard(false, Button::South, ms(8)), Some(false));
        // The virtual pad first, the same place: by place.
        assert_eq!(l.heard(false, Button::East, ms(500)), None);
        assert_eq!(l.heard(true, Button::East, ms(510)), Some(true));
        // Two different presses, or other buttons, say nothing.
        assert_eq!(l.heard(true, Button::East, ms(1000)), None);
        assert_eq!(l.heard(false, Button::South, ms(1200)), None);
        assert_eq!(l.heard(false, Button::West, ms(1201)), None);
    }

    #[test]
    fn power_info_becomes_what_the_interface_shows() {
        // Every state gilrs knows; unknown is what some pads give (no icon then).
        assert_eq!(power_view(&gilrs::PowerInfo::Wired), PadPower { kind: "wired", percent: None });
        assert_eq!(power_view(&gilrs::PowerInfo::Charging(80)), PadPower { kind: "charging", percent: Some(80) });
        assert_eq!(power_view(&gilrs::PowerInfo::Discharging(42)), PadPower { kind: "discharging", percent: Some(42) });
        assert_eq!(power_view(&gilrs::PowerInfo::Charged), PadPower { kind: "charged", percent: None });
        assert_eq!(power_view(&gilrs::PowerInfo::Unknown), PadPower { kind: "unknown", percent: None });
    }
}
