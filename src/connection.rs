use std::collections::HashMap;

use rusqlite::{Connection, ErrorCode, OpenFlags};
use serde_json::Value;

// Debug is test-only so the passphrase cannot end up in a log line.
#[cfg_attr(test, derive(Debug))]
#[derive(PartialEq)]
pub struct ConnectionConfig {
    pub path: String,
    pub passphrase: String,
    pub read_only: bool,
}

impl ConnectionConfig {
    pub fn from_params(params: &Value) -> Result<Self, String> {
        let database = &params["database"];
        let path = database
            .as_str()
            .or_else(|| database[0].as_str())
            .unwrap_or_default();
        if path.is_empty() {
            return Err("Choose a SQLCipher database file.".into());
        }
        // The host leaves the key unset when the keychain entry is unavailable.
        let passphrase = params["extra"]["passphrase"].as_str().unwrap_or_default();
        if passphrase.is_empty() {
            return Err("Set the passphrase for this connection again.".into());
        }
        Ok(Self {
            path: path.into(),
            passphrase: passphrase.into(),
            read_only: match params.get("read_only") {
                None => false,
                Some(flag) => flag.as_bool().ok_or("Invalid read-only setting.")?,
            },
        })
    }
}

fn verify_schema(connection: &Connection, path: &str) -> Result<(), String> {
    connection
        .query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
        .map_err(|error| match error.sqlite_error_code() {
            Some(ErrorCode::NotADatabase) => {
                format!("Cannot decrypt {path}. Check the passphrase and cipher settings.")
            }
            _ => format!("Cannot read {path}: {error}"),
        })?;
    // SQLite reads an empty file as an empty database, so the schema read
    // above succeeds without ever decrypting a page.
    let pages: i64 = connection
        .query_row("PRAGMA page_count", [], |row| row.get(0))
        .map_err(|error| format!("Cannot read {path}: {error}"))?;
    if pages == 0 {
        return Err(format!(
            "{path} is empty. Choose a SQLCipher database file."
        ));
    }
    Ok(())
}

fn open_verified(config: &ConnectionConfig) -> Result<Connection, String> {
    // Without SQLITE_OPEN_CREATE a missing file is reported instead of created.
    let access = if config.read_only {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    } else {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    };
    let mut connection =
        Connection::open_with_flags(&config.path, access | OpenFlags::SQLITE_OPEN_NO_MUTEX)
            .map_err(|_| {
                format!(
                    "Cannot open {}. Check that the file exists and is readable.",
                    config.path
                )
            })?;
    // The key must be applied before any schema access. Its error is not
    // forwarded so the passphrase cannot reach the host.
    connection
        .pragma_update(None, "key", &config.passphrase)
        .map_err(|_| format!("Cannot apply the passphrase to {}.", config.path))?;
    verify_schema(&connection, &config.path)?;
    connection
        .pragma_update(None, "foreign_keys", true)
        .map_err(|_| "Cannot enable foreign key enforcement.")?;
    crate::query::protect(&mut connection, config.read_only)?;
    Ok(connection)
}

struct CachedConnection {
    passphrase: String,
    connection: Connection,
}

/// Verified handles, keyed by file and access mode.
#[derive(Default)]
pub struct Connections {
    cached: HashMap<(String, bool), CachedConnection>,
}

impl Connections {
    /// Returns the cached handle for `config`, opening and verifying a new one
    /// when none is cached or the passphrase changed.
    pub fn get(&mut self, config: &ConnectionConfig) -> Result<&Connection, String> {
        let key = (config.path.clone(), config.read_only);
        match self.cached.get(&key) {
            Some(cached) if cached.passphrase == config.passphrase => {}
            _ => {
                let connection = open_verified(config)?;
                self.cached.insert(
                    key.clone(),
                    CachedConnection {
                        passphrase: config.passphrase.clone(),
                        connection,
                    },
                );
            }
        }
        Ok(&self.cached[&key].connection)
    }

    pub fn test_connection(&mut self, config: &ConnectionConfig) -> Result<(), String> {
        self.cached.remove(&(config.path.clone(), config.read_only));
        self.get(config).map(|_| ())
    }

    pub fn ping(&mut self, config: &ConnectionConfig) -> Result<(), String> {
        let result = self
            .get(config)
            .and_then(|connection| verify_schema(connection, &config.path));
        if result.is_err() {
            self.cached.remove(&(config.path.clone(), config.read_only));
        }
        result
    }
}

#[cfg(test)]
mod tests;
