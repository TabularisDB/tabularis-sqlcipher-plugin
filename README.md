<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/TabularisDB/tabularis/main/.github/assets/banner-dark.png" />
    <img src="https://raw.githubusercontent.com/TabularisDB/tabularis/main/.github/assets/banner-light.png" alt="Tabularis" width="600" />
  </picture>
</div>

# tabularis-sqlcipher-plugin

[![CI](https://github.com/TabularisDB/tabularis-sqlcipher-plugin/actions/workflows/ci.yml/badge.svg)](https://github.com/TabularisDB/tabularis-sqlcipher-plugin/actions/workflows/ci.yml)

A standalone [SQLCipher](https://github.com/sqlcipher/sqlcipher) driver in development
for [Tabularis](https://github.com/TabularisDB/tabularis). Its goal is to let
you open and query passphrase-protected SQLite files from Tabularis.

**Development status.** The driver opens an existing SQLCipher 4 file and
verifies its passphrase. Browsing and querying come next. The passphrase field requires the [local driver slot change](https://github.com/TabularisDB/tabularis/pull/2259).
The manifest targets Tabularis 0.40.0. [Implementation plan](docs/IMPLEMENTATION_PLAN.md)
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

The first release targets three workflows:

- Open an existing SQLCipher 4 database and verify the passphrase by reading its schema.
- Browse tables and columns, run queries and persist edits to a writable file.
- Open a file in read-only mode and have the database engine enforce that choice.

## Connection Configuration

Select **SQLCipher** in New Connection and fill in the following fields.

| Input | Purpose |
| --- | --- |
| Database file | Select an existing SQLCipher 4 file with the Tabularis file picker. |
| Passphrase | Save it in the OS keychain through the host's secret-field API. The driver reads it from `params.extra.passphrase`. |
| Read-only mode | Open the file with read-only flags when selected. |

## Installation

The driver is available from source. To exercise it locally, follow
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
| Other methods, including `execute_query` | Return JSON-RPC error `-32601` (method not found). |

## Building from Source

From the repository root with stable Rust, Node.js 22.12+ and pnpm installed, run:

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
