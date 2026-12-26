import type { Config } from "./api.ts";

/** Tells every window how much it may move, from the owner's settings and, on "auto", from the battery. */
export function applyLook(config: Config): void {
  const html = document.documentElement.dataset;
  html.motion = config.animation;
  const set = (low: boolean) => { html.power = low ? "low" : "full"; };
  set(config.performance === "low");
  if (config.performance !== "auto") return;
  const nav = navigator as Navigator & { getBattery?: () => Promise<{ charging: boolean; level: number }> };
  void nav.getBattery?.().then((b) => set(!b.charging && b.level < 0.3), () => {});
}
