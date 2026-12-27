import type { CoreState } from "./state.ts";

export const look: Record<CoreState, { color: string; label: string; outer: number; inner: number }> = {
  DORMANT: { color: "var(--color-muted)", label: "Paused", outer: 90, inner: 90 },
  READY: { color: "var(--color-accent)", label: "Ready", outer: 0, inner: 0 },
  CONNECTING: { color: "var(--color-accent)", label: "Connecting", outer: 30, inner: -30 },
  LISTENING: { color: "var(--color-ink)", label: "Listening", outer: 0, inner: 0 },
  THINKING: { color: "var(--color-accent)", label: "Thinking", outer: 0, inner: 0 },
  UNDERSTANDING: { color: "var(--color-accent)", label: "Reading your request", outer: 20, inner: -40 },
  AWAITING_AUTHORIZATION: { color: "var(--color-warn)", label: "Needs your answer", outer: 45, inner: -135 },
  SEARCHING: { color: "var(--color-accent)", label: "Searching the internet", outer: 0, inner: 0 },
  READING_SCREEN: { color: "var(--color-accent)", label: "Looking at your screen", outer: 0, inner: 0 },
  RECORDING: { color: "var(--color-bad)", label: "Recording your screen", outer: 0, inner: 0 },
  EXECUTING: { color: "var(--color-accent)", label: "Working", outer: 0, inner: 0 },
  VERIFYING: { color: "var(--color-accent)", label: "Checking the result", outer: 0, inner: 0 },
  SPEAKING: { color: "var(--color-accent)", label: "Speaking", outer: 60, inner: -60 },
  COMPLETED: { color: "var(--color-ok)", label: "Done", outer: 0, inner: 180 },
  UNSURE: { color: "var(--color-warn)", label: "Not confirmed", outer: 20, inner: 200 },
  INTERRUPTED: { color: "var(--color-muted)", label: "Cancelled", outer: -45, inner: 45 },
  ERROR: { color: "var(--color-bad)", label: "Something needs attention", outer: -30, inner: 60 },
};

/** Two open rings around a point. Their gaps line up differently in each state. */
export function Core({ state, level }: { state: CoreState; level: number }) {
  const { color, label, outer, inner } = look[state];
  return (
    <div className="flex items-center gap-4">
      <svg className="core size-10 shrink-0" data-state={state} viewBox="0 0 100 100" aria-hidden="true">
        <g className="outer" style={{ transform: `rotate(${outer}deg)` }}>
          <circle cx="50" cy="50" r="42" fill="none" stroke={color} strokeWidth="3" strokeLinecap="round" pathLength="100" strokeDasharray="80 20" />
        </g>
        <g className="inner" style={{ transform: `rotate(${inner}deg) scale(${state === "LISTENING" ? 1 + level * 0.45 : 1})` }}>
          <circle cx="50" cy="50" r="25" fill="none" stroke={color} strokeWidth="3" strokeLinecap="round" opacity="0.55" pathLength="100" strokeDasharray="70 30" />
        </g>
        <circle cx="50" cy="50" r="6" fill="var(--color-ink)" opacity={state === "DORMANT" ? 0.3 : 1} />
      </svg>
      <p role="status" className="text-lg" data-testid="core-label">{label}</p>
    </div>
  );
}
