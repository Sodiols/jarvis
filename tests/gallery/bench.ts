// Where the hand tracker's time goes, on the graphics chip and on the processor: /tests/gallery/bench.html
import { FilesetResolver, HandLandmarker } from "@mediapipe/tasks-vision";
const out = document.getElementById("out")!, lines: Record<string, unknown> = {};
const g = document.createElement("canvas").getContext("webgl2"), info = g?.getExtension("WEBGL_debug_renderer_info");
lines.chip = info ? g!.getParameter(info.UNMASKED_RENDERER_WEBGL) : "none";
const image = new Image(); image.src = "./local/hands.jpg"; await image.decode();
let t = performance.now();
const files = await FilesetResolver.forVisionTasks("/hands"); lines.files = Math.round(performance.now() - t);
for (const [name, delegate, size] of [["cpu 640", "CPU", 640], ["cpu 320", "CPU", 320], ["gpu 640", "GPU", 640]] as const) {
  const c = new OffscreenCanvas(size, size * 0.75), x = c.getContext("2d")!;
  try {
    t = performance.now();
    const h = await HandLandmarker.createFromOptions(files, { baseOptions: { modelAssetPath: "/hands/hand_landmarker.task", delegate }, runningMode: "VIDEO", numHands: 2 });
    const made = performance.now() - t, took: number[] = []; let found = 0;
    for (let i = 0; i < 40; i++) { x.fillRect(0, 0, size, size); x.drawImage(image, 80 * size / 640 + (i % 10) * 3, -90 * size / 640, size * 0.75, size * 1.125); t = performance.now(); found += h.detectForVideo(c, performance.now()).landmarks.length; took.push(performance.now() - t); }
    lines[name] = { made: Math.round(made), first: Math.round(took[0]!), typical: +[...took.slice(3)].sort((a, b) => a - b)[18]!.toFixed(1), found };
    h.close();
  } catch (e) { lines[name] = String(e); }
  out.textContent = JSON.stringify(lines);
}
out.dataset.done = "1";
