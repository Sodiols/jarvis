import { useEffect, useState } from "react";
import { api } from "./api.ts";

export function Mcp() {
  const [servers, setServers] = useState<any[]>([]);
  const [presets, setPresets] = useState<any[]>([]);
  const [error, setError] = useState("");
  const [draft, setDraft] = useState<any>({ id: "", name: "", transport: "stdio", command: "", args: "", url: "", token: "", workspace: "" });
  const [selectedPreset, setSelectedPreset] = useState("playwright");
  const [testResults, setTestResults] = useState<Record<string, any>>({});
  const [busy, setBusy] = useState("");
  const [tokenDrafts, setTokenDrafts] = useState<Record<string, string>>({});

  const refresh = () => api.mcpServers().then(setServers, (e) => setError(String(e)));
  useEffect(() => {
    void refresh();
    api.mcpPresets().then(setPresets, () => {});
  }, []);

  const parseArgs = (text: string) => text.split(/\r?\n/).map((s) => s.trim()).filter(Boolean);

  const addFromPreset = async () => {
    setBusy("add");
    setError("");
    try {
      const preset = presets.find((p) => p.preset === selectedPreset);
      if (!preset) throw new Error("Choose a preset.");
      const id = (draft.id.trim() || `${preset.preset}-${Date.now().toString(36)}`).toLowerCase().replace(/[^a-z0-9_-]/g, "-");
      let args = preset.args ? [...preset.args] : (draft.args.trim() ? parseArgs(draft.args) : []);
      if (preset.needs_workspace) {
        if (!draft.workspace.trim()) throw new Error("Choose a workspace folder for the Filesystem preset.");
        args = [...args, draft.workspace.trim()];
      }
      if (!preset.args && draft.args.trim()) args = parseArgs(draft.args);
      const token = draft.token.trim();
      const server = {
        id,
        name: draft.name.trim() || preset.name,
        transport: preset.transport || draft.transport,
        command: preset.command || draft.command,
        args,
        url: draft.url.trim() || "",
        timeout_seconds: 30,
        preset: preset.preset,
      };
      setServers(await api.mcpAdd(server));
      if (token) {
        try {
          await api.mcpSetToken(id, token);
          await refresh();
        } catch (e) {
          setError(`The server was added, but its token was not saved: ${e}`);
        }
      }
      setDraft({ id: "", name: "", transport: "stdio", command: "", args: "", url: "", token: "", workspace: "" });
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy("");
    }
  };

  const addCustom = async () => {
    setBusy("add");
    setError("");
    try {
      const args = parseArgs(draft.args);
      const server = {
        id: draft.id.trim().toLowerCase(),
        name: draft.name.trim(),
        transport: draft.transport,
        command: draft.command.trim(),
        args,
        url: draft.url.trim(),
        timeout_seconds: 30,
        preset: "",
      };
      setServers(await api.mcpAdd(server));
      setDraft({ id: "", name: "", transport: "stdio", command: "", args: "", url: "", token: "", workspace: "" });
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy("");
    }
  };

  const toggleEnabled = async (id: string, enabled: boolean) => {
    try { setServers(await api.mcpUpdate(id, { enabled })); } catch (e) { setError(String(e)); }
  };

  const remove = async (id: string) => {
    if (!confirm(`Remove ${id}?`)) return;
    try { setServers(await api.mcpRemove(id)); } catch (e) { setError(String(e)); }
  };

  const saveToken = async (id: string, token: string) => {
    try {
      await api.mcpSetToken(id, token.trim() || null);
      setTokenDrafts((d) => ({ ...d, [id]: "" }));
      await refresh();
    } catch (e) { setError(String(e)); }
  };

  const test = async (id: string) => {
    setBusy(`test:${id}`);
    setError("");
    try {
      const result = await api.mcpTest(id);
      setTestResults((r) => ({ ...r, [id]: result }));
    } catch (e) {
      setTestResults((r) => ({ ...r, [id]: { error: String(e) } }));
    } finally {
      setBusy("");
    }
  };

  const toggleTool = async (serverId: string, tool: string, allowed: boolean) => {
    try {
      const change = { permissions: { [tool]: allowed ? "allow" : "block" } };
      setServers(await api.mcpUpdate(serverId, change));
    } catch (e) { setError(String(e)); }
  };

  const selectedPresetObj = presets.find((p) => p.preset === selectedPreset);

  return (
    <div>
      <h2>MCP servers</h2>
      <p className="text-[13px] text-muted mb-3">Connect JARVIS to external MCP servers over stdio or streamable HTTP. Tools are discovered after a connection test. External tool calls always ask you first.</p>
      {error && <p role="alert" className="text-bad mb-2">{error}</p>}

      <div className="mb-4">
        <h3>Add from a preset</h3>
        <div className="flex items-center gap-2 flex-wrap">
          <select value={selectedPreset} onChange={(e) => setSelectedPreset(e.target.value)} className="line-field">
            {presets.map((p) => <option key={p.preset} value={p.preset}>{p.name} {p.needs_token ? "(needs token)" : ""}</option>)}
          </select>
          <input placeholder="id (generated by default)" value={draft.id} onChange={(e) => setDraft({ ...draft, id: e.target.value })} className="line-field w-40" aria-label="Server id" />
          <input placeholder="name (optional)" value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} className="line-field w-40" aria-label="Server name" />
          {selectedPresetObj?.needs_workspace && (
            <input placeholder="workspace folder" value={draft.workspace} onChange={(e) => setDraft({ ...draft, workspace: e.target.value })} className="line-field w-64" aria-label="Workspace folder" />
          )}
          <input placeholder="token (optional)" type="password" value={draft.token} onChange={(e) => setDraft({ ...draft, token: e.target.value })} className="line-field w-64" aria-label="Server token" />
          <button className="btn btn-main" disabled={busy === "add"} onClick={addFromPreset}>Add</button>
        </div>
        {selectedPresetObj && (
          <p className="text-[12px] text-muted mt-1">
            {selectedPresetObj.command} {(selectedPresetObj.args || []).join(" ")}{selectedPresetObj.needs_workspace && draft.workspace ? ` ${draft.workspace}` : ""}
            {selectedPresetObj.needs_token ? " Needs a token." : ""}
          </p>
        )}
      </div>

      <div className="mb-4">
        <h3>Add a custom server</h3>
        <div className="flex items-center gap-2 flex-wrap">
          <select value={draft.transport} onChange={(e) => setDraft({ ...draft, transport: e.target.value })} className="line-field" aria-label="Transport">
            <option value="stdio">stdio</option>
            <option value="http">streamable HTTP</option>
          </select>
          <input placeholder="id" value={draft.id} onChange={(e) => setDraft({ ...draft, id: e.target.value })} className="line-field w-32" aria-label="Server id" />
          <input placeholder="name" value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} className="line-field w-40" aria-label="Server name" />
          {draft.transport === "stdio" ? (
            <>
              <input placeholder="command" value={draft.command} onChange={(e) => setDraft({ ...draft, command: e.target.value })} className="line-field w-32" aria-label="Command" />
              <textarea placeholder="one argument per line" value={draft.args} onChange={(e) => setDraft({ ...draft, args: e.target.value })} className="line-field w-64" aria-label="Arguments" />
            </>
          ) : (
            <input placeholder="https://..." value={draft.url} onChange={(e) => setDraft({ ...draft, url: e.target.value })} className="line-field w-64" aria-label="Server URL" />
          )}
          <button className="btn btn-main" disabled={busy === "add"} onClick={addCustom}>Add custom</button>
        </div>
      </div>

      {servers.map((s) => {
        const result = testResults[s.id];
        const tools = result?.tools ?? [];
        const tokenValue = tokenDrafts[s.id] ?? "";
        return (
          <div key={s.id} className="border rounded p-3 mb-3">
            <div className="flex items-center justify-between">
              <div>
                <strong>{s.name}</strong> <span className="text-muted text-sm">({s.id})</span>
                <div className="text-[12px] text-muted">{s.transport} {s.enabled ? "enabled" : "disabled"} {s.has_token ? "token saved" : "no token"}{s.preset ? ` · ${s.preset}` : ""}</div>
                {s.command && <div className="text-[12px] text-muted font-mono">{s.command} {(s.args || []).join(" ")}</div>}
              </div>
              <div className="flex items-center gap-2">
                <button className="btn" onClick={() => toggleEnabled(s.id, !s.enabled)}>{s.enabled ? "Disable" : "Enable"}</button>
                <button className="btn" disabled={busy === `test:${s.id}`} onClick={() => test(s.id)}>{busy === `test:${s.id}` ? "Testing..." : "Test connection"}</button>
                <button className="btn" onClick={() => remove(s.id)}>Remove</button>
              </div>
            </div>

            <div className="mt-2 flex items-center gap-2">
              <input type="password" placeholder="token (leave blank to clear)" className="line-field w-64" value={tokenValue} onChange={(e) => setTokenDrafts((d) => ({ ...d, [s.id]: e.target.value }))} aria-label={`Token for ${s.id}`} />
              <button className="btn" onClick={() => saveToken(s.id, tokenValue)}>Save token</button>
              <button className="btn" onClick={() => { setTokenDrafts((d) => ({ ...d, [s.id]: "" })); void saveToken(s.id, ""); }}>Clear token</button>
            </div>

            {result && (
              <div className="mt-2 text-sm">
                {result.error ? (
                  <p className="text-bad">{result.error}</p>
                ) : (
                  <>
                    <p className="text-ok">Connected to {result.server_info?.name ?? "server"}: {tools.length} tools, {(result.resources ?? []).length} resources, {(result.prompts ?? []).length} prompts.</p>
                    {tools.length > 0 && (
                      <ul className="mt-1">
                        {tools.map((t: any) => {
                          const blocked = s.permissions?.[t.name] === "block";
                          return (
                            <li key={t.name} className="flex items-center gap-2">
                              <input type="checkbox" checked={!blocked} onChange={(e) => toggleTool(s.id, t.name, e.target.checked)} />
                              <span className="font-mono text-xs">{t.name}</span>
                              <span className="text-muted text-xs">{t.description}</span>
                            </li>
                          );
                        })}
                      </ul>
                    )}
                  </>
                )}
              </div>
            )}
          </div>
        );
      })}

      {servers.length === 0 && <p className="text-muted">No MCP servers yet. Add one from a preset or as a custom server.</p>}
    </div>
  );
}
