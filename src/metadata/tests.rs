use super::*;
use crate::connection::{ConnectionConfig, Connections};

#[test]
fn discovers_user_tables_and_columns_in_a_read_only_encrypted_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("metadata.db");
    let db = Connection::open(&path).unwrap();
    db.pragma_update(None, "key", "sample passphrase").unwrap();
    db.execute_batch(
        "CREATE TABLE items (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            label VARCHAR(50) NOT NULL DEFAULT '',
            price DECIMAL(10,2),
            length INTEGER AS (length(label)) VIRTUAL,
            total REAL AS (price * 2) STORED
         );
         CREATE TABLE sqliteX (value);
         CREATE VIEW public_items AS SELECT * FROM items;
         CREATE VIRTUAL TABLE documents USING fts5(title, body);",
    )
    .unwrap();
    drop(db);

    let mut connections = Connections::default();
    let config = ConnectionConfig::from_params(&json!({
        "database": path, "read_only": true, "extra": {"passphrase": "sample passphrase"}
    }))
    .unwrap();
    let db = connections.get(&config).unwrap();
    assert_eq!(get_databases(db, &Value::Null).unwrap(), json!([]));
    // Neither sqlite_sequence, the view nor the FTS shadow tables are user tables.
    assert_eq!(
        get_tables(db, &Value::Null).unwrap(),
        json!([{"name":"documents"}, {"name":"items"}, {"name":"sqliteX"}])
    );
    let documents = get_columns(db, &json!({"table": "documents"})).unwrap();
    assert_eq!(documents.as_array().unwrap().len(), 2);
    assert_eq!(documents[0]["name"], "title");
    assert_eq!(documents[1]["name"], "body");
    let items = get_columns(db, &json!({"table":"items"})).unwrap();
    assert_eq!(items[0]["is_pk"], true);
    assert_eq!(items[0]["is_auto_increment"], true);
    assert_eq!(items[0]["is_nullable"], false);
    assert_eq!(items[1]["data_type"], "VARCHAR(50)");
    assert_eq!(items[1]["default_value"], "''");
    assert_eq!(items[1]["default_sql"], "''");
    assert_eq!(items[1]["is_nullable"], false);
    assert_eq!(items[2]["data_type"], "DECIMAL(10,2)");
    assert_eq!(items[2]["is_nullable"], true);
    assert_eq!(items[2]["is_generated"], false);
    assert_eq!(items[3]["is_generated"], true);
    assert_eq!(items[4]["is_generated"], true);
}

#[test]
fn resolves_composite_keys_in_constraint_order_for_batches_and_snapshots() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE parent (a TEXT, b INTEGER, PRIMARY KEY (b, a)) WITHOUT ROWID;
         CREATE TABLE child (
             x INTEGER, y TEXT,
             FOREIGN KEY (x, y) REFERENCES parent ON DELETE CASCADE ON UPDATE RESTRICT
         );
         CREATE TABLE descending (id INTEGER PRIMARY KEY DESC);",
    )
    .unwrap();
    let all = get_all_columns_batch(&db, &json!({})).unwrap();
    for column in all["parent"].as_array().unwrap() {
        assert_eq!(column["is_pk"], true);
        assert_eq!(column["is_auto_increment"], false);
        assert_eq!(column["is_nullable"], false);
    }
    assert_eq!(all["descending"][0]["is_auto_increment"], false);
    let foreign_keys = get_foreign_keys(&db, &json!({"table":"child"})).unwrap();
    assert_eq!(
        foreign_keys,
        json!([
            {"name":"fk_0_parent", "column_name":"x", "ref_table":"parent", "ref_column":"b",
             "seq_in_fk":1, "on_update":"RESTRICT", "on_delete":"CASCADE"},
            {"name":"fk_0_parent", "column_name":"y", "ref_table":"parent", "ref_column":"a",
             "seq_in_fk":2, "on_update":"RESTRICT", "on_delete":"CASCADE"}
        ])
    );
    let subset = get_all_foreign_keys_batch(&db, &json!({"tables":["child"]})).unwrap();
    assert_eq!(subset, json!({"child": foreign_keys}));
    let snapshot = get_schema_snapshot(&db, &json!({})).unwrap();
    assert_eq!(snapshot[0]["name"], "child");
    assert_eq!(snapshot[0]["columns"], all["child"]);
    assert_eq!(snapshot[0]["foreign_keys"], foreign_keys);
    assert_eq!(snapshot[2]["foreign_keys"], json!([]));
    let primary = get_indexes(&db, &json!({"table":"parent"})).unwrap();
    assert_eq!(primary[0]["is_primary"], true);
    assert_eq!(primary[0]["column_name"], "b");
    assert_eq!(primary[1]["column_name"], "a");
}

#[test]
fn binds_identifiers_and_reads_mixed_partial_indexes_from_main() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        r#"CREATE TABLE parent (id INTEGER PRIMARY KEY);
           CREATE TABLE "d'ata""(;." (owner INTEGER REFERENCES parent(id), label TEXT);
           CREATE UNIQUE INDEX "idx(,')" ON "d'ata""(;." (owner, coalesce(label, 'é,),'''))
             WHERE owner IS NOT NULL;
           CREATE TEMP TABLE "d'ata""(;." (shadow TEXT);"#,
    )
    .unwrap();
    let params = json!({"table": "d'ata\"(;."});
    assert_eq!(get_columns(&db, &params).unwrap()[0]["name"], "owner");
    assert_eq!(
        get_foreign_keys(&db, &params).unwrap()[0]["ref_column"],
        "id"
    );
    let indexes = get_indexes(&db, &params).unwrap();
    assert_eq!(indexes[0]["name"], "idx(,')");
    assert_eq!(indexes[0]["column_name"], "owner");
    assert_eq!(indexes[0]["seq_in_index"], 0);
    assert_eq!(indexes[0]["is_expression"], false);
    assert_eq!(indexes[1]["seq_in_index"], 1);
    assert_eq!(indexes[1]["is_unique"], true);
    assert_eq!(indexes[1]["is_partial"], true);
    assert_eq!(indexes[1]["is_expression"], true);
    assert_eq!(indexes[1]["column_name"], "coalesce(label, 'é,),''')");
    let unknown = json!({"table":"missing'); DROP TABLE parent; --"});
    assert_eq!(get_columns(&db, &unknown).unwrap(), json!([]));
    assert_eq!(get_indexes(&db, &unknown).unwrap(), json!([]));
    assert_eq!(get_foreign_keys(&db, &unknown).unwrap(), json!([]));
    assert_eq!(get_tables(&db, &Value::Null).unwrap()[1]["name"], "parent");
}

#[test]
fn index_terms_skip_quoted_delimiters_and_comments() {
    let ddl = "CREATE INDEX [ix(] ON t ([a,b], /* ) */ upper(x), -- ,\n lower(y)) WHERE y != ','";
    assert_eq!(index::expression(ddl, 1), Some("/* ) */ upper(x)"));
    assert_eq!(index::expression(ddl, 2), Some("-- ,\n lower(y)"));
    assert_eq!(index::expression(ddl, 3), None);
    assert_eq!(index::expression("missing", 0), None);
}

#[test]
fn rejects_malformed_requests_without_reading_a_different_table() {
    let db = Connection::open_in_memory().unwrap();
    assert!(get_columns(&db, &json!({})).is_err());
    assert!(get_foreign_keys(&db, &json!({"table": false})).is_err());
    assert!(get_indexes(&db, &json!({"table":"one\0two"})).is_err());
    assert!(get_all_columns_batch(&db, &json!({"tables":"one"})).is_err());
    assert!(get_all_foreign_keys_batch(&db, &json!({"tables":[1]})).is_err());
}
