use rusqlite::fallible_iterator::FallibleIterator;
use rusqlite::{Batch, Connection, Error, ErrorCode, Statement, MAIN_DB};
use serde_json::{json, Value};

use crate::values::to_json;

mod policy;
pub use policy::protect;

#[cfg(test)]
mod tests;

// A missing limit (e.g. Run All) still needs a bound on the stdio response.
const MAX_ROWS: u32 = 100_000;

fn query_error(error: Error) -> String {
    // SqlInputError includes the entire input; SQLite messages can also quote
    // values or contain trigger-supplied text. Return safe diagnostics only.
    match error {
        Error::SqlInputError { offset, .. } => format!("Invalid SQL at byte {offset}."),
        Error::InvalidParameterCount(..) => "The query has unbound parameters.".into(),
        Error::SqliteFailure(code, _) => match code.code {
            ErrorCode::AuthorizationForStatementDenied => {
                "This operation is not allowed on the SQLCipher connection.".into()
            }
            ErrorCode::ReadOnly => "The database is read-only.".into(),
            _ => format!("SQLCipher query failed: {code}."),
        },
        _ => "Cannot execute the SQLCipher query.".into(),
    }
}

fn positive_number(value: &Value, name: &str, default: u32) -> Result<u32, String> {
    if value.is_null() {
        return Ok(default);
    }
    value
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n > 0)
        .ok_or_else(|| format!("{name} must be a positive 32-bit integer."))
}

pub fn execute(connection: &Connection, params: &Value, read_only: bool) -> Result<Value, String> {
    if read_only && !connection.is_readonly(MAIN_DB).map_err(query_error)? {
        return Err("Protected queries require a read-only database handle.".into());
    }
    let sql = params["query"].as_str().ok_or("Expected a SQL query.")?;
    // SQLite stops parsing at a NUL. Never run just a prefix of a write.
    if sql.contains('\0') {
        return Err("SQL cannot contain a NUL character.".into());
    }
    let limit = positive_number(&params["limit"], "limit", MAX_ROWS)?;
    let page = positive_number(&params["page"], "page", 1)?;
    if limit > MAX_ROWS {
        return Err(format!("The maximum page size is {MAX_ROWS} rows."));
    }

    // Let SQLite parse the boundaries, including comments and trigger bodies.
    // Check for a second statement before stepping the first one.
    let mut statements = Batch::new(connection, sql);
    let mut statement = statements
        .next()
        .map_err(query_error)?
        .ok_or("Empty query.")?;
    if statements.next().map_err(query_error)?.is_some() {
        return Err("Run one statement at a time.".into());
    }

    let writable = !statement.readonly() && statement.is_explain() == 0;
    if writable && read_only {
        return Err("The database is read-only.".into());
    }
    let paged = !writable && !params["limit"].is_null();
    if page > 1 && !paged {
        return Err("Only reads with a page size support subsequent pages.".into());
    }

    // A cached handle has no editor-session affinity. Never leave a transaction
    // open for another tab, even after an explicit BEGIN or SAVEPOINT.
    let changes_before = connection.total_changes();
    let result = collect(connection, &mut statement, writable, page, limit);
    if !connection.is_autocommit() {
        connection.execute_batch("ROLLBACK").map_err(query_error)?;
        return Err("Explicit transactions are not supported.".into());
    }
    let (rows, truncated) = result?;
    // DDL and reads can leave changes() pointing at a previous DML statement.
    let affected = if writable && connection.total_changes() != changes_before {
        connection.changes()
    } else {
        0
    };
    let pagination = paged.then(|| {
        json!({
            "page": page, "page_size": limit, "total_rows": null, "has_more": truncated
        })
    });
    let mut result = json!({
        "columns": statement.column_names().collect::<Vec<_>>(),
        "affected_rows": affected,
        "pagination": pagination,
        "truncated": truncated
    });
    result["rows"] = Value::Array(rows);
    Ok(result)
}

fn collect(
    connection: &Connection,
    statement: &mut Statement<'_>,
    writable: bool,
    page: u32,
    limit: u32,
) -> Result<(Vec<Value>, bool), String> {
    // Roll back a RETURNING statement if a returned value cannot be encoded.
    let transaction = (writable && statement.column_count() > 0)
        .then(|| connection.unchecked_transaction())
        .transpose()
        .map_err(query_error)?;
    let mut cursor = statement.query([]).map_err(query_error)?;
    let mut rows = Vec::new();
    let mut truncated = false;
    // Stream the original statement once. This preserves existing LIMIT,
    // OFFSET, CTE, duplicate column names and the user's ordering.
    let mut skip = u64::from(page - 1) * u64::from(limit);
    while let Some(row) = cursor.next().map_err(query_error)? {
        if skip > 0 {
            skip -= 1;
            continue;
        }
        if rows.len() == limit as usize {
            truncated = true;
            if !writable {
                break;
            }
            // Drain RETURNING to SQLITE_DONE so a deferred error is reported
            // and changes() reflects all rows, even if only some fit.
            continue;
        }
        let values = (0..row.as_ref().column_count())
            .map(|column| to_json(row.get_ref(column).map_err(query_error)?))
            .collect::<Result<Vec<_>, _>>()?;
        rows.push(Value::Array(values));
    }
    drop(cursor);
    if let Some(transaction) = transaction {
        transaction.commit().map_err(query_error)?;
    }
    Ok((rows, truncated))
}
