# DepositTrail

A local-first desktop app for Mac and Windows that helps a small business follow money in,
money out and cash timing, and see what needs attention.

**Status: foundation only.** The schema, the API contract and the shell exist. Import, matching,
analysis and the interface are not implemented yet; those operations return "not available".

## Run it

Needs Rust (stable) and Node with npm.

```sh
cd app && npm install

# Desktop app
npm run tauri dev

# Or in a browser, with the development bridge
cargo run -p dt-bridge -- --db target/bridge-data   # in one terminal, from the repository root
npm run dev                                          # in another, from app/; open localhost:1420
```

## Check it

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd app && npm run check && npm run build
```

## Read next

- [Architecture and module ownership](docs/ARCHITECTURE.md)
- [Database schema](docs/SCHEMA.md)
- [API and figure definitions](docs/API.md)

MIT licence.
