//! A small MCP server over standard input and output, so another local program can list and call JARVIS's read-only tools.
//! It never runs an action that changes the computer or needs the owner's approval: an outside caller cannot answer for
//! the owner. Off unless started explicitly with `jarvis mcp`.
use crate::{engine::Engine, tools};
use serde_json::{json, Value};
use std::{
    io::{BufRead, Write},
    sync::Arc,
};

pub const VERSION: &str = "2024-11-05";

/// Handles one JSON-RPC line. Returns None for a notification (no id), which gets no reply.
pub fn respond(engine: &Arc<Engine>, line: &str) -> Option<String> {
    let msg: Value = serde_json::from_str(line).ok()?;
    let id = msg.get("id").cloned()?;
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let reply: Result<Value, (i64, &str)> = match method {
        "initialize" => Ok(json!({
            "protocolVersion": msg.pointer("/params/protocolVersion").and_then(Value::as_str).unwrap_or(VERSION),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "JARVIS", "version": env!("CARGO_PKG_VERSION") }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({
            "tools": tools::TOOLS.iter().map(|t| json!({
                "name": t.name,
                "description": t.description,
                "inputSchema": { "type": "object", "properties": {}, "additionalProperties": true }
            })).collect::<Vec<_>>()
        })),
        "tools/call" => {
            let name = msg.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
            let args = msg.pointer("/params/arguments").cloned().unwrap_or_else(|| json!({}));
            match engine.mcp_call(name, &args) {
                Ok(text) => Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": false })),
                Err(why) => Ok(json!({ "content": [{ "type": "text", "text": why }], "isError": true })),
            }
        }
        _ => Err((-32601, "Method not found")),
    };
    Some(match reply {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string(),
        Err((code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string(),
    })
}

/// Runs until standard input closes.
pub fn serve(engine: &Arc<Engine>) {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some(reply) = respond(engine, trimmed) else { continue };
        if writeln!(stdout, "{reply}").and_then(|_| stdout.flush()).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn engine() -> (Arc<Engine>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("jarvis-mcp-{}-{}", std::process::id(), crate::store::now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let engine = Engine::open(&dir, Box::new(|_| {})).unwrap();
        (engine, dir)
    }

    #[test]
    fn the_mcp_server_lists_tools_and_refuses_changes() {
        let (engine, dir) = engine();
        let init = respond(&engine, r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#).unwrap();
        let init: Value = serde_json::from_str(&init).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "JARVIS");
        assert_eq!(init["result"]["capabilities"]["tools"], json!({}));
        // A notification gets no reply.
        assert!(respond(&engine, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        let list = respond(&engine, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).unwrap();
        let list: Value = serde_json::from_str(&list).unwrap();
        let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
        assert!(names.contains(&"system.status"));
        assert!(names.contains(&"memory.search"));
        // A tool that deletes is refused, and nothing is run.
        let call = respond(&engine, r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"history.clear","arguments":{}}}"#).unwrap();
        let call: Value = serde_json::from_str(&call).unwrap();
        assert_eq!(call["result"]["isError"], true);
        assert!(call["result"]["content"][0]["text"].as_str().unwrap().contains("JARVIS"));
        // An unknown method is an error, and an unknown tool is refused.
        let missing = respond(&engine, r#"{"jsonrpc":"2.0","id":4,"method":"no/such"}"#).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&missing).unwrap()["error"]["code"], -32601);
        let unknown = respond(&engine, r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"no.such.tool","arguments":{}}}"#).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&unknown).unwrap()["result"]["isError"], true);
        drop(engine);
        let _ = std::fs::remove_dir_all(dir);
    }
}
