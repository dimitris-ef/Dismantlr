import { useEffect, useRef, useState } from "react";
import { addPack, onPackProgress } from "./api";
import { formatBytes } from "./components/AddPacksDialog";
import type { Job, PackProgress } from "./types";

interface QueuedPack {
  name: string;
  path: string;
}

/**
 * Adds packs one at a time (each one runs Unreal), reporting progress as a status-bar job.
 * Progress from rebuilding an existing pack's previews is shown here too.
 */
export function usePackQueue(onPackAdded: () => Promise<unknown>) {
  const [queue, setQueue] = useState<QueuedPack[]>([]);
  const [job, setJob] = useState<Job | null>(null);
  const running = useRef(false);
  const waiting = useRef(0);
  waiting.current = Math.max(queue.length - 1, 0);
  const adding = useRef<string[]>([]);
  adding.current = queue.map((p) => p.name);

  useEffect(() => {
    const unlisten = onPackProgress((p) => setJob(progressJob(p, waiting.current, adding.current.includes(p.pack))));
    return () => {
      unlisten.then((stop) => stop());
    };
  }, []);

  useEffect(() => {
    const next = queue[0];
    if (!next || running.current) return;
    running.current = true;
    setJob({ state: "running", message: `Adding ${next.name}…`, fraction: 0 });
    addPack(next.path)
      .then(async (added) => {
        await onPackAdded();
        setJob({
          state: "done",
          message: `Added ${added.name} · ${added.models} models in ${Math.ceil(added.seconds / 60)} min`,
        });
      })
      .catch((e) => setJob({ state: "error", message: `Could not add ${next.name}: ${e}` }))
      .finally(() => {
        running.current = false;
        setQueue((q) => q.slice(1));
      });
  }, [queue, onPackAdded]);

  const enqueue = (packs: QueuedPack[]) =>
    setQueue((q) => [...q, ...packs.filter((p) => !q.some((x) => x.path === p.path))]);

  return { queued: queue.map((p) => p.name), job, enqueue, clearJob: () => setJob(null) };
}

function progressJob(p: PackProgress, waiting: number, isNew: boolean): Job {
  const more = waiting ? ` · ${waiting} more waiting` : "";
  const verb = isNew ? "Adding" : "Updating";
  const fraction = p.total ? p.done / p.total : 0;
  switch (p.stage) {
    case "copy":
      return { state: "running", fraction, message: `${verb} ${p.pack}: copying ${formatBytes(p.done)} of ${formatBytes(p.total)}${more}` };
    case "scan":
      return { state: "running", message: `${verb} ${p.pack}: finding models in its maps…${more}` };
    case "tagging":
      return { state: "running", fraction, message: `AI tagging: ${p.done} of ${p.total} models${more}` };
    case "previews":
      return {
        state: "running",
        fraction,
        message:
          p.done === 0
            ? `${verb} ${p.pack}: preparing previews (the first one compiles shaders and can take a few minutes)${more}`
            : `${verb} ${p.pack}: previews ${p.done} of ${p.total}${more}`,
      };
  }
}
