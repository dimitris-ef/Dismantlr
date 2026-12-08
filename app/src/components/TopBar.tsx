import { useEffect, useRef, useState } from "react";
import type { OpenEditor } from "../types";

interface Props {
  query: string;
  chips: string[];
  targetName: string;
  targetEngine: string | null;
  editors: OpenEditor[];
  connecting: boolean;
  onQuery: (q: string) => void;
  onChips: (chips: string[]) => void;
  onConnect: (editor: OpenEditor) => void;
  onSettings: () => void;
}

const shortVersion = (v: string | null) => (v ? v.split(".").slice(0, 2).join(".") : "?");

function PlugIcon() {
  return (
    <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
      <path
        d="M6 1.5v3M10 1.5v3M4 4.5h8v2.5a4 4 0 0 1-8 0V4.5ZM8 11v3.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** What the target's status dot and label say. */
function targetState(target: OpenEditor | undefined): { dot: string; label: string; title: string } {
  if (!target) {
    return { dot: "", label: "Editor closed", title: "The target project isn't open in Unreal. Sending still works." };
  }
  if (target.bridge) {
    return {
      dot: "on",
      label: "Open in Unreal",
      title: "Connected: sent models appear in its Content Browser, and Claude can place them in the level.",
    };
  }
  return {
    dot: "half",
    label: target.pluginInstalled ? "Restart Unreal" : "Plugin missing",
    title: target.pluginInstalled
      ? "The Dismantlr plugin is installed and loads the next time Unreal starts."
      : "Open in Unreal, but without the Dismantlr plugin. Sending works; selecting and placing models needs the plugin.",
  };
}

export function TopBar(props: Props) {
  const { query, chips, targetName, targetEngine, editors, connecting, onQuery, onChips, onConnect, onSettings } = props;
  const input = useRef<HTMLInputElement>(null);
  const menuRoot = useRef<HTMLDivElement>(null);
  const [menuOpen, setMenuOpen] = useState(false);

  const target = editors.find((e) => e.isTarget);
  const others = editors.filter((e) => !e.isTarget && !e.problem);
  // Offer a one-click connect when the target isn't open but exactly one usable editor is.
  const suggestion = !target && others.length === 1 ? others[0] : null;
  const state = targetState(target);

  useEffect(() => {
    if (!menuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (!menuRoot.current?.contains(e.target as Node)) setMenuOpen(false);
    };
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setMenuOpen(false);
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [menuOpen]);

  const onKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    const word = query.trim().toLowerCase();
    if (e.key === "Enter" && word) {
      if (!chips.includes(word)) onChips([...chips, word]);
      onQuery("");
    } else if (e.key === "Backspace" && !query && chips.length) {
      onChips(chips.slice(0, -1));
    } else if (e.key === "Escape") {
      onQuery("");
      input.current?.blur();
    }
  };

  const connect = (editor: OpenEditor) => {
    setMenuOpen(false);
    onConnect(editor);
  };

  return (
    <header className="topbar">
      <div className="brand">Dismantlr</div>
      <div className="search" onClick={() => input.current?.focus()}>
        <svg className="search-icon" viewBox="0 0 16 16" aria-hidden="true">
          <circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" strokeWidth="1.5" />
          <path d="M10.5 10.5L14 14" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
        </svg>
        {chips.map((c) => (
          <span key={c} className="chip chip-accent">
            {c}
            <button aria-label={`Remove ${c}`} onClick={() => onChips(chips.filter((x) => x !== c))}>
              ×
            </button>
          </span>
        ))}
        <input
          ref={input}
          value={query}
          placeholder={chips.length ? "Add a tag…" : "Search models and tags · Enter makes a tag chip"}
          onChange={(e) => onQuery(e.target.value)}
          onKeyDown={onKeyDown}
        />
      </div>

      <div className="target-area" ref={menuRoot}>
        {suggestion && (
          <button
            className="connect-btn"
            disabled={connecting}
            title={`Make ${suggestion.name} the target project${suggestion.pluginInstalled ? "" : " and install the Dismantlr plugin in it"}`}
            onClick={() => connect(suggestion)}
          >
            <PlugIcon />
            {connecting ? "Connecting…" : `Connect to ${suggestion.name}`}
          </button>
        )}
        <button
          className={`target ${menuOpen ? "open" : ""}`}
          title={state.title}
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          onClick={() => setMenuOpen((o) => !o)}
        >
          <span className={`status-dot ${state.dot}`} />
          <span className="target-label">Target</span>
          <span className="target-name">{targetName || "Not chosen"}</span>
          {targetName && <span className="target-engine">UE {targetEngine ?? "?"}</span>}
          <span className="target-label">{state.label}</span>
          <svg className="dropdown-chevron" viewBox="0 0 12 12" aria-hidden="true">
            <path d="M3 4.5 6 7.5 9 4.5" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        </button>

        {menuOpen && (
          <div className="target-menu" role="menu">
            <div className="target-menu-head">Open in Unreal Engine</div>
            {editors.length === 0 && (
              <p className="target-menu-empty">No Unreal Editor is open. Open your project in Unreal and it shows up here.</p>
            )}
            {editors.map((e) => (
              <div key={e.pid} className={`editor-row ${e.isTarget ? "current" : ""}`}>
                <span className={`status-dot ${e.bridge ? "on" : e.problem ? "" : "half"}`} />
                <div className="editor-info">
                  <div>
                    <strong>{e.name}</strong>
                    <span className="target-engine">UE {shortVersion(e.engine)}</span>
                  </div>
                  <div className="editor-sub">
                    {e.problem ??
                      (e.bridge
                        ? "Plugin running"
                        : e.pluginInstalled
                          ? "Plugin installed · restart Unreal to load it"
                          : "No Dismantlr plugin yet · Connect installs it")}
                  </div>
                </div>
                {e.isTarget ? (
                  !e.bridge && !e.pluginInstalled ? (
                    <button className="btn-ghost small" disabled={connecting} onClick={() => connect(e)}>
                      Install plugin
                    </button>
                  ) : (
                    <span className="editor-current">Target</span>
                  )
                ) : (
                  <button className="btn-primary small" disabled={!!e.problem || connecting} onClick={() => connect(e)}>
                    Connect
                  </button>
                )}
              </div>
            ))}
            <button
              className="target-menu-foot"
              onClick={() => {
                setMenuOpen(false);
                onSettings();
              }}
            >
              Choose a project that isn't open… <span className="muted">Settings</span>
            </button>
          </div>
        )}
      </div>

      <button className="icon-btn" aria-label="Settings" title="Settings" onClick={onSettings}>
        <svg viewBox="0 0 24 24" width="17" height="17" aria-hidden="true">
          <path
            fill="currentColor"
            d="M19.4 13a7.6 7.6 0 0 0 0-2l2.1-1.6-2-3.4-2.5 1a7.4 7.4 0 0 0-1.7-1L15 3.3h-4l-.4 2.7a7.4 7.4 0 0 0-1.7 1l-2.5-1-2 3.4L6.6 11a7.6 7.6 0 0 0 0 2l-2.1 1.6 2 3.4 2.5-1c.5.4 1.1.8 1.7 1l.4 2.7h4l.4-2.7c.6-.2 1.2-.6 1.7-1l2.5 1 2-3.4L19.4 13ZM13 15.5a3.5 3.5 0 1 1 0-7 3.5 3.5 0 0 1 0 7Z"
            transform="translate(-1 0)"
          />
        </svg>
      </button>
    </header>
  );
}
