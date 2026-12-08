//! Finding packs inside the user's Unreal projects, and adding one to the library:
//! copy it into the vault project, scan it, then export previews of every model.

use crate::previews;
use crate::settings::Settings;
use crate::unreal;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Content folders that belong to Unreal or to the project itself, never to a pack.
const NOT_PACKS: &[&str] = &["Collections", "Developers", "Splash", "Movies"];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackSource {
    name: String,
    path: PathBuf,
    project: String,
    engine: Option<String>,
    maps: usize,
    assets: usize,
    bytes: u64,
    /// How many of the user's projects contain a pack folder with this name.
    copies: usize,
    in_library: bool,
    problem: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackSources {
    sources: Vec<PackSource>,
    vault_free_bytes: Option<u64>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub pack: String,
    /// "copy", "scan", "previews" or "tagging".
    pub stage: &'static str,
    pub done: u64,
    pub total: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    name: String,
    models: usize,
    seconds: u64,
}

/// Every pack-like folder in the user's projects. When the same pack sits in several projects,
/// the most recently used project whose engine the vault can open is picked as the source.
pub fn find_sources(settings: &Settings) -> PackSources {
    let vault_engine = unreal::project_engine(&settings.vault_project);
    let mut by_name: BTreeMap<String, Vec<PackSource>> = BTreeMap::new();

    for project in unreal::find_projects() {
        if same_file(&project.path, &settings.vault_project) {
            continue;
        }
        let Ok(entries) = fs::read_dir(unreal::content_dir(&project.path)) else { continue };
        for dir in entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()) {
            let name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if name.starts_with("__") || NOT_PACKS.contains(&name.as_str()) {
                continue;
            }
            let files = walk_files(&dir);
            let assets = files.iter().filter(|(p, _)| has_ext(p, "uasset")).count();
            if assets < 5 {
                continue;
            }
            by_name.entry(name.clone()).or_default().push(PackSource {
                maps: files.iter().filter(|(p, _)| has_ext(p, "umap")).count(),
                bytes: files.iter().map(|(_, size)| size).sum(),
                problem: engine_problem(project.engine.as_deref(), vault_engine.as_deref()),
                in_library: settings.library_dir.join("packs").join(&name).join("scan.json").exists(),
                project: project.name.clone(),
                engine: project.engine.clone(),
                copies: 0,
                path: dir,
                assets,
                name,
            });
        }
    }

    let sources = by_name
        .into_values()
        .map(|mut found| {
            let copies = found.len();
            // find_projects lists the most recently changed projects first.
            let best = found.iter().position(|s| s.problem.is_none()).unwrap_or(0);
            let mut source = found.swap_remove(best);
            source.copies = copies;
            source
        })
        .collect();

    PackSources { sources, vault_free_bytes: fs2::available_space(&settings.vault_project).ok() }
}

fn engine_problem(pack: Option<&str>, vault: Option<&str>) -> Option<String> {
    let (Some(pack), Some(vault)) = (pack, vault) else { return Some("Unknown engine version".into()) };
    if pack == "custom" {
        return Some("Made with a custom engine build".into());
    }
    // Unreal opens assets from older versions, never from newer ones.
    (unreal::version_key(pack) > unreal::version_key(vault))
        .then(|| format!("Made with UE {pack}; the vault uses UE {vault}"))
}

/// Copies a pack into the vault, scans it, and renders previews of every model.
pub fn add(settings: &Settings, source: &Path, mut on_progress: impl FnMut(Progress)) -> io::Result<Added> {
    let started = Instant::now();
    let name = source
        .file_name()
        .ok_or_else(|| io::Error::other("Not a pack folder"))?
        .to_string_lossy()
        .into_owned();
    let mut progress = |stage, done, total| on_progress(Progress { pack: name.clone(), stage, done, total });

    // 1. Copy the pack, plus its World Partition actor files if its maps use them.
    let source_content = source.parent().ok_or_else(|| io::Error::other("Pack is not inside a Content folder"))?;
    let vault_content = unreal::content_dir(&settings.vault_project);
    let mut jobs = vec![(source.to_path_buf(), vault_content.join(&name))];
    for external in ["__ExternalActors__", "__ExternalObjects__"] {
        let dir = source_content.join(external).join(&name);
        if dir.is_dir() {
            jobs.push((dir, vault_content.join(external).join(&name)));
        }
    }
    let files: Vec<(PathBuf, PathBuf, u64)> = jobs
        .iter()
        .flat_map(|(from, to)| {
            walk_files(from).into_iter().map(move |(file, size)| {
                let rel = file.strip_prefix(from).unwrap_or(&file).to_path_buf();
                (file, to.join(rel), size)
            })
        })
        .collect();
    let total: u64 = files.iter().map(|(_, _, size)| size).sum();
    let mut copied = 0;
    let mut reported = 0;
    progress("copy", 0, total);
    for (from, to, size) in &files {
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::copy(from, to)?;
        copied += size;
        if copied - reported > total / 100 {
            reported = copied;
            progress("copy", copied, total);
        }
    }
    progress("copy", total, total);

    // 2. Scan. Written next to the final scan.json so the library ignores the pack until it has previews.
    let pack_dir = settings.library_dir.join("packs").join(&name);
    fs::create_dir_all(&pack_dir)?;
    let partial = pack_dir.join("scan.partial.json");
    progress("scan", 0, 1);
    unreal::scan_pack(settings, &format!("/Game/{name}"), &partial)?;
    let scan: serde_json::Value = serde_json::from_str(&fs::read_to_string(&partial)?).map_err(io::Error::other)?;
    let models: Vec<String> = scan["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["package"].as_str().map(String::from))
        .collect();

    // 3. Previews, in one Unreal launch.
    render_previews(settings, &models, &pack_dir.join("models"), |done, total| progress("previews", done, total))?;

    fs::rename(&partial, pack_dir.join("scan.json"))?;
    Ok(Added { name, models: models.len(), seconds: started.elapsed().as_secs() })
}

/// Renders a pack's previews again with the current preview settings, e.g. after changing them.
pub fn rebuild_previews(settings: &Settings, pack: &str, mut on_progress: impl FnMut(Progress)) -> io::Result<()> {
    let pack_dir = settings.library_dir.join("packs").join(pack);
    let scan: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(pack_dir.join("scan.json"))?).map_err(io::Error::other)?;
    let models: Vec<String> = scan["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["package"].as_str().map(String::from))
        .collect();
    let models_dir = pack_dir.join("models");
    for entry in fs::read_dir(&models_dir).into_iter().flatten().filter_map(|e| e.ok()) {
        if !settings.previews.turntable {
            let _ = fs::remove_file(entry.path().join(previews::TURNTABLE_FILE));
        }
    }
    render_previews(settings, &models, &models_dir, |done, total| {
        on_progress(Progress { pack: pack.to_string(), stage: "previews", done, total })
    })
}

/// Thumbnails, turntable strips and (if kept) small 3D copies for the given models.
fn render_previews(
    settings: &Settings,
    models: &[String],
    models_dir: &Path,
    mut on_progress: impl FnMut(u64, u64),
) -> io::Result<()> {
    on_progress(0, models.len() as u64);
    unreal::export_models(settings, models, models_dir, |done, total| on_progress(done as u64, total as u64))?;
    // Model folders only; the worker also writes export.json here.
    for entry in fs::read_dir(models_dir)?.filter_map(|e| e.ok()).filter(|e| e.path().is_dir()) {
        let dir = entry.path();
        previews::pack_turntable(&dir)?;
        if settings.previews.keep_all_3d {
            let name = entry.file_name().to_string_lossy().into_owned();
            let glb = dir.join(format!("{name}.glb"));
            if glb.exists() {
                previews::shrink_glb(&glb)?;
            }
        }
    }
    Ok(())
}

fn walk_files(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            match entry.metadata() {
                Ok(m) if m.is_dir() => stack.push(path),
                Ok(m) => out.push((path, m.len())),
                Err(_) => {}
            }
        }
    }
    out
}

fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}
