const WORDS = "abstract|as|async|await|break|case|catch|class|const|continue|def|default|del|do|elif|else|enum|except|export|extends|finally|fn|for|from|function|if|impl|import|in|interface|is|lambda|let|match|mod|mut|new|not|null|None|or|and|pass|pub|raise|return|select|self|static|struct|super|switch|this|throw|trait|True|False|true|false|try|type|undefined|use|var|void|where|while|with|yield|SELECT|FROM|WHERE|INSERT|INTO|UPDATE|JOIN|ON|ORDER|BY|GROUP|CREATE|TABLE";
const TOKEN = new RegExp(`(\\/\\/[^\\n]*|(?<![\\w&])#(?!\\w{3,8}\\b)[^\\n]*|\\/\\*[\\s\\S]*?\\*\\/|--\\s[^\\n]*)|("(?:\\\\.|[^"\\\\\\n])*"|'(?:\\\\.|[^'\\\\\\n])*'|\`(?:\\\\.|[^\`\\\\])*\`)|\\b(${WORDS})\\b|\\b(\\d[\\w.]*)\\b|(\\b[A-Za-z_]\\w*)(?=\\()`, "g");

/** Cuts code into coloured pieces. Good enough to read by, for any language that looks like C, Python or SQL. */
export function pieces(code: string): [string, string][] {
  const out: [string, string][] = [];
  let at = 0;
  for (const m of code.matchAll(TOKEN)) {
    if (m.index > at) out.push(["", code.slice(at, m.index)]);
    out.push([m[1] ? "comment" : m[2] ? "text" : m[3] ? "word" : m[4] ? "number" : "call", m[0]]);
    at = m.index + m[0].length;
  }
  if (at < code.length) out.push(["", code.slice(at)]);
  return out;
}

export interface Step { from: string; to: string; text: string }

/** Reads lines such as "Browser -> Server: GET /users". */
export function exchange(source: string): { parts: string[]; steps: Step[] } {
  const steps = source.split("\n").flatMap((line) => {
    const m = line.match(/^\s*(.+?)\s*-+>+\s*(.+?)\s*(?::\s*(.*))?$/);
    return m ? [{ from: m[1]!, to: m[2]!, text: m[3] ?? "" }] : [];
  }).slice(0, 14);
  return { parts: [...new Set(steps.flatMap((s) => [s.from, s.to]))].slice(0, 5), steps };
}
