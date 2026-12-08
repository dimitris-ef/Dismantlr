export interface MapUse {
  id: string;
  name: string;
  count: number;
}

export interface Model {
  id: string;
  name: string;
  displayName: string;
  pack: string;
  triangles: number | null;
  lods: number;
  materials: number;
  sizeCm: [number, number, number];
  nanite: boolean | null;
  collisionShapes: number | null;
  placements: number;
  maps: MapUse[];
  prefabs: string[];
  migrateFiles: number;
  migrateMb: number;
  thumbnail: string | null;
  /** Strip of 24 Unreal-rendered frames around the model, shown on hover. */
  turntable: string | null;
  /** Cached 3D copy; made on first "3D view" when missing. */
  glb: string | null;
  autoTags: string[];
  userTags: string[];
  /** One of CATEGORIES: from AI tagging if done, else guessed from the name and size. */
  category: string;
  categoryByAi: boolean;
  aiTags: string[];
  description: string | null;
  sent: boolean;
}

/** Same ids and order as tagging::CATEGORIES in the backend. */
export const CATEGORIES: [string, string][] = [
  ["building", "Building pieces"],
  ["furniture", "Furniture"],
  ["lighting", "Lighting"],
  ["nature", "Nature"],
  ["decoration", "Decoration"],
  ["electronics", "Electronics"],
  ["vehicle", "Vehicles"],
  ["prop", "Other props"],
];

export interface TagSummary {
  tagged: number;
  skipped: number;
  failed: number;
  firstError: string | null;
}

export interface Environment {
  id: string;
  name: string;
  uniqueMeshes: number;
  placements: number;
}

export interface Prefab {
  id: string;
  name: string;
  models: string[];
}

export interface Pack {
  name: string;
  engine: string;
  modelCount: number;
  environments: Environment[];
  prefabs: Prefab[];
}

export interface Library {
  packs: Pack[];
  models: Model[];
  target: { name: string; engine: string | null; contentDir: string };
}

export interface Settings {
  libraryDir: string;
  unrealCmd: string;
  vaultProject: string;
  targetProject: string;
  workersDir: string;
  previews: PreviewSettings;
}

export interface PreviewSettings {
  turntable: boolean;
  keepAll3d: boolean;
  /** 0 = no limit. */
  cache3dMb: number;
}

export interface SettingsCheck {
  unrealVersion: string | null;
  vaultEngine: string | null;
  targetEngine: string | null;
  libraryPacks: number | null;
  workersFound: boolean;
  problems: string[];
}

export interface UnrealInstall {
  version: string;
  cmd: string;
}

export interface PackSource {
  name: string;
  path: string;
  project: string;
  engine: string | null;
  maps: number;
  assets: number;
  bytes: number;
  copies: number;
  inLibrary: boolean;
  problem: string | null;
}

export interface PackSources {
  sources: PackSource[];
  vaultFreeBytes: number | null;
}

export interface PackProgress {
  pack: string;
  stage: "copy" | "scan" | "previews" | "tagging";
  done: number;
  total: number;
}

export interface PackAdded {
  name: string;
  models: number;
  seconds: number;
}

export interface ProjectInfo {
  name: string;
  path: string;
  engine: string | null;
}

export interface SendResult {
  assets: string[];
  targetContentDir: string;
  seconds: number;
  packages: string[];
  alreadyInTarget: string[];
  copied: string[];
  missingAfterMigrate: string[];
  estimatedMb: number;
  revealed: boolean;
}

/** An open Unreal Editor running the Dismantlr Bridge plugin on the target project. */
export interface BridgeStatus {
  port: number;
  project: string;
  engine: string;
}

/** An Unreal Editor that is open right now, found from running processes. */
export interface OpenEditor {
  pid: number;
  project: string;
  name: string;
  engine: string | null;
  /** The Dismantlr Bridge plugin answers from this editor. */
  bridge: boolean;
  bridgeVersion: number;
  /** The plugin is in the project's Plugins folder (loads when Unreal next starts). */
  pluginInstalled: boolean;
  isTarget: boolean;
  /** Why models cannot be sent there, if they cannot. */
  problem: string | null;
}

export type View =
  | { kind: "all" }
  | { kind: "sent" }
  | { kind: "unused" }
  | { kind: "untagged" }
  | { kind: "category"; id: string }
  | { kind: "environment"; id: string }
  | { kind: "prefab"; id: string }
  | { kind: "pack"; name: string };

export type SizeFilter = "any" | "small" | "medium" | "large";
export type TrisFilter = "any" | "1k" | "10k" | "100k" | "more";
export type SortKey = "used" | "name" | "tris" | "size";

export interface Filters {
  size: SizeFilter;
  tris: TrisFilter;
  nanite: boolean;
  collision: boolean;
  sort: SortKey;
}

export interface Job {
  state: "running" | "done" | "error";
  message: string;
  /** 0–1 when the job knows how far along it is. */
  fraction?: number;
}

/** The target project's name, or a stand-in until one is chosen in Settings (first run). */
export const targetLabel = (library: Library) => library.target.name || "target project";
