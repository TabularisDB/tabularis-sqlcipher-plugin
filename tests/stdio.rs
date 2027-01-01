use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use rusqlite::Connection;
use serde_json::{json, Value};

const PASSPHRASE: &str = "  investigator's test 🔑  ";

fn fixture(path: &Path) {
    let db = Connection::open(path).unwrap();
    db.pragma_update(None, "key", PASSPHRASE).unwrap();
    db.execute_batch(
        "CREATE TABLE items (id INTEGER PRIMARY KEY, label TEXT UNIQUE);
         INSERT INTO items VALUES (1, 'one'), (2, 'two');",
    )
    .unwrap();
}

fn run(path: &Path, read_only: bool, calls: &[(&str, Value)]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sqlcipher-plugin"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for (id, (method, args)) in calls.iter().enumerate() {
        let mut params = args.clone();
        params["params"] = json!({
            "driver": "sqlcipher", "database": [path], "read_only": read_only,
            "extra": {"passphrase": PASSPHRASE}
        });
        let request = json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params});
        writeln!(stdin, "{request}").unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    for bytes in [&output.stdout, &output.stderr] {
        assert!(!String::from_utf8_lossy(bytes).contains(PASSPHRASE));
    }
    let responses: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .enumerate()
        .map(|(id, line)| {
            let response: Value = serde_json::from_str(line).unwrap();
            assert_eq!(response["jsonrpc"], "2.0");
            assert_eq!(response["id"], id);
            response
        })
        .collect();
    assert_eq!(responses.len(), calls.len());
    responses
}

#[test]
fn browses_an_encrypted_database_and_rejects_writes_over_stdio() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    fixture(&path);
    let before = std::fs::read(&path).unwrap();
    assert!(!before.starts_with(b"SQLite format 3"));
    let results = run(
        &path,
        true,
        &[
            ("test_connection", json!({})),
            ("get_tables", json!({})),
            ("get_columns", json!({"table": "items"})),
            (
                "execute_query",
                json!({"query":"SELECT * FROM items ORDER BY id", "page":2, "limit":1}),
            ),
            ("execute_query", json!({"query":"DELETE FROM items"})),
            ("ping", json!({})),
        ],
    );
    assert_eq!(results[0]["result"]["success"], true);
    assert_eq!(results[1]["result"][0]["name"], "items");
    assert_eq!(results[2]["result"][0]["is_pk"], true);
    assert_eq!(results[3]["result"]["rows"], json!([[2, "two"]]));
    assert_eq!(results[3]["result"]["pagination"]["has_more"], false);
    assert_eq!(results[4]["error"]["code"], -32000);
    assert_eq!(results[5].get("result"), Some(&Value::Null));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn keeps_protected_calls_separate_and_persists_grid_edits_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("edits.db");
    fixture(&path);
    let results = run(
        &path,
        false,
        &[
            (
                "insert_record",
                json!({"table":"items", "data":{"id":3,"label":"three"}}),
            ),
            (
                "execute_read_only_query",
                json!({"query":"DELETE FROM items"}),
            ),
            (
                "execute_read_only_query",
                json!({"query":"SELECT count(*) FROM items"}),
            ),
            (
                "update_record",
                json!({"table":"items", "pk_map":{"id":3}, "col_name":"label", "new_val":"updated", "expected_values":{"label":"three"}}),
            ),
            ("delete_record", json!({"table":"items", "pk_map":{"id":1}})),
            (
                "execute_query",
                json!({"query":"UPDATE items SET label = 'second' WHERE id = 2"}),
            ),
        ],
    );
    assert_eq!(results[0]["result"], 1);
    assert_eq!(results[1]["error"]["code"], -32000);
    assert_eq!(results[2]["result"]["rows"], json!([[3]]));
    assert_eq!(results[3]["result"], 1);
    assert_eq!(results[4]["result"], 1);
    assert_eq!(results[5]["result"]["affected_rows"], 1);
    let reopened = run(
        &path,
        true,
        &[
            (
                "execute_query",
                json!({"query":"SELECT * FROM items ORDER BY id"}),
            ),
            ("delete_record", json!({"table":"items","pk_map":{"id":2}})),
        ],
    );
    assert_eq!(
        reopened[0]["result"]["rows"],
        json!([[2, "second"], [3, "updated"]])
    );
    assert_eq!(reopened[1]["error"]["code"], -32000);
    assert!(!std::fs::read(path).unwrap().starts_with(b"SQLite format 3"));
}
