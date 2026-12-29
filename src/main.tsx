import { createRoot } from "react-dom/client";
import { App } from "./App.tsx";
import { Companion } from "./Companion.tsx";
import { CursorOverlay } from "./CursorOverlay.tsx";
import { Panel } from "./Panel.tsx";
import { Stage } from "./Stage.tsx";
import "./index.css";

// Every window loads this page. Its address says which one it is.
const which = location.search.slice(1);
if (which === "companion" || which === "panel" || which === "cursor") document.documentElement.dataset[which] = "";
createRoot(document.getElementById("root")!).render(which === "companion" ? <Companion /> : which === "panel" ? <Panel /> : which === "cursor" ? <CursorOverlay /> : which === "hands-air" || which === "hands-desk" ? <Stage mode={which === "hands-air" ? "air" : "desk"} /> : <App />);
