use super::*;
use rusqlite::OpenFlags;
use tempfile::tempdir;

fn database() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    connection
        .execute_batch(
            "CREATE TABLE items (id INTEGER PRIMARY KEY, label TEXT UNIQUE);
             INSERT INTO items VALUES (1, 'a'), (2, 'b'), (3, 'c'), (4, NULL);",
        )
        .unwrap();
    protect(&mut connection, false).unwrap();
    connection
}

fn run(connection: &Connection, query: &str) -> Value {
    execute(connection, &json!({"query":query}), false).unwrap()
}

#[test]
fn pages_the_original_statement_and_retains_headers_on_empty_pages() {
    let db = database();
    let sql = "WITH data AS (SELECT * FROM items)
               SELECT id AS x, label AS x FROM data ORDER BY id
               LIMIT 2+1 OFFSET 1; -- keep this limit";
    let page = |p| execute(&db, &json!({"query": sql, "limit":2, "page":p}), false).unwrap();
    let first = page(1);
    assert_eq!(first["columns"], json!(["x", "x"]));
    assert_eq!(first["rows"], json!([[2, "b"], [3, "c"]]));
    assert_eq!(first["truncated"], true);
    assert_eq!(
        first["pagination"],
        json!({"page":1,"page_size":2,"total_rows":null,"has_more":true})
    );
    let last = page(2);
    assert_eq!(last["rows"], json!([[4, null]]));
    assert_eq!(last["pagination"]["has_more"], false);
    assert_eq!(last["truncated"], false);
    let empty = page(3);
    assert_eq!(empty["columns"], first["columns"]);
    assert_eq!(empty["rows"], json!([]));
    let all = run(&db, "SELECT 'a;b', 1.5, NULL; /* ok */ ;");
    assert_eq!(all["rows"], json!([["a;b", 1.5, null]]));
    assert!(all["pagination"].is_null());
}

#[test]
fn returning_runs_once_and_reports_all_changes_without_enabling_replay() {
    let db = database();
    let mut request = json!({
        "query": "WITH delta(n) AS (SELECT 10)
                  UPDATE items SET id=id+(SELECT n FROM delta) RETURNING id",
        "limit":2, "page":1
    });
    let r = execute(&db, &request, false).unwrap();
    assert_eq!(r["affected_rows"], 4);
    assert_eq!(r["columns"], json!(["id"]));
    assert_eq!(r["rows"].as_array().unwrap().len(), 2);
    assert!(r["pagination"].is_null());
    assert_eq!(r["truncated"], true);
    request["page"] = json!(2);
    assert!(execute(&db, &request, false).is_err());
    let after = run(&db, "SELECT sum(id) FROM items");
    assert_eq!(after["rows"], json!([[50]]));
    assert_eq!(after["affected_rows"], 0);
    assert_eq!(run(&db, "CREATE TABLE log(x)")["affected_rows"], 0);
    assert_eq!(run(&db, "DELETE FROM items WHERE id<0")["affected_rows"], 0);
    assert_eq!(run(&db, "DELETE FROM items")["affected_rows"], 4);
}

#[test]
fn rolls_back_unencodable_returning_rows_and_keeps_the_handle_usable() {
    let db = database();
    let request = json!({
        "query": "DELETE FROM items RETURNING CAST(x'ff' AS TEXT)"
    });
    assert!(execute(&db, &request, false).unwrap_err().contains("UTF-8"));
    assert!(db.is_autocommit());
    let result = run(
        &db,
        "SELECT count(*), x'0001ff', 9223372036854775807 FROM items",
    );
    assert_eq!(
        result["rows"],
        json!([[
            4,
            "BLOB:3:application/octet-stream:AAH/",
            "9223372036854775807"
        ]])
    );
}

#[test]
fn rejects_bad_requests_before_writing_and_never_echoes_sql() {
    let db = database();
    for request in [
        json!({}),
        json!({"query": " -- no statement"}),
        json!({"query": "DELETE FROM items; SELECT 1"}),
        json!({"query": "DELETE FROM items\0 WHERE 1=0"}),
        json!({"query": "DELETE FROM items", "page": 0}),
        json!({"query": "DELETE FROM items", "limit": -1}),
        json!({"query": "DELETE FROM items", "limit": MAX_ROWS + 1}),
        json!({"query": "DELETE FROM items", "page": 4_294_967_296u64}),
        json!({"query": "DELETE FROM items WHERE id = ?"}),
        json!({"query": "BEGIN IMMEDIATE"}),
        json!({"query": "SAVEPOINT foo"}),
        json!({"query": "SELECT 'sensitive' FROM"}),
        json!({"query": "SELEC sensitive"}),
    ] {
        let message = execute(&db, &request, false).unwrap_err();
        assert!(!message.contains("sensitive"));
        assert!(db.is_autocommit());
    }
    assert_eq!(run(&db, "SELECT count(*) FROM items")["rows"], json!([[4]]));
    assert!(execute(&db, &json!({"query":"DELETE FROM items"}), true).is_err());
}

#[test]
fn both_modes_protect_encrypted_file_and_allow_metadata() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("encrypted.db");
    let other = directory.path().join("other.db");
    let mut writable = Connection::open(&path).unwrap();
    writable.pragma_update(None, "key", "only in test").unwrap();
    writable
        .execute_batch(
            "CREATE TABLE items(id INTEGER PRIMARY KEY, label TEXT UNIQUE);
             INSERT INTO items VALUES(1, 'first');",
        )
        .unwrap();
    protect(&mut writable, false).unwrap();
    let mut protected =
        Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    protected
        .pragma_update(None, "key", "only in test")
        .unwrap();
    protect(&mut protected, true).unwrap();

    for (db, read_only) in [(&writable, false), (&protected, true)] {
        let call = |sql: &str| execute(db, &json!({"query":sql}), read_only);
        for sql in [
            "PRAGMA main.'KeY' = 'sensitive'",
            "PRAGMA rekey('sensitive')",
            "PRAGMA hexkey = 'sensitive'",
            "PRAGMA key",
            "PRAGMA cipher_migrate",
            "PRAGMA cipher_log='sensitive'",
            "PRAGMA kdf_iter=10",
            "PRAGMA writable_schema = ON",
            "PRAGMA query_only = OFF",
            "SELECT sqlcipher_export('sensitive')",
            "ATTACH DATABASE ':memory:' AS other",
            "ATTACH (':memory' || ':') AS other",
            "CREATE TEMP TABLE shadow(x)",
            &format!("VACUUM INTO '{}'", other.display()),
        ] {
            let message = call(sql).unwrap_err();
            assert!(!message.contains("sensitive"));
        }
        assert!(!other.exists());
        for sql in [
            "PRAGMA page_count",
            "PRAGMA table_info('items')",
            "SELECT * FROM pragma_table_list",
            "SELECT * FROM pragma_table_xinfo('items', 'main')",
            "SELECT * FROM pragma_foreign_key_list('items', 'main')",
            "SELECT * FROM pragma_index_list('items','main') AS i, pragma_index_info(i.name,'main')",
        ] {
            call(sql).unwrap_or_else(|e| panic!("{sql}: {e}"));
        }
        assert_eq!(
            call("SELECT label FROM items").unwrap()["rows"],
            json!([["first"]])
        );
    }
    for sql in [
        "UPDATE items SET label = 'no'",
        "WITH t(v) AS (SELECT 2) INSERT INTO items(id) SELECT v FROM t RETURNING id",
        "DROP TABLE items",
        "BEGIN",
    ] {
        assert!(execute(&protected, &json!({"query":sql}), true).is_err());
    }
    assert_eq!(
        run(&writable, "UPDATE items SET label = 'second'")["affected_rows"],
        1
    );
    assert_eq!(
        execute(&protected, &json!({"query":"SELECT * FROM items"}), true).unwrap()["rows"],
        json!([[1, "second"]])
    );
}
