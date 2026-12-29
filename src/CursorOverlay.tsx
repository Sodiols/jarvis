import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow, PhysicalPosition } from "@tauri-apps/api/window";
import { useEffect, useRef, useState } from "react";

/** Where the pointer tip sits inside its small, click-through window. */
const TIP_X = 22;
const TIP_Y = 20;

interface CursorEvent {
  hide?: boolean;
  x?: number;
  y?: number;
  label?: string;
}

/** The floating agent pointer: glides to a target JARVIS is acting on and rings it once. It never moves the real mouse. */
export function CursorOverlay() {
  const [at, setAt] = useState<{ x: number; y: number } | null>(null);
  const [label, setLabel] = useState("");
  const [pulse, setPulse] = useState(0);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);

  useEffect(() => {
    const win = getCurrentWindow();
    const place = async (x: number, y: number) => {
      await win.setPosition(new PhysicalPosition(Math.round(x - TIP_X), Math.round(y - TIP_Y))).catch(() => {});
      await win.show().catch(() => {});
    };
    const off = listen<CursorEvent>("cursor", ({ payload }) => {
      clearTimeout(timer.current);
      if (payload.hide || payload.x === undefined || payload.y === undefined) {
        setAt(null);
        void win.hide().catch(() => {});
        return;
      }
      const x = payload.x, y = payload.y;
      setLabel(payload.label ?? "");
      setAt({ x, y });
      setPulse((n) => n + 1);
      void place(x, y);
      timer.current = setTimeout(() => { setAt(null); void win.hide().catch(() => {}); }, 4200);
    });
    return () => { clearTimeout(timer.current); void off.then((stop) => stop()); };
  }, []);

  if (!at) return <div className="cursor-root" aria-hidden="true" />;
  return (
    <div className="cursor-root" data-on="true" aria-hidden="true">
      <span key={pulse} className="cursor-ring" />
      <span className="cursor-ring cursor-ring-late" />
      <svg className="cursor-arrow" viewBox="0 0 24 24" width="24" height="24">
        <path d="M4 2l14 9-6.2 1.2L9 18z" />
      </svg>
      {label && <span className="cursor-label">{label}</span>}
    </div>
  );
}
