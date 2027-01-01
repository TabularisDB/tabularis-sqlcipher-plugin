# Changelog

## [0.1.0-alpha.3]

- Enable SQL writes and single-row grid inserts, updates and deletes on writable connections.
- Check original values for concurrent edits and roll back ambiguous row changes.
- Enforce read-only mode per connection and run protected queries on a separate read-only handle.
- Reject incomplete BLOB previews on writes and retain large integer identifiers.

## [0.1.0-alpha.2]

- Add the JSON-RPC scaffold, development plan, CI and release packaging.
- Open an existing SQLCipher 4 file in `test_connection` and `ping`, honoring read-only mode.
- Collect, replace and clear the database passphrase through the Tabularis keychain API.
- Build the connection UI once and verify each native ZIP before publishing.
- Browse tables, columns, indexes and foreign keys in an existing SQLCipher 4 file.
- Run paginated read-only queries. Open every connection read-only even when the caller omits the flag.
- Reject attachments, cipher changes and attempts to export the database through SQL.
