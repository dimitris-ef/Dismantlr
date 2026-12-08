import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  Library,
  OpenEditor,
  PackAdded,
  PackProgress,
  PackSources,
  ProjectInfo,
  SendResult,
  Settings,
  SettingsCheck,
  TagSummary,
  UnrealInstall,
} from "./types";

/** After dragging models out of Dismantlr: sends them to the Unreal Editor under the mouse, if any. */
export const dropOnUnreal = (ids: string[]) => invoke<(SendResult & { project: string }) | null>("drop_on_unreal", { ids });

/** Path of the model's 3D copy; the first call may start a background Unreal (10–20 s). */
export const ensure3d = (id: string) => invoke<string>("ensure_3d", { id });

export const rebuildPreviews = () => invoke<void>("rebuild_previews");

export const hasApiKey = () => invoke<boolean>("has_api_key");

/** Saves the Claude API key in the Windows Credential Manager; "" removes it. */
export const setApiKey = (key: string) => invoke<void>("set_api_key", { key });

/** Tags models with Claude: only untagged ones unless `all`. */
export const aiTag = (all: boolean) => invoke<TagSummary>("ai_tag", { all });

/** Unreal Editors open right now, with or without the Bridge plugin; the target first. */
export const openEditors = () => invoke<OpenEditor[]>("open_editors");

/** Makes an open editor's project the target, optionally installing the Bridge plugin into it. */
export const connectEditor = (project: string, installPlugin: boolean) =>
  invoke<void>("connect_editor", { project, installPlugin });

export const bridgeInstalled = (project: string) => invoke<boolean>("bridge_installed", { project });

export const installBridge = (project: string) => invoke<void>("install_bridge", { project });

export const findPackSources = () => invoke<PackSources>("find_pack_sources");

export const addPack = (source: string) => invoke<PackAdded>("add_pack", { source });

export const onPackProgress = (fn: (p: PackProgress) => void) => listen<PackProgress>("pack-progress", (e) => fn(e.payload));

export const loadLibrary = () => invoke<Library>("load_library");

export const setUserTags = (id: string, tags: string[]) => invoke<void>("set_user_tags", { id, tags });

export const sendToUnreal = (ids: string[]) => invoke<SendResult>("send_to_unreal", { ids });

export const getSettings = () => invoke<Settings>("get_settings");

export const checkSettings = (settings: Settings) => invoke<SettingsCheck>("check_settings", { settings });

export const saveSettings = (settings: Settings) => invoke<void>("save_settings", { settings });

export const detectUnrealInstalls = () => invoke<UnrealInstall[]>("detect_unreal_installs");

export const findUnrealProjects = () => invoke<ProjectInfo[]>("find_unreal_projects");

/** A URL the webview can load for a file in the library folder. */
export const fileUrl = (path: string) => convertFileSrc(path);
