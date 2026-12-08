// Public so the MCP server binary (src/bin/dismantlr-mcp.rs) can reuse them.
pub mod ai_tag;
pub mod bridge;
pub mod editors;
pub mod library;
pub mod packs;
pub mod preview3d;
pub mod previews;
pub mod settings;
pub mod tagging;
pub mod unreal;

use library::Library;
use settings::{Settings, SettingsCheck};
use std::collections::BTreeSet;
use tauri::{Emitter, Manager};

#[tauri::command]
async fn find_pack_sources() -> packs::PackSources {
    let settings = Settings::load();
    tauri::async_runtime::spawn_blocking(move || packs::find_sources(&settings))
        .await
        .expect("pack search panicked")
}

/// Adds one pack; progress arrives as "pack-progress" events while it runs.
#[tauri::command]
async fn add_pack(app: tauri::AppHandle, source: String) -> Result<packs::Added, String> {
    let settings = Settings::load();
    tauri::async_runtime::spawn_blocking(move || {
        packs::add(&settings, std::path::Path::new(&source), |p| {
            let _ = app.emit("pack-progress", p);
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn load_library() -> Result<Library, String> {
    library::load(&Settings::load()).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_user_tags(id: String, tags: BTreeSet<String>) -> Result<(), String> {
    library::save_user_tags(&Settings::load(), &id, tags).map_err(|e| e.to_string())
}

/// Copies the models' files into the target project (or, for old scans without file lists,
/// runs Unreal's Migrate), then asks an open editor to show them.
#[tauri::command]
async fn send_to_unreal(ids: Vec<String>) -> Result<unreal::SendResult, String> {
    let settings = Settings::load();
    tauri::async_runtime::spawn_blocking(move || {
        let mut result = match library::dependencies(&settings, &ids)? {
            Some(packages) => {
                unreal::copy_packages(&settings, &unreal::content_dir(&settings.target_project), &ids, &packages)?
            }
            None => unreal::migrate(&settings, &ids)?,
        };
        if let Some(editor) = bridge::find(&settings.target_project) {
            result.revealed = bridge::reveal(&editor, &ids).is_ok();
        }
        Ok::<_, std::io::Error>(result)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct DropResult {
    /// Name of the project the models went into.
    project: String,
    #[serde(flatten)]
    send: unreal::SendResult,
}

/// Called when models are dragged out of Dismantlr and released. If the mouse is over an Unreal
/// Editor running the bridge, the models are copied into that editor's project and selected there.
/// Returns `None` when the drop landed back on Dismantlr.
#[tauri::command]
async fn drop_on_unreal(ids: Vec<String>) -> Result<Option<DropResult>, String> {
    let settings = Settings::load();
    tauri::async_runtime::spawn_blocking(move || {
        let editor = match bridge::drop_target() {
            bridge::DropTarget::Dismantlr => return Ok(None),
            bridge::DropTarget::Elsewhere => {
                return Err("Drop it on an Unreal Editor window that has the Dismantlr Bridge plugin (Settings → Install).".to_string())
            }
            bridge::DropTarget::Editor(editor) => editor,
        };
        let project = std::path::PathBuf::from(&editor.project);
        if let Some(vault) = unreal::project_engine(&settings.vault_project) {
            if unreal::version_key(&editor.engine) < unreal::version_key(&vault) {
                return Err(format!("That editor runs UE {}, older than the vault's UE {vault}; the models would not open there.", editor.engine));
            }
        }
        let packages = library::dependencies(&settings, &ids)
            .map_err(|e| e.to_string())?
            .ok_or("These models were scanned before drag and drop existed; rescan their pack or use Send to Unreal.")?;
        let mut send = unreal::copy_packages(&settings, &unreal::content_dir(&project), &ids, &packages).map_err(|e| e.to_string())?;
        send.revealed = bridge::reveal(&editor, &ids).is_ok();
        let name = project.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        Ok(Some(DropResult { project: name, send }))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Path of a model's 3D copy, made on demand by the background Unreal if it isn't cached.
#[tauri::command]
async fn ensure_3d(app: tauri::AppHandle, id: String) -> Result<String, String> {
    let settings = Settings::load();
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<preview3d::PreviewServer>()
            .ensure(&settings, &id)
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// Renders every pack's previews again with the current preview settings; progress arrives as
/// "pack-progress" events.
#[tauri::command]
async fn rebuild_previews(app: tauri::AppHandle) -> Result<(), String> {
    let settings = Settings::load();
    tauri::async_runtime::spawn_blocking(move || {
        let packs = std::fs::read_dir(settings.library_dir.join("packs")).map_err(|e| e.to_string())?;
        for pack in packs.filter_map(|e| e.ok()).filter(|e| e.path().join("scan.json").exists()) {
            let name = pack.file_name().to_string_lossy().into_owned();
            packs::rebuild_previews(&settings, &name, |p| {
                let _ = app.emit("pack-progress", p);
            })
            .map_err(|e| format!("{name}: {e}"))?;
        }
        previews::enforce_cache_limit(&settings.library_dir, settings.previews.cache_3d_mb * 1_000_000, None);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn has_api_key() -> bool {
    ai_tag::api_key().is_some()
}

/// Stores the Claude API key in the Windows Credential Manager; an empty key removes it.
#[tauri::command]
fn set_api_key(key: String) -> Result<(), String> {
    ai_tag::set_api_key(&key)
}

/// Tags models with Claude; only those not AI-tagged yet unless `all`. Progress arrives as
/// "pack-progress" events with stage "tagging".
#[tauri::command]
async fn ai_tag(app: tauri::AppHandle, all: bool) -> Result<ai_tag::TagSummary, String> {
    let settings = Settings::load();
    tauri::async_runtime::spawn_blocking(move || {
        let lib = library::load(&settings).map_err(|e| e.to_string())?;
        let ids: Vec<String> = lib.models.iter().filter(|m| all || !m.category_by_ai).map(|m| m.id.clone()).collect();
        ai_tag::tag_models(&settings, &lib, &ids, |done, total| {
            let _ = app.emit(
                "pack-progress",
                packs::Progress { pack: "AI tagging".into(), stage: "tagging", done: done as u64, total: total as u64 },
            );
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn bridge_status() -> Option<bridge::BridgeStatus> {
    let target = Settings::load().target_project;
    tauri::async_runtime::spawn_blocking(move || bridge::find(&target)).await.ok().flatten()
}

/// Open Unreal Editors, found from running processes (no plugin needed), target first.
#[tauri::command]
async fn open_editors() -> Vec<editors::OpenEditor> {
    tauri::async_runtime::spawn_blocking(|| editors::open_editors(&Settings::load())).await.unwrap_or_default()
}

/// Makes an open editor's project the target. Optionally installs the Bridge plugin into it too.
#[tauri::command]
async fn connect_editor(project: String, install_plugin: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut settings = Settings::load();
        let project = std::path::PathBuf::from(project);
        let engine = editors::open_editors(&settings).into_iter().find(|e| e.project == project).and_then(|e| e.engine);
        if let Some(problem) = editors::problem(&settings, &project, engine.as_deref()) {
            return Err(problem);
        }
        if install_plugin && !bridge::installed(&project) {
            bridge::install(&settings, &project).map_err(|e| format!("Could not install the plugin: {e}"))?;
        }
        settings.target_project = project;
        settings.save().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn bridge_installed(project: String) -> bool {
    bridge::installed(std::path::Path::new(&project))
}

#[tauri::command]
fn install_bridge(project: String) -> Result<(), String> {
    bridge::install(&Settings::load(), std::path::Path::new(&project)).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_settings() -> Settings {
    Settings::load()
}

#[tauri::command]
fn check_settings(settings: Settings) -> SettingsCheck {
    settings.check()
}

#[tauri::command]
fn save_settings(app: tauri::AppHandle, settings: Settings) -> Result<(), String> {
    settings.save().map_err(|e| e.to_string())?;
    allow_library_files(&app, &settings);
    previews::enforce_cache_limit(&settings.library_dir, settings.previews.cache_3d_mb * 1_000_000, None);
    Ok(())
}

#[tauri::command]
fn detect_unreal_installs() -> Vec<unreal::UnrealInstall> {
    unreal::detect_installs()
}

#[tauri::command]
async fn find_unreal_projects() -> Vec<unreal::ProjectInfo> {
    tauri::async_runtime::spawn_blocking(unreal::find_projects).await.unwrap_or_default()
}

/// Lets the webview load thumbnails and 3D files from the library folder, wherever it is.
fn allow_library_files(app: &tauri::AppHandle, settings: &Settings) {
    let _ = app.asset_protocol_scope().allow_directory(&settings.library_dir, true);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(preview3d::PreviewServer::default())
        .setup(|app| {
            allow_library_files(app.handle(), &Settings::load());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_library,
            set_user_tags,
            send_to_unreal,
            get_settings,
            check_settings,
            save_settings,
            detect_unreal_installs,
            find_unreal_projects,
            find_pack_sources,
            add_pack,
            bridge_status,
            open_editors,
            connect_editor,
            bridge_installed,
            install_bridge,
            drop_on_unreal,
            ensure_3d,
            rebuild_previews,
            has_api_key,
            set_api_key,
            ai_tag
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                // Don't leave the background Unreal running after the app closes.
                app.state::<preview3d::PreviewServer>().stop();
            }
        });
}
