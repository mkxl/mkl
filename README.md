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
use serde_mkl::{Value, from_str, mkl, to_string};
use std::str::FromStr;

#[derive(Deserialize, Serialize)]
struct Server {
    host: String,
    port: u16,
}

let value = Value::from_str("host: \"0.0.0.0\"\nport: 8080\n")?;
let inline = mkl! {
    server.host: "0.0.0.0",
    server.port: 8080,
};
let server: Server = from_str("host: \"0.0.0.0\"\nport: 8080\n")?;
let rendered: String = to_string(&server)?;
let formatted: String = value.to_string();
```
