import { emit, listen } from "@tauri-apps/api/event";
import { useEffect, useReducer, useRef, useState } from "react";
import { api, type Config, type FloatingPanel } from "./api.ts";
import type { Kind } from "./draw.ts";
import { Drawing } from "./Drawing.tsx";
import { crossed, Gestures, pitch, USUAL, type Hand, type Point, type Settings } from "./gestures.ts";
import { drawingIn } from "./Markdown.tsx";
import { Clap, SOUNDS, Strings, type Sound } from "./music.ts";
import { applyLook } from "./power.ts";
import { APART, board, carry, letGo, over, THROWN, under, type Board, type Held, type Pane } from "./stage.ts";
import type { Task } from "./state.ts";
import { cameraTrouble, LINES, openTracker, type Tracker } from "./tracker.ts";
import type { VoiceState } from "./voice.ts";

export function handSettings(c: Config, aspect: number): Settings {
  const area = c.hands_area.split(",").map(Number);
  return { pinch: c.hands_pinch, speed: c.hands_speed, area: area.length === 4 && area.every(Number.isFinite) ? (area as Settings["area"]) : USUAL.area, aspect };
}

interface Line { id: number; a: Point; b: Point; hue: number; at: number; gone?: { x: number; y: number; at: number } }

/** Hands in the air. "air" is the full screen with panes over the camera picture; "desk" is a small window while the
 * hands work the mouse and the floating panels. The small light is on for as long as the camera is. */
export function Stage({ mode }: { mode: "air" | "desk" }) {
  const [, redraw] = useReducer((n: number) => n + 1, 0);
  const [trouble, setTrouble] = useState("");
  const [ready, setReady] = useState(false);
  const [config, setConfig] = useState<Config>();
  const [bare, setBare] = useState(false);
  const [music, setMusic] = useState(false);
  const [sound, setSound] = useState<Sound>("Guitar");
  const [voice, setVoice] = useState<VoiceState>();
  const [hint, setHint] = useState("");
  const [gradual, setGradual] = useState(false);
  const canvas = useRef<HTMLCanvasElement>(null);
  const picture = useRef<HTMLDivElement>(null);
  const shared = useRef<MediaStream | null>(null);
  const s = useRef({ boards: [] as Board[], at: -1, held: new Map<number, Held>(), lines: [] as Line[], music: false, sound: "Guitar" as Sound, gradual: false, bare: false, asked: "", hold: 0, tips: new Map<number, Point>(), next: 1, tracker: null as Tracker | null, gestures: new Gestures(), strings: null as Strings | null });
  Object.assign(s.current, { music, sound, gradual, bare });
  const now = () => s.current.boards[s.current.at];
  const noise = () => (s.current.strings ??= new Strings());
  const tellHint = useRef<ReturnType<typeof setTimeout>>(undefined);
  const say = (text: string) => { setHint(text); clearTimeout(tellHint.current); tellHint.current = setTimeout(() => setHint(""), 3200); };

  const show = (b: Board) => { const m = s.current; m.boards = [...m.boards.slice(0, m.at + 1), b].slice(-12); m.at = m.boards.length - 1; m.held.clear(); };
  const go = (step: number) => { const m = s.current, to = m.at + step; if (to >= 0 && to < m.boards.length) { m.at = to; m.held.clear(); noise().click(true); } };
  const clear = () => { const b = now(), t = performance.now(); if (b) b.panes.forEach((p) => { p.gone = { x: (p.x - 0.5) * 3, y: (p.y - 0.5) * 3 - 0.4, at: t }; }); s.current.lines.forEach((l) => { l.gone = { x: ((l.a.x + l.b.x) / 2 - 0.5) * 3, y: -0.5, at: t }; }); setTimeout(() => { s.current.boards = []; s.current.at = -1; s.current.lines = []; }, 620); };
  const deeper = (what: string) => { noise().click(true); say(`Opening ${what}`); s.current.asked = what; void emit("ask", `Explain "${what}" as a flow drawing with 4 to 8 short boxes.`); };
  const screenAt = (r?: { left: number; top: number; right: number; bottom: number }) => {
    if (!shared.current) return say("Press Shift and S to choose what to bring in");
    const track = shared.current.getVideoTracks()[0]!.getSettings(), ratio = (track.width ?? 16) / (track.height ?? 9), w = r ? Math.max(0.22, r.right - r.left) : 0.4;
    if (!now()) show({ key: "screen", title: "", panes: [], edges: [], shown: 99 });
    const b = now()!, h = (w * innerWidth) / ratio / innerHeight;
    b.panes = [...b.panes.filter((p) => p.kind !== "screen"), { id: "screen", text: "Live screen", lines: [], kind: "screen", x: r ? (r.left + r.right) / 2 : 0.5, y: r ? (r.top + r.bottom) / 2 : 0.4, w, h, scale: 1 }];
    noise().click(true);
  };
  const share = async () => {
    try {
      shared.current?.getTracks().forEach((t) => t.stop());
      shared.current = await navigator.mediaDevices.getDisplayMedia({ video: { frameRate: { ideal: 24, max: 30 } }, audio: false });
      shared.current.getVideoTracks()[0]!.onended = () => { shared.current = null; const b = now(); if (b) b.panes = b.panes.filter((p) => p.kind !== "screen"); };
      if (mode === "air") say("Make a frame with both hands to bring it in");
    } catch { say("Nothing was chosen"); }
  };
  const acts = useRef({ go, clear, deeper, screenAt, share, say, show });
  acts.current = { go, clear, deeper, screenAt, share, say, show };

  // Answers become panes while the stage is open.
  useEffect(() => {
    const born = Date.now(), seen = new Map<number, string>();
    void emit("stage", true);
    const off = [
      listen("stage-ask", () => void emit("stage", true)),
      listen<Config>("config", ({ payload }) => { setConfig(payload); applyLook(payload); }),
      listen<VoiceState>("voice", ({ payload }) => setVoice(payload)),
      listen<Task>("task", ({ payload: t }) => {
        if (mode !== "air" || t.created_at < born || !["chat", "answer.show", "screen.explain", "web.research", "knowledge.ask"].includes(t.tool ?? "") || t.origin === "agent") return;
        const text = t.result ?? t.progress ?? "";
        if (!text || seen.get(t.id) === text) return;
        seen.set(t.id, text);
        const m = s.current, d = drawingIn(text), old = m.boards.find((b) => b.key === String(t.id));
        // Words alone wait until they are complete, because a drawing may still follow them.
        if (!d && !t.completed_at) return;
        const next = board(String(t.id), m.asked || t.request, (d?.kind as Kind) ?? null, d?.source ?? "", text, old);
        if (!next.panes.length) return;
        if (old) Object.assign(old, next); else { acts.current.show(next); m.asked = ""; }
      }),
    ];
    api.boot().then((b) => { setConfig(b.config); applyLook(b.config); }, (e) => setTrouble(String(e)));
    return () => { void emit("stage", false); off.forEach((p) => void p.then((stop) => stop())); shared.current?.getTracks().forEach((t) => t.stop()); s.current.strings?.close(); };
  }, [mode]);

  // The camera is on only while this window is open and hand control is switched on.
  const allowed = config?.hands_enabled ?? false, low = config?.performance === "low";
  useEffect(() => {
    if (!allowed) return;
    let over = false;
    openTracker(low).then((t) => {
      if (over) return t.stop();
      s.current.tracker = t;
      picture.current?.replaceChildren(t.video);
      setReady(true); setTrouble("");
    }, (e) => setTrouble(cameraTrouble(e)));
    return () => { over = true; s.current.tracker?.stop(); s.current.tracker = null; setReady(false); };
  }, [allowed, low]);
  useEffect(() => { const v = s.current.tracker?.video; if (config) s.current.gestures.settings = handSettings(config, v?.videoWidth ? v.videoWidth / v.videoHeight : 4 / 3); }, [config, ready]);

  // A clap switches the music on and off. The microphone is only opened for that, and only in the air.
  useEffect(() => {
    if (!ready || mode !== "air") return;
    let stop = () => {}, over = false;
    navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: false, autoGainControl: false } }).then((stream) => {
      const c = new AudioContext(), a = c.createAnalyser(), wave = new Float32Array(1024), tones = new Uint8Array(512), clap = new Clap();
      a.fftSize = 1024; c.createMediaStreamSource(stream).connect(a);
      const timer = setInterval(() => {
        a.getFloatTimeDomainData(wave); a.getByteFrequencyData(tones);
        const loud = wave.reduce((m, v) => Math.max(m, Math.abs(v)), 0), all = tones.reduce((x, v) => x + v, 0) || 1, high = tones.subarray(90).reduce((x, v) => x + v, 0);
        if (clap.hears(loud, high / all, performance.now())) setMusic((m) => !m);
      }, 16);
      stop = () => { clearInterval(timer); stream.getTracks().forEach((t) => t.stop()); void c.close(); };
      if (over) stop();
    }, () => {});
    return () => { over = true; stop(); };
  }, [ready, mode]);

  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      const k = e.key.toLowerCase();
      if (k === "escape") void api.handsClose();
      else if (k === " " && !e.repeat) { e.preventDefault(); void emit("talk", true); }
      else if (e.shiftKey && k === "s") void acts.current.share();
      else if (k === "h" || k === "i") setBare((b) => !b);
      else if (k === "m") setMusic((m) => !m);
      else if (k === "g") setGradual((g) => !g);
      else if (k === "arrowleft") acts.current.go(-1);
      else if (k === "arrowright") acts.current.go(1);
      else if (k === "delete" || k === "backspace") acts.current.clear();
      else if (/^[1-5]$/.test(k)) setSound(SOUNDS[Number(k) - 1]!);
    };
    const up = (e: KeyboardEvent) => { if (e.key === " ") void emit("talk", false); };
    addEventListener("keydown", down); addEventListener("keyup", up);
    return () => { removeEventListener("keydown", down); removeEventListener("keyup", up); };
  }, []);

  // One loop: look, understand, act, draw.
  useEffect(() => {
    if (!ready) return;
    let frame = 0, last = 0, busy = false, down = false, grip: { panel: FloatingPanel; dx: number; dy: number; gap: number; w: number; h: number; opened: boolean } | null = null, scroll: number | null = null, spot: [number, number] = [0, 0];
    const m = s.current, g = m.gestures;
    const mouse = async (p: Point, act: string) => { try { spot = await api.handMouse(p.x, p.y, act); } catch (e) { setTrouble(String(e)); } };
    const lead = () => g.hands.find((h) => h.side === "right") ?? g.hands[0];
    const desk = async (seen: ReturnType<Gestures["see"]>) => {
      const h = lead(), other = g.hands.find((x) => x !== h);
      for (const e of seen) {
        if ((e.type === "release" || e.type === "lost") && (down || grip) && (!h || !h.pinching)) {
          if (grip && e.type === "release" && !grip.opened && Math.hypot(e.hand.speed.x, e.hand.speed.y) > THROWN) { await api.panelClose(grip.panel.label); noise().click(true); }
          grip = null;
          if (down) { down = false; await mouse(g.screen(e.hand.hold), "up"); }
        }
        if (e.type === "swipe") void api.submit(e.to === "left" ? "go back" : "go forward").catch(() => {});
        if (e.type === "wipe") void api.submit("close all panels").catch(() => {});
      }
      if (!h) return;
      const p = g.screen(h.hold);
      if (h.pose === "fist" && !down && !grip) {
        // A closed hand pushes the page.
        if (scroll !== null && Math.abs(h.hold.y - scroll) > 0.03) { await mouse(p, h.hold.y > scroll ? "scroll up" : "scroll down"); scroll = h.hold.y; }
        scroll ??= h.hold.y;
        return;
      }
      scroll = null;
      if (!down && !grip) await mouse(p, "move");
      if (seen.some((e) => e.type === "pinch" && e.hand === h)) {
        const panel = (await api.panels()).reverse().find((q) => spot[0] >= q.x && spot[0] < q.x + q.w && spot[1] >= q.y && spot[1] < q.y + q.h);
        noise().click();
        if (panel && panel.kind !== "web") grip = { panel, dx: panel.x - spot[0], dy: panel.y - spot[1], gap: 0, w: panel.w, h: panel.h, opened: false };
        else { down = true; await mouse(p, "down"); }
      } else if (down) await mouse(p, "drag");
      if (grip && h.pinching) {
        await mouse(p, "move");
        if (other?.pinching) {
          const gap = Math.hypot(h.hold.x - other.hold.x, h.hold.y - other.hold.y);
          grip.gap ||= Math.max(0.03, gap);
          const k = gap / grip.gap;
          if (k > APART && grip.panel.kind === "answer" && !grip.opened) { grip.opened = true; noise().click(true); void emit("ask", `Go deeper into "${grip.panel.title}" with a new drawing.`); }
          if (!grip.opened) await api.panelMove(grip.panel.label, grip.panel.x, grip.panel.y, Math.round(grip.w * Math.min(2.2, k)), Math.round(grip.h * Math.min(2.2, k)));
        } else {
          grip.gap = 0;
          grip.panel.x = Math.round(spot[0] + grip.dx); grip.panel.y = Math.round(spot[1] + grip.dy);
          await api.panelMove(grip.panel.label, grip.panel.x, grip.panel.y, grip.w, grip.h);
        }
      }
    };
    const air = (seen: ReturnType<Gestures["see"]>, at: number) => {
      const b = now();
      for (const e of seen) {
        if (e.type === "pinch") {
          const h = e.hand, line = m.music && m.lines.find((l) => !l.gone && Math.hypot((l.a.x + l.b.x) / 2 - h.hold.x, (l.a.y + l.b.y) / 2 - h.hold.y) < 0.05), p = !m.music && b && under(b.panes, h.hold);
          if (p) { m.held.set(h.id, { pane: p.id, dx: p.x - h.hold.x, dy: p.y - h.hold.y, gap: 0, scale: p.scale, opened: false }); b.panes = [...b.panes.filter((x) => x !== p), p]; noise().click(); }
          else if (line) { m.held.set(h.id, { pane: `line${line.id}`, dx: 0, dy: 0, gap: 0, scale: 1, opened: true }); noise().click(); }
          m.hold = at;
        } else if (e.type === "release" || e.type === "lost") {
          const grip = m.held.get(e.hand.id), line = grip && m.lines.find((l) => `line${l.id}` === grip.pane);
          if (line) { m.held.delete(e.hand.id); if (Math.hypot(e.hand.speed.x, e.hand.speed.y) > THROWN) line.gone = { ...e.hand.speed, at }; }
          else if (b) { const how = letGo(b.panes, m.held, e.hand, at); if (how) noise().click(how === "thrown"); }
          const first = m.lines.at(-1);
          if (m.music && first && first.at === -1) { first.at = 0; if (Math.hypot(first.a.x - first.b.x, first.a.y - first.b.y) < 0.09) m.lines.pop(); else noise().play(m.sound, pitch(Math.hypot(first.a.x - first.b.x, first.a.y - first.b.y)), 0.5); }
        } else if (e.type === "swipe" && !m.music) acts.current.go(e.to === "left" ? -1 : 1);
        else if (e.type === "wipe") acts.current.clear();
        else if (e.type === "frame" && !m.music) acts.current.screenAt(e);
      }
      const free = g.hands.filter((h) => h.pinching && !m.held.has(h.id));
      if (m.music) {
        for (const h of g.hands) { const grip = m.held.get(h.id), l = h.pinching && grip && m.lines.find((x) => `line${x.id}` === grip.pane); if (l) { const dx = h.hold.x - (l.a.x + l.b.x) / 2, dy = h.hold.y - (l.a.y + l.b.y) / 2; l.a = { x: l.a.x + dx, y: l.a.y + dy }; l.b = { x: l.b.x + dx, y: l.b.y + dy }; } }
        const making = m.lines.at(-1)?.at === -1 ? m.lines.at(-1)! : null;
        if (free.length === 2) { const [p, q] = free as [Hand, Hand]; if (making) { making.a = p.hold; making.b = q.hold; } else if (m.lines.length < 10) m.lines.push({ id: m.next++, a: p.hold, b: q.hold, hue: (m.next * 47) % 360, at: -1 }); }
        for (const h of g.hands) {
          const was = m.tips.get(h.id);
          m.tips.set(h.id, h.tip);
          if (!was || h.pinching) continue;
          for (const l of m.lines) if (!l.gone && l.at !== -1 && at - l.at > 90 && crossed(was, h.tip, l.a, l.b) !== null) { l.at = at; noise().play(m.sound, pitch(Math.hypot(l.a.x - l.b.x, l.a.y - l.b.y)), Math.hypot(h.tip.x - was.x, h.tip.y - was.y) * 9); }
        }
      } else if (b) {
        const pulled = carry(b.panes, m.held, g.hands);
        if (pulled) acts.current.deeper(pulled.text);
        // Held still over nothing, a pinch brings out the next part.
        const most = Math.max(b.panes.length, 1);
        if (free.length === 1 && at - m.hold > 650 && b.shown < most) { b.shown++; m.hold = at; noise().click(); }
        else if (!m.gradual && b.shown < most && at - m.hold > 380) { b.shown++; m.hold = at; }
      }
      for (const x of m.boards) x.panes = x.panes.filter((p) => !p.gone || at - p.gone.at < 620);
      m.lines = m.lines.filter((l) => !l.gone || at - l.gone.at < 620);
    };
    const paint = (at: number) => {
      const c = canvas.current;
      if (!c) return;
      const W = (c.width = c.clientWidth), H = (c.height = c.clientHeight), x = c.getContext("2d")!;
      for (const l of m.lines) {
        const age = at - l.at, shake = l.at > 0 && age < 900 ? Math.exp(-age / 260) * 16 : 0, off = l.gone ? (at - l.gone.at) / 1000 : 0, a = { x: (l.a.x + (l.gone?.x ?? 0) * off) * W, y: (l.a.y + (l.gone?.y ?? 0) * off) * H }, b = { x: (l.b.x + (l.gone?.x ?? 0) * off) * W, y: (l.b.y + (l.gone?.y ?? 0) * off) * H };
        const n = Math.hypot(b.x - a.x, b.y - a.y) || 1, nx = -(b.y - a.y) / n, ny = (b.x - a.x) / n, bend = Math.sin(at / 9) * shake;
        x.strokeStyle = `hsl(${l.hue} 85% 72%)`; x.lineWidth = 2.5 + shake * 0.1; x.globalAlpha = l.gone ? Math.max(0, 1 - off * 1.7) : 1;
        x.beginPath(); x.moveTo(a.x, a.y); x.quadraticCurveTo((a.x + b.x) / 2 + nx * bend * 2, (a.y + b.y) / 2 + ny * bend * 2, b.x, b.y); x.stroke();
        for (const p of [a, b]) { x.fillStyle = "#fff"; x.beginPath(); x.arc(p.x, p.y, 4, 0, 7); x.fill(); }
        x.globalAlpha = 1;
      }
      for (const h of g.hands) {
        if (!m.bare || mode === "desk") {
          x.strokeStyle = "#ffffff70"; x.lineWidth = 1.2; x.beginPath();
          for (const [p, q] of LINES) { x.moveTo(h.points[p]!.x * W, h.points[p]!.y * H); x.lineTo(h.points[q]!.x * W, h.points[q]!.y * H); }
          x.stroke(); x.fillStyle = "#eafcff";
          for (const p of h.points) { x.beginPath(); x.arc(p.x * W, p.y * H, 2, 0, 7); x.fill(); }
        }
        x.strokeStyle = h.pinching ? "#69ddf5" : "#ffffff90"; x.lineWidth = h.pinching ? 3 : 1.5; x.beginPath(); x.arc(h.hold.x * W, h.hold.y * H, h.pinching ? 9 : 14, 0, 7); x.stroke();
      }
    };
    const loop = () => {
      frame = requestAnimationFrame(loop);
      const at = performance.now(), cost = m.tracker?.took() ?? 0;
      // Slower when a look takes long, so the rest of the computer keeps its share. Slower still when no hand is there.
      const every = Math.max(low ? 60 : 30, cost * 1.8, g.hands.length ? 0 : 90);
      if (busy || at - last < every) return;
      const raw = m.tracker?.look(at);
      if (!raw) return;
      last = at;
      const seen = g.see(raw, at);
      if (mode === "air") { air(seen, at); paint(at); redraw(); }
      else { paint(at); busy = true; void desk(seen).finally(() => { busy = false; }); }
    };
    loop();
    return () => { cancelAnimationFrame(frame); if (down) void api.handMouse(0.5, 0.5, "up").catch(() => {}); };
  }, [ready, mode, low]);

  const b = now(), W = innerWidth, H = innerHeight, time = performance.now();
  const place = (p: Pane) => { const off = p.gone ? (time - p.gone.at) / 1000 : 0; return { x: (p.x + (p.gone?.x ?? 0) * off) * W, y: (p.y + (p.gone?.y ?? 0) * off) * H }; };
  const seenPanes = b?.panes.filter((p) => b.shown >= 99 || order(b, p) < b.shown) ?? [];
  const near = (p: Pane) => s.current.gestures.hands.some((h) => over(p, h.hold, 0.02));
  return (
    <main className="air" data-mode={mode} data-bare={bare} data-testid="stage">
      <div ref={picture} className="air-picture" />
      {mode === "air" && b && (
        <>
          <svg className="air-arrows" viewBox={`0 0 ${W} ${H}`}>
            {b.edges.map((e) => {
              const from = seenPanes.find((p) => p.id === e.from), to = seenPanes.find((p) => p.id === e.to);
              if (!from || !to || from.gone || to.gone) return null;
              return <Arrow key={`${e.from}>${e.to}`} from={from} to={to} label={e.label} W={W} H={H} />;
            })}
          </svg>
          {b.title && <p className="air-title">{s.current.boards.slice(0, s.current.at).slice(-2).map((x) => <span key={x.key}>{x.title} / </span>)}{b.title}</p>}
          {seenPanes.map((p) => {
            const at = place(p);
            return (
              <div key={`${b.key} ${p.id}`} className="air-pane" data-kind={p.kind} data-near={near(p)} data-held={[...s.current.held.values()].some((h) => h.pane === p.id)} style={{ width: p.w * W, height: p.h * H, transform: `translate(${at.x - (p.w * W) / 2}px, ${at.y - (p.h * H) / 2}px) scale(${p.scale * (near(p) ? 1.06 : 1)}) rotate(${p.gone ? (time - p.gone.at) * 0.03 : 0}deg)`, opacity: p.gone ? Math.max(0, 1 - (time - p.gone.at) / 600) : 1 }}>
                {p.kind === "box" && p.lines.map((l, i) => <span key={i}>{l}</span>)}
                {p.kind === "drawing" && b.drawing && <Drawing kind={b.drawing.kind} source={b.drawing.source} />}
                {p.kind === "screen" && <video autoPlay muted ref={(v) => { if (v && v.srcObject !== shared.current) v.srcObject = shared.current; }} />}
              </div>
            );
          })}
        </>
      )}
      <canvas ref={canvas} className="air-hands" />
      <p className="air-light" data-on={ready}><i />{ready ? "Camera on" : allowed ? "Starting. The first time takes a little longer" : "Hand control is off"}</p>
      {!allowed && config && <div className="air-off"><p>Hand control needs the camera. The picture stays on this PC and is never kept.</p><button onClick={() => void api.changeConfig({ hands_enabled: true }).then((c) => { setConfig(c); void emit("config", c); })}>Turn on the camera</button></div>}
      {trouble && <p role="alert" className="air-trouble">{trouble}</p>}
      {mode === "air" && !bare && ready && (
        <p className="air-help">{music ? `Music, ${sound}. Two pinches make a string, a finger plays it. 1 to 5 change the sound. Clap or M to stop.` : b ? "Pinch to move, pull apart to go deeper, throw to remove. Swipe to go back. Sweep both hands apart to clear." : "Hold Space and ask something. Clap or M for music."} H hides this. Esc ends.</p>
      )}
      {(hint || voice?.captions.owner || voice?.spoken) && mode === "air" && <p className="air-words" role="status">{hint || voice?.spoken?.slice(-120) || voice?.captions.owner}</p>}
      <button className="air-end" aria-label="Turn off the camera and close" title="Turn off the camera and close" onClick={() => void api.handsClose()}>&#10005;</button>
    </main>
  );
}

/** Boxes come out in the order they were drawn in, whichever was moved to the front since. */
const orders = new WeakMap<Board, Map<string, number>>();
function order(b: Board, p: Pane): number {
  let o = orders.get(b);
  if (!o || o.size < b.panes.length) { o = new Map([...b.panes].sort((x, y) => (x.x < 0.5 ? 0 : 1) - (y.x < 0.5 ? 0 : 1) || (x.x < 0.5 ? x.y - y.y : y.y - x.y)).map((x, i) => [x.id, i])); orders.set(b, o); }
  return o.get(p.id) ?? 0;
}

function Arrow({ from, to, label, W, H }: { from: Pane; to: Pane; label: string; W: number; H: number }) {
  const a = { x: from.x * W, y: from.y * H }, b = { x: to.x * W, y: to.y * H }, dx = b.x - a.x, dy = b.y - a.y, long = Math.hypot(dx, dy) || 1;
  // From edge to edge of the boxes, wherever they are.
  const out = (p: Pane) => Math.min((p.w * W * p.scale) / 2 / (Math.abs(dx / long) || 1e-6), (p.h * H * p.scale) / 2 / (Math.abs(dy / long) || 1e-6)) + 7, s = out(from), e = long - out(to);
  if (e - s < 14) return null;
  const p = (d: number, side = 0) => `${a.x + (dx / long) * d - (dy / long) * side} ${a.y + (dy / long) * d + (dx / long) * side}`;
  return <g><path d={`M${p(s)}L${p(e)}`} /><path d={`M${p(e - 9, 5)}L${p(e)}L${p(e - 9, -5)}`} />{label && <text x={a.x + (dx / long) * ((s + e) / 2)} y={a.y + (dy / long) * ((s + e) / 2) - 8} textAnchor="middle">{label}</text>}</g>;
}
