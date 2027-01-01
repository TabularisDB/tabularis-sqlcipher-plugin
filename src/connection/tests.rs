use super::*;
use serde_json::json;
use tempfile::TempDir;

const PASSPHRASE: &str = "correct horse";

/// Creates a SQLCipher 4 file holding one row in `items`.
fn encrypted_fixture(dir: &TempDir, passphrase: &str) -> String {
    let path = dir.path().join("fixture.db");
    let connection = Connection::open(&path).unwrap();
    connection.pragma_update(None, "key", passphrase).unwrap();
    connection
        .execute_batch("CREATE TABLE items (name TEXT); INSERT INTO items VALUES ('first');")
        .unwrap();
    assert_ne!(&std::fs::read(&path).unwrap()[..16], b"SQLite format 3\0");
    path.to_str().unwrap().into()
}

fn config(path: &str, passphrase: &str, read_only: bool) -> ConnectionConfig {
    ConnectionConfig {
        path: path.into(),
        passphrase: passphrase.into(),
        read_only,
    }
}

#[test]
fn reads_the_file_passphrase_and_read_only_flag() {
    let params =
        json!({"database": ["/tmp/a.db"], "read_only": true, "extra": {"passphrase": "p"}});
    assert_eq!(
        ConnectionConfig::from_params(&params),
        Ok(config("/tmp/a.db", "p", true))
    );
    let params = json!({"database": "/tmp/a.db", "extra": {"passphrase": "p"}});
    assert_eq!(
        ConnectionConfig::from_params(&params),
        Ok(config("/tmp/a.db", "p", false))
    );
}

#[test]
fn requires_a_file_and_a_passphrase() {
    let missing_file = json!({"database": "", "extra": {"passphrase": "p"}});
    assert_eq!(
        ConnectionConfig::from_params(&missing_file),
        Err("Choose a SQLCipher database file.".into())
    );
    for extra in [json!({}), json!({"passphrase": ""})] {
        let params = json!({"database": "/tmp/a.db", "extra": extra});
        assert_eq!(
            ConnectionConfig::from_params(&params),
            Err("Set the passphrase for this connection again.".into())
        );
    }
}

#[test]
fn opens_a_file_with_the_right_passphrase() {
    let dir = TempDir::new().unwrap();
    for passphrase in [PASSPHRASE, "it's a 'quoted' key"] {
        let path = encrypted_fixture(&dir, passphrase);
        let mut connections = Connections::default();
        assert_eq!(
            connections.test_connection(&config(&path, passphrase, false)),
            Ok(())
        );
        drop(connections);
        std::fs::remove_file(&path).unwrap();
    }
}

#[test]
fn a_wrong_passphrase_asks_to_check_the_cipher_settings() {
    let dir = TempDir::new().unwrap();
    let path = encrypted_fixture(&dir, PASSPHRASE);
    let message = Connections::default()
        .test_connection(&config(&path, "wrong passphrase", false))
        .unwrap_err();
    assert_eq!(
        message,
        format!("Cannot decrypt {path}. Check the passphrase and cipher settings.")
    );
}

#[test]
fn an_empty_file_is_rejected() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("empty.db");
    std::fs::write(&path, b"").unwrap();
    let path = path.to_str().unwrap();
    for read_only in [false, true] {
        assert_eq!(
            Connections::default().test_connection(&config(path, PASSPHRASE, read_only)),
            Err(format!(
                "{path} is empty. Choose a SQLCipher database file."
            ))
        );
    }
    assert_eq!(std::fs::metadata(path).unwrap().len(), 0);
}

#[test]
fn opens_an_encrypted_file_with_no_tables() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("no-tables.db");
    let connection = Connection::open(&path).unwrap();
    connection.pragma_update(None, "key", PASSPHRASE).unwrap();
    connection.pragma_update(None, "user_version", 1).unwrap();
    drop(connection);
    let path = path.to_str().unwrap();
    for read_only in [false, true] {
        assert_eq!(
            Connections::default().test_connection(&config(path, PASSPHRASE, read_only)),
            Ok(())
        );
    }
}

#[test]
fn a_missing_file_is_not_created() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("missing.db");
    let path = path.to_str().unwrap();
    for read_only in [false, true] {
        let message = Connections::default()
            .test_connection(&config(path, PASSPHRASE, read_only))
            .unwrap_err();
        assert_eq!(
            message,
            format!("Cannot open {path}. Check that the file exists and is readable.")
        );
        assert!(!dir.path().join("missing.db").exists());
    }
}

#[test]
fn read_only_mode_rejects_writes() {
    let dir = TempDir::new().unwrap();
    let path = encrypted_fixture(&dir, PASSPHRASE);
    let mut connections = Connections::default();
    let insert = "INSERT INTO items VALUES ('second')";

    let read_only = connections.get(&config(&path, PASSPHRASE, true)).unwrap();
    let error = read_only.execute(insert, []).unwrap_err();
    assert_eq!(error.sqlite_error_code(), Some(ErrorCode::ReadOnly));

    // Switching the flag opens a separate, writable handle.
    let writable = connections.get(&config(&path, PASSPHRASE, false)).unwrap();
    assert_eq!(writable.execute(insert, []), Ok(1));
}

#[test]
fn a_changed_passphrase_is_checked_again() {
    let dir = TempDir::new().unwrap();
    let path = encrypted_fixture(&dir, PASSPHRASE);
    let mut connections = Connections::default();
    assert_eq!(connections.ping(&config(&path, PASSPHRASE, false)), Ok(()));
    assert!(connections
        .ping(&config(&path, "wrong passphrase", false))
        .unwrap_err()
        .starts_with("Cannot decrypt"));
    assert_eq!(connections.ping(&config(&path, PASSPHRASE, false)), Ok(()));
}
