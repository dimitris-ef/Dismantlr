import { useState } from "react";
import { fileUrl } from "../api";
import { formatCount, formatSize } from "../filtering";
import { SpinPreview } from "./SpinPreview";
import { CATEGORIES, targetLabel, type Library, type Model } from "../types";

interface Props {
  library: Library;
  models: Model[];
  sending: boolean;
  onSend: (ids: string[]) => void;
  onOpen3d: (id: string) => void;
  onUserTags: (id: string, tags: string[]) => void;
}

export function DetailPanel({ library, models, sending, onSend, onOpen3d, onUserTags }: Props) {
  if (!models.length) {
    return (
      <aside className="detail detail-empty">
        <p>Select a model to see it here.</p>
        <p className="muted">
          Hover a card to spin the model. Double-click opens the 3D view. Ctrl-click or Shift-click selects several.
        </p>
      </aside>
    );
  }
  return models.length === 1 ? (
    <Single key={models[0].id} {...{ library, sending, onSend, onOpen3d, onUserTags }} model={models[0]} />
  ) : (
    <Multi {...{ library, models, sending, onSend }} />
  );
}

function SendBlock({ library, models, sending, onSend }: Pick<Props, "library" | "models" | "sending" | "onSend">) {
  const toSend = models.filter((m) => !m.sent);
  const files = toSend.reduce((n, m) => n + m.migrateFiles, 0);
  const mb = toSend.reduce((n, m) => n + m.migrateMb, 0);
  const target = targetLabel(library);
  return (
    <div className="send">
      {toSend.length ? (
        <p className="send-summary">
          Up to {files} files · about {mb.toFixed(1)} MB → <strong>{target}</strong>
        </p>
      ) : (
        <p className="send-summary">Its files are already in {target}.</p>
      )}
      {toSend.length ? (
        <button className="btn-primary" disabled={sending} onClick={() => onSend(toSend.map((m) => m.id))}>
          {sending ? "Sending…" : toSend.length > 1 ? `Send ${toSend.length} models to Unreal` : "Send to Unreal"}
        </button>
      ) : (
        <div className="sent-done">✓ In {target}</div>
      )}
    </div>
  );
}

function Single({ library, model: m, sending, onSend, onOpen3d, onUserTags }: Omit<Props, "models"> & { model: Model }) {
  const [draft, setDraft] = useState("");
  const prefabs = library.packs.flatMap((p) => p.prefabs).filter((p) => m.prefabs.includes(p.id));

  const addTag = () => {
    const tag = draft.trim().toLowerCase();
    if (tag && !m.userTags.includes(tag)) onUserTags(m.id, [...m.userTags, tag]);
    setDraft("");
  };

  return (
    <aside className="detail">
      <div className="preview">
        <SpinPreview thumbnail={m.thumbnail} turntable={m.turntable} />
        <button className="btn-overlay" onClick={() => onOpen3d(m.id)}>
          3D view
        </button>
      </div>

      <h2 className="detail-name">{m.displayName}</h2>
      {m.description && <p className="description">{m.description}</p>}
      <p className="muted mono">{m.id}</p>
      <p className="category-line">
        <span className="chip chip-category">{CATEGORIES.find(([id]) => id === m.category)?.[1] ?? m.category}</span>
        <span className="muted">{m.categoryByAi ? "tagged by AI" : "guessed from the name"}</span>
      </p>

      <section>
        <h4>Tags</h4>
        <div className="tags">
          {m.userTags.map((t) => (
            <span key={t} className="chip chip-accent">
              {t}
              <button aria-label={`Remove ${t}`} onClick={() => onUserTags(m.id, m.userTags.filter((x) => x !== t))}>
                ×
              </button>
            </span>
          ))}
          {m.aiTags.map((t) => (
            <span key={`ai-${t}`} className="chip chip-ai" title="Tag from AI tagging">
              {t}
            </span>
          ))}
          {m.autoTags.filter((t) => !m.aiTags.includes(t)).map((t) => (
            <span key={t} className="chip" title="Automatic tag from the name, pack or map">
              {t}
            </span>
          ))}
          <input
            className="tag-input"
            value={draft}
            placeholder="+ tag"
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && addTag()}
            onBlur={addTag}
          />
        </div>
      </section>

      <section>
        <h4>Details</h4>
        <dl className="stats">
          <dt>Triangles</dt>
          <dd>{formatCount(m.triangles)}</dd>
          <dt>Size</dt>
          <dd>{formatSize(m.sizeCm)}</dd>
          <dt>Materials</dt>
          <dd>{m.materials}</dd>
          <dt>LODs</dt>
          <dd>{m.lods}</dd>
          <dt>Nanite</dt>
          <dd>{m.nanite ? "Yes" : "No"}</dd>
          <dt>Collision</dt>
          <dd className={m.collisionShapes ? "" : "warn"}>{m.collisionShapes ? `${m.collisionShapes} shape(s)` : "None"}</dd>
        </dl>
      </section>

      <section>
        <h4>Used in</h4>
        {m.maps.length || prefabs.length ? (
          <ul className="uses">
            {m.maps.map((u) => (
              <li key={u.id}>
                <span>{u.name}</span>
                <span className="muted">{u.count}×</span>
              </li>
            ))}
            {prefabs.map((p) => (
              <li key={p.id}>
                <span>{p.name}</span>
                <span className="muted">prefab</span>
              </li>
            ))}
          </ul>
        ) : (
          <p className="muted">Not placed in any map or prefab of {m.pack}.</p>
        )}
      </section>

      <SendBlock library={library} models={[m]} sending={sending} onSend={onSend} />
    </aside>
  );
}

function Multi({ library, models, sending, onSend }: Pick<Props, "library" | "models" | "sending" | "onSend">) {
  return (
    <aside className="detail">
      <h2 className="detail-name">{models.length} models selected</h2>
      <div className="multi-thumbs">
        {models.slice(0, 12).map((m) => (
          <div key={m.id} className="multi-thumb" title={m.displayName}>
            {m.thumbnail && <img src={fileUrl(m.thumbnail)} alt="" draggable={false} />}
          </div>
        ))}
      </div>
      {models.length > 12 && <p className="muted">and {models.length - 12} more</p>}
      <p className="muted">Shared materials and textures are copied once, so the real total is usually lower.</p>
      <SendBlock library={library} models={models} sending={sending} onSend={onSend} />
    </aside>
  );
}
