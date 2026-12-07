use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Deserialize, Clone)]
pub struct Program {
    pub id: String,
    pub name: String,
    pub args: Vec<String>,
    #[serde(default)]
    pub(crate) install: BTreeMap<String, Value>,
    #[serde(default)]
    pub(crate) cores: BTreeMap<String, String>,
    #[serde(default)]
    pub(crate) binaries: Vec<String>,
    #[serde(default)]
    pub(crate) mac_apps: Vec<String>,
    #[serde(default)]
    pub user_provided: bool,
    /// Lines in the emulator's output that mean the game did not start (case ignored): the
    /// emulator is then closed instead of staying on its own screen with no game.
    #[serde(default)]
    pub(crate) fails: Vec<String>,
    /// File extensions the program does not take, and the one to give it instead (Azahar reads
    /// a .3ds image only as .cci): the game is handed over through a link with that name.
    #[serde(default)]
    pub(crate) rename_ext: BTreeMap<String, String>,
    /// The emulator's own log files, inside its data folder (a folder: its newest file). Many
    /// write their errors there rather than to their output; watched like the output.
    #[serde(default)]
    pub logs: Vec<String>,
}

impl Program {
    pub fn install_spec(&self) -> Option<Value> {
        self.install.get(crate::emuinstall::os()).cloned()
    }
    pub fn cores_url(&self) -> Option<String> {
        self.cores.get(crate::emuinstall::os()).cloned()
    }
}

#[derive(Deserialize)]
pub(crate) struct Manifest {
    programs: Vec<Program>,
    pub(crate) consoles: BTreeMap<String, Vec<(String, String)>>,
}

/// The catalog, parsed once: it never changes while Borne runs, and it is read on every listing,
/// choice and launch.
pub(crate) fn manifest() -> &'static Manifest {
    static MANIFEST: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
    MANIFEST.get_or_init(|| serde_json::from_str(include_str!("emulators.json")).expect("emulators.json"))
}

pub fn programs() -> Vec<Program> {
    manifest().programs.clone()
}
pub fn program(id: &str) -> Option<Program> {
    if let Some(o) = crate::devmode::own_program(id) {
        return Some(Program {
            id: o.id,
            name: o.name,
            args: crate::devmode::split_args(&o.args).unwrap_or_default(),
            install: BTreeMap::new(),
            cores: BTreeMap::new(),
            binaries: vec![],
            mac_apps: vec![],
            user_provided: true,
            fails: vec![],
            rename_ext: BTreeMap::new(),
            logs: vec![],
        });
    }
    manifest().programs.iter().find(|p| p.id == id).cloned()
}
