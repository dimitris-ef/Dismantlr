import { SpinPreview } from "./SpinPreview";
import { formatCount } from "../filtering";
import type { Model } from "../types";

interface Props {
  models: Model[];
  selected: string[];
  thumbSize: number;
  onClick: (id: string, e: React.MouseEvent) => void;
  onOpen3d: (id: string) => void;
  onDragOut: (id: string, phase: "start" | "end") => void;
  /** The library has no models at all (first run), as opposed to none matching the filters. */
  libraryEmpty: boolean;
  onSettings: () => void;
  onAddPacks: () => void;
}

export function Grid({ models, selected, thumbSize, onClick, onOpen3d, onDragOut, libraryEmpty, onSettings, onAddPacks }: Props) {
  if (libraryEmpty) {
    return (
      <div className="grid-empty">
        <h2>Your library is empty</h2>
        <p>Choose your vault and target projects in Settings, then add packs from your Unreal projects.</p>
        <div className="grid-empty-actions">
          <button className="btn-ghost" onClick={onSettings}>Open Settings</button>
          <button className="btn-primary" onClick={onAddPacks}>Add packs…</button>
        </div>
      </div>
    );
  }
  if (!models.length) {
    return <div className="grid-empty">No models match. Try removing a tag or a filter.</div>;
  }
  return (
    <div className="grid" style={{ gridTemplateColumns: `repeat(auto-fill, minmax(${thumbSize}px, 1fr))` }}>
      {models.map((m) => (
        <button
          key={m.id}
          className={`card ${selected.includes(m.id) ? "selected" : ""}`}
          onClick={(e) => onClick(m.id, e)}
          onDoubleClick={() => onOpen3d(m.id)}
          draggable
          onDragStart={(e) => {
            e.dataTransfer.effectAllowed = "copy";
            e.dataTransfer.setData("text/plain", m.id);
            onDragOut(m.id, "start");
          }}
          onDragEnd={() => onDragOut(m.id, "end")}
          title={m.name}
        >
          <div className="card-thumb">
            <SpinPreview thumbnail={m.thumbnail} turntable={m.turntable} />
            {m.sent && <span className="badge badge-good">Sent</span>}
            {m.placements === 0 && m.prefabs.length === 0 && <span className="badge badge-dim">Unused</span>}
          </div>
          <div className="card-name">{m.displayName}</div>
          <div className="card-meta">{formatCount(m.triangles)} tris</div>
        </button>
      ))}
    </div>
  );
}
