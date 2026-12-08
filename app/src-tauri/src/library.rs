//! Reads dismantled packs from the library folder.
//!
//! Layout: `<library>/packs/<Pack>/scan.json` (from `workers/unreal/scan_pack.py`) and
//! `<library>/packs/<Pack>/models/<Name>/{<Name>.glb, thumbnail.png}` (from `export_asset.py`).

use crate::settings::Settings;
use crate::tagging;
use crate::unreal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

#[derive(Deserialize)]
struct ScanFile {
    pack_path: String,
    engine: String,
    maps: BTreeMap<String, ScanMap>,
    blueprints: BTreeMap<String, Vec<String>>,
    models: Vec<ScanModel>,
}

#[derive(Deserialize)]
struct ScanMap {
    unique_meshes: u32,
    placements: u32,
}

#[derive(Deserialize)]
struct ScanModel {
    package: String,
    name: String,
    lods: u32,
    materials: u32,
    triangles: Option<u64>,
    size_cm: [f64; 3],
    nanite: Option<bool>,
    simple_collision_shapes: Option<u32>,
    placements: u32,
    maps: BTreeMap<String, u32>,
    in_blueprints: Vec<String>,
    migrate_files: u32,
    migrate_mb: f64,
    /// Every /Game package the model needs; missing in scans made before it was recorded.
    #[serde(default)]
    dependencies: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub packs: Vec<Pack>,
    pub models: Vec<Model>,
    pub target: Target,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pack {
    pub name: String,
    pub engine: String,
    pub model_count: usize,
    pub environments: Vec<Environment>,
    pub prefabs: Vec<Prefab>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    pub id: String,
    pub name: String,
    pub unique_meshes: u32,
    pub placements: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Prefab {
    pub id: String,
    pub name: String,
    pub models: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapUse {
    pub id: String,
    pub name: String,
    pub count: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub pack: String,
    pub triangles: Option<u64>,
    pub lods: u32,
    pub materials: u32,
    pub size_cm: [f64; 3],
    pub nanite: Option<bool>,
    pub collision_shapes: Option<u32>,
    pub placements: u32,
    pub maps: Vec<MapUse>,
    pub prefabs: Vec<String>,
    pub migrate_files: u32,
    pub migrate_mb: f64,
    pub thumbnail: Option<String>,
    /// Horizontal strip of turntable frames (`turntable.jpg`), shown when hovering.
    pub turntable: Option<String>,
    /// The 3D copy, if one is cached; otherwise it is made on first "3D view".
    pub glb: Option<String>,
    pub auto_tags: Vec<String>,
    pub user_tags: BTreeSet<String>,
    /// One of `tagging::CATEGORIES`: from AI tagging if done, otherwise guessed from name and size.
    pub category: String,
    pub category_by_ai: bool,
    pub ai_tags: Vec<String>,
    /// One line from AI tagging, e.g. "Black leather office chair with chrome base".
    pub description: Option<String>,
    pub sent: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub name: String,
    pub engine: Option<String>,
    pub content_dir: String,
}

pub fn load(settings: &Settings) -> io::Result<Library> {
    let user_tags = read_user_tags(settings);
    let ai = tagging::read(settings);
    let target_content = unreal::content_dir(&settings.target_project);
    let mut packs = Vec::new();
    let mut models = Vec::new();

    let packs_dir = settings.library_dir.join("packs");
    // No packs folder yet (first run): an empty library.
    let entries = match fs::read_dir(&packs_dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        other => Some(other?),
    };
    let mut pack_dirs: Vec<_> = entries.into_iter().flatten().filter_map(|e| e.ok()).map(|e| e.path()).collect();
    pack_dirs.sort();

    for dir in pack_dirs {
        let Ok(text) = fs::read_to_string(dir.join("scan.json")) else { continue };
        let scan: ScanFile = serde_json::from_str(&text).map_err(io::Error::other)?;
        let pack = last_segment(&scan.pack_path).to_string();
        let pack_words = words(&pack);

        packs.push(Pack {
            name: pack.clone(),
            engine: scan.engine.split('-').next().unwrap_or_default().to_string(),
            model_count: scan.models.len(),
            environments: scan
                .maps
                .iter()
                .map(|(id, m)| Environment {
                    id: id.clone(),
                    name: last_segment(id).to_string(),
                    unique_meshes: m.unique_meshes,
                    placements: m.placements,
                })
                .collect(),
            prefabs: scan
                .blueprints
                .iter()
                .map(|(id, meshes)| Prefab { id: id.clone(), name: display_name(last_segment(id)), models: meshes.clone() })
                .collect(),
        });

        for m in scan.models {
            let model_dir = dir.join("models").join(&m.name);
            let mut auto_tags: BTreeSet<String> = words(&m.name).into_iter().collect();
            auto_tags.extend(pack_words.iter().cloned());
            // Map names stay whole: "WorkSpace" is the tag "workspace", not "work" and "space".
            auto_tags.extend(m.maps.keys().map(|map| last_segment(map).to_lowercase()));
            let ai_info = ai.get(&m.package);
            let category = match ai_info {
                Some(info) => info.category.clone(),
                None => tagging::guess_category(&words(&m.name), m.size_cm).to_string(),
            };
            models.push(Model {
                category,
                category_by_ai: ai_info.is_some(),
                ai_tags: ai_info.map(|i| i.tags.clone()).unwrap_or_default(),
                description: ai_info.map(|i| i.description.clone()).filter(|d| !d.is_empty()),
                display_name: display_name(&m.name),
                pack: pack.clone(),
                triangles: m.triangles,
                lods: m.lods,
                materials: m.materials,
                size_cm: m.size_cm,
                nanite: m.nanite,
                collision_shapes: m.simple_collision_shapes,
                placements: m.placements,
                maps: m
                    .maps
                    .iter()
                    .map(|(id, count)| MapUse { id: id.clone(), name: last_segment(id).to_string(), count: *count })
                    .collect(),
                prefabs: m.in_blueprints.clone(),
                migrate_files: m.migrate_files,
                migrate_mb: m.migrate_mb,
                thumbnail: existing(&model_dir.join("thumbnail.png")),
                turntable: existing(&model_dir.join(crate::previews::TURNTABLE_FILE)),
                glb: existing(&model_dir.join(format!("{}.glb", m.name))),
                auto_tags: auto_tags.into_iter().collect(),
                user_tags: user_tags.get(&m.package).cloned().unwrap_or_default(),
                sent: unreal::package_exists(&target_content, &m.package),
                name: m.name,
                id: m.package,
            });
        }
    }

    Ok(Library {
        packs,
        models,
        target: Target {
            name: settings.target_project.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            engine: unreal::project_engine(&settings.target_project),
            content_dir: target_content.to_string_lossy().into_owned(),
        },
    })
}

/// The packages the given models need, merged. `None` if a model's scan predates dependency lists.
pub fn dependencies(settings: &Settings, ids: &[String]) -> io::Result<Option<Vec<String>>> {
    let mut found: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for dir in fs::read_dir(settings.library_dir.join("packs"))?.filter_map(|e| e.ok()) {
        let Ok(text) = fs::read_to_string(dir.path().join("scan.json")) else { continue };
        let scan: ScanFile = serde_json::from_str(&text).map_err(io::Error::other)?;
        for m in scan.models {
            if let Some(id) = ids.iter().find(|id| **id == m.package) {
                found.insert(id, m.dependencies);
            }
        }
    }
    if found.len() < ids.len() || found.values().any(|deps| deps.is_empty()) {
        return Ok(None);
    }
    let all: BTreeSet<String> = found.into_values().flatten().collect();
    Ok(Some(all.into_iter().collect()))
}

pub fn save_user_tags(settings: &Settings, id: &str, tags: BTreeSet<String>) -> io::Result<()> {
    let mut all = read_user_tags(settings);
    let tags: BTreeSet<String> = tags.into_iter().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect();
    if tags.is_empty() {
        all.remove(id);
    } else {
        all.insert(id.to_string(), tags);
    }
    let json = serde_json::to_string_pretty(&all).map_err(io::Error::other)?;
    fs::write(settings.library_dir.join("user_tags.json"), json)
}

fn read_user_tags(settings: &Settings) -> BTreeMap<String, BTreeSet<String>> {
    fs::read_to_string(settings.library_dir.join("user_tags.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn existing(path: &Path) -> Option<String> {
    path.exists().then(|| path.to_string_lossy().into_owned())
}

fn last_segment(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Unreal naming prefixes that say what an asset is, not what it shows.
const PREFIXES: &[&str] = &["sm", "sk", "bp", "mi", "m", "t", "s"];

/// Words in an asset name: `SM_Kitchen_bottom_sink_1m` -> kitchen, bottom, sink.
/// Splits on underscores and camelCase, drops type prefixes and anything with a digit.
pub fn words(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, part) in name.split(['_', '-', ' ']).enumerate() {
        let mut word = String::new();
        let mut prev_lower = false;
        for ch in part.chars() {
            if ch.is_uppercase() && prev_lower {
                out.push(std::mem::take(&mut word));
            }
            prev_lower = ch.is_lowercase();
            word.push(ch);
        }
        out.push(word);
        if i == 0 && out.last().is_some_and(|w| PREFIXES.contains(&w.to_lowercase().as_str())) {
            out.pop();
        }
    }
    out.into_iter()
        .map(|w| w.to_lowercase())
        .filter(|w| w.len() > 1 && !w.chars().any(|c| c.is_ascii_digit()))
        .collect()
}

/// `SM_Kitchen_bottom_sink_1m` -> `Kitchen bottom sink 1m`.
fn display_name(name: &str) -> String {
    let mut parts: Vec<&str> = name.split('_').filter(|p| !p.is_empty()).collect();
    if parts.len() > 1 && PREFIXES.contains(&parts[0].to_lowercase().as_str()) {
        parts.remove(0);
    }
    let text = parts.join(" ");
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_drop_prefixes_and_sizes() {
        assert_eq!(words("SM_Kitchen_bottom_sink_1m"), ["kitchen", "bottom", "sink"]);
        assert_eq!(words("SM_Wall_3mx40cm_Window"), ["wall", "window"]);
        assert_eq!(words("LoftOffice"), ["loft", "office"]);
        assert_eq!(words("BP_Point_Lamps"), ["point", "lamps"]);
    }

    #[test]
    fn display_names_read_naturally() {
        assert_eq!(display_name("SM_Kitchen_bottom_sink_1m"), "Kitchen bottom sink 1m");
        assert_eq!(display_name("SM_Chair_2"), "Chair 2");
        assert_eq!(display_name("BP_Conference_Room_Doors"), "Conference Room Doors");
    }
}
