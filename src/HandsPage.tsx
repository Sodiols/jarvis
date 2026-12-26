import { useEffect, useRef, useState } from "react";
import { api, type Config } from "./api.ts";
import { button } from "./Approval.tsx";
import { calibrated, gapOf, type Point } from "./gestures.ts";
import { cameraTrouble, LINES, openTracker } from "./tracker.ts";

const WAYS: [string, string][] = [
  ["Pinch", "Click, or take hold of a pane"], ["Pinch and move", "Drag"], ["Pinch with both hands, pull apart", "Make larger, or open a box to go deeper"], ["Let go while moving fast", "Throw a pane away"],
  ["Open hand, quickly to one side", "Back and forward"], ["Both open hands, apart", "Clear everything"], ["Closed hand, up and down", "Scroll"], ["A frame with both hands", "Bring in a live screen"], ["Hold a pinch over nothing", "Show the next part"], ["Clap", "Strings to play in the air"],
];

/** Hand control: on or off, how it feels, and what the hands can do. */
export function HandsPage({ config, save }: { config: Config; save: (c: Partial<Config>) => Promise<boolean> }) {
  const [measuring, setMeasuring] = useState(false);
  const slider = (label: string, about: string, key: "hands_speed" | "hands_pinch", min: number, max: number) => (
    <div className="flex items-start justify-between gap-8 border-b border-line py-4">
      <div className="max-w-md"><p>{label}</p><p className="mt-0.5 text-sm text-muted">{about}</p></div>
      <label className="flex items-center gap-3"><input type="range" aria-label={label} min={min} max={max} step={5} defaultValue={config[key]} key={config[key]} onPointerUp={(e) => void save({ [key]: Number(e.currentTarget.value) })} onKeyUp={(e) => void save({ [key]: Number(e.currentTarget.value) })} className="accent-(--color-accent)" /><span className="w-12 text-right tabular-nums">{config[key]}%</span></label>
    </div>
  );
  return (
    <>
      <div className="flex items-start justify-between gap-8 border-b border-line py-4">
        <div className="max-w-md"><p>Hand control</p><p className="mt-0.5 text-sm text-muted">Uses your camera, only while the hand window is open, and that window shows a light. The picture is looked at on this PC, and is never kept or sent. Switching this off turns the camera off at once.</p></div>
        <button role="switch" aria-checked={config.hands_enabled} aria-label="Hand control" onClick={() => void save({ hands_enabled: !config.hands_enabled })} className={`switch ${config.hands_enabled ? "switch-on" : ""}`}><span /></button>
      </div>
      {config.hands_enabled && (
        <>
          <div className="flex flex-wrap gap-3 border-b border-line py-4">
            <button className={button} onClick={() => void api.handsOpen("air")}>Hands in the air</button>
            <button className={button} onClick={() => void api.handsOpen("desk")}>Hands as the mouse</button>
            <button className={button} onClick={() => void api.handsClose()}>Camera off</button>
            <button className={button} disabled={measuring} onClick={() => { void api.handsClose(); setMeasuring(true); }}>Calibrate</button>
          </div>
          {measuring && <Calibrate low={config.performance === "low"} save={save} done={() => setMeasuring(false)} />}
          {slider("How far the pointer goes", "Higher means smaller movements of your hand.", "hands_speed", 25, 300)}
          {slider("How easily a pinch counts", "Lower it when things get clicked by accident.", "hands_pinch", 50, 180)}
          <h2 className="pt-8 pb-2 text-xl">What your hands can do</h2>
          <dl className="grid grid-cols-[auto_1fr] gap-x-8 gap-y-2">{WAYS.map(([how, what]) => <div key={how} className="contents"><dt>{how}</dt><dd className="text-muted">{what}</dd></div>)}</dl>
        </>
      )}
    </>
  );
}

/** Watches one hand for eight seconds: how far it reaches, and how wide its fingers open. */
function Calibrate({ low, save, done }: { low: boolean; save: (c: Partial<Config>) => Promise<boolean>; done: () => void }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [said, setSaid] = useState("Starting the camera");
  const finish = useRef(done);
  finish.current = done;
  const keep = useRef(save);
  keep.current = save;
  useEffect(() => {
    const LONG = 8000;
    let over = false, frame = 0, stop = () => {};
    openTracker(low).then((t) => {
      if (over) return t.stop();
      stop = t.stop;
      const reached: Point[] = [], gaps: number[] = [], aspect = t.video.videoWidth / t.video.videoHeight || 4 / 3;
      let began = 0;
      const step = () => {
        const at = performance.now(), raw = t.look(at), c = canvas.current;
        if (raw && c) {
          const g = c.getContext("2d")!;
          g.setTransform(-1, 0, 0, 1, c.width, 0); g.drawImage(t.video, 0, 0, c.width, c.height); g.setTransform(1, 0, 0, 1, 0, 0);
          const p = raw[0]?.points;
          if (p) {
            began ||= at;
            reached.push({ x: (p[4]!.x + p[8]!.x) / 2, y: (p[4]!.y + p[8]!.y) / 2 }); gaps.push(gapOf(p, aspect));
            g.strokeStyle = "#69ddf5"; g.lineWidth = 2; g.beginPath(); for (const [a, b] of LINES) { g.moveTo(p[a]!.x * c.width, p[a]!.y * c.height); g.lineTo(p[b]!.x * c.width, p[b]!.y * c.height); } g.stroke();
          }
          setSaid(!began ? "Hold up one hand" : `Reach to every corner that is comfortable, and pinch now and then. ${Math.max(0, Math.ceil((LONG - (at - began)) / 1000))}`);
          if (began && at - began > LONG) {
            const found = calibrated(reached, gaps);
            stop();
            if (!found) { setSaid("I didn't see enough. Reach further, pinch a few times, and try again."); return; }
            void keep.current({ hands_area: found.area.join(","), hands_pinch: found.pinch }).then((ok) => { setSaid(ok ? "Done. It fits your hand now." : "That didn't work. Try again."); setTimeout(() => finish.current(), 1600); });
            return;
          }
        }
        frame = requestAnimationFrame(step);
      };
      step();
    }, (e) => setSaid(cameraTrouble(e)));
    return () => { over = true; cancelAnimationFrame(frame); stop(); };
  }, [low]);
  return <div className="flex items-center gap-6 border-b border-line py-4"><canvas ref={canvas} width="320" height="240" className="rounded border border-line" /><p role="status" className="max-w-sm">{said}</p><button className={button} onClick={done}>Close</button></div>;
}
