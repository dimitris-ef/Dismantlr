import { useCallback, useEffect, useMemo, useState } from "react";
import {
  aiTag,
  connectEditor,
  dropOnUnreal,
  ensure3d,
  loadLibrary,
  openEditors,
  rebuildPreviews,
  sendToUnreal,
  setUserTags,
} from "./api";
import { AddPacksDialog } from "./components/AddPacksDialog";
import { DetailPanel } from "./components/DetailPanel";
import { FilterBar } from "./components/FilterBar";
import { Grid } from "./components/Grid";
import { SettingsDialog } from "./components/SettingsDialog";
import { Sidebar } from "./components/Sidebar";
import { StatusBar } from "./components/StatusBar";
import { TopBar } from "./components/TopBar";
import { Viewer3D } from "./components/Viewer3D";
import { viewTitle, visibleModels } from "./filtering";
import { targetLabel, type Filters, type Job, type Library, type OpenEditor, type View } from "./types";
import { usePackQueue } from "./usePackQueue";

const DEFAULT_FILTERS: Filters = { size: "any", tris: "any", nanite: false, collision: false, sort: "used" };

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

export default function App() {
  const [library, setLibrary] = useState<Library | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [view, setView] = useState<View>({ kind: "all" });
  const [query, setQuery] = useState("");
  const [chips, setChips] = useState<string[]>([]);
  const [filters, setFilters] = useState<Filters>(DEFAULT_FILTERS);
  const [thumbSize, setThumbSize] = useState(160);
  const [selected, setSelected] = useState<string[]>([]);
  const [viewer, setViewer] = useState<string | null>(null);
  const [job, setJob] = useState<Job | null>(null);
  const [sending, setSending] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [addOpen, setAddOpen] = useState(false);

  const reload = useCallback(
    () =>
      loadLibrary()
        .then(setLibrary)
        .catch((e) => setLoadError(String(e))),
    [],
  );
  useEffect(() => {
    reload();
    // Claude can change the library from chat (MCP: tags, sends), so pick that up when the window is focused.
    window.addEventListener("focus", reload);
    return () => window.removeEventListener("focus", reload);
  }, [reload]);
  const packs = usePackQueue(reload);

  // Unreal Editors open right now (with or without the Bridge plugin), the target first.
  const [editors, setEditors] = useState<OpenEditor[]>([]);
  const pollEditors = useCallback(
    () =>
      openEditors()
        .then(setEditors)
        .catch(() => setEditors([])),
    [],
  );
  useEffect(() => {
    pollEditors();
    const timer = setInterval(pollEditors, 3000);
    return () => clearInterval(timer);
  }, [pollEditors]);

  const [connecting, setConnecting] = useState(false);
  const onConnect = async (editor: OpenEditor) => {
    setConnecting(true);
    const installing = !editor.bridge && !editor.pluginInstalled;
    try {
      await connectEditor(editor.project, true);
      await Promise.all([reload(), pollEditors()]);
      setSelected([]);
      const version = editor.engine ? ` (UE ${editor.engine.split(".").slice(0, 2).join(".")})` : "";
      setJob({
        state: "done",
        message: installing
          ? `Connected to ${editor.name}${version} · installed the Dismantlr plugin: restart Unreal once to load it`
          : `Connected to ${editor.name}${version}`,
      });
    } catch (e) {
      setJob({ state: "error", message: `Could not connect to ${editor.name}: ${e}` });
    } finally {
      setConnecting(false);
    }
  };

  const visible = useMemo(
    () => (library ? visibleModels(library, view, query, chips, filters) : []),
    [library, view, query, chips, filters],
  );

  const onCardClick = (id: string, e: React.MouseEvent) => {
    if (e.ctrlKey || e.metaKey) {
      setSelected((s) => (s.includes(id) ? s.filter((x) => x !== id) : [...s, id]));
    } else if (e.shiftKey && selected.length) {
      const ids = visible.map((m) => m.id);
      const [a, b] = [ids.indexOf(selected[selected.length - 1]), ids.indexOf(id)].sort((x, y) => x - y);
      setSelected(ids.slice(a, b + 1));
    } else {
      setSelected([id]);
    }
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // The 3D viewer handles its own keys; Esc there should close it, not also clear the selection.
      if (viewer || settingsOpen || addOpen || (e.target as HTMLElement).tagName === "INPUT") return;
      if (e.key === "Escape") setSelected([]);
      if (e.key === "a" && e.ctrlKey) {
        e.preventDefault();
        setSelected(visible.map((m) => m.id));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [visible, viewer, settingsOpen, addOpen]);

  const onSend = async (ids: string[]) => {
    if (!library) return;
    const names = library.models.filter((m) => ids.includes(m.id)).map((m) => m.displayName);
    const label = names.length === 1 ? names[0] : `${names.length} models`;
    setSending(true);
    setJob({ state: "running", message: `Sending ${label} to ${targetLabel(library)}…` });
    try {
      const r = await sendToUnreal(ids);
      const missing = r.missingAfterMigrate.length ? ` · ${r.missingAfterMigrate.length} missing!` : "";
      const shown = r.revealed ? " · selected in Unreal's Content Browser" : "";
      setJob({
        state: r.missingAfterMigrate.length ? "error" : "done",
        message: `Sent ${label} to ${targetLabel(library)} · ${plural(r.copied.length, "file")} copied, ${r.alreadyInTarget.length} reused${missing}${shown}`,
      });
      await reload();
    } catch (e) {
      setJob({ state: "error", message: `Send failed: ${e}` });
    } finally {
      setSending(false);
    }
  };

  // Dragging cards out of the window: release over an Unreal Editor to send them there.
  const [dragging, setDragging] = useState<string[] | null>(null);
  const onDragOut = async (id: string, phase: "start" | "end") => {
    const ids = selected.includes(id) ? selected : [id];
    if (phase === "start") {
      setDragging(ids);
      return;
    }
    setDragging(null);
    try {
      const r = await dropOnUnreal(ids);
      if (!r) return; // released back over Dismantlr
      const shown = r.revealed ? " · selected in its Content Browser" : "";
      setJob({
        state: r.missingAfterMigrate.length ? "error" : "done",
        message: `Dropped ${ids.length === 1 ? "1 model" : `${ids.length} models`} into ${r.project} · ${plural(r.copied.length, "file")} copied, ${r.alreadyInTarget.length} reused${shown}`,
      });
      await reload();
    } catch (e) {
      setJob({ state: "error", message: String(e) });
    }
  };

  // 3D copies are made on first use by a background Unreal, then cached.
  const open3d = async (id: string) => {
    const model = library?.models.find((m) => m.id === id);
    if (!model) return;
    // Always ask: the cache limit may have removed a copy the library still lists. A cached copy returns at once.
    let showedProgress = false;
    const slow = setTimeout(() => {
      showedProgress = true;
      setJob({
        state: "running",
        message: `Preparing the 3D view of ${model.displayName}… (the first one starts Unreal in the background, 10–20 s)`,
      });
    }, 300);
    try {
      const glb = await ensure3d(id);
      setLibrary((lib) => lib && { ...lib, models: lib.models.map((m) => (m.id === id ? { ...m, glb } : m)) });
      if (showedProgress) setJob(null);
      setViewer(id);
    } catch (e) {
      setJob({ state: "error", message: `Could not prepare the 3D view: ${e}` });
    } finally {
      clearTimeout(slow);
    }
  };

  const onRebuildPreviews = async () => {
    setJob({ state: "running", message: "Rebuilding previews…" });
    try {
      await rebuildPreviews();
      await reload();
      setJob({ state: "done", message: "Previews rebuilt" });
    } catch (e) {
      setJob({ state: "error", message: `Could not rebuild previews: ${e}` });
    } finally {
      packs.clearJob();
    }
  };

  const runAiTag = async (all: boolean) => {
    setSettingsOpen(false);
    setJob({ state: "running", message: "AI tagging…" });
    try {
      const r = await aiTag(all);
      await reload();
      const extra = [
        r.skipped ? `${r.skipped} skipped` : "",
        r.failed ? `${r.failed} failed${r.firstError ? `: ${r.firstError}` : ""}` : "",
      ].filter(Boolean);
      setJob({
        state: r.failed && !r.tagged ? "error" : "done",
        message: `AI tagged ${plural(r.tagged, "model")}${extra.length ? ` · ${extra.join(" · ")}` : ""}`,
      });
    } catch (e) {
      setJob({ state: "error", message: `AI tagging failed: ${e}` });
    } finally {
      packs.clearJob();
    }
  };

  const onUserTags = async (id: string, tags: string[]) => {
    setLibrary((lib) => lib && { ...lib, models: lib.models.map((m) => (m.id === id ? { ...m, userTags: tags } : m)) });
    await setUserTags(id, tags).catch((e) => setJob({ state: "error", message: `Could not save tags: ${e}` }));
  };

  if (loadError) {
    return (
      <div className="splash">
        <h2>Could not open the library</h2>
        <p className="mono">{loadError}</p>
      </div>
    );
  }
  if (!library) return <div className="splash">Loading library…</div>;

  const selectedModels = library.models.filter((m) => selected.includes(m.id));
  const viewerModel = library.models.find((m) => m.id === viewer);

  return (
    <div className="app">
      <TopBar
        query={query}
        chips={chips}
        targetName={library.target.name}
        targetEngine={library.target.engine}
        editors={editors}
        connecting={connecting}
        onQuery={setQuery}
        onChips={setChips}
        onConnect={onConnect}
        onSettings={() => setSettingsOpen(true)}
      />
      <Sidebar
        library={library}
        view={view}
        onAddPacks={() => setAddOpen(true)}
        onView={(v) => {
          setView(v);
          setSelected([]);
        }}
      />
      <main className="main">
        <FilterBar
          title={viewTitle(view, library, targetLabel(library))}
          count={visible.length}
          filters={filters}
          thumbSize={thumbSize}
          onFilters={setFilters}
          onThumbSize={setThumbSize}
        />
        <Grid
          models={visible}
          selected={selected}
          thumbSize={thumbSize}
          onClick={onCardClick}
          onOpen3d={open3d}
          onDragOut={onDragOut}
          libraryEmpty={library.models.length === 0}
          onSettings={() => setSettingsOpen(true)}
          onAddPacks={() => setAddOpen(true)}
        />
      </main>
      <DetailPanel
        library={library}
        models={selectedModels}
        sending={sending}
        onSend={onSend}
        onOpen3d={open3d}
        onUserTags={onUserTags}
      />
      <StatusBar library={library} jobs={[packs.job, job]} />
      {dragging && (
        <div className="drag-hint">
          Release over an Unreal Editor window to send {dragging.length === 1 ? "this model" : `${dragging.length} models`} there
        </div>
      )}
      {viewerModel && <Viewer3D model={viewerModel} onClose={() => setViewer(null)} />}
      {addOpen && (
        <AddPacksDialog
          queued={packs.queued}
          onClose={() => setAddOpen(false)}
          onAdd={(list) => {
            packs.enqueue(list);
            setAddOpen(false);
          }}
        />
      )}
      {settingsOpen && (
        <SettingsDialog
          onClose={() => setSettingsOpen(false)}
          onAiTag={runAiTag}
          onSaved={async (previewsChanged) => {
            setSettingsOpen(false);
            setSelected([]);
            await reload();
            setJob({ state: "done", message: "Settings saved" });
            if (previewsChanged) await onRebuildPreviews();
          }}
        />
      )}
    </div>
  );
}
