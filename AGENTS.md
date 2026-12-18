# AGENTS.md

## Commands
- Use the pinned nightly toolchain from `rust-toolchain.toml` (`nightly-2026-07-25`, edition 2024).
- Fast verification: `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features`, then
  `cargo test --workspace`.
- Optional Nix entrypoint: `nix develop` provides the pinned Rust toolchain via `github:mkxl/flake-rs`; `nix build`
  builds and tests the workspace via crane (including `serde-mkl/tests/fixtures/` via `pkgs.lib.fileset`).
- Keep tests in `serde-mkl/tests/` (conformance fixtures in `serde-mkl/tests/fixtures/{valid,invalid}` plus Rust
  integration tests) and `mkl-cli/tests/` rather than inline `#[cfg(test)]` blocks inside production modules.

## Architecture
- Two-crate Cargo workspace (`serde-mkl` library + `mkl-cli` binary producing `mkl`):
  - `serde-mkl/` has only `indexmap` and `serde` as runtime dependencies so downstream crates (including `mkutils`) can
    depend on `serde-mkl` cleanly without cycles or CLI overhead.
    - `serde-mkl/src/error.rs` defines `Position`, `Span`, `ErrorKind`, and `Error` (implementing `serde::de::Error` and
      `serde::ser::Error`) with source-snippet formatting.
    - `serde-mkl/src/value.rs` defines the JSON-parity data model (`Value`, `Number`, `Map`, `Index`) backed by
      `IndexMap`, including `FromStr`, `Display`, `Default`/`take`, `get`/`get_mut`, and indexing.
    - `serde-mkl/src/lexer.rs` tokenizes UTF-8 MKL source into flat tokens carrying exact `Span` (1-based line/column),
      handling `#` line comments, strict block-mode tab rejection, single-line `"..."` escapes, Nix-style `''...''`
      dedented multiline strings, and finite numeric literals.
    - `serde-mkl/src/parser.rs` implements a column-guided recursive-descent parser for hybrid block/flow syntax and
      recursive dotted-path map merging.
    - `serde-mkl/src/format.rs` renders any `Value` back to canonical `.mkl` (backing `Display for Value` and
      `to_string`).
    - `serde-mkl/src/de.rs` implements zero-copy native `serde::Deserializer` (`from_str`, `from_slice`, `from_reader`,
      `from_value`, `from_value_ref`), borrowing unescaped keys and strings directly as `&'de str` via
      `ParsedValue<'de>`.
    - `serde-mkl/src/ser.rs` implements native `serde::Serializer` into `Value` (`to_value`, `to_string`, `to_vec`,
      `to_writer`).
    - `serde-mkl/src/macros.rs` defines the `serde_mkl::mkl!` declarative macro for constructing `Value` literals with
      bare, hyphenated, quoted, and dynamic `(expr)` keys, dotted paths with recursive map merging, and implicit
      top-level maps.
  - `mkl-cli/` exposes the `mkl` CLI (`to-json`, `check`, `fmt`) using `mkutils`, `clap`, `camino`, `anyhow`, and
    `serde_json`.
  - `editors/sublime/MKL.sublime-syntax` provides Sublime Text / `bat` / `syntect` syntax highlighting for `.mkl`.

## Style Guide
- In `mkl-cli`, follow the `mkutils::Utils` extension style (`.ok()`, `.err()`, `.some()`, `.push_to(...)`,
  `.ref_immut()`, `.ref_mut()`, `.println()`).
- In `serde-mkl`, keep runtime dependencies minimal (`indexmap` + `serde` only).
- Match local import aliases such as `anyhow::Error as AnyhowError`, `std::io::Error as IoError`, and
  `serde_json::Value as JsonValue`.
- Root `Cargo.toml` denies Rust warnings and Clippy `all`, `cargo`, `nursery`, and `pedantic` across the workspace.
- Formatting is configured in `rustfmt.toml` (`max_width = 120`, crate-level import grouping).

## Agent Maintenance
- Review and update `AGENTS.md` whenever commands, architecture, spec behavior, or conventions change.
