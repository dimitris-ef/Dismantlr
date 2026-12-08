import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useMemo, useState } from "react";
import { findPackSources } from "../api";
import type { PackSource, PackSources } from "../types";

interface Props {
  queued: string[];
  onClose: () => void;
  onAdd: (packs: { name: string; path: string }[]) => void;
}

export const formatBytes = (n: number) =>
  n >= 1e9 ? `${(n / 1e9).toFixed(1)} GB` : n >= 1e6 ? `${Math.round(n / 1e6)} MB` : `${Math.round(n / 1e3)} KB`;

export function AddPacksDialog({ queued, onClose, onAdd }: Props) {
  const [found, setFound] = useState<PackSources | null>(null);
  const [picked, setPicked] = useState<string[]>([]);
  const [filter, setFilter] = useState("");

  useEffect(() => {
    findPackSources().then(setFound);
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const unavailable = (s: PackSource) =>
    s.inLibrary ? "In library" : queued.includes(s.name) ? "Queued" : s.problem;

  const shown = useMemo(() => {
    const words = filter.toLowerCase().split(/\s+/).filter(Boolean);
    return (found?.sources ?? []).filter((s) =>
      words.every((w) => s.name.toLowerCase().includes(w) || s.project.toLowerCase().includes(w)),
    );
  }, [found, filter]);

  const pickedSources = (found?.sources ?? []).filter((s) => picked.includes(s.path));
  const pickedBytes = pickedSources.reduce((n, s) => n + s.bytes, 0);
  const tooBig = found?.vaultFreeBytes != null && pickedBytes > found.vaultFreeBytes;

  const toggle = (s: PackSource) =>
    setPicked((p) => (p.includes(s.path) ? p.filter((x) => x !== s.path) : [...p, s.path]));

  const browse = async () => {
    const path = await open({ multiple: false, directory: true, title: "Pick a pack folder inside a project's Content folder" });
    if (typeof path === "string") {
      onAdd([{ name: path.split(/[\\/]/).pop() ?? path, path }]);
    }
  };

  return (
    <div className="viewer-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="settings add-packs" role="dialog" aria-label="Add packs">
        <div className="settings-head">
          <h2>Add packs</h2>
          <input
            className="path-input add-filter"
            placeholder="Filter packs or projects"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
          />
          <button className="btn-ghost" onClick={onClose}>
            Close
          </button>
        </div>

        <div className="settings-body">
          <p className="muted">
            Packs found in your Unreal projects. Dismantlr copies each one into its vault, finds every model and renders
            previews. The pack in your project is not changed.
          </p>
          {!found ? (
            <p className="muted">Looking through your Unreal projects…</p>
          ) : (
            <table className="pack-table">
              <thead>
                <tr>
                  <th />
                  <th>Pack</th>
                  <th>From project</th>
                  <th className="num">Maps</th>
                  <th className="num">Assets</th>
                  <th className="num">Size</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {shown.map((s) => {
                  const reason = unavailable(s);
                  return (
                    <tr key={s.path} className={reason ? "disabled" : ""} onClick={() => !reason && toggle(s)}>
                      <td>
                        <input type="checkbox" disabled={!!reason} checked={picked.includes(s.path)} readOnly />
                      </td>
                      <td className="pack-name">{s.name}</td>
                      <td className="muted">
                        {s.project} · UE {s.engine ?? "?"}
                        {s.copies > 1 && <span className="copies" title="Same pack name found in other projects too"> +{s.copies - 1} {s.copies === 2 ? "copy" : "copies"}</span>}
                      </td>
                      <td className="num">{s.maps}</td>
                      <td className="num">{s.assets}</td>
                      <td className="num">{formatBytes(s.bytes)}</td>
                      <td className="pack-status">{reason}</td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>

        <div className="settings-foot add-foot">
          <button className="btn-ghost" onClick={browse}>
            Other folder…
          </button>
          <span className={tooBig ? "warn" : "muted"}>
            {picked.length ? `${picked.length} selected · ${formatBytes(pickedBytes)} to copy` : "Nothing selected"}
            {found?.vaultFreeBytes != null && ` · ${formatBytes(found.vaultFreeBytes)} free on the vault drive`}
          </span>
          <button
            className="btn-primary"
            disabled={!picked.length || tooBig}
            onClick={() => onAdd(pickedSources.map((s) => ({ name: s.name, path: s.path })))}
          >
            {picked.length > 1 ? `Add ${picked.length} packs` : "Add pack"}
          </button>
        </div>
      </div>
    </div>
  );
}
