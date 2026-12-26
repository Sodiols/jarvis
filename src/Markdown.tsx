import { Fragment, useEffect, useState, type ReactNode } from "react";
import { api } from "./api.ts";
import { isDrawing } from "./draw.ts";
import { Drawing } from "./Drawing.tsx";
import { pieces } from "./text.ts";

/** Written answers. Everything becomes React elements, never raw HTML, because the text can come from a web page. */
export function Markdown({ text }: { text: string }) {
  return <div className="md selectable">{blocks(text)}</div>;
}

/** The first drawing in an answer, for places that show only that. */
export const drawingIn = (text: string) => { const m = text.match(/^\s*```\s*([a-z]+)[^\n]*\n([\s\S]*?)(?:^\s*```|$(?![\s\S]))/m); return m && isDrawing(m[1]!) ? { kind: m[1]!, source: m[2]! } : null; };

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
      const growing = i >= lines.length;
      i++;
      const code = body.join("\n");
      // While it is still being written, the last line may be half a line.
      out.push(isDrawing(fence[1]!) ? <Drawing key={key} kind={fence[1]} source={growing ? code : `${code}\n`} growing={growing} /> : <Code key={key} code={code} language={fence[1] ?? ""} />);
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

export interface Source { title: string; url?: string; path?: string }

/** Where an answer comes from: web pages, and the owner's own documents. */
export function Sources({ list }: { list: Source[] | undefined }) {
  const all = (list ?? []).filter((s, i, l) => l.findIndex((o) => (o.url ?? o.path) === (s.url ?? s.path)) === i).slice(0, 8);
  if (!all.length) return null;
  return <div className="sources"><p className="text-muted">Sources</p>{all.map((s, i) => <p key={s.url ?? s.path}>{i + 1}. {s.url ? <Link url={s.url}>{s.title}</Link> : <button type="button" className="md-link" title={s.path} onClick={() => void api.openDocument(s.path!).catch(() => {})}>{s.title}</button>}</p>)}</div>;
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
