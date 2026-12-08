//! Runs Dismantlr's Python workers inside a headless Unreal Editor.

use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendResult {
    pub assets: Vec<String>,
    #[serde(alias = "target_content_dir")]
    pub target_content_dir: String,
    pub seconds: f64,
    pub packages: Vec<String>,
    #[serde(alias = "already_in_target")]
    pub already_in_target: Vec<String>,
    pub copied: Vec<String>,
    #[serde(alias = "missing_after_migrate")]
    pub missing_after_migrate: Vec<String>,
    #[serde(alias = "estimated_mb")]
    pub estimated_mb: f64,
    /// Whether an open editor was asked to show the sent models in its Content Browser.
    #[serde(default)]
    pub revealed: bool,
}

/// Copies the given packages' files from the vault into a project's Content folder, skipping ones
/// already there. Same result as Unreal's Migrate for these paths, without starting Unreal.
pub fn copy_packages(settings: &Settings, target: &Path, assets: &[String], packages: &[String]) -> io::Result<SendResult> {
    let started = std::time::Instant::now();
    let vault = content_dir(&settings.vault_project);
    let (mut copied, mut already, mut missing, mut bytes) = (Vec::new(), Vec::new(), Vec::new(), 0u64);

    for package in packages {
        if package_exists(&target, package) {
            already.push(package.clone());
            continue;
        }
        let files = package_files(&vault, package);
        if files.is_empty() {
            missing.push(package.clone());
            continue;
        }
        for (from, rel) in files {
            let to = target.join(rel);
            if let Some(dir) = to.parent() {
                std::fs::create_dir_all(dir)?;
            }
            bytes += std::fs::copy(&from, &to)?;
        }
        copied.push(package.clone());
    }

    Ok(SendResult {
        assets: assets.to_vec(),
        target_content_dir: target.to_string_lossy().into_owned(),
        seconds: started.elapsed().as_secs_f64(),
        packages: packages.to_vec(),
        already_in_target: already,
        copied,
        missing_after_migrate: missing,
        estimated_mb: bytes as f64 / 1e6,
        revealed: false,
    })
}

/// A package's files in a Content folder, as (absolute path, path relative to Content).
fn package_files(content: &Path, package: &str) -> Vec<(PathBuf, PathBuf)> {
    let Some(rel) = package.strip_prefix("/Game/") else { return Vec::new() };
    ["uasset", "umap", "uexp", "ubulk", "uptnl"]
        .iter()
        .map(|ext| PathBuf::from(format!("{rel}.{ext}")))
        .filter(|rel| content.join(rel).exists())
        .map(|rel| (content.join(&rel), rel))
        .collect()
}

/// Migrates assets, with only their dependencies, from the vault project into the target project.
pub fn migrate(settings: &Settings, assets: &[String]) -> io::Result<SendResult> {
    let out = std::env::temp_dir().join(format!("dismantlr-migrate-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let args = serde_json::json!({
        "assets": assets,
        "target_content_dir": content_dir(&settings.target_project),
        "out": out,
    });
    run_worker(settings, "migrate_asset.py", &args, false, |_| {})?;
    let text = std::fs::read_to_string(&out)
        .map_err(|e| io::Error::other(format!("Unreal finished without a result ({e})")))?;
    serde_json::from_str(&text).map_err(io::Error::other)
}

/// Lists every model in `/Game/<Pack>` of the vault and how its maps use them, into `out` (scan.json).
pub fn scan_pack(settings: &Settings, pack_path: &str, out: &Path) -> io::Result<()> {
    let args = serde_json::json!({ "pack_path": pack_path, "out": out });
    run_for_result(settings, "scan_pack.py", &args, false, |_| {}, out)
}

/// Renders previews per model into `out_dir/<Name>/`: always a thumbnail, plus turntable frames
/// and a glTF copy as the preview settings ask. `on_progress(done, total)` follows the worker's
/// "DISMANTLR exported 3/101" log lines.
pub fn export_models(
    settings: &Settings,
    assets: &[String],
    out_dir: &Path,
    mut on_progress: impl FnMut(usize, usize),
) -> io::Result<()> {
    let outputs = serde_json::json!({
        "thumbnail": true,
        "turntable": settings.previews.turntable,
        "gltf": settings.previews.keep_all_3d,
    });
    let args = serde_json::json!({ "assets": assets, "out_dir": out_dir, "outputs": outputs });
    run_for_result(settings, "export_asset.py", &args, true, |line| {
        if let Some((done, total)) = line
            .split_once("DISMANTLR exported ")
            .and_then(|(_, rest)| rest.split(':').next())
            .and_then(|count| count.split_once('/'))
        {
            if let (Ok(done), Ok(total)) = (done.trim().parse(), total.trim().parse()) {
                on_progress(done, total);
            }
        }
    }, &out_dir.join("export.json"))
}

/// Runs a worker whose last step writes `out`, and lets that file decide success. Unreal exits
/// with 1 when any asset it loads logs an error, such as a demo blueprint that no longer
/// compiles, even though the script finished; packs that ship one would otherwise never add.
fn run_for_result(
    settings: &Settings,
    script: &str,
    args: &serde_json::Value,
    render: bool,
    on_line: impl FnMut(&str),
    out: &Path,
) -> io::Result<()> {
    let _ = std::fs::remove_file(out);
    let ran = run_worker(settings, script, args, render, on_line);
    if out.exists() {
        return Ok(());
    }
    ran?;
    Err(io::Error::other(format!("Unreal finished {script} without a result")))
}

/// Runs a script in `workers/unreal` inside a headless Unreal Editor on the vault project,
/// passing each line Unreal prints to `on_line` as it arrives.
fn run_worker(
    settings: &Settings,
    script: &str,
    args: &serde_json::Value,
    render: bool,
    mut on_line: impl FnMut(&str),
) -> io::Result<()> {
    let script = settings.workers_dir.join("unreal").join(script);
    let mut cmd = Command::new(&settings.unreal_cmd);
    cmd.arg(&settings.vault_project)
        .arg("-run=pythonscript")
        .arg(format!("-script={}", script.to_string_lossy().replace('\\', "/")))
        .args(["-unattended", "-nosplash", "-nop4", "-stdout", "-FullStdOutLogOutput"])
        .env("DISMANTLR_ARGS", args.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if render {
        cmd.arg("-AllowCommandletRendering");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn()?;
    let mut errors = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let mut reader = BufReader::new(stdout);
        let mut buf = Vec::new();
        while reader.read_until(b'\n', &mut buf)? > 0 {
            let line = String::from_utf8_lossy(&buf);
            if line.contains("Error:") && errors.len() < 5 {
                errors.push(line.trim().to_string());
            }
            on_line(&line);
            buf.clear();
        }
    }
    let status = child.wait()?;
    if !status.success() {
        return Err(io::Error::other(format!("Unreal exited with {status}: {}", errors.join(" | "))));
    }
    Ok(())
}

pub fn content_dir(project: &Path) -> PathBuf {
    project.parent().map(|p| p.join("Content")).unwrap_or_default()
}

/// Whether `/Game/...` already exists as a file in a project's Content folder.
pub fn package_exists(content_dir: &Path, package: &str) -> bool {
    let Some(rel) = package.strip_prefix("/Game/") else { return false };
    let base = content_dir.join(rel);
    ["uasset", "umap"].iter().any(|ext| base.with_extension(ext).exists())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnrealInstall {
    version: String,
    pub cmd: PathBuf,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub name: String,
    pub path: PathBuf,
    pub engine: Option<String>,
}

/// `5.6.1` for the engine an `UnrealEditor-Cmd.exe` belongs to, read from `Engine/Build/Build.version`.
pub fn engine_version(cmd: &Path) -> Option<String> {
    if !cmd.is_file() {
        return None;
    }
    // <Engine>/Binaries/Win64/UnrealEditor-Cmd.exe
    let engine = cmd.parent()?.parent()?.parent()?;
    let text = std::fs::read_to_string(engine.join("Build").join("Build.version")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    Some(format!("{}.{}.{}", v["MajorVersion"], v["MinorVersion"], v["PatchVersion"]))
}

/// The engine a `.uproject` asks for: `5.6`, or `custom` for a source build's GUID.
pub fn project_engine(uproject: &Path) -> Option<String> {
    let text = std::fs::read_to_string(uproject).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let association = v["EngineAssociation"].as_str().unwrap_or_default();
    Some(if association.starts_with('{') { "custom".to_string() } else { association.to_string() })
}

/// Sortable form of a version string: `5.6.1` -> [5, 6, 1].
pub fn version_key(version: &str) -> Vec<u32> {
    version.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// Unreal Engine versions installed through the Epic Games Launcher, newest first.
pub fn detect_installs() -> Vec<UnrealInstall> {
    let program_data = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| r"C:\ProgramData".into());
    let list = program_data.join("Epic").join("UnrealEngineLauncher").join("LauncherInstalled.dat");
    let Ok(text) = std::fs::read_to_string(list) else { return Vec::new() };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return Vec::new() };

    let mut installs: Vec<UnrealInstall> = v["InstallationList"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|app| app["AppName"].as_str().is_some_and(|n| n.starts_with("UE_")))
        .filter_map(|app| {
            let cmd = PathBuf::from(app["InstallLocation"].as_str()?)
                .join("Engine")
                .join("Binaries")
                .join("Win64")
                .join("UnrealEditor-Cmd.exe");
            Some(UnrealInstall { version: engine_version(&cmd)?, cmd })
        })
        .collect();
    installs.sort_by(|a, b| version_key(&b.version).cmp(&version_key(&a.version)));
    installs
}

/// Unreal projects under the user's Documents folder, most recently changed first.
pub fn find_projects() -> Vec<ProjectInfo> {
    const SKIP: &[&str] = &["Content", "Saved", "Intermediate", "Binaries", "DerivedDataCache", "Plugins", "node_modules"];
    fn walk(dir: &Path, depth: u32, out: &mut Vec<(std::time::SystemTime, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if depth > 0 && !name.starts_with('.') && !SKIP.contains(&name.as_str()) {
                    walk(&path, depth - 1, out);
                }
            } else if path.extension().is_some_and(|e| e == "uproject") {
                let modified = entry.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                out.push((modified, path));
            }
        }
    }

    let documents = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Documents");
    let mut found = Vec::new();
    walk(&documents, 4, &mut found);
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found
        .into_iter()
        .map(|(_, path)| ProjectInfo {
            name: path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            engine: project_engine(&path),
            path,
        })
        .collect()
}
