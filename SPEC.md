# MKL Language Specification (v0.1)

**File extension:** `.mkl`
**Encoding:** UTF-8 (LF `\n` or CRLF `\r\n`, normalized to `\n`)
**Data model:** Strict 1:1 JSON — `Map`, `List`, `String`, `Number` (finite), `Boolean`, `Null`.

MKL is a data-only configuration language combining YAML's visual lightness (implicit top-level map, `key: value`,
indented blocks, `-` lists) with Nix's structural clarity (dotted attribute paths, recursive map merging, `''...''`
indented multiline strings, and strict scalars).

---

## 1. Quick Example

```mkl
# Top-level document is an implicit map
name: "web-stack"
version: "2.4.0"

# Dotted paths & recursive map merging
server.host: "0.0.0.0"
server.port: 8080
server:
  tls: { enable: true, cert: "./certs/fullchain.pem" }

# Indented maps + Nix-style multiline strings
services.nginx:
  enable: true
  workers: 4
  virtual-hosts."example.com":
    root: "/var/www/example"
    force-ssl: true
  config: ''
    worker_connections 1024;
    keepalive_timeout 65;
  ''

# Indented block lists + inline flow lists
routes:
  - match.path: "/api"
    backend.host: "127.0.0.1"
    backend.port: 3000
    methods: ["GET", "POST"]
  - match.path: "/static"
    root: "./public"
```

---

## 2. Comments & Whitespace

- **Line comments only:** `#` through end of line. (No block comments.)
- **Indentation (block mode):**
  - Spaces (`0x20`) only. Leading tabs (`\t`) in block mode are a syntax error.
  - Any consistent indentation width per nested block is allowed.
  - Blank lines (spaces and/or comments only) are ignored for indentation tracking.
- **Flow mode (`{ ... }` and `[ ... ]`):**
  - Indentation is ignored.
  - Block constructs (`-` lists and unbraced indented maps) are not allowed inside `{ ... }` or `[ ... ]`.

---

## 3. Lexical Elements

### Keys & Dotted Paths
- **Bare key:** `[A-Za-z_][A-Za-z0-9_-]*`
  - Keywords (`true`, `false`, `null`) are valid bare keys when in key position (before `:` or `.`).
- **Quoted key:** Standard double-quoted string `"..."` (may be empty `""`).
- **Key path:** One or more keys joined by `.` with no surrounding whitespace (e.g. `services.nginx."example.com".root`).

### Strings

1. **Single-line strings `"..."`:**
   - Raw newlines and unescaped control characters (`U+0000`–`U+001F`) are syntax errors.
   - Escapes: `\"`, `\\`, `\/`, `\b`, `\f`, `\n`, `\r`, `\t`, `\uXXXX` (including UTF-16 surrogate pairs), and `\u{X...}`
     (1–6 hex digits).

2. **Indented multiline strings `''...''`:**
   - Delimited by `''` and `''`.
   - **Escapes** (lexed inside `''...''`):
     - `'''` -> literal `''`
     - `''\'` -> literal `'`
     - `''\\` -> literal `\`
     - `''\n`, `''\r`, `''\t` -> LF, CR, TAB
     - Any other `''\` sequence is a syntax error.
   - **Dedent algorithm** (applied before expanding escapes):
     1. Normalize `\r\n` to `\n`.
     2. If the content immediately after the opening `''` is zero or more spaces followed by `\n`, strip that first
        line (including the `\n`).
     3. Split into lines. Compute `min_indent` as the minimum count of leading spaces (`0x20`) across all lines that
        contain at least one non-space character (default `0` if none).
     4. Strip `min(leading_spaces, min_indent)` spaces from each line.
     5. If the final line (immediately before the closing `''`) contains only spaces, strip it to `""`.
     6. Rejoin lines with `\n`, then expand escapes.

### Numbers (Strictly Finite)
- **Integers:**
  - Decimal: `-?(0|[1-9](_?[0-9])*)`
  - Hex: `-?0x[0-9a-fA-F](_?[0-9a-fA-F])*`
  - Octal: `-?0o[0-7](_?[0-7])*`
  - Binary: `-?0b[01](_?[01])*`
- **Floats:**
  - `-?(0|[1-9](_?[0-9])*)(\.[0-9](_?[0-9])*([eE][+-]?[0-9](_?[0-9])*)?|[eE][+-]?[0-9](_?[0-9])*)`
- No `NaN`, `Infinity`, leading zeros (`01`), leading decimal (`.5`), or trailing decimal (`1.`).

### Booleans & Null
- Booleans: `true`, `false` (exact lowercase only).
- Null: `null` (exact lowercase only).

---

## 4. Collections & Indentation Rules

### Maps
- **Document root** may be any MKL value starting at column `0`: an implicit `block_map` (`key: value` entries), a
  `block_list` (`-` items), or a single `flow_value` (scalar, `{ ... }`, or `[ ... ]`). An empty (or comment-only) file
  parses as `{}`.
- **Block map:** One `key_path ":" value` entry per line at the same indentation column.
  - A key followed by nothing (`key:`) is a syntax error—write `key: {}` or `key: null` explicitly.
- **Flow map `{ ... }`:**
  - Entries are `key_path ":" flow_value`.
  - Separated by `,` and/or `NEWLINE` (same-line entries require `,`; trailing `,` allowed).

### Lists
- **Block list:** Strictly indented under its parent key (or outer `-`):
  ```mkl
  routes:
    - match.path: "/api"
      backend.port: 3000
    - match.path: "/static"
      root: "./public"
  ```
  Each item starts with `-` followed by either:
  1. Space + a `flow_value` (`- "prod"`, `- { a: 1 }`),
  2. Space + an inline-started `block_map` (its first `key_path ":"` sets the indentation column for subsequent keys
     in that item),
  3. Space + another `-` (nested inline-started `block_list`), or
  4. `NEWLINE` + indented value (`block_map`, `block_list`, or `flow_value`).
- **Flow list `[ ... ]`:**
  - Elements are `flow_value`.
  - Separated by `,` and/or `NEWLINE` (same-line elements require `,`; trailing `,` allowed).

---

## 5. Dotted-Path Merging Semantics

Every `key_path: value` inserts `value` into the current map along segments `[k_1, ..., k_n]`:

1. For intermediate segments `k_1 .. k_{n-1}`:
   - Missing -> create `{}` and descend.
   - Existing map -> descend.
   - Existing non-map -> **error** (type conflict).
2. For leaf segment `k_n`:
   - Missing -> assign `value`.
   - Existing map **and** `value` is a map -> recursively merge `value` into the existing map using these same rules.
   - Otherwise -> **error** (duplicate key / type conflict).

Lists are atomic values and never merge (`a: [1]` followed by `a: [2]` is an error).

Merging applies uniformly in both block maps and flow maps (e.g. `{ a.x: 1, a.y: 2 }` -> `{"a": {"x": 1, "y": 2}}`).

---

## 6. Grammar (EBNF)

```ebnf
document     = [ block_map | block_list | flow_value ] EOF ;

block_map    = block_entry { NEWLINE block_entry } [ NEWLINE ] ;
block_entry  = key_path ":" block_value ;

block_value  = flow_value
             | NEWLINE INDENT ( block_map | block_list ) DEDENT ;

block_list   = list_item { NEWLINE list_item } [ NEWLINE ] ;
list_item    = "-" ( flow_value
                   | inline_block_map
                   | inline_block_list
                   | NEWLINE INDENT ( block_map | block_list | flow_value ) DEDENT ) ;

flow_value   = scalar | flow_map | flow_list ;

flow_map     = "{" [ sep ] [ flow_entry { sep flow_entry } [ sep ] ] "}" ;
flow_entry   = key_path ":" flow_value ;

flow_list    = "[" [ sep ] [ flow_value { sep flow_value } [ sep ] ] "]" ;

sep          = ( "," [ NEWLINE ] ) | NEWLINE ;

key_path     = key { "." key } ;
key          = IDENT | STRING ;

scalar       = STRING | INDENTED_STRING | NUMBER | "true" | "false" | "null" ;
```

---

## 7. Intentionally Omitted

- No computation: no functions, variables, interpolation, imports, conditionals, or operators.
- No YAML footguns: no unquoted strings, no `yes`/`no`/`on`/`off` booleans, no `~` or empty `null`, no anchors/aliases
  (`&`, `*`, `<<`), no tags (`!tag`), no `|`/`>` chomping indicators.
- No block comments (`/* ... */`).
