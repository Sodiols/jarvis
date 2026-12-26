import { Fragment, useEffect, useState, type ReactNode } from "react";
import { api } from "./api.ts";
import { exchange, pieces } from "./text.ts";

/** Written answers. Everything becomes React elements, never raw HTML, because the text can come from a web page. */
export function Markdown({ text }: { text: string }) {
  return <div className="md selectable">{blocks(text)}</div>;
}

const LIST = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/;
const special = (line: string) => /^(#{1,6}\s|```|\s*[-*+]\s|\s*\d+[.)]\s|>|\$\$|\|)/.test(line) || /^(-{3,}|\*{3,})\s*$/.test(line);

function blocks(text: string): ReactNode[] {
  const lines = text.replace(/\r/g, "").split("\n");
  const out: ReactNode[] = [];
  for (let i = 0; i < lines.length; ) {
    const line = lines[i]!;
    const key = i;
    if (!line.trim()) { i++; continue; }
    const fence = line.match(/^\s*```\s*([\w+#-]*)/);
    if (fence) {
      const body: string[] = [];
      for (i++; i < lines.length && !/^\s*```/.test(lines[i]!); i++) body.push(lines[i]!);
      i++;
      const code = body.join("\n");
      out.push(fence[1] === "diagram" ? <Diagram key={key} source={code} /> : <Code key={key} code={code} language={fence[1] ?? ""} />);
      continue;
    }
    if (line.startsWith("$$")) {
      const body = [line.slice(2)];
      while (!body.at(-1)!.includes("$$") && ++i < lines.length) body.push(lines[i]!);
      i++;
      out.push(<Formula key={key} tex={body.join("\n").replace(/\$\$\s*$/, "")} block />);
      continue;
    }
    const heading = line.match(/^(#{1,6})\s+(.*)$/);
    if (heading) { i++; out.push(<h3 key={key} data-level={heading[1]!.length}>{inline(heading[2]!)}</h3>); continue; }
    if (/^(-{3,}|\*{3,})\s*$/.test(line)) { i++; out.push(<hr key={key} />); continue; }
    if (line.startsWith("|") && /^\|?[\s:|-]+\|?$/.test(lines[i + 1] ?? "")) {
      const row = (l: string) => l.trim().replace(/^\||\|$/g, "").split(/(?<!\\)\|/).map((c) => c.trim().replace(/\\\|/g, "|"));
      const head = row(line);
      const body: string[][] = [];
      for (i += 2; i < lines.length && lines[i]!.trim().startsWith("|"); i++) body.push(row(lines[i]!));
      out.push(
        <div key={key} className="md-table"><table>
          <thead><tr>{head.map((c, n) => <th key={n}>{inline(c)}</th>)}</tr></thead>
          <tbody>{body.map((r, n) => <tr key={n}>{head.map((_, c) => <td key={c}>{inline(r[c] ?? "")}</td>)}</tr>)}</tbody>
        </table></div>);
      continue;
    }
    if (LIST.test(line)) {
      const items: { depth: number; numbered: boolean; text: string }[] = [];
      for (; i < lines.length; i++) {
        const m = lines[i]!.match(LIST);
        if (m) items.push({ depth: Math.min(3, Math.floor(m[1]!.length / 2)), numbered: /\d/.test(m[2]!), text: m[3]! });
        else if (lines[i]!.trim() && /^\s{2,}/.test(lines[i]!) && items.length) items.at(-1)!.text += ` ${lines[i]!.trim()}`;
        else break;
      }
      let number = 0;
      out.push(<ul key={key}>{items.map((item, n) => {
        if (item.depth === 0 && item.numbered) number++;
        return <li key={n} style={{ marginLeft: `${item.depth * 1.2}rem` }} data-mark={item.numbered && item.depth === 0 ? `${number}.` : "\u2022"}>{inline(item.text)}</li>;
      })}</ul>);
      continue;
    }
    if (line.startsWith(">")) {
      const body: string[] = [];
      for (; i < lines.length && lines[i]!.startsWith(">"); i++) body.push(lines[i]!.replace(/^>\s?/, ""));
      out.push(<blockquote key={key}>{inline(body.join(" "))}</blockquote>);
      continue;
    }
    const body = [line];
    for (i++; i < lines.length && lines[i]!.trim() && !special(lines[i]!); i++) body.push(lines[i]!);
    out.push(<p key={key}>{inline(body.join(" "))}</p>);
  }
  return out;
}

/** Bold, italics, code, links and formulas inside a line. */
function inline(text: string): ReactNode[] {
  const parts = text.split(/(`[^`]+`|\*\*[^*]+\*\*|\[[^\]]+\]\(https?:\/\/[^\s)]+\)|https?:\/\/[^\s<>)\]]+|\$[^$\s](?:[^$]*[^$\s])?\$(?!\d)|\*[^*\s][^*]*\*)/g);
  return parts.map((p, i) => {
    if (i % 2 === 0) return <Fragment key={i}>{p}</Fragment>;
    if (p.startsWith("`")) return <code key={i}>{p.slice(1, -1)}</code>;
    if (p.startsWith("**")) return <strong key={i}>{inline(p.slice(2, -2))}</strong>;
    if (p.startsWith("[")) { const [, label, url] = p.match(/^\[([^\]]+)\]\((.+)\)$/)!; return <Link key={i} url={url!}>{label}</Link>; }
    if (p.startsWith("http")) { const url = p.replace(/[.,;:!?]+$/, ""); return <Fragment key={i}><Link url={url}>{url}</Link>{p.slice(url.length)}</Fragment>; }
    if (p.startsWith("$")) return <Formula key={i} tex={p.slice(1, -1)} />;
    return <em key={i}>{p.slice(1, -1)}</em>;
  });
}

/** Opens in the owner's own browser, never inside JARVIS. */
export function Link({ url, children }: { url: string; children: ReactNode }) {
  return <button type="button" className="md-link" title={url} onClick={() => void api.openLink(url).catch(() => {})}>{children}</button>;
}

function Code({ code, language }: { code: string; language: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <figure className="md-code">
      <figcaption><span>{language || "code"}</span><button type="button" onClick={() => void navigator.clipboard.writeText(code).then(() => { setCopied(true); setTimeout(() => setCopied(false), 1500); })}>{copied ? "Copied" : "Copy"}</button></figcaption>
      <pre><code>{pieces(code).map(([kind, text], i) => (kind ? <span key={i} className={`c-${kind}`}>{text}</span> : text))}</code></pre>
    </figure>
  );
}

function Formula({ tex, block }: { tex: string; block?: boolean }) {
  const [html, setHtml] = useState("");
  useEffect(() => {
    let live = true;
    // Loaded only when an answer has a formula in it. It writes MathML, which the window draws itself.
    void import("katex").then(({ default: katex }) => { if (live) setHtml(katex.renderToString(tex, { output: "mathml", displayMode: block, throwOnError: false, trust: false })); }, () => {});
    return () => { live = false; };
  }, [tex, block]);
  const Tag = block ? "div" : "span";
  return html ? <Tag className={block ? "md-math" : undefined} dangerouslySetInnerHTML={{ __html: html }} /> : <code>{tex}</code>;
}

/** Who sends what to whom, from top to bottom. */
function Diagram({ source }: { source: string }) {
  const { parts, steps } = exchange(source);
  if (!steps.length) return <Code code={source} language="diagram" />;
  const wide = 560, gap = wide / parts.length, x = (name: string) => gap * (Math.max(0, parts.indexOf(name)) + 0.5), high = 46 + steps.length * 38;
  return (
    <svg className="md-diagram" viewBox={`0 0 ${wide} ${high}`} role="img" aria-label={steps.map((s) => `${s.from} to ${s.to}: ${s.text}`).join(". ")}>
      {parts.map((p) => (
        <g key={p}>
          <line x1={x(p)} x2={x(p)} y1="30" y2={high} className="lane" />
          <rect x={x(p) - gap / 2 + 6} y="2" width={gap - 12} height="28" rx="4" />
          <text x={x(p)} y="21" textAnchor="middle">{p.slice(0, 22)}</text>
        </g>
      ))}
      {steps.map((s, i) => {
        const y = 66 + i * 38, a = x(s.from), b = x(s.to), self = a === b, d = b > a ? -1 : 1;
        return (
          <g key={i} className="step">
            {self ? <path d={`M${a} ${y - 8}h22v14h-18`} /> : <line x1={a} x2={b} y1={y} y2={y} />}
            <path d={self ? `M${a + 9} ${y + 2}l-6 4 6 4` : `M${b + d * 7} ${y - 4}L${b} ${y}l${d * 7} 4`} />
            <text x={self ? a + 28 : (a + b) / 2} y={self ? y + 3 : y - 6} textAnchor={self ? "start" : "middle"}>{i + 1}. {s.text.slice(0, 48)}</text>
          </g>
        );
      })}
    </svg>
  );
}
