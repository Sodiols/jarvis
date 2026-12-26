// The characters in every state, and the job card: npm run dev, then /tests/gallery/people.html
import { createRoot } from "react-dom/client";
import { Character, CHARACTERS } from "../../src/Character.tsx";
import { JobCard } from "../../src/JobCard.tsx";
import type { CoreState, Task } from "../../src/state.ts";
import "../../src/index.css";

const STATES: [CoreState, number][] = [["READY", 0], ["LISTENING", 0.6], ["THINKING", 0], ["SPEAKING", 0.7], ["EXECUTING", 0], ["AWAITING_AUTHORIZATION", 0], ["ERROR", 0], ["DORMANT", 0]];
const job = { id: 1, request: "x", status: "RUNNING", progress: "typing \"One agent\"", data: { goal: "Add the five videos from my document as info cards", used: 14, most: 80, notes: [], log: [], now: "", paused: false, steps: [{ text: "Read the document", seen: "five lines" }, { text: "Add card one", seen: "it is at 1:22" }, { text: "Add card two", seen: "" }, { text: "Check all five", seen: "" }] } } as unknown as Task;
createRoot(document.getElementById("root")!).render(
  <div style={{ padding: 18, display: "grid", gap: 10 }}>
    {CHARACTERS.map((c) => <div key={c.id} style={{ display: "flex", gap: 14, alignItems: "center" }}><b style={{ width: 60 }}>{c.name}</b>{STATES.map(([s, l]) => <div key={s} style={{ textAlign: "center", fontSize: 11 }}><Character look={c.id} size={92} state={s} level={l} />{s.toLowerCase().slice(0, 14)}</div>)}<Character look={c.id} size={40} state="SPEAKING" level={0.5} /></div>)}
    <div className="companion" style={{ width: "34rem" }}><JobCard task={job} send={() => {}} cancel={() => {}} /></div>
  </div>);
