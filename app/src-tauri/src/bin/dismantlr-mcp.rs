//! Dismantlr MCP server: lets Claude search the library, look at models, send them to Unreal
//! projects, place them in an open level, and save AI tags. Speaks MCP (JSON-RPC 2.0) over stdio.
//!
//! Register with Claude Code:
//!     claude mcp add dismantlr -- "<path>\dismantlr-mcp.exe"

use base64::Engine;
use dismantlr_lib::library::{self, Library, Model};
use dismantlr_lib::settings::Settings;
use dismantlr_lib::tagging::{self, AiInfo};
use dismantlr_lib::{bridge, packs, previews, unreal};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

const PROTOCOL_VERSION: &str = "2025-06-18";

fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            eprintln!("dismantlr-mcp: not JSON: {line}");
            continue;
        };
        let Some(id) = msg.get("id").cloned() else { continue }; // notifications need no answer
        let method = msg["method"].as_str().unwrap_or_default();
        let reply = match method {
            "initialize" => json!({ "jsonrpc": "2.0", "id": id, "result": {
                "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or(PROTOCOL_VERSION),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "dismantlr", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS,
            }}),
            "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
            "tools/list" => json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": tools() } }),
            "tools/call" => {
                let name = msg["params"]["name"].as_str().unwrap_or_default();
                let args = msg["params"]["arguments"].clone();
                let result = match call(name, &args) {
                    Ok(content) => json!({ "content": content, "isError": false }),
                    Err(e) => json!({ "content": [text(e)], "isError": true }),
                };
                json!({ "jsonrpc": "2.0", "id": id, "result": result })
            }
            _ => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Unknown method {method}") } }),
        };
        let _ = writeln!(stdout, "{reply}");
        let _ = stdout.flush();
    }
}

const INSTRUCTIONS: &str = "Dismantlr is the user's library of 3D models taken apart from Unreal Engine asset packs \
they own. Use search_models to find models (by words, category, size, triangles, pack or environment), \
show_model to look at one before choosing, send_to_unreal to copy models into a UE5 project, and \
place_in_level to put them in the level open in the Unreal Editor (needs the Dismantlr Bridge plugin). \
Sizes are in centimetres. When tagging, look at each model with show_model first, then save with set_model_tags.";

fn tools() -> Value {
    let categories: Vec<&str> = tagging::CATEGORIES.iter().map(|(id, _)| *id).collect();
    json!([
        {
            "name": "search_models",
            "description": "Find models in the library. Every word in `query` must match the model's name, tags or description. Returns up to `limit` models, most used first.",
            "inputSchema": { "type": "object", "properties": {
                "query": { "type": "string", "description": "Words, e.g. \"office chair\"" },
                "category": { "type": "string", "enum": categories },
                "pack": { "type": "string" },
                "environment": { "type": "string", "description": "Map/level name the model is used in, e.g. \"Kitchen\"" },
                "max_triangles": { "type": "integer" },
                "min_size_cm": { "type": "number", "description": "Largest side at least this long" },
                "max_size_cm": { "type": "number", "description": "Largest side at most this long" },
                "ai_tagged": { "type": "boolean", "description": "true: only AI-tagged models; false: only models not tagged yet" },
                "limit": { "type": "integer", "default": 25 }
            }}
        },
        {
            "name": "show_model",
            "description": "Details of one model plus pictures rendered by Unreal: the thumbnail and, if available, four views a quarter turn apart.",
            "inputSchema": { "type": "object", "required": ["id"], "properties": {
                "id": { "type": "string", "description": "Model id from search_models, e.g. /Game/LoftOffice/Meshes/SM_Chair_2" }
            }}
        },
        {
            "name": "list_library",
            "description": "Packs, their environments (maps) and prefabs, and how many models are in each category.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "list_open_editors",
            "description": "Unreal Editors that are open right now (with or without the Dismantlr Bridge plugin), and the default target project.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "send_to_unreal",
            "description": "Copy models (and only the files they need) into an Unreal project. Files already there are reused. If that project is open in Unreal, the models get selected in its Content Browser.",
            "inputSchema": { "type": "object", "required": ["ids"], "properties": {
                "ids": { "type": "array", "items": { "type": "string" } },
                "project": { "type": "string", "description": "Project name or .uproject path; default: the target project in Dismantlr's Settings" }
            }}
        },
        {
            "name": "place_in_level",
            "description": "Copy models into a project that is open in the Unreal Editor and place them in its open level, side by side on the floor in front of the editor camera, as one undo step. The new actors are selected.",
            "inputSchema": { "type": "object", "required": ["ids"], "properties": {
                "ids": { "type": "array", "items": { "type": "string" } },
                "project": { "type": "string", "description": "Name of the open project; default: the only open one, or the target" },
                "spacing_cm": { "type": "number", "default": 50 },
                "rotate_deg": { "type": "number", "default": 0, "description": "Extra turn for every model, e.g. 180 if they face away from the camera" }
            }}
        },
        {
            "name": "find_packs",
            "description": "Packs found in the user's Unreal projects (folders in a project's Content folder), with size, engine version, whether each is already in the library, and any problem that stops it being added. Same list as the app's Add packs dialog.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "add_pack",
            "description": "Add one pack to the library: copy it into the vault, scan it in Unreal and render previews of every model. Slow (minutes to an hour for big packs). The pack in the user's project is not changed.",
            "inputSchema": { "type": "object", "required": ["path"], "properties": {
                "path": { "type": "string", "description": "Pack folder inside a project's Content folder, as `path` from find_packs" }
            }}
        },
        {
            "name": "set_model_tags",
            "description": "Save AI tagging results: a category, search tags and a one-line description per model. They show in the Dismantlr app and make search better.",
            "inputSchema": { "type": "object", "required": ["models"], "properties": {
                "models": { "type": "array", "items": { "type": "object", "required": ["id", "category", "tags"], "properties": {
                    "id": { "type": "string" },
                    "category": { "type": "string", "enum": categories },
                    "tags": { "type": "array", "items": { "type": "string" }, "description": "5-12 lowercase words: what it is, material, style, colour, where it fits" },
                    "description": { "type": "string", "description": "One short sentence" }
                }}}
            }}
        }
    ])
}

fn text(s: impl Into<String>) -> Value {
    json!({ "type": "text", "text": s.into() })
}

fn image(bytes: &[u8], mime: &str) -> Value {
    json!({ "type": "image", "data": base64::engine::general_purpose::STANDARD.encode(bytes), "mimeType": mime })
}

fn call(name: &str, args: &Value) -> Result<Vec<Value>, String> {
    let settings = Settings::load();
    match name {
        "search_models" => search(&settings, args),
        "show_model" => show(&settings, args),
        "list_library" => list_library(&settings),
        "list_open_editors" => Ok(vec![text(list_editors(&settings))]),
        "send_to_unreal" => send(&settings, args),
        "place_in_level" => place(&settings, args),
        "set_model_tags" => set_tags(&settings, args),
        "find_packs" => {
            let found = serde_json::to_string_pretty(&packs::find_sources(&settings)).map_err(|e| e.to_string())?;
            Ok(vec![text(found)])
        }
        "add_pack" => {
            let path = args["path"].as_str().ok_or("`path` is required")?;
            let added = packs::add(&settings, Path::new(path), |_| {}).map_err(|e| format!("Could not add {path}: {e}"))?;
            Ok(vec![text(serde_json::to_string(&added).map_err(|e| e.to_string())?)])
        }
        _ => Err(format!("Unknown tool {name}")),
    }
}

fn load(settings: &Settings) -> Result<Library, String> {
    library::load(settings).map_err(|e| format!("Could not read the library: {e}"))
}

fn largest_side(m: &Model) -> f64 {
    m.size_cm.iter().cloned().fold(0.0, f64::max)
}

fn search(settings: &Settings, args: &Value) -> Result<Vec<Value>, String> {
    let lib = load(settings)?;
    let words: Vec<String> =
        args["query"].as_str().unwrap_or_default().to_lowercase().split_whitespace().map(String::from).collect();
    let lower = |v: &Value| v.as_str().map(str::to_lowercase);
    let (category, pack, env) = (lower(&args["category"]), lower(&args["pack"]), lower(&args["environment"]));

    let mut hits: Vec<&Model> = lib
        .models
        .iter()
        .filter(|m| {
            let haystack = format!(
                "{} {} {} {} {} {}",
                m.display_name.to_lowercase(),
                m.auto_tags.join(" "),
                m.user_tags.iter().cloned().collect::<Vec<_>>().join(" "),
                m.ai_tags.join(" "),
                m.description.clone().unwrap_or_default().to_lowercase(),
                m.category,
            );
            words.iter().all(|w| haystack.contains(w.as_str()))
                && category.as_ref().is_none_or(|c| &m.category == c)
                && pack.as_ref().is_none_or(|p| m.pack.to_lowercase() == *p)
                && env.as_ref().is_none_or(|e| m.maps.iter().any(|u| u.name.to_lowercase() == *e))
                && args["max_triangles"].as_u64().is_none_or(|t| m.triangles.unwrap_or(0) <= t)
                && args["min_size_cm"].as_f64().is_none_or(|s| largest_side(m) >= s)
                && args["max_size_cm"].as_f64().is_none_or(|s| largest_side(m) <= s)
                && args["ai_tagged"].as_bool().is_none_or(|t| m.category_by_ai == t)
        })
        .collect();
    hits.sort_by(|a, b| b.placements.cmp(&a.placements).then(a.display_name.cmp(&b.display_name)));
    let total = hits.len();
    let limit = args["limit"].as_u64().unwrap_or(25) as usize;

    let mut out = format!("{total} model(s) found{}.\n", if total > limit { format!(", showing {limit}") } else { String::new() });
    for m in hits.into_iter().take(limit) {
        out += &format!(
            "- {} | {} | {} | {} tris | {} | pack {}{}{}\n",
            m.id,
            m.display_name,
            m.category,
            m.triangles.map_or("?".into(), |t| t.to_string()),
            m.size_cm.iter().map(|v| format!("{v:.0}")).collect::<Vec<_>>().join("x") + " cm",
            m.pack,
            if m.sent { " | already in target project" } else { "" },
            m.description.as_ref().map_or(String::new(), |d| format!(" | {d}")),
        );
    }
    Ok(vec![text(out)])
}

fn find_model<'a>(lib: &'a Library, id: &str) -> Result<&'a Model, String> {
    lib.models
        .iter()
        .find(|m| m.id == id || m.name == id)
        .ok_or_else(|| format!("No model with id {id}; use search_models to find ids"))
}

fn show(settings: &Settings, args: &Value) -> Result<Vec<Value>, String> {
    let lib = load(settings)?;
    let m = find_model(&lib, args["id"].as_str().unwrap_or_default())?;
    let mut tags: Vec<String> = m.user_tags.iter().cloned().collect();
    tags.extend(m.ai_tags.iter().cloned());
    tags.extend(m.auto_tags.iter().cloned());
    tags.dedup();
    let used: Vec<String> = m.maps.iter().map(|u| format!("{} ({}x)", u.name, u.count)).collect();
    let mut content = vec![text(format!(
        "{} ({})\nCategory: {}{}\nDescription: {}\nTags: {}\nTriangles: {} | Size: {:.0} x {:.0} x {:.0} cm | Materials: {} | LODs: {} | Nanite: {} | Collision shapes: {}\nUsed in: {}\nIn prefabs: {}\nPack: {} | Already in target project: {}\nPictures: thumbnail, then four views a quarter turn apart.",
        m.display_name,
        m.id,
        m.category,
        if m.category_by_ai { " (AI)" } else { " (guessed from the name)" },
        m.description.clone().unwrap_or_else(|| "none yet".into()),
        tags.join(", "),
        m.triangles.map_or("?".into(), |t| t.to_string()),
        m.size_cm[0], m.size_cm[1], m.size_cm[2],
        m.materials,
        m.lods,
        m.nanite.unwrap_or(false),
        m.collision_shapes.unwrap_or(0),
        if used.is_empty() { "no maps".into() } else { used.join(", ") },
        m.prefabs.len(),
        m.pack,
        m.sent,
    ))];
    if let Some(thumb) = &m.thumbnail {
        if let Ok(bytes) = std::fs::read(thumb) {
            content.push(image(&bytes, "image/png"));
        }
    }
    if let Some(strip) = &m.turntable {
        if let Ok(quad) = previews::turntable_quad(Path::new(strip), 24) {
            content.push(image(&quad, "image/jpeg"));
        }
    }
    Ok(content)
}

fn list_library(settings: &Settings) -> Result<Vec<Value>, String> {
    let lib = load(settings)?;
    let mut out = format!("{} pack(s), {} models.\n", lib.packs.len(), lib.models.len());
    for p in &lib.packs {
        out += &format!("\nPack {} (UE {}): {} models\n", p.name, p.engine, p.model_count);
        for e in &p.environments {
            out += &format!("  environment {}: {} unique models\n", e.name, e.unique_meshes);
        }
        for f in &p.prefabs {
            out += &format!("  prefab {}: {} models\n", f.name, f.models.len());
        }
    }
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for m in &lib.models {
        *counts.entry(m.category.as_str()).or_default() += 1;
    }
    let tagged = lib.models.iter().filter(|m| m.category_by_ai).count();
    out += &format!("\nCategories ({tagged} of {} models AI-tagged, the rest guessed from names):\n", lib.models.len());
    for (id, label) in tagging::CATEGORIES {
        out += &format!("  {id} ({label}): {}\n", counts.get(id).unwrap_or(&0));
    }
    Ok(vec![text(out)])
}

fn list_editors(settings: &Settings) -> String {
    let editors = dismantlr_lib::editors::open_editors(settings);
    let mut out = format!(
        "Default target project: {} ({})
",
        settings.target_project.file_stem().unwrap_or_default().to_string_lossy(),
        settings.target_project.display()
    );
    if editors.is_empty() {
        out += "No Unreal Editor is open.";
    }
    for e in editors {
        let plugin = match (e.bridge, e.bridge_version, e.plugin_installed) {
            (true, v, _) if v >= 3 => "Bridge plugin running".to_string(),
            (true, v, _) => format!("Bridge plugin v{v} running; reinstall it to enable place_in_level"),
            (false, _, true) => "Bridge plugin installed; loads when Unreal restarts".to_string(),
            (false, _, false) => "no Bridge plugin: send_to_unreal works, place_in_level does not".to_string(),
        };
        out += &format!(
            "Open: {} (UE {}){} · {plugin}{}
",
            e.name,
            e.engine.as_deref().map(dismantlr_lib::editors::short).unwrap_or_else(|| "?".into()),
            if e.is_target { " [target]" } else { "" },
            e.problem.map(|p| format!(" · cannot receive models: {p}")).unwrap_or_default()
        );
    }
    out
}

/// A project by name or path: open editors first, then projects under Documents.
fn resolve_project(settings: &Settings, wanted: Option<&str>) -> Result<(PathBuf, Option<bridge::BridgeStatus>), String> {
    let editors = bridge::all();
    let stem = |p: &Path| p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let editor_for = |path: &Path| {
        editors.iter().find(|e| stem(Path::new(&e.project)) == stem(path) && Path::new(&e.project).parent().map(stem) == path.parent().map(stem)).cloned()
    };
    let Some(wanted) = wanted.filter(|w| !w.trim().is_empty()) else {
        let target = settings.target_project.clone();
        let editor = editor_for(&target);
        return Ok((target, editor));
    };
    let key = wanted.trim().trim_end_matches(".uproject").to_lowercase();
    if let Some(e) = editors.iter().find(|e| stem(Path::new(&e.project)) == key || e.project.eq_ignore_ascii_case(wanted)) {
        return Ok((PathBuf::from(&e.project), Some(e.clone())));
    }
    let path = Path::new(wanted);
    if path.extension().is_some_and(|x| x == "uproject") && path.exists() {
        return Ok((path.to_path_buf(), editor_for(path)));
    }
    let projects = unreal::find_projects();
    match projects.iter().find(|p| p.name.to_lowercase() == key) {
        Some(p) => Ok((p.path.clone(), editor_for(&p.path))),
        None => Err(format!(
            "No project called \"{wanted}\". Known: {}",
            projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")
        )),
    }
}

fn ids_arg(args: &Value) -> Result<Vec<String>, String> {
    let ids: Vec<String> = args["ids"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
    if ids.is_empty() { Err("Give at least one model id in `ids`".into()) } else { Ok(ids) }
}

/// Copies models into a project's Content folder after checking the engine versions fit.
fn copy_into(settings: &Settings, project: &Path, ids: &[String]) -> Result<unreal::SendResult, String> {
    let lib = load(settings)?;
    for id in ids {
        if !lib.models.iter().any(|m| &m.id == id) {
            return Err(format!("No model with id {id}; use search_models to find ids"));
        }
    }
    if let (Some(vault), Some(engine)) = (unreal::project_engine(&settings.vault_project), unreal::project_engine(project)) {
        if engine != "custom" && unreal::version_key(&engine) < unreal::version_key(&vault) {
            return Err(format!("That project uses UE {engine}, older than the vault's UE {vault}; the models would not open there."));
        }
    }
    let packages = library::dependencies(settings, ids)
        .map_err(|e| e.to_string())?
        .ok_or("Some of these models were scanned before file lists were recorded; rescan their pack.")?;
    unreal::copy_packages(settings, &unreal::content_dir(project), ids, &packages).map_err(|e| e.to_string())
}

fn send(settings: &Settings, args: &Value) -> Result<Vec<Value>, String> {
    let ids = ids_arg(args)?;
    let (project, editor) = resolve_project(settings, args["project"].as_str())?;
    let r = copy_into(settings, &project, &ids)?;
    let shown = editor.as_ref().is_some_and(|e| bridge::reveal(e, &ids).is_ok());
    Ok(vec![text(format!(
        "Sent {} model(s) to {}: {} file(s) copied, {} already there{}{}.",
        ids.len(),
        project.file_stem().unwrap_or_default().to_string_lossy(),
        r.copied.len(),
        r.already_in_target.len(),
        if r.missing_after_migrate.is_empty() { String::new() } else { format!(", {} missing in the vault", r.missing_after_migrate.len()) },
        if shown { "; selected in the open editor's Content Browser" } else { "" },
    ))])
}

fn place(settings: &Settings, args: &Value) -> Result<Vec<Value>, String> {
    let ids = ids_arg(args)?;
    let wanted = args["project"].as_str();
    let (project, editor) = match wanted {
        Some(_) => resolve_project(settings, wanted)?,
        None => match bridge::all().as_slice() {
            [only] => (PathBuf::from(&only.project), Some(only.clone())),
            _ => resolve_project(settings, None)?,
        },
    };
    let editor = editor.ok_or_else(|| {
        format!(
            "{} is not open in the Unreal Editor with the Dismantlr Bridge plugin. Open it there (or use send_to_unreal to only copy the files).",
            project.file_stem().unwrap_or_default().to_string_lossy()
        )
    })?;
    let r = copy_into(settings, &project, &ids)?;
    let reply = bridge::place(&editor, &ids, args["spacing_cm"].as_f64().unwrap_or(50.0), args["rotate_deg"].as_f64().unwrap_or(0.0)).map_err(|e| e.to_string())?;
    let placed: Vec<String> = reply["placed"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
    Ok(vec![text(format!(
        "Placed {} actor(s) in level {} of {} ({} file(s) copied first): {}. They are selected; Ctrl+Z in Unreal undoes the placement.",
        placed.len(),
        reply["level"].as_str().unwrap_or("?"),
        project.file_stem().unwrap_or_default().to_string_lossy(),
        r.copied.len(),
        placed.join(", ")
    ))])
}

fn set_tags(settings: &Settings, args: &Value) -> Result<Vec<Value>, String> {
    let lib = load(settings)?;
    let mut updates = BTreeMap::new();
    for item in args["models"].as_array().into_iter().flatten() {
        let id = item["id"].as_str().unwrap_or_default();
        let m = find_model(&lib, id)?;
        updates.insert(
            m.id.clone(),
            AiInfo {
                category: item["category"].as_str().unwrap_or("prop").to_string(),
                tags: item["tags"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(String::from)).collect(),
                description: item["description"].as_str().unwrap_or_default().to_string(),
            },
        );
    }
    let n = updates.len();
    tagging::save(settings, updates).map_err(|e| e.to_string())?;
    Ok(vec![text(format!("Saved tags for {n} model(s)."))])
}
