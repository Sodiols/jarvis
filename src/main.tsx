import { createRoot } from "react-dom/client";
import { App } from "./App.tsx";
import { Companion } from "./Companion.tsx";
import "./index.css";

// Both windows load this page. The small one over the desktop is marked in its address.
const companion = location.search === "?companion";
if (companion) document.documentElement.dataset.companion = "";
createRoot(document.getElementById("root")!).render(companion ? <Companion /> : <App />);
