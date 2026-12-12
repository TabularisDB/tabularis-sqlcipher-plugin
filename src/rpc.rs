use serde_json::{json, Value};

use crate::connection::{ConnectionConfig, Connections};

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn connection_result(
    id: &Value,
    params: &Value,
    run: impl FnOnce(&ConnectionConfig) -> Result<Value, String>,
) -> Value {
    match ConnectionConfig::from_params(&params["params"]).and_then(|config| run(&config)) {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err(message) => error(id, -32000, &message),
    }
}

pub fn respond(connections: &mut Connections, line: &str) -> Option<Value> {
    let Ok(request) = serde_json::from_str::<Value>(line) else {
        return Some(error(&Value::Null, -32700, "Parse error"));
    };
    let id = &request["id"];
    let method = request["method"].as_str();
    if request["jsonrpc"] != "2.0"
        || method.is_none()
        || !(id.is_number() || id.is_string() || id.is_null())
    {
        return Some(error(&Value::Null, -32600, "Invalid request"));
    }
    request.get("id")?;
    let params = &request["params"];
    Some(match method {
        Some("initialize" | "shutdown") => json!({"jsonrpc": "2.0", "id": id, "result": null}),
        Some("test_connection") => connection_result(id, params, |config| {
            connections
                .test_connection(config)
                .map(|()| json!({"success": true}))
        }),
        Some("ping") => connection_result(id, params, |config| {
            connections.ping(config).map(|()| Value::Null)
        }),
        _ => error(id, -32601, "Method not found"),
    })
}

#[cfg(test)]
mod tests;
