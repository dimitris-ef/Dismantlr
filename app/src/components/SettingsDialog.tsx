import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import {
  bridgeInstalled,
  checkSettings,
  detectUnrealInstalls,
  findUnrealProjects,
  getSettings,
  hasApiKey,
  installBridge,
  saveSettings,
  setApiKey,
} from "../api";
import type { ProjectInfo, Settings, SettingsCheck, UnrealInstall } from "../types";

interface Props {
  onClose: () => void;
  /** Close and tag models with Claude: only untagged ones unless `all`. */
  onAiTag: (all: boolean) => void;
  /** `previewsChanged`: the preview settings changed, so existing previews should be rebuilt. */
  onSaved: (previewsChanged: boolean) => void;
}

export function SettingsDialog({ onClose, onSaved, onAiTag }: Props) {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [savedPreviews, setSavedPreviews] = useState<string>("");
  const [check, setCheck] = useState<SettingsCheck | null>(null);
  const [installs, setInstalls] = useState<UnrealInstall[]>([]);
  const [projects, setProjects] = useState<ProjectInfo[] | null>(null);
  const [advanced, setAdvanced] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [keySaved, setKeySaved] = useState<boolean | null>(null);
  const [keyDraft, setKeyDraft] = useState("");
  const [plugin, setPlugin] = useState<"missing" | "installed" | "just-installed" | null>(null);

  useEffect(() => {
    getSettings().then((s) => {
      setSettings(s);
      setSavedPreviews(JSON.stringify(s.previews));
    });
    detectUnrealInstalls().then(setInstalls);
    hasApiKey().then(setKeySaved);
    findUnrealProjects().then(setProjects);
  }, []);

  useEffect(() => {
    if (settings) checkSettings(settings).then(setCheck);
  }, [settings]);

  const targetProject = settings?.targetProject;
  useEffect(() => {
    if (targetProject) bridgeInstalled(targetProject).then((ok) => setPlugin(ok ? "installed" : "missing"));
  }, [targetProject]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  if (!settings) return null;
  type PathKey = Exclude<keyof Settings, "previews">;
  const set = (key: PathKey, value: string) => setSettings({ ...settings, [key]: value });

  const browseFile = async (key: PathKey, name: string, extensions: string[]) => {
    const path = await open({ multiple: false, directory: false, filters: [{ name, extensions }] });
    if (typeof path === "string") set(key, path);
  };
  const browseFolder = async (key: PathKey) => {
    const path = await open({ multiple: false, directory: true, defaultPath: settings[key] });
    if (typeof path === "string") set(key, path);
  };

  const save = async (rebuild = false) => {
    setSaving(true);
    try {
      await saveSettings(settings);
      const p = settings.previews;
      // A smaller cache limit is applied on save; only the other two need previews rendered again.
      const old = JSON.parse(savedPreviews || "{}");
      onSaved(rebuild || p.turntable !== old.turntable || p.keepAll3d !== old.keepAll3d);
    } catch (e) {
      setError(String(e));
      setSaving(false);
    }
  };

  const projectOptions = (current: string) => {
    const list = projects ?? [];
    return (
      <>
        {!list.some((p) => samePath(p.path, current)) && <option value={current}>{current || "Choose a project"}</option>}
        {list.map((p) => (
          <option key={p.path} value={p.path}>
            {p.name} · UE {p.engine ?? "?"} — {shortPath(p.path)}
          </option>
        ))}
      </>
    );
  };

  return (
    <div className="viewer-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="settings" role="dialog" aria-label="Settings">
        <div className="settings-head">
          <h2>Settings</h2>
          <button className="btn-ghost" onClick={onClose}>
            Close
          </button>
        </div>

        <div className="settings-body">
          <Field
            title="Unreal Engine"
            help="Used to dismantle packs and to send models."
            status={check?.unrealVersion ? `UE ${check.unrealVersion} found` : "Not found"}
            ok={!!check?.unrealVersion}
          >
            <select value={settings.unrealCmd} onChange={(e) => set("unrealCmd", e.target.value)}>
              {!installs.some((i) => samePath(i.cmd, settings.unrealCmd)) && (
                <option value={settings.unrealCmd}>{settings.unrealCmd}</option>
              )}
              {installs.map((i) => (
                <option key={i.cmd} value={i.cmd}>
                  UE {i.version} — {shortPath(i.cmd)}
                </option>
              ))}
            </select>
            <button className="btn-ghost" onClick={() => browseFile("unrealCmd", "UnrealEditor-Cmd", ["exe"])}>
              Browse…
            </button>
          </Field>

          <Field
            title="Your game project"
            help="Send to Unreal copies models into this project."
            status={check?.targetEngine ? `UE ${check.targetEngine} project` : "Not found"}
            ok={!!check?.targetEngine}
          >
            <select value={settings.targetProject} onChange={(e) => set("targetProject", e.target.value)}>
              {projectOptions(settings.targetProject)}
            </select>
            <button className="btn-ghost" onClick={() => browseFile("targetProject", "Unreal project", ["uproject"])}>
              Browse…
            </button>
          </Field>
          {projects === null && <p className="muted settings-note">Looking for your Unreal projects in Documents…</p>}
          {check?.targetEngine && plugin && (
            <div className="plugin-row">
              <div>
                <strong>Dismantlr Bridge plugin</strong>
                <p className="muted">
                  {plugin === "missing"
                    ? "Optional. Lets Dismantlr see when this project is open and select sent models in the Content Browser. Adds a small Python plugin to the project's Plugins folder."
                    : plugin === "just-installed"
                      ? "Installed. Restart Unreal (or open the project) to load it."
                      : "Installed in this project."}
                </p>
              </div>
              {plugin === "missing" ? (
                <button
                  className="btn-ghost"
                  onClick={() =>
                    installBridge(settings.targetProject)
                      .then(() => setPlugin("just-installed"))
                      .catch((e) => setError(String(e)))
                  }
                >
                  Install
                </button>
              ) : (
                <span className="field-ok">✓</span>
              )}
            </div>
          )}

          <Field
            title="Library folder"
            help="Where Dismantlr keeps previews, 3D copies and your tags."
            status={check?.libraryPacks != null ? `${check.libraryPacks} pack(s)` : "Empty, will be created"}
            ok
          >
            <input className="path-input" value={settings.libraryDir} onChange={(e) => set("libraryDir", e.target.value)} />
            <button className="btn-ghost" onClick={() => browseFolder("libraryDir")}>
              Browse…
            </button>
          </Field>

          <section className="field">
            <div className="field-head">
              <h4>Previews</h4>
            </div>
            <p className="muted">How much disk space previews may use.</p>
            <label className="check-row">
              <input
                type="checkbox"
                checked={settings.previews.turntable}
                onChange={(e) => setSettings({ ...settings, previews: { ...settings.previews, turntable: e.target.checked } })}
              />
              <span>
                <strong>Spin on hover</strong>
                <span className="muted"> · 24 frames rendered by Unreal, about 0.3 MB per model</span>
              </span>
            </label>
            <label className="check-row">
              <input
                type="checkbox"
                checked={settings.previews.keepAll3d}
                onChange={(e) => setSettings({ ...settings, previews: { ...settings.previews, keepAll3d: e.target.checked } })}
              />
              <span>
                <strong>Make every 3D copy in advance</strong>
                <span className="muted"> · 3D view opens instantly, about 1–3 MB per model</span>
              </span>
            </label>
            <label className="select">
              Keep opened 3D copies up to
              <select
                value={settings.previews.cache3dMb}
                onChange={(e) => setSettings({ ...settings, previews: { ...settings.previews, cache3dMb: Number(e.target.value) } })}
              >
                <option value={100}>100 MB</option>
                <option value={300}>300 MB</option>
                <option value={1000}>1 GB</option>
                <option value={5000}>5 GB</option>
                <option value={0}>No limit</option>
              </select>
            </label>
            <p className="muted">
              Without a copy in advance, the first 3D view of a model takes a second or two (10–20 s for the very first
              one while Unreal starts in the background).
            </p>
            <button
              className="btn-ghost rebuild-btn"
              disabled={saving || !check || check.problems.length > 0}
              onClick={() => save(true)}
            >
              Save and rebuild all previews
            </button>
          </section>

          <section className="field">
            <div className="field-head">
              <h4>AI tagging</h4>
              <span className={keySaved ? "field-ok" : "muted"}>{keySaved ? "✓ Claude API key saved" : "No key yet"}</span>
            </div>
            <p className="muted">
              Claude looks at each model from four sides and adds a category, search tags and a short description. Uses
              your Claude API key with Claude Opus 5.5, roughly a cent per model. The key is kept in the Windows
              Credential Manager. Without a key, you can also ask Claude in chat to tag models through the Dismantlr
              MCP server.
            </p>
            {keySaved ? (
              <div className="key-row">
                <button className="btn-ghost" onClick={() => onAiTag(false)}>
                  Tag models not tagged yet
                </button>
                <button className="btn-ghost" onClick={() => onAiTag(true)}>
                  Re-tag all
                </button>
                <button
                  className="btn-ghost"
                  onClick={() => setApiKey("").then(() => setKeySaved(false)).catch((e) => setError(String(e)))}
                >
                  Remove key
                </button>
              </div>
            ) : (
              <div className="key-row">
                <input
                  className="path-input"
                  type="password"
                  placeholder="Claude API key (sk-ant-…)"
                  value={keyDraft}
                  onChange={(e) => setKeyDraft(e.target.value)}
                />
                <button
                  className="btn-ghost"
                  disabled={!keyDraft.trim()}
                  onClick={() =>
                    setApiKey(keyDraft)
                      .then(() => {
                        setKeyDraft("");
                        setKeySaved(true);
                      })
                      .catch((e) => setError(String(e)))
                  }
                >
                  Save key
                </button>
              </div>
            )}
          </section>

          <button className="advanced-toggle" onClick={() => setAdvanced(!advanced)}>
            {advanced ? "▾" : "▸"} Advanced
          </button>
          {advanced && (
            <Field
              title="Vault project"
              help="Holds the original packs that models are taken from. Use the same engine version as above."
              status={check?.vaultEngine ? `UE ${check.vaultEngine} project` : "Not found"}
              ok={!!check?.vaultEngine}
            >
              <select value={settings.vaultProject} onChange={(e) => set("vaultProject", e.target.value)}>
                {projectOptions(settings.vaultProject)}
              </select>
              <button className="btn-ghost" onClick={() => browseFile("vaultProject", "Unreal project", ["uproject"])}>
                Browse…
              </button>
            </Field>
          )}

          {!!check?.problems.length && (
            <div className="problems">
              {check.problems.map((p) => (
                <p key={p}>⚠ {p}</p>
              ))}
            </div>
          )}
          {error && <p className="problems">Could not save: {error}</p>}
        </div>

        <div className="settings-foot">
          <button className="btn-ghost" onClick={onClose}>
            Cancel
          </button>
          <button
            className="btn-primary"
            disabled={saving || !check || check.problems.length > 0}
            title={check?.problems.length ? "Fix the warnings above first" : undefined}
            onClick={() => save()}
          >
            {saving ? "Saving…" : "Save"}
          </button>
        </div>
      </div>
    </div>
  );
}

function Field(props: { title: string; help: string; status: string; ok: boolean; children: React.ReactNode }) {
  return (
    <section className="field">
      <div className="field-head">
        <h4>{props.title}</h4>
        <span className={props.ok ? "field-ok" : "field-bad"}>
          {props.ok ? "✓" : "✗"} {props.status}
        </span>
      </div>
      <p className="muted">{props.help}</p>
      <div className="field-row">{props.children}</div>
    </section>
  );
}

const samePath = (a: string, b: string) => a.replace(/\//g, "\\").toLowerCase() === b.replace(/\//g, "\\").toLowerCase();

/** `C:\Users\Name\Documents\Unreal Projects\X\X.uproject` -> `…\Unreal Projects\X\X.uproject` */
const shortPath = (p: string) => {
  const parts = p.split(/[\\/]/);
  return parts.length > 4 ? "…\\" + parts.slice(-3).join("\\") : p;
};
