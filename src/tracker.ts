import type { HandLandmarker } from "@mediapipe/tasks-vision";
import type { Raw } from "./gestures.ts";

/** The camera and the hand tracker. Everything stays on this computer: the tracker is a file that comes with JARVIS. */
export interface Tracker { video: HTMLVideoElement; look: (at: number) => Raw[] | null; took: () => number; on: "GPU" | "CPU"; stop: () => void }

export async function openTracker(low: boolean): Promise<Tracker> {
  // The camera first, so a "no" costs nothing.
  const stream = await navigator.mediaDevices.getUserMedia({ audio: false, video: { width: { ideal: low ? 480 : 640 }, height: { ideal: low ? 360 : 480 }, frameRate: { ideal: 30, max: 30 }, facingMode: "user" } });
  const video = document.createElement("video");
  const drop = () => stream.getTracks().forEach((t) => t.stop());
  try {
    video.srcObject = stream; video.muted = true; video.playsInline = true;
    await video.play();
    const { FilesetResolver, HandLandmarker } = await import("@mediapipe/tasks-vision");
    const files = await FilesetResolver.forVisionTasks("/hands");
    const make = (delegate: "GPU" | "CPU") => HandLandmarker.createFromOptions(files, { baseOptions: { modelAssetPath: "/hands/hand_landmarker.task", delegate }, runningMode: "VIDEO", numHands: 2, minHandDetectionConfidence: 0.6, minHandPresenceConfidence: 0.6, minTrackingConfidence: 0.55 });
    let on: "GPU" | "CPU" = "GPU", tracker: HandLandmarker;
    // The first look warms up, so the best of the next few counts.
    const cheapest = (t: HandLandmarker) => { let best = Infinity; for (let i = 0; i < 4; i++) { const began = performance.now(); t.detectForVideo(video, began); if (i) best = Math.min(best, performance.now() - began); } return best; };
    try {
      tracker = await make("GPU");
      const cost = cheapest(tracker);
      // Some graphics chips are slower at this than the processor. Then the quicker one stays.
      if (cost > 28) { const other = await make("CPU"); if (cheapest(other) < cost) { tracker.close(); tracker = other; on = "CPU"; } else other.close(); }
    } catch { on = "CPU"; tracker = await make("CPU"); }
    let last = -1, cost = 0;
    return {
      video, on, took: () => cost,
      look(at) {
        if (video.currentTime === last || video.readyState < 2) return null;
        last = video.currentTime;
        const began = performance.now(), r = tracker.detectForVideo(video, at);
        cost += (performance.now() - began - cost) * 0.1;
        // Mirrored, so that a hand moves the way its owner sees it in a mirror.
        return r.landmarks.map((points, i): Raw => ({ points: points.map((p) => ({ x: 1 - p.x, y: p.y })), side: r.handedness[i]?.[0]?.categoryName === "Left" ? "left" : "right" }));
      },
      stop() { drop(); video.srcObject = null; tracker.close(); },
    };
  } catch (e) { drop(); throw e; }
}

export const LINES = [[0, 1], [1, 2], [2, 3], [3, 4], [0, 5], [5, 6], [6, 7], [7, 8], [5, 9], [9, 10], [10, 11], [11, 12], [9, 13], [13, 14], [14, 15], [15, 16], [13, 17], [17, 18], [18, 19], [19, 20], [0, 17]] as const;

/** Why the camera can't be used, in words that help. */
export function cameraTrouble(e: unknown): string {
  const name = e instanceof DOMException ? e.name : "";
  if (name === "NotAllowedError") return "I may not use the camera. Allow it in Windows Settings, Privacy, Camera, then try again.";
  if (name === "NotFoundError") return "I can't find a camera.";
  if (name === "NotReadableError") return "Another program is using the camera. Close it and try again.";
  return `The hand tracker could not start: ${String(e)}`;
}
