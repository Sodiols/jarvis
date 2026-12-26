import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { api, type Config, type Content } from "./api.ts";
import { Around } from "./Drawing.tsx";
import { Link, Markdown } from "./Markdown.tsx";
import { applyLook } from "./power.ts";
import { mergeTask, type Task } from "./state.ts";
import type { VoiceState } from "./voice.ts";

const EDGES = { North: "n", South: "s", East: "e", West: "w", NorthEast: "ne", NorthWest: "nw", SouthEast: "se", SouthWest: "sw" } as const;
const page = getCurrentWindow();

/** One thing floating over the desktop: an answer with its drawing, a live window, or a picture. */
export function Panel() {
  const [content, setContent] = useState<Content>();
  const [pinned, setPinned] = useState(false);
  const [folded, setFolded] = useState(false);
  const [leaving, setLeaving] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [zoom, setZoom] = useState(1);
  const words = useRef("");
  const root = useRef<HTMLDivElement>(null);

  const act = useCallback((what: string) => {
    if (what === "close") { setLeaving(true); setTimeout(() => void api.panelAct("close"), document.documentElement.dataset.motion === "full" ? 170 : 0); return; }
    void api.panelAct(what);
  }, []);
  const doing = useRef((_: string) => {});
  doing.current = (what) => {
    if (what === "collapse") setFolded(true);
    if (what === "expand") setFolded(false);
    if (what === "bigger") setZoom((z) => Math.min(2, z * 1.18));
    if (what === "smaller") setZoom((z) => Math.max(0.75, z / 1.18));
    if (what === "copy") {
      const code = copyable(words.current);
      void navigator.clipboard.writeText(code).catch(() => setProblem("Windows would not let me copy. Click the panel once, then press Copy."));
    }
  };

  useEffect(() => {
    const off = [
      listen<Content>("panel-content", ({ payload }) => { setContent(payload); setFolded(false); setLeaving(false); }),
      listen<boolean>("panel-pinned", ({ payload }) => setPinned(payload)),
      listen<string>("panel-do", ({ payload }) => doing.current(payload)),
      listen<Config>("config", ({ payload }) => applyLook(payload)),
    ];
    void Promise.all(off).then(() => Promise.all([api.panelInfo(), api.boot()] as const)).then(([info, boot]) => {
      applyLook(boot.config);
      document.documentElement.dataset.glass = String(info.glass);
      setContent(info.content); setPinned(info.pinned);
    }, (e) => setProblem(String(e)));
    const keys = (e: KeyboardEvent) => { if (e.key === "Escape") act("close"); };
    window.addEventListener("keydown", keys);
    return () => { off.forEach((p) => void p.then((stop) => stop())); window.removeEventListener("keydown", keys); };
  }, [act]);

  // The window is as tall as what is in it, until the owner drags an edge.
  useLayoutEffect(() => {
    const el = root.current;
    if (!el) return;
    const fit = () => void api.panelFit(el.scrollHeight).catch(() => {});
    const watch = new ResizeObserver(fit);
    watch.observe(el.querySelector(".p-measure") ?? el);
    fit();
    return () => watch.disconnect();
  }, [content?.kind, folded]);

  const small = (label: string, path: string, press: () => void, on = false) => (
    <button type="button" className="pill-button" aria-label={label} title={label} aria-pressed={on} onClick={press}>
      <svg viewBox="0 0 24 24" fill={on ? "currentColor" : "none"} stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={path} /></svg>
    </button>
  );
  return (
    <div ref={root} className="p-root" data-kind={content?.kind} data-leaving={leaving} data-testid="panel" onPointerDown={() => void api.panelFront()}>
      {Object.entries(EDGES).map(([edge, name]) => <i key={edge} className={`p-edge p-${name}`} onPointerDown={() => void page.startResizeDragging(edge as keyof typeof EDGES)} />)}
      <div className="p-measure">
        <header className="p-head" data-tauri-drag-region onDoubleClick={() => setFolded((f) => !f)}>
          <p className="min-w-0 flex-1 truncate" data-tauri-drag-region>{content?.title}</p>
          <span className="p-tools">
            {content?.kind === "answer" && small("Copy", "M9 9h11v11H9ZM5 15H4V4h11v1", () => doing.current("copy"))}
            {content?.kind === "window" && small("Go to that window", "M14 4h6v6M20 4l-9 9M18 14v5H5V6h5", () => act("return"))}
            {small(folded ? "Unfold" : "Fold up", folded ? "M6 9l6 6 6-6" : "M6 15l6-6 6 6", () => setFolded((f) => !f))}
            {small("Full screen", "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5", () => act("full screen"))}
            {small(pinned ? "Unpin" : "Keep it here", "M9 3h6l-1 7 3 3H7l3-3-1-7ZM12 13v8", () => act(pinned ? "unpin" : "keep"), pinned)}
            {small("Close", "M6 6l12 12M18 6L6 18", () => act("close"))}
          </span>
        </header>
        {problem && <p role="alert" className="px-4 pb-3 text-warn">{problem}</p>}
        {content?.kind === "answer" && <div className="p-body" hidden={folded} style={{ zoom }}><Answer key={content.task} id={content.task} words={words} /></div>}
      </div>
      {content?.kind === "window" && !folded && <Live gone={() => act("close")} problem={setProblem} />}
      {content?.kind === "picture" && !folded && <Picture title={content.title} problem={setProblem} />}
    </div>
  );
}

/** "Copy that code" means the code when there is some. A drawing's own lines are of no use anywhere else. */
export function copyable(text: string): string {
  const blocks = [...text.matchAll(/```([^\n]*)\n([\s\S]*?)```/g)].filter((m) => !/^\s*(diagram|flow|mind|timeline|chart|plot|sketch|solid)\b/.test(m[1]!));
  return blocks[0]?.[2] ?? text.replace(/```(?:diagram|flow|mind|timeline|chart|plot|sketch|solid)\b[\s\S]*?```\n?/g, "").trim();
}

function Answer({ id, words }: { id: number; words: { current: string } }) {
  const [task, setTask] = useState<Task>();
  const [spoken, setSpoken] = useState("");
  useEffect(() => {
    const off = [
      listen<Task>("task", ({ payload }) => { if (payload.id === id) setTask((old) => (old ? mergeTask([old], payload)[0] : payload)); }),
      listen<VoiceState>("voice", ({ payload }) => setSpoken(payload.spoken)),
    ];
    void Promise.all(off).then(api.tasks).then((list) => setTask((now) => now ?? list.find((t) => t.id === id)), () => {});
    return () => off.forEach((p) => void p.then((stop) => stop()));
  }, [id]);
  const text = task ? task.result ?? task.progress ?? (task.error ? `${task.error} ${task.recovery ?? ""}` : "") : "";
  words.current = text;
  const sources = ((task?.data?.["sources"] as { title: string; url: string }[] | undefined) ?? []).filter((s, i, all) => all.findIndex((o) => o.url === s.url) === i).slice(0, 8);
  return (
    <Around value={{ spoken, ask: (about) => void emit("ask", `Explain "${about}" from the drawing in more detail, with a drawing of that part.`) }}>
      <Markdown text={text} />
      {sources.length > 0 && <div className="sources"><p className="text-muted">Sources</p>{sources.map((s, i) => <p key={s.url}>{i + 1}. <Link url={s.url}>{s.title}</Link></p>)}</div>}
      {task?.evidence && <p className="mt-3 text-xs text-muted">{task.evidence}</p>}
    </Around>
  );
}

/** The live picture is drawn by Windows over this empty place, so it is never a copy that grows old. */
function Live({ gone, problem }: { gone: () => void; problem: (text: string | null) => void }) {
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<[number, number]>();
  const inner = useRef({ x: 0, y: 0, w: 1, h: 1 });
  const place = useCallback(async () => {
    const r = box.current?.getBoundingClientRect();
    if (!r || r.height < 8) return;
    const [sw, sh] = size ?? [16, 10], k = Math.min(r.width / sw, r.height / sh), w = sw * k, h = sh * k;
    inner.current = { x: r.left + (r.width - w) / 2, y: r.top + (r.height - h) / 2, w, h };
    const i = inner.current;
    try {
      const now = await api.panelMirror(i.x, i.y, i.w, i.h, true);
      if (!now) return gone();
      setSize((s) => (s && s[0] === now[0] && s[1] === now[1] ? s : now));
    } catch (e) { problem(String(e)); }
  }, [size, gone, problem]);
  useEffect(() => {
    void place();
    const watch = new ResizeObserver(() => void place());
    watch.observe(box.current!);
    // The other window may change its size or close.
    const timer = setInterval(() => void place(), 1500);
    return () => { watch.disconnect(); clearInterval(timer); };
  }, [place]);
  useEffect(() => () => { void api.panelMirror(0, 0, 1, 1, false).catch(() => {}); }, []);
  const turn = useRef(0);
  const touch = (e: { clientX: number; clientY: number }, how: string, steps = 1) => {
    const i = inner.current, x = (e.clientX - i.x) / i.w, y = (e.clientY - i.y) / i.h;
    if (x < 0 || y < 0 || x > 1 || y > 1) return;
    problem(null);
    void api.panelTouch(x, y, how, steps).catch((err) => problem(String(err)));
  };
  return (
    <div ref={box} className="p-live" data-testid="live" role="application" aria-label="A live view. Clicks go to the real window."
      onClick={(e) => touch(e, "click")} onContextMenu={(e) => { e.preventDefault(); touch(e, "right click"); }}
      onWheel={(e) => { turn.current += e.deltaY; if (Math.abs(turn.current) >= 100) { touch(e, turn.current > 0 ? "scroll down" : "scroll up", Math.min(6, Math.round(Math.abs(turn.current) / 100))); turn.current = 0; } }} />
  );
}

function Picture({ title, problem }: { title: string; problem: (text: string) => void }) {
  const [url, setUrl] = useState<string>();
  useEffect(() => {
    let made: string | undefined;
    api.panelPicture().then((bytes) => { made = URL.createObjectURL(new Blob([bytes])); setUrl(made); }, (e) => problem(String(e)));
    return () => { if (made) URL.revokeObjectURL(made); };
  }, [problem]);
  return <div className="p-live">{url && <img src={url} alt={title} draggable={false} data-tauri-drag-region />}</div>;
}
