import { emit } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { api, type Tool } from "./api.ts";
import type { Task } from "./state.ts";

export type Attempt = (work: () => Promise<unknown>) => Promise<boolean>;

export const base = "rounded px-3 py-1.5 border disabled:opacity-40";
export const button = `${base} border-line hover:border-muted disabled:hover:border-line`;

/** Asks for a yes, saying what will happen. */
export function Approval({ task, tools, attempt }: { task: Task; tools: Tool[]; attempt: Attempt }) {
  const [memory, setMemory] = useState<string>();
  // Show what would be deleted, not only its number.
  useEffect(() => {
    const same = (x: { id: number }) => x.id === task.args["id"];
    if (task.tool === "memory.forget") void attempt(async () => setMemory((await api.memories("")).find(same)?.content));
    if (task.tool === "todo.delete") void attempt(async () => setMemory((await api.todos()).find(same)?.text));
  }, [task.id, task.tool, task.args, attempt]);
  const documents = task.tool === "knowledge.ask" && task.origin !== "owner";
  const screen = task.args["may_look"] === true || (task.tool?.startsWith("screen.") && task.origin !== "owner");
  // The exact button, text or key, as found on the screen.
  const input = task.tool === "input.press" ? `Press "${task.args["label"]}"`
    : task.tool === "input.type" ? `Type "${task.args["text"]}"${task.args["into"] ? ` into ${task.args["into"]}` : ""}`
    : task.args["may_look"] ? undefined
    : task.tool === "input.mouse" ? `${{ drag: "Drag", move: "Move the mouse to", "right click": "Right-click", "double click": "Double-click" }[String(task.args["how"])] ?? (String(task.args["how"]).startsWith("scroll") ? "" : "Click")} ${task.args["label"]}${task.args["how"] === "drag" ? ` to ${task.args["to"]}` : ""}`
    : task.tool === "input.key" && task.args["key"] === "paste" ? `Paste "${task.args["words"]}"`
    : task.tool === "input.key" ? `Press the ${task.args["key"]} key` : undefined;
  return (
    <section aria-label="Needs your answer" className="flex items-center justify-between gap-4 rounded border border-warn p-3" data-testid="approval">
      <div className="min-w-0">
        <p className="truncate">Allow "{task.request}"?</p>
        {memory && <p className="line-clamp-3 break-words">{memory}</p>}
        {/* The AI may have misunderstood, so say what will happen, not only what was asked. */}
        <p className="line-clamp-3 break-words text-muted">
          {input ? `${input} in ${task.args["program"]}. ` : <>
            {tools.find((t) => t.name === task.tool)?.description}
            {[task.args["content"], task.args["text"], task.args["name"], task.args["app"], task.args["url"], task.args["site"], task.args["query"]].filter((x) => typeof x === "string").map((x) => `: ${x}`)}.
          </>}
          {task.args["unsure"] === true && "I marked it on the screen, but I can't tell what it does. "}
          {task.args["covers"] === true && "For the next 10 minutes I'll also press other harmless things there without asking."}
          {task.risk === "destructive" && " This can't be undone."}
          {documents && " Google will receive the passages of your documents that fit the question. Allow counts for the next 30 minutes."}
          {screen && " Google will receive a picture and the text of the window you are using. Allow counts for the next 30 minutes."}
        </p>
      </div>
      <div className="flex shrink-0 gap-2">
        {screen && <button className={button} onClick={() => void attempt(async () => { await emit("config", await api.changeConfig({ screen_to_google: true })); await api.decide(task.id, true); })}>Always allow</button>}
        <button className={button} onClick={() => void attempt(() => api.decide(task.id, false))}>No</button>
        <button className={`${base} border-warn text-warn hover:bg-surface`} onClick={() => void attempt(() => api.decide(task.id, true))}>{screen || documents || task.args["covers"] === true ? "Allow" : "Allow once"}</button>
      </div>
    </section>
  );
}
