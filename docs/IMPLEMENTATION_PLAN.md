# SQLCipher v1 implementation plan

## Open an existing encrypted database

Implement `test_connection` with `rusqlite` and the
`bundled-sqlcipher-vendored-openssl` feature in this plugin. Use the host
file picker and a password field in the `connection-modal.extra_fields` slot.
Save the passphrase with `setSecretField("passphrase", value)` so Tabularis
stores it in the OS keychain and supplies it to the driver in `params.extra`.

Open an existing file without the create flag. Honor `params.read_only` at
open time. Apply the key before any schema access, then read
`SELECT count(*) FROM sqlite_master` before returning success or caching the
handle. Close the handle on failure. If decryption fails, tell the user to
check the passphrase and cipher settings. Keep passphrases and key statements
out of logs and errors.

Test a SQLCipher 4 fixture with a valid passphrase, a passphrase containing
a quote, a wrong passphrase and a missing passphrase. Check that a missing
file stays missing and that changing the key or read-only flag forces a fresh
connection check.

## Read and write

Implement table and column discovery and SQL execution. On a writable
fixture, read a known row, update it, reopen the file and verify the change.
Open the same fixture in read-only mode and check that reads succeed and
writes fail. Once these paths pass, enable the corresponding manifest
capabilities and exercise the driver from Tabularis.

## Release scope

Package the connection UI with the driver and test opening a file from a
packaged build. Raw keys, SQLCipher 3 compatibility, custom cipher settings
and prompting for an unsaved passphrase are follow-up work.

[Scope agreed in issue #757](https://github.com/TabularisDB/tabularis/issues/757#issuecomment-7581795495)
