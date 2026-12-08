import { CATEGORIES, targetLabel, type Library, type View } from "../types";

interface Props {
  library: Library;
  view: View;
  onView: (v: View) => void;
  onAddPacks: () => void;
}

const same = (a: View, b: View) => JSON.stringify(a) === JSON.stringify(b);

export function Sidebar({ library, view, onView, onAddPacks }: Props) {
  const { models, packs } = library;
  const item = (v: View, label: string, count?: number) => (
    <button key={JSON.stringify(v)} className={`nav-item ${same(v, view) ? "active" : ""}`} onClick={() => onView(v)}>
      <span className="nav-label">{label}</span>
      {count !== undefined && <span className="nav-count">{count}</span>}
    </button>
  );

  return (
    <nav className="sidebar">
      <h3>Library</h3>
      {item({ kind: "all" }, "All models", models.length)}
      {item({ kind: "sent" }, `In ${targetLabel(library)}`, models.filter((m) => m.sent).length)}
      {item({ kind: "unused" }, "Unused", models.filter((m) => m.placements === 0 && m.prefabs.length === 0).length)}
      {item({ kind: "untagged" }, "Without your tags", models.filter((m) => m.userTags.length === 0).length)}

      <h3>Categories</h3>
      {CATEGORIES.map(([id, label]) => [id, label, models.filter((m) => m.category === id).length] as const)
        .filter(([, , count]) => count > 0)
        .map(([id, label, count]) => item({ kind: "category", id }, label, count))}

      <h3>Environments</h3>
      {packs.flatMap((p) => p.environments).map((e) => item({ kind: "environment", id: e.id }, e.name, e.uniqueMeshes))}

      <h3>Prefabs</h3>
      {packs.flatMap((p) => p.prefabs).map((p) => item({ kind: "prefab", id: p.id }, p.name, p.models.length))}

      <h3>Packs</h3>
      {packs.map((p) => item({ kind: "pack", name: p.name }, p.name, p.modelCount))}
      <button className="nav-item nav-add" onClick={onAddPacks}>
        + Add packs…
      </button>
    </nav>
  );
}
