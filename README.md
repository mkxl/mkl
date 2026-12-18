# mkl

A data-only configuration language (`.mkl`) combining YAML's visual lightness with Nix's structural clarity.

See [SPEC.md](SPEC.md) for the full language specification.

## Workspace Crates
- `serde-mkl` — lightweight library (`serde` + `indexmap` only) with parser, canonical formatter, `mkl!` macro, and native `serde` serializer/deserializer.
- `mkl-cli` — CLI binary (`mkl`) for converting, checking, and formatting `.mkl` files.

## CLI Usage

```sh
# Convert .mkl to JSON (reads stdin if no file is given)
mkl to-json config.mkl
mkl to-json --compact config.mkl

# Validate one or more .mkl files
mkl check config.mkl

# Format a .mkl file
mkl fmt config.mkl
mkl fmt --write config.mkl
mkl fmt --check config.mkl
```

## Library Usage

```rust
use serde::{Deserialize, Serialize};
use serde_mkl::{Value, from_str, from_value, mkl, to_string, to_value};
use std::str::FromStr;

#[derive(Deserialize, Serialize)]
struct Server {
    host: String,
    port: u16,
}

let value = Value::from_str("host: \"0.0.0.0\"\nport: 8080\n")?;
let server: Server = from_str("host: \"0.0.0.0\"\nport: 8080\n")?;
let as_value: Value = to_value(&server)?;
let round_tripped: Server = from_value(as_value)?;
let rendered: String = to_string(&round_tripped)?;
let formatted: String = value.to_string();

// Construct values with `mkl!` (bare keys are literal; wrap dynamic keys in `(expr)`):
let domain = "example.com";
let port = 8080;
let inline = mkl! {
    server.host: "0.0.0.0",
    server.port: port,
    services.nginx.virtual-hosts.(domain).force-ssl: true,
};
```

In `mkl!`, bare identifiers in key position are literal MKL keys (including hyphenated keys like `force-ssl`), while parenthesized key segments like `(domain)` evaluate any `AsRef<str>` Rust expression by reference and treat the result as a single key segment (preserving dots).
