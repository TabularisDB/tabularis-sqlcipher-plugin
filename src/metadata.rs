use rusqlite::{Connection, Params, Row};
use serde_json::{json, Map, Value};

mod index;

#[cfg(test)]
mod tests;

// Keep metadata scoped to the opened file even if a temporary table has the
// same name. Table-valued PRAGMAs accept bound names, including quoted names.
fn rows<T>(
    connection: &Connection,
    sql: &str,
    params: impl Params,
    read: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>, String> {
    let read_rows = || -> rusqlite::Result<_> {
        let mut statement = connection.prepare_cached(sql)?;
        let result = statement.query_map(params, read)?;
        result.collect::<rusqlite::Result<Vec<T>>>()
    };
    read_rows().map_err(|error| format!("Cannot read SQLCipher metadata: {error}"))
}

fn table_name(name: &Value) -> Result<&str, String> {
    name.as_str()
        .filter(|s| !s.contains('\0'))
        .ok_or_else(|| "Expected a table name.".to_string())
}

fn tables(connection: &Connection) -> Result<Vec<String>, String> {
    rows(
        connection,
        "SELECT name FROM pragma_table_list
         WHERE schema = 'main' AND type IN ('table', 'virtual')
           AND name NOT GLOB 'sqlite_*' ORDER BY name",
        [],
        |row| row.get(0),
    )
}

pub fn get_databases(_connection: &Connection, _params: &Value) -> Result<Value, String> {
    // As with the built-in SQLite driver, the file is the only database.
    Ok(json!([]))
}

pub fn get_tables(connection: &Connection, _params: &Value) -> Result<Value, String> {
    Ok(Value::Array(
        tables(connection)?
            .into_iter()
            .map(|name| json!({"name": name}))
            .collect(),
    ))
}

pub fn get_columns(connection: &Connection, params: &Value) -> Result<Value, String> {
    columns(connection, table_name(&params["table"])?)
}

fn columns(connection: &Connection, table: &str) -> Result<Value, String> {
    // An INTEGER PRIMARY KEY aliases the automatically assigned rowid only
    // when the key has no backing index (excludes composite and WITHOUT ROWID
    // primary keys, and the column-level INTEGER PRIMARY KEY DESC case).
    let columns = rows(
        connection,
        r#"SELECT name, type, "notnull", dflt_value, pk, hidden,
                  pk = 1 AND type = 'INTEGER' COLLATE NOCASE AND NOT EXISTS (
                      SELECT 1 FROM pragma_index_list(?1, 'main') WHERE origin = 'pk'
                  ) AS rowid_alias
           FROM pragma_table_xinfo(?1, 'main') WHERE hidden != 1 ORDER BY cid"#,
        [table],
        |row| {
            let default = row.get::<_, Option<String>>("dflt_value")?;
            let rowid_alias = row.get::<_, bool>("rowid_alias")?;
            Ok(json!({
                "name": row.get::<_, String>("name")?,
                "data_type": row.get::<_, String>("type")?,
                "is_pk": row.get::<_, i64>("pk")? > 0,
                "is_nullable": !rowid_alias && !row.get::<_, bool>("notnull")?,
                "is_auto_increment": rowid_alias,
                "is_generated": matches!(row.get::<_, i64>("hidden")?, 2 | 3),
                "default_value": default,
                "default_sql": default,
            }))
        },
    )?;
    Ok(Value::Array(columns))
}

pub fn get_foreign_keys(connection: &Connection, params: &Value) -> Result<Value, String> {
    foreign_keys(connection, table_name(&params["table"])?)
}

fn foreign_keys(connection: &Connection, table: &str) -> Result<Value, String> {
    // REFERENCES parent without explicit columns refers to the parent's
    // primary key in key order. Preserve the FK even for a missing parent.
    let keys = rows(
        connection,
        r#"SELECT id, seq, "table", "from", on_update, on_delete,
                  COALESCE("to", (
                      SELECT name FROM pragma_table_xinfo(fk."table", 'main')
                      WHERE pk = fk.seq + 1
                  ), '') AS target
           FROM pragma_foreign_key_list(?1, 'main') AS fk ORDER BY id, seq"#,
        [table],
        |row| {
            let id: i64 = row.get("id")?;
            let parent: String = row.get("table")?;
            Ok(json!({
                "name": format!("fk_{id}_{parent}"),
                "column_name": row.get::<_, String>("from")?,
                "ref_table": parent,
                "ref_column": row.get::<_, String>("target")?,
                "on_update": row.get::<_, String>("on_update")?,
                "on_delete": row.get::<_, String>("on_delete")?,
                "seq_in_fk": row.get::<_, i64>("seq")? + 1,
            }))
        },
    )?;
    Ok(Value::Array(keys))
}

pub fn get_indexes(connection: &Connection, params: &Value) -> Result<Value, String> {
    let indexes = rows(
        connection,
        r#"SELECT idx.name, idx."unique", idx.origin, idx.partial,
                  col.seqno, col.name AS column_name, ddl.sql
           FROM pragma_index_list(?1, 'main') AS idx
           CROSS JOIN pragma_index_info(idx.name, 'main') AS col
           LEFT JOIN main.sqlite_schema AS ddl ON ddl.type = 'index' AND ddl.name = idx.name
           ORDER BY idx.name, col.seqno"#,
        [table_name(&params["table"])?],
        |row| {
            let position = row.get::<_, u32>("seqno")? as usize;
            let column: Option<String> = row.get("column_name")?;
            let expression = column.is_none();
            let name = match column {
                Some(name) => name,
                None => index::expression(&row.get::<_, String>("sql")?, position)
                    .ok_or(rusqlite::Error::InvalidQuery)?
                    .to_owned(),
            };
            Ok(json!({
                "name": row.get::<_, String>("name")?,
                "column_name": name,
                "is_unique": row.get::<_, bool>("unique")?,
                "is_primary": row.get::<_, String>("origin")? == "pk",
                "is_partial": row.get::<_, bool>("partial")?,
                "is_expression": expression,
                "seq_in_index": position,
            }))
        },
    )?;
    Ok(Value::Array(indexes))
}

fn batch(
    connection: &Connection,
    params: &Value,
    read: fn(&Connection, &str) -> Result<Value, String>,
) -> Result<Value, String> {
    let mut result = Map::new();
    match &params["tables"] {
        Value::Null => {
            for name in tables(connection)? {
                let values = read(connection, &name)?;
                result.insert(name, values);
            }
        }
        Value::Array(names) => {
            for name in names {
                let name = table_name(name)?;
                result.insert(name.to_owned(), read(connection, name)?);
            }
        }
        _ => return Err("Expected an array of table names.".into()),
    }
    Ok(Value::Object(result))
}

pub fn get_all_columns_batch(connection: &Connection, params: &Value) -> Result<Value, String> {
    batch(connection, params, columns)
}

pub fn get_all_foreign_keys_batch(
    connection: &Connection,
    params: &Value,
) -> Result<Value, String> {
    batch(connection, params, foreign_keys)
}

pub fn get_schema_snapshot(connection: &Connection, _params: &Value) -> Result<Value, String> {
    let mut result = Vec::new();
    for name in tables(connection)? {
        result.push(json!({
            "name": name,
            "columns": columns(connection, &name)?,
            "foreign_keys": foreign_keys(connection, &name)?,
        }));
    }
    Ok(Value::Array(result))
}
