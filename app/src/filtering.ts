import { CATEGORIES, type Filters, type Library, type Model, type View } from "./types";

export const allTags = (m: Model) => [...m.userTags, ...m.aiTags, ...m.autoTags, m.category];

const largestSide = (m: Model) => Math.max(...m.sizeCm);

function inView(m: Model, view: View, library: Library): boolean {
  switch (view.kind) {
    case "all":
      return true;
    case "sent":
      return m.sent;
    case "unused":
      return m.placements === 0 && m.prefabs.length === 0;
    case "untagged":
      return m.userTags.length === 0;
    case "category":
      return m.category === view.id;
    case "environment":
      return m.maps.some((u) => u.id === view.id);
    case "prefab": {
      const prefab = library.packs.flatMap((p) => p.prefabs).find((p) => p.id === view.id);
      return prefab?.models.includes(m.id) ?? false;
    }
    case "pack":
      return m.pack === view.name;
  }
}

/** Every word typed must start a tag or appear in the name; every chip must be a tag. */
function matchesSearch(m: Model, query: string, chips: string[]): boolean {
  const tags = allTags(m);
  const name = `${m.displayName} ${m.description ?? ""}`.toLowerCase();
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return (
    words.every((w) => name.includes(w) || tags.some((t) => t.startsWith(w))) &&
    chips.every((c) => tags.includes(c) || name.includes(c))
  );
}

function matchesFilters(m: Model, f: Filters): boolean {
  const side = largestSide(m);
  if (f.size === "small" && side >= 50) return false;
  if (f.size === "medium" && (side < 50 || side > 200)) return false;
  if (f.size === "large" && side <= 200) return false;
  const tris = m.triangles ?? 0;
  if (f.tris === "1k" && tris > 1_000) return false;
  if (f.tris === "10k" && tris > 10_000) return false;
  if (f.tris === "100k" && tris > 100_000) return false;
  if (f.tris === "more" && tris <= 100_000) return false;
  if (f.nanite && !m.nanite) return false;
  if (f.collision && !m.collisionShapes) return false;
  return true;
}

const SORTS: Record<Filters["sort"], (a: Model, b: Model) => number> = {
  used: (a, b) => b.placements - a.placements || a.displayName.localeCompare(b.displayName),
  name: (a, b) => a.displayName.localeCompare(b.displayName),
  tris: (a, b) => (b.triangles ?? 0) - (a.triangles ?? 0),
  size: (a, b) => largestSide(b) - largestSide(a),
};

export function visibleModels(library: Library, view: View, query: string, chips: string[], filters: Filters) {
  return library.models
    .filter((m) => inView(m, view, library) && matchesSearch(m, query, chips) && matchesFilters(m, filters))
    .sort(SORTS[filters.sort]);
}

export function viewTitle(view: View, library: Library, target: string): string {
  switch (view.kind) {
    case "all":
      return "All models";
    case "sent":
      return `In ${target}`;
    case "unused":
      return "Unused models";
    case "untagged":
      return "Without your tags";
    case "category":
      return CATEGORIES.find(([id]) => id === view.id)?.[1] ?? view.id;
    case "environment":
      return library.packs.flatMap((p) => p.environments).find((e) => e.id === view.id)?.name ?? "Environment";
    case "prefab":
      return library.packs.flatMap((p) => p.prefabs).find((p) => p.id === view.id)?.name ?? "Prefab";
    case "pack":
      return view.name;
  }
}

export const formatCount = (n: number | null) => (n === null ? "?" : n.toLocaleString("en-US"));

export const formatSize = (cm: [number, number, number]) => cm.map((v) => Math.round(v)).join(" × ") + " cm";
