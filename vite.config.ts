import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { copyFileSync, existsSync } from "node:fs";
import { defineConfig } from "vite";

/** The hand tracker's program comes from its package. Only the two files this window needs are taken along. */
const handTracker = { name: "hand-tracker", configResolved() { for (const f of ["vision_wasm_internal.js", "vision_wasm_internal.wasm"]) if (!existsSync(`public/hands/${f}`)) copyFileSync(`node_modules/@mediapipe/tasks-vision/wasm/${f}`, `public/hands/${f}`); } };

export default defineConfig({
  plugins: [handTracker, react(), tailwindcss()],
  define: { __BUILD_MS__: JSON.stringify(Date.now()) },
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: "127.0.0.1", watch: { ignored: ["**/src-tauri/**"] } },
  build: { target: "chrome120" },
});
