//! Single-row writes for the data grid.

use rusqlite::{params_from_iter, types::Value as SqlValue, Connection, ErrorCode, MAIN_DB};
use serde_json::Value;

use crate::values::{quote_identifier, to_sql};

const READ_ONLY: &str = "This SQLCipher database is read-only.";
const DEFAULT_MAX_BLOB_SIZE: u64 = 100 * 1024 * 1024;

// SQL errors can contain arbitrary trigger messages, SQL text or user data.
fn write_error(error: rusqlite::Error) -> String {
    match error.sqlite_error_code() {
        Some(ErrorCode::ReadOnly) => READ_ONLY,
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => {
            "The database is locked. Retry the edit after the other transaction finishes."
        }
        Some(ErrorCode::ConstraintViolation) => "The edit violates a database constraint.",
        Some(ErrorCode::DiskFull) => "There is no space left to save the edit.",
        _ => "Cannot edit this row. Check the table, columns and database permissions.",
    }
    .into()
}

fn identifier(name: &str) -> Result<String, String> {
    if name.is_empty() || name.contains('\0') {
        return Err("Invalid table or column name.".into());
    }
    Ok(quote_identifier(name))
}

fn target(connection: &Connection, params: &Value) -> Result<String, String> {
    if params["params"]["read_only"] == true
        || connection.is_readonly(MAIN_DB).map_err(write_error)?
    {
        return Err(READ_ONLY.into());
    }
    if !params["schema"].is_null() && params["schema"] != "main" && params["schema"] != "" {
        return Err("Only the main SQLCipher database can be edited.".into());
    }
    let name = params["table"].as_str().ok_or("Missing table name.")?;
    // A temp table can shadow an encrypted table of the same name.
    Ok(format!("main.{}", identifier(name)?))
}

fn write_value(value: &Value, params: &Value) -> Result<SqlValue, String> {
    let bound = to_sql(value)?;
    if let SqlValue::Blob(bytes) = &bound {
        let limit = match params.get("max_blob_size") {
            Some(size) => size.as_u64().ok_or("Invalid max_blob_size.")?,
            None => DEFAULT_MAX_BLOB_SIZE,
        };
        if bytes.len() as u64 > limit {
            return Err("BLOB exceeds the configured maximum size.".into());
        }
    }
    Ok(bound)
}

pub fn insert_record(connection: &Connection, params: &Value) -> Result<Value, String> {
    let table = target(connection, params)?;
    let data = params["data"]
        .as_object()
        .ok_or("Expected a data object.")?;
    let mut columns = Vec::with_capacity(data.len());
    let mut values = Vec::with_capacity(data.len());
    for (column, value) in data {
        columns.push(identifier(column)?);
        values.push(write_value(value, params)?);
    }
    let clause = if columns.is_empty() {
        "DEFAULT VALUES".into()
    } else {
        let placeholders = vec!["?"; columns.len()].join(", ");
        format!("({}) VALUES ({placeholders})", columns.join(", "))
    };
    // Override schema-level ON CONFLICT REPLACE so a grid edit cannot silently
    // delete a different row that already owns the same unique key.
    let sql = format!("INSERT OR ABORT INTO {table} {clause}");
    write_one(connection, &sql, values)
}

pub fn update_record(connection: &Connection, params: &Value) -> Result<Value, String> {
    let table = target(connection, params)?;
    let column = identifier(params["col_name"].as_str().ok_or("Missing column name.")?)?;
    let value = params.get("new_val").ok_or("Missing new_val.")?;
    if value == "__USE_DEFAULT__" {
        return Err("SQLite cannot reset a column to DEFAULT. Enter its value explicitly.".into());
    }
    let sql = format!("UPDATE OR ABORT {table} AS target SET {column} = ?");
    edit_row(connection, params, sql, vec![write_value(value, params)?])
}

pub fn delete_record(connection: &Connection, params: &Value) -> Result<Value, String> {
    let table = target(connection, params)?;
    edit_row(
        connection,
        params,
        format!("DELETE FROM {table} AS target"),
        vec![],
    )
}

fn edit_row(
    connection: &Connection,
    params: &Value,
    statement: String,
    mut values: Vec<SqlValue>,
) -> Result<Value, String> {
    let keys = params["pk_map"]
        .as_object()
        .filter(|keys| !keys.is_empty())
        .ok_or("A non-empty pk_map is required to edit a row.")?;
    let mut predicates = Vec::with_capacity(keys.len());
    for (column, value) in keys {
        predicates.push(predicate(column, value, false, &mut values)?);
    }
    if !params["expected_values"].is_null() {
        let expected = params["expected_values"]
            .as_object()
            .ok_or("expected_values must be an object.")?;
        for (column, value) in expected {
            predicates.push(predicate(column, value, true, &mut values)?);
        }
    }
    let sql = format!("{statement} WHERE {}", predicates.join(" AND "));
    write_one(connection, &sql, values)
}

fn predicate(
    column: &str,
    value: &Value,
    expected: bool,
    values: &mut Vec<SqlValue>,
) -> Result<String, String> {
    // Qualifying the name prevents SQLite from treating an unknown column as
    // a string literal. Expected values must detect case-only changes too.
    let name = format!("target.{}", identifier(column)?);
    let collation = if expected { " COLLATE BINARY" } else { "" };
    let condition = format!("{name}{collation} IS ?");
    let bound = to_sql(value)?;

    // An untyped column can hold the serialized value as literal text as well
    // as the original numeric or binary value. Match both so write_one can
    // refuse an ambiguous edit instead of changing the text row by mistake.
    let mut alternatives = Vec::new();
    let large_integer = match &bound {
        SqlValue::Integer(n) => Some(*n),
        SqlValue::Text(s) => s.parse::<i64>().ok().filter(|n| n.to_string() == *s),
        _ => None,
    };
    if let Some(n) = large_integer.filter(|n| n.unsigned_abs() >= 1 << 53) {
        if matches!(bound, SqlValue::Text(_)) {
            alternatives.push(("integer", SqlValue::Integer(n)));
        }
        // JavaScript can serialize an integral REAL using the decimal digits
        // of a different INTEGER. Only match the double for its shortest digits.
        let real = n as f64;
        if real.to_string() == n.to_string() {
            alternatives.push(("real", SqlValue::Real(real)));
        }
    }
    match &bound {
        SqlValue::Blob(_) => {
            if let Some(s) = value.as_str() {
                alternatives.push(("text", SqlValue::Text(s.to_owned())));
            }
        }
        SqlValue::Text(s) if s == "inf" => {
            alternatives.push(("real", SqlValue::Real(f64::INFINITY)))
        }
        SqlValue::Text(s) if s == "-inf" => {
            alternatives.push(("real", SqlValue::Real(f64::NEG_INFINITY)))
        }
        _ => {}
    }
    values.push(bound);
    if alternatives.is_empty() {
        return Ok(condition);
    }
    let mut choices = vec![condition.clone()];
    for (kind, other) in alternatives {
        values.push(other);
        choices.push(format!("(typeof({name}) = '{kind}' AND {condition})"));
    }
    Ok(format!("({})", choices.join(" OR ")))
}

fn write_one(connection: &Connection, sql: &str, values: Vec<SqlValue>) -> Result<Value, String> {
    let transaction = connection.unchecked_transaction().map_err(write_error)?;
    let affected = transaction
        .execute(sql, params_from_iter(values))
        .map_err(write_error)?;
    // Drop rolls back the write and its triggers. Even a zero-row change may
    // have side effects when a trigger uses RAISE(IGNORE).
    match affected {
        0 => Ok(Value::from(0)),
        1 => {
            transaction.commit().map_err(write_error)?;
            Ok(Value::from(1))
        }
        _ => Err("The row key matches multiple records. The edit was cancelled.".into()),
    }
}

#[cfg(test)]
mod tests;
