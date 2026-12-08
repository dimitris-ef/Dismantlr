use crate::unreal;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

/// Where the library lives and which Unreal install and projects to use.
///
/// Stored in `%APPDATA%\Dismantlr\settings.json`. Until the user saves settings, the library is
/// `Documents\Dismantlr\library`, Unreal is the newest install found, and no projects are chosen.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub library_dir: PathBuf,
    pub unreal_cmd: PathBuf,
    pub vault_project: PathBuf,
    pub target_project: PathBuf,
    pub workers_dir: PathBuf,
    #[serde(default)]
    pub previews: PreviewSettings,
}

/// How much disk previews may use.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct PreviewSettings {
    /// Render a 24-frame turntable per model, shown when hovering a card (about 0.3 MB each).
    pub turntable: bool,
    /// Make every model's 3D copy when a pack is added, instead of on first "3D view".
    pub keep_all_3d: bool,
    /// Size limit for 3D copies made on demand; the least recently opened are removed first. 0 = no limit.
    pub cache_3d_mb: u64,
}

impl Default for PreviewSettings {
    fn default() -> Self {
        PreviewSettings { turntable: true, keep_all_3d: false, cache_3d_mb: 300 }
    }
}

fn settings_file() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Dismantlr").join("settings.json"))
}

impl Settings {
    pub fn load() -> Settings {
        let mut settings = settings_file()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
            .unwrap_or_else(Settings::default);
        // A saved workers folder can go stale when the app is moved or updated.
        if !has_workers(&settings.workers_dir) {
            settings.workers_dir = default_workers_dir();
        }
        settings
    }

    pub fn save(&self) -> io::Result<()> {
        let file = settings_file().ok_or_else(|| io::Error::other("APPDATA is not set"))?;
        std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
        std::fs::create_dir_all(self.library_dir.join("packs"))?;
        std::fs::write(file, serde_json::to_string_pretty(self).map_err(io::Error::other)?)
    }

    /// What the settings point at, and anything that would make Send to Unreal fail.
    pub fn check(&self) -> SettingsCheck {
        let unreal_version = unreal::engine_version(&self.unreal_cmd);
        let vault_engine = unreal::project_engine(&self.vault_project);
        let target_engine = unreal::project_engine(&self.target_project);
        let library_packs = std::fs::read_dir(self.library_dir.join("packs"))
            .ok()
            .map(|dir| dir.filter_map(|e| e.ok()).filter(|e| e.path().join("scan.json").exists()).count());
        let workers_found = self.workers_dir.join("unreal").join("migrate_asset.py").exists();

        let mut problems = Vec::new();
        if unreal_version.is_none() {
            problems.push("Unreal Engine was not found at this path.".to_string());
        }
        if vault_engine.is_none() {
            problems.push("The vault project was not found.".to_string());
        }
        if target_engine.is_none() {
            problems.push("The target project was not found.".to_string());
        }
        if self.vault_project == self.target_project {
            problems.push("The target and the vault are the same project.".to_string());
        }
        if let (Some(engine), Some(vault)) = (&unreal_version, &vault_engine) {
            if !engine.starts_with(vault.as_str()) {
                problems.push(format!("The vault project uses UE {vault}, but the selected engine is UE {engine}."));
            }
        }
        if let (Some(target), Some(vault)) = (&target_engine, &vault_engine) {
            if unreal::version_key(target) < unreal::version_key(vault) {
                problems.push(format!(
                    "The target uses UE {target}, older than the vault's UE {vault}. Sent assets would not open there."
                ));
            }
        }
        if !workers_found {
            problems.push("Dismantlr's Unreal scripts were not found.".to_string());
        }

        SettingsCheck { unreal_version, vault_engine, target_engine, library_packs, workers_found, problems }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsCheck {
    unreal_version: Option<String>,
    vault_engine: Option<String>,
    target_engine: Option<String>,
    library_packs: Option<usize>,
    workers_found: bool,
    problems: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
        Settings {
            library_dir: home.join("Documents").join("Dismantlr").join("library"),
            // The newest Unreal install the Epic Games Launcher knows about; the user picks projects in Settings.
            unreal_cmd: unreal::detect_installs().into_iter().next().map(|i| i.cmd).unwrap_or_default(),
            vault_project: PathBuf::new(),
            target_project: PathBuf::new(),
            workers_dir: default_workers_dir(),
            previews: PreviewSettings::default(),
        }
    }
}

/// The Unreal scripts and Bridge plugin: installed in `workers` next to the app (and the MCP server),
/// or, in a debug build run from the repo, the repo's own `workers` folder.
fn default_workers_dir() -> PathBuf {
    let installed = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("workers")))
        .unwrap_or_default();
    #[cfg(debug_assertions)]
    if !has_workers(&installed) {
        return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("workers");
    }
    installed
}

fn has_workers(dir: &Path) -> bool {
    dir.join("unreal").join("migrate_asset.py").exists()
}
