import type { Filters } from "../types";
import { Dropdown, type Option } from "./Dropdown";

interface Props {
  title: string;
  count: number;
  filters: Filters;
  thumbSize: number;
  onFilters: (f: Filters) => void;
  onThumbSize: (px: number) => void;
}

const SIZES: Option<Filters["size"]>[] = [
  { value: "any", label: "Any" },
  { value: "small", label: "Small", hint: "under 50 cm" },
  { value: "medium", label: "Medium", hint: "50 cm – 2 m" },
  { value: "large", label: "Large", hint: "over 2 m" },
];

const TRIS: Option<Filters["tris"]>[] = [
  { value: "any", label: "Any" },
  { value: "1k", label: "Up to 1k" },
  { value: "10k", label: "Up to 10k" },
  { value: "100k", label: "Up to 100k" },
  { value: "more", label: "Over 100k" },
];

const SORTS: Option<Filters["sort"]>[] = [
  { value: "used", label: "Most used" },
  { value: "name", label: "Name" },
  { value: "tris", label: "Triangles" },
  { value: "size", label: "Size" },
];

const THUMB_MIN = 110;
const THUMB_MAX = 260;

function Pill({ on, label, onToggle }: { on: boolean; label: string; onToggle: (on: boolean) => void }) {
  return (
    <button type="button" className={`pill ${on ? "on" : ""}`} aria-pressed={on} onClick={() => onToggle(!on)}>
      <svg className="pill-check" viewBox="0 0 12 12" aria-hidden="true">
        <path d="M2.5 6.2 5 8.5 9.5 3.5" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
      </svg>
      {label}
    </button>
  );
}

export function FilterBar({ title, count, filters, thumbSize, onFilters, onThumbSize }: Props) {
  const set = <K extends keyof Filters>(key: K, value: Filters[K]) => onFilters({ ...filters, [key]: value });
  const fill = ((thumbSize - THUMB_MIN) / (THUMB_MAX - THUMB_MIN)) * 100;

  return (
    <div className="filterbar">
      <div className="filterbar-title">
        <h2>{title}</h2>
        <span className="muted">{count} models</span>
      </div>
      <div className="filterbar-controls">
        <Dropdown label="Size" value={filters.size} options={SIZES} onChange={(v) => set("size", v)} />
        <Dropdown label="Triangles" value={filters.tris} options={TRIS} onChange={(v) => set("tris", v)} />
        <Pill on={filters.nanite} label="Nanite" onToggle={(v) => set("nanite", v)} />
        <Pill on={filters.collision} label="Has collision" onToggle={(v) => set("collision", v)} />
        <span className="filterbar-sep" />
        <Dropdown label="Sort" value={filters.sort} options={SORTS} onChange={(v) => set("sort", v)} />
        <div className="thumb-size" title="Thumbnail size">
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <rect x="3.5" y="3.5" width="9" height="9" rx="2" fill="none" stroke="currentColor" strokeWidth="1.4" />
          </svg>
          <input
            className="slider"
            type="range"
            min={THUMB_MIN}
            max={THUMB_MAX}
            value={thumbSize}
            style={{ "--fill": `${fill}%` } as React.CSSProperties}
            aria-label="Thumbnail size"
            onChange={(e) => onThumbSize(Number(e.target.value))}
          />
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <rect x="1" y="1" width="14" height="14" rx="3" fill="none" stroke="currentColor" strokeWidth="1.4" />
          </svg>
        </div>
      </div>
    </div>
  );
}
