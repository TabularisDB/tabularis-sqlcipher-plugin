use super::*;
use crate::connection::{ConnectionConfig, Connections};
use serde_json::json;

fn fixture(sql: &str) -> Connection {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(sql).unwrap();
    db
}

fn count(db: &Connection) -> i64 {
    db.query_row("SELECT count(*) FROM items", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn persists_edits_on_reopen_and_rejects_all_three_writes_in_read_only_mode() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("grid.db");
    let mut config = ConnectionConfig {
        path: db_path.to_str().unwrap().into(),
        passphrase: "grid test passphrase".into(),
        read_only: false,
    };
    let db = Connection::open(&db_path).unwrap();
    db.pragma_update(None, "key", &config.passphrase).unwrap();
    db.execute_batch("CREATE TABLE items (id INTEGER PRIMARY KEY, label TEXT DEFAULT 'first');")
        .unwrap();
    let insert = json!({"table":"items", "data":{}});
    let update = json!({"table":"items", "pk_map":{"id":1}, "col_name":"label",
        "new_val":"changed", "expected_values":{"label":"first"}});
    let delete = json!({"table":"items", "pk_map":{"id":1}});
    assert_eq!(insert_record(&db, &insert), Ok(json!(1)));
    assert_eq!(update_record(&db, &update), Ok(json!(1)));
    drop(db);

    config.read_only = true;
    let mut connections = Connections::default();
    let ro = connections.get(&config).unwrap();
    let label: String = ro
        .query_row("SELECT label FROM items", [], |row| row.get(0))
        .unwrap();
    assert_eq!(label, "changed");
    assert_eq!(insert_record(ro, &insert), Err(READ_ONLY.into()));
    assert_eq!(update_record(ro, &update), Err(READ_ONLY.into()));
    assert_eq!(delete_record(ro, &delete), Err(READ_ONLY.into()));
    config.read_only = false;
    let writable = connections.get(&config).unwrap();
    assert_eq!(delete_record(writable, &delete), Ok(json!(1)));
    assert_eq!(update_record(writable, &update), Ok(json!(0)));
    assert_eq!(count(writable), 0);
}

#[test]
fn binds_values_and_quotes_every_part_of_a_composite_key() {
    let db = fixture(
        r#"CREATE TABLE "a""b" ("k""1" TEXT, k2 INTEGER, "set" TEXT,
        PRIMARY KEY ("k""1", k2)) WITHOUT ROWID;"#,
    );
    let text = "'; DROP TABLE items; --";
    for k2 in [1, 2] {
        let insert = json!({"table":"a\"b", "data":{"k\"1":text, "k2":k2, "set":null}});
        assert_eq!(insert_record(&db, &insert), Ok(json!(1)));
    }
    let update = json!({"table":"a\"b", "pk_map":{"k\"1":text, "k2":2}, "col_name":"set",
        "new_val":text, "expected_values":{"set":null}});
    assert_eq!(update_record(&db, &update), Ok(json!(1)));
    assert_eq!(update_record(&db, &update), Ok(json!(0)));
    let delete = json!({"table":"a\"b", "pk_map":{"k\"1":text, "k2":1}});
    assert_eq!(delete_record(&db, &delete), Ok(json!(1)));
    let stored: String = db
        .query_row(r#"SELECT "set" FROM "a""b""#, [], |row| row.get(0))
        .unwrap();
    assert_eq!(stored, text);
}

#[test]
fn compares_original_text_exactly_but_obeys_the_key_collation() {
    let db = fixture(
        "CREATE TABLE items (id TEXT COLLATE NOCASE PRIMARY KEY, value TEXT COLLATE NOCASE);
        INSERT INTO items VALUES ('key', 'Credit');",
    );
    let mut update = json!({"table":"items", "pk_map":{"id":"KEY"}, "col_name":"value",
        "new_val":null, "expected_values":{"value":"credit"}});
    assert_eq!(update_record(&db, &update), Ok(json!(0)));
    update["expected_values"]["value"] = json!("Credit");
    assert_eq!(update_record(&db, &update), Ok(json!(1)));
    let delete = json!({"table":"items", "pk_map":{"id":"key", "value":null}});
    assert_eq!(delete_record(&db, &delete), Ok(json!(1)));
}

#[test]
fn ambiguous_edits_roll_back_every_row_and_trigger() {
    let db = fixture(
        "CREATE TABLE items (k INTEGER, value TEXT);
        CREATE TABLE log (k INTEGER);
        CREATE TRIGGER edited AFTER UPDATE ON items BEGIN INSERT INTO log VALUES (new.k); END;
        INSERT INTO items VALUES (1,'a'),(1,'b');",
    );
    let edit = json!({"table":"items", "pk_map":{"k":1}, "col_name":"value", "new_val":"edited"});
    assert!(update_record(&db, &edit).is_err());
    assert!(delete_record(&db, &edit).is_err());
    assert!(db.is_autocommit());
    assert_eq!(count(&db), 2);
    let changes: i64 = db
        .query_row(
            "SELECT count(*) + (SELECT count(*) FROM log) FROM items WHERE value='edited'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(changes, 0);
}

#[test]
fn ignored_edits_roll_back_trigger_side_effects_and_errors_stay_private() {
    let db = fixture(
        "CREATE TABLE items (id INTEGER PRIMARY KEY);
         INSERT INTO items VALUES (1);
         CREATE TRIGGER skip BEFORE DELETE ON items BEGIN
           INSERT INTO items VALUES (2);
           SELECT RAISE(IGNORE);
         END;
         CREATE TRIGGER reject BEFORE UPDATE ON items BEGIN
           SELECT RAISE(ABORT, 'sensitive trigger text');
         END;",
    );
    let edit = json!({"table":"items", "pk_map":{"id":1}, "col_name":"id", "new_val":2});
    assert_eq!(delete_record(&db, &edit), Ok(json!(0)));
    assert_eq!(count(&db), 1);
    let message = update_record(&db, &edit).unwrap_err();
    assert!(!message.contains("sensitive"));
    assert!(db.is_autocommit());
}

#[test]
fn a_unique_conflict_cannot_replace_another_row() {
    let db = fixture(
        "CREATE TABLE items (id INTEGER PRIMARY KEY, v TEXT UNIQUE ON CONFLICT REPLACE);
        INSERT INTO items VALUES (1,'a'),(2,'b');",
    );
    let duplicate = json!({"table":"items", "data":{"id":3,"v":"a"}});
    let rename = json!({"table":"items", "pk_map":{"id":2}, "col_name":"v", "new_val":"a"});
    assert!(insert_record(&db, &duplicate).is_err());
    assert!(update_record(&db, &rename).is_err());
    assert_eq!(count(&db), 2);
}

#[test]
fn missing_fields_and_unknown_columns_cannot_target_an_arbitrary_row() {
    let db = fixture("CREATE TABLE items (k INTEGER, v TEXT); INSERT INTO items VALUES (1,'a');");
    for keys in [
        json!({}),
        json!(null),
        json!([]),
        json!({"unknown":"unknown"}),
    ] {
        let edit = json!({"table":"items","pk_map":keys,"col_name":"v","new_val":null});
        assert!(update_record(&db, &edit).is_err());
        assert!(delete_record(&db, &edit).is_err());
    }
    for invalid in [
        json!({"table":"items", "pk_map":{"k":1}, "col_name":"v"}),
        json!({"table":"items", "pk_map":{"k":1}, "col_name":"v", "new_val":"__USE_DEFAULT__"}),
        json!({"table":"items", "pk_map":{"k":1}, "col_name":"v", "new_val":"b", "expected_values":[]}),
    ] {
        assert!(update_record(&db, &invalid).is_err());
    }
    for invalid in [
        json!({"table":"items"}),
        json!({"table":"missing","data":{}}),
        json!({"table":"items","schema":"temp","data":{}}),
        json!({"table":"items","data":{}, "params":{"read_only":true}}),
    ] {
        assert!(insert_record(&db, &invalid).is_err());
    }
    assert_eq!(count(&db), 1);
}

#[test]
fn untyped_integer_keys_match_losslessly_and_refuse_text_collisions() {
    let db = fixture(
        "CREATE TABLE items (id PRIMARY KEY, label TEXT);
         INSERT INTO items VALUES (9007199254740993,'integer'),('9007199254740993','text'),
                                  (9007199254740992,'neighbor');",
    );
    let delete = json!({"table":"items", "pk_map":{"id":"9007199254740993"}});
    assert!(delete_record(&db, &delete).is_err());
    assert_eq!(count(&db), 3);
    db.execute("DELETE FROM items WHERE label='text'", [])
        .unwrap();
    assert_eq!(delete_record(&db, &delete), Ok(json!(1)));
    let id: i64 = db
        .query_row("SELECT id FROM items", [], |row| row.get(0))
        .unwrap();
    assert_eq!(id, 9_007_199_254_740_992);
}

#[test]
fn serialized_blob_and_infinity_keys_cannot_select_a_text_lookalike() {
    let db = fixture(
        "CREATE TABLE items (id PRIMARY KEY);
         INSERT INTO items VALUES (x'00FF'),('BLOB:2:application/octet-stream:AP8='), (9e999),('inf');",
    );
    for key in ["BLOB:2:application/octet-stream:AP8=", "inf"] {
        let delete = json!({"table":"items", "pk_map":{"id":key}});
        assert!(delete_record(&db, &delete).is_err());
        db.execute("DELETE FROM items WHERE id = ?", [key]).unwrap();
        assert_eq!(delete_record(&db, &delete), Ok(json!(1)));
    }
    assert_eq!(count(&db), 0);
}

#[test]
fn writes_real_blobs_and_respects_the_host_size_limit() {
    let db = fixture("CREATE TABLE items (id INTEGER PRIMARY KEY, body BLOB)");
    let blob = "BLOB:2:application/octet-stream:AP8=";
    let mut insert = json!({"table":"items", "data":{"body":blob}, "max_blob_size":1});
    assert!(insert_record(&db, &insert).is_err());
    insert["max_blob_size"] = json!(2);
    assert_eq!(insert_record(&db, &insert), Ok(json!(1)));
    let update = json!({"table":"items", "pk_map":{"id":1}, "col_name":"body",
        "new_val":blob, "max_blob_size":1});
    assert!(update_record(&db, &update).is_err());
    let bytes: Vec<u8> = db
        .query_row("SELECT body FROM items", [], |row| row.get(0))
        .unwrap();
    assert_eq!(bytes, [0, 255]);
}

#[test]
fn ambiguous_large_real_and_integer_keys_cannot_edit_the_wrong_row() {
    for key in [
        json!(1_766_966_400_123_456_800_i64),
        json!("1766966400123456800"),
    ] {
        let db = fixture(
            "CREATE TABLE items (id PRIMARY KEY, label TEXT);
             INSERT INTO items VALUES (1.7669664001234568e18, 'real'),
                                      (1766966400123456800, 'integer');",
        );
        let edit =
            json!({"table":"items", "pk_map":{"id":key}, "col_name":"label", "new_val":"changed"});
        assert!(update_record(&db, &edit).is_err());
        assert!(delete_record(&db, &edit).is_err());
        assert_eq!(count(&db), 2);
        assert_eq!(
            db.execute("DELETE FROM items WHERE label='integer'", [])
                .unwrap(),
            1
        );
        assert_eq!(update_record(&db, &edit), Ok(json!(1)));
        assert_eq!(delete_record(&db, &edit), Ok(json!(1)));
    }
}
