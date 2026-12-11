# SQLCipher driver for Tabularis

[![CI](https://github.com/TabularisDB/tabularis-sqlcipher-plugin/actions/workflows/ci.yml/badge.svg)](https://github.com/TabularisDB/tabularis-sqlcipher-plugin/actions/workflows/ci.yml)

This standalone Rust plugin is in early development. The scaffold handles
`initialize` and `shutdown` over JSON-RPC on stdin and stdout. Database
connections and queries are planned for v1.

The first milestone is to open an existing SQLCipher 4 file with a passphrase
and verify the key by reading the schema. See the
[implementation plan](docs/IMPLEMENTATION_PLAN.md) and
[Tabularis issue #757](https://github.com/TabularisDB/tabularis/issues/757).

## Build and test

Run these commands from the repository root with stable Rust installed.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
echo '{"jsonrpc":"2.0","id":1,"method":"initialize"}' | ./target/release/sqlcipher-plugin
```

The example returns a null result with request ID 1. The scaffold returns an
explicit error for `test_connection` and `ping`.

## Release packaging

Before tagging a release, align the versions in `Cargo.toml`, `Cargo.lock`
and `.tabularium`, and add a versioned section to the [changelog](CHANGELOG.md).
A matching `v*` tag builds ZIP archives for Linux and macOS on x64 and ARM64
and Windows on x64. The workflow also attaches the manifest to the release.

## Maintainer

[@aaravmaloo](https://github.com/aaravmaloo) maintains this driver.
Open a pull request against `main` and include steps to verify the change.
The [Tabularis plugin guide](https://github.com/TabularisDB/tabularis/blob/main/plugins/PLUGIN_GUIDE.md)
describes the host protocol.

## License

[Apache License 2.0](LICENSE)
