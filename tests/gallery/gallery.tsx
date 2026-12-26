// Every kind of drawing on one page, to look at: npm run dev, then http://127.0.0.1:1420/tests/gallery/
import { createRoot } from "react-dom/client";
import { Around } from "../../src/Drawing.tsx";
import { Markdown } from "../../src/Markdown.tsx";
import "../../src/index.css";

const SAMPLES: string[] = [
  "flow\ntitle: Binary search\n(Start) -> low <= high?\nlow <= high? -> Look at the middle: yes\nlow <= high? -> (Not found): no\nLook at the middle -> Is it the target?\nIs it the target? -> (Found): yes\nIs it the target? -> Keep the left half: too big\nIs it the target? -> Keep the right half: too small\nKeep the left half -> low <= high?\nKeep the right half -> low <= high?",
  "flow\ntitle: A web shop\nCustomer -> Website -> API\nAPI -> Orders service\nAPI -> Payments\nOrders service -> Database\nPayments -> Card company: charge\nin Our cloud: API, Orders service, Payments, Database\nwarm: Card company",
  "mind\ntitle: Rust\n- Safety\n  - Ownership\n  - Borrowing\n  - Lifetimes\n- Speed\n  - No garbage collector\n  - Zero-cost abstractions\n- Tools\n  - Cargo\n  - Clippy\n- Uses\n  - Browsers\n  - Command-line tools",
  "timeline\ntitle: The race to the Moon\n1957: Sputnik is the first satellite\n1961: Yuri Gagarin is the first person in space, once around the Earth in 108 minutes\n1968: Apollo 8 flies around the Moon\nJuly 1969: Neil Armstrong and Buzz Aldrin walk on the Moon",
  "chart\ntype: bar\ntitle: Views this week\nMon: 1200\nTue: 1850\nWed: 990\nThu: 2400\nFri: 3100",
  "chart\ntype: line\ntitle: Subscribers\nseries: Main channel, Shorts\nJan: 1200, 300\nFeb: 1400, 900\nMar: 1900, 2100\nApr: 2300, 3600\nMay: 2500, 5200",
  "chart\ntype: pie\ntitle: Browsers\nChrome: 64\nSafari: 18\nEdge: 9\nFirefox: 6\nOther: 3",
  "chart\ntype: bar\ntitle: Memory by program\nunit: MB\nGoogle Chrome: 1840\nVisual Studio Code: 960\nJARVIS: 399\nFile Explorer: 160",
  "plot\ntitle: A parabola and its slope\ny = x^2 - 4\ny = 2x\nx: -5 to 5\n(2, 0): root",
  "plot\ny = sin(x) / x\nx: -20 to 20",
  "sketch\ntitle: A black hole\nring 50 32 26 gold: Disc of hot gas\nring 50 32 15 warm: Event horizon\ncircle 50 32 8 dark: Singularity\narrow 98 6 -> 68 22 plain: Light bends in\narrow 6 56 -> 30 42 accent: A star falls in",
  "sketch\ntitle: The water cycle\nshape 0 52 25 49 50 53 75 50 100 52 100 64 0 64 blue: Sea\ncircle 88 10 6 gold: Sun\nshape 22 14 32 8 44 10 48 16 36 20 24 19 plain: Cloud\narrow 70 48 -> 50 20 blue: Evaporation\narrow 30 22 -> 26 46 blue: Rain",
  "diagram\nBrowser -> Server: GET /users\nServer -> Database: find users\nDatabase -> Server: 3 rows\nServer -> Server: make a list\nServer -> Browser: 200 OK",
  "solid\ntitle: Water\nball 0 0 0 0.62 red: Oxygen\nball 0.76 -0.58 0 0.42 white: Hydrogen\nball -0.76 -0.58 0 0.42 white: Hydrogen\nstick 0 0 0 0.76 -0.58 0\nstick 0 0 0 -0.76 -0.58 0",
  "solid\ntitle: A little house\nbox 0 0 0 4 2 3 blue: Rooms\nbox 0 1.4 0 4.4 0.8 3.4 orange: Roof\nbox 1.2 2.1 0.6 0.5 1.2 0.5 violet: Chimney",
];
const one = new URLSearchParams(location.search).get("only");
createRoot(document.getElementById("root")!).render(
  <Around value={{ ask: (about) => { document.title = `asked: ${about}`; }, spoken: new URLSearchParams(location.search).get("said") ?? "" }}>
    <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(31rem, 1fr))", gap: 14, padding: 14, fontSize: 14 }}>
      {SAMPLES.filter((_, i) => one === null || String(i) === one).map((s, i) => <div key={i} className="sheet" style={{ width: "auto", padding: 14 }}><Markdown text={`\`\`\`${s}\n\`\`\``} /></div>)}
    </div>
  </Around>);
