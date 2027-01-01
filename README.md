<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/TabularisDB/tabularis/main/.github/assets/banner-dark.png" />
    <img src="https://raw.githubusercontent.com/TabularisDB/tabularis/main/.github/assets/banner-light.png" alt="Tabularis" width="600" />
  </picture>
</div>

# tabularis-sqlcipher-plugin

[![CI](https://github.com/TabularisDB/tabularis-sqlcipher-plugin/actions/workflows/ci.yml/badge.svg)](https://github.com/TabularisDB/tabularis-sqlcipher-plugin/actions/workflows/ci.yml)

A standalone [SQLCipher](https://github.com/sqlcipher/sqlcipher) driver for
[Tabularis](https://github.com/TabularisDB/tabularis).

**Alpha.** Browse, query and edit an existing SQLCipher 4 database.
The passphrase field requires the [local driver slot change](https://github.com/TabularisDB/tabularis/pull/2259).
The manifest targets Tabularis 0.40.0. [Release checks](docs/IMPLEMENTATION_PLAN.md)
· [Feature request](https://github.com/TabularisDB/tabularis/issues/757)

## Table of Contents

- [Features](#features)
- [Connection Configuration](#connection-configuration)
- [Installation](#installation)
- [How It Works](#how-it-works)
- [Supported Operations](#supported-operations)
- [Building from Source](#building-from-source)
- [Development](#development)
- [Changelog](#changelog)
- [Maintainers](#maintainers)
- [License](#license)

## Features

- Open a SQLCipher 4 file with the default cipher settings.
- Inspect tables, columns, indexes and foreign keys.
- Run SQL with pagination. Each request runs one statement.
- Insert, update and delete grid rows on a writable connection.
- Enforce read-only access per connection using the database engine.

## Connection Configuration

Select **SQLCipher** in New Connection and fill in the following fields.

| Input | Purpose |
| --- | --- |
| Database file | Select an existing SQLCipher 4 file with the Tabularis file picker. |
| Passphrase | The host stores it in the system keychain. Leave the field untouched to keep a saved value, type a replacement or select Clear to remove it on save. |
| Read-only mode | Select Read-only mode in Advanced to block writes. Otherwise the driver requests write access. |

## Installation

On a compatible Tabularis build, install **SQLCipher** from the plugin
catalogue once it is published. For a development build, extract the local ZIP
into the `sqlcipher` folder under the Tabularis plugins directory and enable
the driver in Settings. Tabularis 0.39.0 cannot render the passphrase field.

To exercise it locally, follow
[Building from Source](#building-from-source). The release workflow packages
the binary, passphrase field, translations and manifest for Linux and macOS on x64 and ARM64, and Windows on x64.

## How It Works

Tabularis starts the executable named in `.tabularium` and sends one JSON-RPC
2.0 request per line on stdin. The driver writes each response to stdout with
the same request ID. Notifications produce no response.
[Tabularis plugin guide](https://github.com/TabularisDB/tabularis/blob/main/plugins/PLUGIN_GUIDE.md)

## Supported Operations

| Method | Current behavior |
| --- | --- |
| `initialize`, `shutdown` | Return a null result. |
| `test_connection` | Opens the file, applies the passphrase and reads `sqlite_master`, then caches the handle. Returns `{"success": true}`. |
| `ping` | Reuses the cached handle for the same file, read-only flag and passphrase, and reads `sqlite_master` again. Returns a null result. |
| `get_tables`, `get_columns`, `get_indexes`, `get_foreign_keys` | Inspect the opened database. |
| `get_schema_snapshot`, `get_all_columns_batch`, `get_all_foreign_keys_batch` | Load schema metadata for several tables. |
| `execute_query` | Run a single statement with the connection's access mode. |
| `execute_read_only_query` | Always use a read-only handle, including on writable connections. |
| `insert_record`, `update_record`, `delete_record` | Edit one row, checking original values when provided. A change matching multiple rows rolls back. |
| Unknown methods | Return JSON-RPC error `-32601`. |

### Limits

Use one statement per request and order paginated queries explicitly. Each
result or page is limited to 100,000 rows. BLOB previews include the first
10 KiB. Large integers that cannot be represented safely in JavaScript are
returned as decimal strings. Truncated BLOB previews cannot be written back.
To reset a column on an existing row, enter its value explicitly. SQLite does
not support `SET column = DEFAULT`. New rows can use database defaults.

The driver does not create database files, attach other databases, open
explicit transactions, change cipher settings or export databases through SQL.
SQLCipher 3 files, raw keys and prompting for an unsaved passphrase are
outside this release. If verification fails, check the passphrase and cipher
settings. If the keychain entry is unavailable, enter the passphrase again.

## Building from Source

Run these commands from the repository root with stable Rust, Node.js 22.12+, pnpm and Python 3.11+ installed.

```sh
cargo build --locked --release
pnpm --dir ui install --frozen-lockfile
pnpm --dir ui build
python3 .github/scripts/package.py target/release sqlcipher-local.zip
```

The executable is `target/release/sqlcipher-plugin` (`.exe` on Windows).
To check startup from a shell, send a lifecycle request:

```sh
echo '{"jsonrpc":"2.0","id":1,"method":"initialize"}' | ./target/release/sqlcipher-plugin
```

The response contains request ID `1` and `"result": null`.

## Development

### Local checks

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
pnpm --dir ui typecheck
pnpm --dir ui test
```

CI also checks the stdio protocol, Markdown, dependencies and the registry manifest.

### PR titles and versioning

Use a Conventional Commits title such as `feat(connection): open an encrypted file`.
Apply exactly one release-channel label to each PR. Use `prerelease:alpha` during
initial development. The other channels are `prerelease:beta`, `prerelease:rc`
and `prerelease:stable`.

CI uses the title and label to suggest a version. On a stable baseline, a
feature increments the minor version and a fix increments the patch version.
Within the same prerelease channel, the sequence advances by one. Documentation
and CI changes alone do not request a release.

### Publishing a release

Align the versions in `Cargo.toml`, `Cargo.lock` and `.tabularium`, then add a
`## [x.y.z]` section to the changelog using the full version, including any
prerelease suffix. Use the manual Release workflow to check all five ZIPs without publishing.
Pushing the matching `v` tag runs the release workflow.
It attaches a ZIP for each platform and the standalone manifest to GitHub Releases.

## Changelog

See the [changelog](CHANGELOG.md) for the development history.

## Maintainers

- [@aaravmaloo](https://github.com/aaravmaloo)

## License

[Apache License 2.0](LICENSE)
