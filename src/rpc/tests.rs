use super::*;
use tempfile::TempDir;

fn respond(line: &str) -> Option<Value> {
    super::respond(&mut Connections::default(), line)
}

#[test]
fn lifecycle_requests_preserve_the_id() {
    for method in ["initialize", "shutdown"] {
        let request = json!({"jsonrpc":"2.0","id":"test","method":method});
        assert_eq!(
            respond(&request.to_string()),
            Some(json!({"jsonrpc":"2.0","id":"test","result":null}))
        );
    }
}

#[test]
fn reports_protocol_errors() {
    assert_eq!(respond("{").unwrap()["error"]["code"], -32700);
    assert_eq!(respond("{}").unwrap()["error"]["code"], -32600);
    let request = json!({"id":2,"jsonrpc":"2.0","method":"unknown_operation"});
    assert_eq!(
        respond(&request.to_string()).unwrap()["error"]["code"],
        -32601
    );
}

#[test]
fn notifications_have_no_reply() {
    assert_eq!(respond(r#"{"jsonrpc":"2.0","method":"initialize"}"#), None);
}

#[test]
fn connection_methods_open_the_encrypted_file() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("fixture.db");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.pragma_update(None, "key", "secret").unwrap();
    connection.execute_batch("CREATE TABLE t (id)").unwrap();
    drop(connection);

    let mut connections = Connections::default();
    let mut call = |method: &str, passphrase: &str| {
        let request = json!({"jsonrpc":"2.0","id":1,"method":method,"params":{"params":{
            "driver":"sqlcipher","database":path,"extra":{"passphrase":passphrase}}}});
        super::respond(&mut connections, &request.to_string()).unwrap()
    };
    assert_eq!(
        call("test_connection", "secret")["result"],
        json!({"success": true})
    );
    assert_eq!(
        call("ping", "secret"),
        json!({"jsonrpc":"2.0","id":1,"result":null})
    );
    let failed = call("test_connection", "wrong");
    assert_eq!(failed["error"]["code"], -32000);
    assert!(!failed.to_string().contains("wrong"));
}

#[test]
fn connection_methods_report_missing_settings() {
    let request = json!({"jsonrpc":"2.0","id":1,"method":"ping","params":{"params":{"database":"/tmp/a.db"}}});
    assert_eq!(
        respond(&request.to_string()).unwrap()["error"],
        json!({"code": -32000, "message": "Set the passphrase for this connection again."})
    );
}
