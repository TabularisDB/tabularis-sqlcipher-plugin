use rusqlite::config::DbConfig;
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::Connection;

// SQLCipher processes some PRAGMAs at prepare time, before a statement can
// be checked for writes. Only permit inspection and metadata lookups.
fn inspection(name: &str, value: Option<&str>) -> bool {
    match name.to_ascii_lowercase().as_str() {
        "table_list" | "table_info" | "table_xinfo" | "index_list" | "index_info"
        | "index_xinfo" | "foreign_key_list" | "foreign_key_check" | "integrity_check"
        | "quick_check" => true,
        "application_id" | "cipher_version" | "cipher_status" | "collation_list"
        | "compile_options" | "database_list" | "data_version" | "encoding" | "foreign_keys"
        | "freelist_count" | "function_list" | "journal_mode" | "module_list" | "page_count"
        | "page_size" | "pragma_list" | "query_only" | "schema_version" | "user_version" => {
            value.is_none()
        }
        _ => false,
    }
}

fn allowed(action: AuthAction<'_>, read_only: bool) -> bool {
    use AuthAction::*;
    match action {
        Pragma {
            pragma_name,
            pragma_value,
        } => inspection(pragma_name, pragma_value),
        Function { function_name } => !matches!(
            function_name.to_ascii_lowercase().as_str(),
            "sqlcipher_export" | "load_extension" | "fts3_tokenizer"
        ),
        // An ATTACH with a computed path can arrive without a filename, as
        // Unknown. VACUUM INTO also opens its destination through ATTACH.
        Attach { .. }
        | Detach { .. }
        | Unknown { .. }
        | CreateTempTable { .. }
        | CreateTempIndex { .. }
        | CreateTempView { .. }
        | CreateTempTrigger { .. } => false,
        Transaction { .. } | Savepoint { .. } => !read_only,
        _ => true,
    }
}

/// Installed once, after key verification, for the lifetime of the handle.
/// Read-only and writable handles are cached separately by the driver.
pub fn protect(connection: &mut Connection, read_only: bool) -> Result<(), String> {
    let mut configure = || -> rusqlite::Result<()> {
        connection.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
        connection.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
        if read_only {
            // In addition to the file's read-only open flags, reject writes
            // to every schema (including temp) in the SQLite engine.
            connection.pragma_update(None, "query_only", true)?;
        }
        connection.authorizer(Some(move |context: AuthContext<'_>| {
            if allowed(context.action, read_only) {
                Authorization::Allow
            } else {
                Authorization::Deny
            }
        }))
    };
    configure().map_err(|_| "Cannot apply SQLCipher connection protections.".into())
}
