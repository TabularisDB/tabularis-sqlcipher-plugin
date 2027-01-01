use serde_json::{json, Value};

use crate::connection::{ConnectionConfig, Connections};
use crate::{crud, metadata, query};

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn connection_result(
    id: &Value,
    params: &Value,
    run: impl FnOnce(&mut ConnectionConfig) -> Result<Value, String>,
) -> Value {
    match ConnectionConfig::from_params(&params["params"]).and_then(|mut config| run(&mut config)) {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err(message) => error(id, -32000, &message),
    }
}

pub fn respond(connections: &mut Connections, line: &str) -> Option<Value> {
    let Ok(request) = serde_json::from_str::<Value>(line) else {
        return Some(error(&Value::Null, -32700, "Parse error"));
    };
    let id = &request["id"];
    let Some(method) = request["method"].as_str() else {
        return Some(error(&Value::Null, -32600, "Invalid request"));
    };
    if request["jsonrpc"] != "2.0" || !(id.is_number() || id.is_string() || id.is_null()) {
        return Some(error(&Value::Null, -32600, "Invalid request"));
    }
    request.get("id")?;
    let params = &request["params"];
    Some(match method {
        "initialize" | "shutdown" => json!({"jsonrpc": "2.0", "id": id, "result": null}),
        "test_connection" => connection_result(id, params, |config| {
            connections
                .test_connection(config)
                .map(|()| json!({"success": true}))
        }),
        "ping" => connection_result(id, params, |config| {
            connections.ping(config).map(|()| Value::Null)
        }),
        method @ ("execute_query" | "execute_read_only_query") => {
            connection_result(id, params, |config| {
                // A protected call may arrive on an otherwise writable connection.
                config.read_only |= method == "execute_read_only_query";
                query::execute(connections.get(config)?, params, config.read_only)
            })
        }
        _ => {
            let handler: fn(&rusqlite::Connection, &Value) -> Result<Value, String> = match method {
                "insert_record" => crud::insert_record,
                "update_record" => crud::update_record,
                "delete_record" => crud::delete_record,
                "get_databases" => metadata::get_databases,
                "get_tables" => metadata::get_tables,
                "get_columns" => metadata::get_columns,
                "get_indexes" => metadata::get_indexes,
                "get_foreign_keys" => metadata::get_foreign_keys,
                "get_all_columns_batch" => metadata::get_all_columns_batch,
                "get_all_foreign_keys_batch" => metadata::get_all_foreign_keys_batch,
                "get_schema_snapshot" => metadata::get_schema_snapshot,
                "get_schemas" | "get_views" | "get_routines" | "get_triggers" => {
                    |_, _| Ok(json!([]))
                }
                _ => return Some(error(id, -32601, "Method not found")),
            };
            connection_result(id, params, |config| {
                handler(connections.get(config)?, params)
            })
        }
    })
}

#[cfg(test)]
mod tests;
