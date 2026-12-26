import type { Job } from "./api.ts";
import { button } from "./Approval.tsx";
import type { Task } from "./state.ts";

/** A long job as it goes on: its plan, what has been checked, and what he is doing right now. */
export function JobCard({ task, send, cancel }: { task: Task; send: (request: string) => unknown; cancel: () => unknown }) {
  const job = task.data as unknown as Job | null;
  const steps = job?.steps ?? [], done = steps.filter((s) => s.seen).length, now = steps.findIndex((s) => !s.seen);
  return (
    <section className="job" aria-label="Long job" data-testid="job" data-paused={job?.paused ?? false}>
      <header>
        <p className="min-w-0 flex-1 truncate" title={job?.goal}>{job?.goal ?? task.request}</p>
        {steps.length > 0 && <span className="text-muted">{done} of {steps.length}</span>}
      </header>
      {steps.length > 0 && <div className="job-bar" role="progressbar" aria-valuemin={0} aria-valuemax={steps.length} aria-valuenow={done}><i style={{ width: `${(done / steps.length) * 100}%` }} /></div>}
      <ol>
        {steps.map((s, i) => (
          <li key={s.text} data-state={s.seen ? "done" : i === now ? "now" : "later"} title={s.seen || undefined}>
            <svg viewBox="0 0 16 16" aria-hidden="true">{s.seen ? <path d="M3.5 8.5l3 3 6-7" /> : <circle cx="8" cy="8" r="4" />}</svg>
            <span>{s.text}</span>
          </li>
        ))}
      </ol>
      <footer>
        <p className="min-w-0 flex-1 truncate text-muted" data-testid="job-now">{job?.paused ? "Paused" : task.progress ?? job?.now}</p>
        <button className={button} onClick={() => void send(job?.paused ? "resume the job" : "pause the job")}>{job?.paused ? "Resume" : "Pause"}</button>
        <button className={button} onClick={() => void cancel()}>Stop</button>
      </footer>
    </section>
  );
}
