use std::io::BufRead;
use std::io::Write;

use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "Builds, starts, waits on and stops the mcrs server, a vanilla server and the mcrs client. \
Start a server, then `wait` for `server_ready` instead of a sleep. Pass `workdir` = your worktree.";

pub fn serve(tools: &Value, mut call: impl FnMut(&str, &Value) -> Value) {
    let mut stdout = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = handle_line(&line, tools, &mut call)
            && writeln!(stdout, "{reply}")
                .and_then(|()| stdout.flush())
                .is_err()
        {
            break;
        }
    }
}

#[derive(Deserialize)]
struct Request {
    id: Option<Value>,
    #[serde(default)]
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Params {
    protocol_version: Option<String>,
    name: String,
    arguments: Value,
}

pub fn handle_line(
    line: &str,
    tools: &Value,
    call: &mut impl FnMut(&str, &Value) -> Value,
) -> Option<Value> {
    let request: Request = match serde_json::from_str(line) {
        Ok(request) => request,
        Err(error) => return Some(error_reply(&Value::Null, -32700, &error.to_string())),
    };
    let id = request.id?;
    let params = match Option::<Params>::deserialize(request.params) {
        Ok(params) => params.unwrap_or_default(),
        Err(error) => return Some(error_reply(&id, -32602, &error.to_string())),
    };
    let result = match request.method.as_str() {
        "initialize" => json!({
            "protocolVersion": negotiate(params.protocol_version.as_deref()),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "mcrs", "version": env!("CARGO_PKG_VERSION") },
            "instructions": INSTRUCTIONS,
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools }),
        "tools/call" => call(&params.name, &params.arguments),
        method => {
            return Some(error_reply(
                &id,
                -32601,
                &format!("Method not found: {method}"),
            ));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn negotiate(wanted: Option<&str>) -> &'static str {
    VERSIONS
        .into_iter()
        .find(|version| Some(*version) == wanted)
        .unwrap_or(VERSIONS[0])
}

fn error_reply(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}
