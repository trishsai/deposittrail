# Contributing

Bug reports, import formats that do not work and small fixes are welcome. For a larger change,
open an issue first.

**Never attach real financial records**, in an issue, a pull request or a test. Make up a few
rows that show the problem, with invented names and numbers.

## Set up

Stable Rust (1.90 or later), Node with npm and Python 3. See the
[README](README.md#build-from-source).

## How the code is arranged

[Architecture](docs/ARCHITECTURE.md). In short:

- All money logic is in `crates/dt-core`. The interface formats values and never calculates them.
- Money is whole minor units. Never use floating point for it.
- Every imported record points back to its source row.
- Missing data is reported as missing, never as zero.
- A figure's rows add up to the figure.

## Before a pull request

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python3 scripts/check_docs.py
cd app && npm run check && npm run format:check && npm run build
```

- A change to a calculation comes with a test whose expected figure is worked out by hand or
  from the raw input, not copied from the program's output.
- A new operation or table is added to [API.md](docs/API.md) or [SCHEMA.md](docs/SCHEMA.md).
- After changing a dependency, run `python3 scripts/third_party.py`. Keep new dependencies
  permissively licensed.
- After changing the sample generator, rewrite `sample-data/` and run
  `python3 scripts/verify_sample.py`.
- Write interface text in plain words and sentence case.

Contributions are under the [MIT licence](LICENSE). Report security problems as described in
[SECURITY.md](SECURITY.md).
