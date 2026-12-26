import { emit } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import { api, type Config, type KnownFolder } from "./api.ts";
import { button, type Attempt } from "./Approval.tsx";

/** The folders he has read, how much he found there, and what he couldn't read. */
export function KnowledgePage({ config, attempt, setConfig }: { config: Config; attempt: Attempt; setConfig: (c: Config) => void }) {
  const [folders, setFolders] = useState<KnownFolder[]>();
  const [reading, setReading] = useState(false);
  const [said, setSaid] = useState("");
  const load = useCallback(() => api.knowledge().then(setFolders, () => {}), []);
  useEffect(() => { void load(); }, [load, config.knowledge_folders.length]);
  const read = async () => {
    setReading(true); setSaid("");
    // The numbers grow while he reads.
    const timer = setInterval(() => void load(), 1200);
    await attempt(async () => { const r = await api.readKnowledge(); setSaid(`${r.new} read, ${r.same} unchanged${r.copies ? `, ${r.copies} copies` : ""}${r.gone ? `, ${r.gone} forgotten` : ""}${r.failed ? `, ${r.failed} without readable text` : ""}.`); });
    clearInterval(timer); setReading(false); void load();
  };
  const change = (next: Partial<Config>) => attempt(async () => { const c = await api.changeConfig(next); setConfig(c); void emit("config", c); });
  return (
    <div className="space-y-6">
      <p className="text-muted">Folders you choose here are read on this PC, and never changed. Then you can ask me about what is in them, such as "what do my notes say about the launch?". I read text, Markdown, PDF, Word, PowerPoint, Excel, CSV, JSON and web pages. Lines that look like passwords are left out.</p>
      <ul className="divide-y divide-line">
        {folders?.map((f) => (
          <li key={f.path} className="flex items-start justify-between gap-6 py-3" data-testid="known-folder">
            <div className="min-w-0">
              <p className="selectable break-all font-mono text-sm">{f.path}</p>
              <p className="text-sm text-muted">{f.missing ? "This folder can't be reached right now. What I know from it stays." : `${f.documents} ${f.documents === 1 ? "document" : "documents"}, ${f.passages} passages`}</p>
              {f.problems.length > 0 && <details className="text-sm text-warn"><summary>{f.problems.length} without readable text</summary><ul className="selectable pl-4">{f.problems.map(([name, why]) => <li key={name}>{name}: {why}</li>)}</ul></details>}
            </div>
            <button className={button} disabled={reading} onClick={() => void change({ knowledge_folders: config.knowledge_folders.filter((x) => x !== f.path) }).then((ok) => { if (ok) void read(); })}>Forget</button>
          </li>
        ))}
      </ul>
      <div className="flex items-center gap-3">
        <button className={button} disabled={reading} onClick={() => void attempt(async () => { const c = await api.addKnowledgeFolder(); if (c) { setConfig(c); void emit("config", c); void read(); } })}>Add a folder</button>
        {config.knowledge_folders.length > 0 && <button className={button} disabled={reading} onClick={() => void read()}>{reading ? "Reading" : "Read again"}</button>}
        <span role="status" className="text-sm text-muted">{said}</span>
      </div>
      <div className="flex items-start justify-between gap-8 border-t border-line py-4">
        <div className="max-w-md"><p>Let Google use them without asking</p><p className="mt-0.5 text-sm text-muted">While this is off, I ask you before passages of your documents go to Google. Typed questions about your notes are then answered on this PC.</p></div>
        <button role="switch" aria-checked={config.knowledge_to_google} aria-label="Let Google use them without asking" onClick={() => void change({ knowledge_to_google: !config.knowledge_to_google })} className={`switch ${config.knowledge_to_google ? "switch-on" : ""}`}><span /></button>
      </div>
    </div>
  );
}
