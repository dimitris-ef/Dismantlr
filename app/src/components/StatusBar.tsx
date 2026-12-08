import type { Job, Library } from "../types";

export function StatusBar({ library, jobs }: { library: Library; jobs: (Job | null)[] }) {
  const environments = library.packs.reduce((n, p) => n + p.environments.length, 0);
  const prefabs = library.packs.reduce((n, p) => n + p.prefabs.length, 0);
  return (
    <footer className="statusbar">
      <span>
        {library.packs.length} {library.packs.length === 1 ? "pack" : "packs"} · {library.models.length} models ·{" "}
        {environments} environments · {prefabs} prefabs
      </span>
      <span className="jobs">
        {jobs.map(
          (job, i) =>
            job && (
              <span key={i} className={`job job-${job.state}`}>
                {job.state === "running" && (
                  <span className={`progress ${job.fraction === undefined ? "indeterminate" : ""}`}>
                    {job.fraction !== undefined && <span className="progress-fill" style={{ width: `${job.fraction * 100}%` }} />}
                  </span>
                )}
                {job.message}
              </span>
            ),
        )}
      </span>
    </footer>
  );
}
