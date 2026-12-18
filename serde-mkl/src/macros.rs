/// Constructs an MKL [`Value`](crate::Value) using MKL/JSON-like literal syntax.
///
/// Supports everything `serde_json::json!` supports (`null`, `true`, `false`, lists, maps,
/// trailing commas, and arbitrary [`serde::Serialize`] Rust expressions), plus MKL-specific map
/// features:
///
/// - **Bare keys** (including hyphens and keywords): `{ host: "0.0.0.0", force-ssl: true }`. Bare identifiers in key
///   position are always literal key names, not Rust variables.
/// - **Quoted keys**: `{ "example.com": true }`.
/// - **Dynamic expression keys**: `{ (key_var): 42 }` or `services.(name).port: 8080`. Parenthesize any Rust expression
///   implementing `AsRef<str>` (`&str`, `String`, `&String`, `Cow<str>`, `format!(...)`, etc.); the expression is
///   borrowed (never moved) and treated as a single literal key segment (dots inside the string are preserved, not
///   split).
/// - **Dotted key paths & recursive map merging**: `{ server.host: "0.0.0.0", server.port: 8080 }`.
/// - **Implicit top-level map** (matching `.mkl` documents): `mkl! { host: "0.0.0.0", port: 8080 }`.
///
/// # Panics
///
/// Panics at runtime if:
/// - A Rust expression fails to serialize into a [`Value`](crate::Value) (for example, a non-finite float such as
///   `f64::NAN`).
/// - Map entries have a duplicate key or a map/non-map merge conflict (matching MKL's dotted-path merging rules).
///
/// # Examples
///
/// ```
/// use serde_mkl::{Value, mkl};
///
/// let port = 8080;
/// let domain = "example.com";
///
/// // Implicit top-level map with dotted paths, bare/hyphenated/quoted/dynamic keys, and merging:
/// let config = mkl! {
///     name: "web-stack",
///     server.host: "0.0.0.0",
///     server.port: port,
///     server: {
///         tls.enable: true,
///     },
///     services.nginx.virtual-hosts.(domain): {
///         force-ssl: true,
///         root: "/var/www/example",
///     },
///     routes: [
///         { match.path: "/api", methods: ["GET", "POST"] },
///         { match.path: "/health", auth: null },
///     ],
/// };
///
/// assert_eq!(config.as_map().unwrap()["server"].as_map().unwrap()["port"], mkl!(8080));
/// assert_eq!(mkl!([1, true, null, "ok"]).as_list().unwrap().len(), 4);
/// assert_eq!(mkl!(), Value::empty_map());
/// ```
#[macro_export]
macro_rules! mkl {
    () => {
        $crate::Value::empty_map()
    };
    (null) => {
        $crate::Value::Null
    };
    (true) => {
        $crate::Value::Bool(true)
    };
    (false) => {
        $crate::Value::Bool(false)
    };
    ([ $($tt:tt)* ]) => {
        $crate::mkl_internal!(@array [] $($tt)*)
    };
    ({ $($tt:tt)* }) => {
        $crate::mkl_internal!(@map_start $($tt)*)
    };
    ($($tt:tt)+) => {
        $crate::mkl_internal!(@top_scan_seg [ $($tt)+ ] $($tt)+)
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! mkl_internal {
    // -------------------------------------------------------------------------
    // Top-level lookahead: distinguishes implicit top-level map (`k1.k2: v, ...`)
    // from an arbitrary Rust expression (`a.b`, `a - b`, `foo::bar`, `(x)`, etc.).
    // -------------------------------------------------------------------------
    (@top_scan_seg [ $($orig:tt)+ ] $k:ident $($rest:tt)*) => {
        $crate::mkl_internal!(@top_scan_after_bare [ $($orig)+ ] $($rest)*)
    };
    (@top_scan_seg [ $($orig:tt)+ ] $k:literal $($rest:tt)*) => {
        $crate::mkl_internal!(@top_scan_after_seg [ $($orig)+ ] $($rest)*)
    };
    (@top_scan_seg [ $($orig:tt)+ ] ($($k:tt)*) $($rest:tt)*) => {
        $crate::mkl_internal!(@top_scan_after_seg [ $($orig)+ ] $($rest)*)
    };
    (@top_scan_seg [ $($orig:tt)+ ] $($rest:tt)*) => {
        $crate::mkl_internal!(@expr $($orig)+)
    };

    (@top_scan_after_bare [ $($orig:tt)+ ] : $($rest:tt)*) => {
        $crate::mkl_internal!(@map_start $($orig)+)
    };
    (@top_scan_after_bare [ $($orig:tt)+ ] . $($rest:tt)*) => {
        $crate::mkl_internal!(@top_scan_seg [ $($orig)+ ] $($rest)*)
    };
    (@top_scan_after_bare [ $($orig:tt)+ ] - $part:ident $($rest:tt)*) => {
        $crate::mkl_internal!(@top_scan_after_bare [ $($orig)+ ] $($rest)*)
    };
    (@top_scan_after_bare [ $($orig:tt)+ ] - - $($rest:tt)*) => {
        $crate::mkl_internal!(@top_scan_after_bare [ $($orig)+ ] - $($rest)*)
    };
    (@top_scan_after_bare [ $($orig:tt)+ ] - : $($rest:tt)*) => {
        $crate::mkl_internal!(@map_start $($orig)+)
    };
    (@top_scan_after_bare [ $($orig:tt)+ ] - . $($rest:tt)*) => {
        $crate::mkl_internal!(@top_scan_seg [ $($orig)+ ] $($rest)*)
    };
    (@top_scan_after_bare [ $($orig:tt)+ ] - $part:literal $($rest:tt)*) => {
        $crate::mkl_internal!(@top_scan_after_bare [ $($orig)+ ] $($rest)*)
    };
    (@top_scan_after_bare [ $($orig:tt)+ ] $($rest:tt)*) => {
        $crate::mkl_internal!(@expr $($orig)+)
    };

    (@top_scan_after_seg [ $($orig:tt)+ ] : $($rest:tt)*) => {
        $crate::mkl_internal!(@map_start $($orig)+)
    };
    (@top_scan_after_seg [ $($orig:tt)+ ] . $($rest:tt)*) => {
        $crate::mkl_internal!(@top_scan_seg [ $($orig)+ ] $($rest)*)
    };
    (@top_scan_after_seg [ $($orig:tt)+ ] $($rest:tt)*) => {
        $crate::mkl_internal!(@expr $($orig)+)
    };

    (@expr $other:expr) => {
        $crate::__private::to_value(&$other)
    };

    // -------------------------------------------------------------------------
    // Lists: `[ ... ]`
    // -------------------------------------------------------------------------
    (@array [ $($elems:expr,)* ]) => {
        $crate::Value::List($crate::__private::vec![ $($elems),* ])
    };

    (@array [ $($elems:expr,)* ] null $(,)?) => {
        $crate::mkl_internal!(@array [ $($elems,)* $crate::Value::Null, ])
    };
    (@array [ $($elems:expr,)* ] null, $($rest:tt)+) => {
        $crate::mkl_internal!(@array [ $($elems,)* $crate::Value::Null, ] $($rest)+)
    };

    (@array [ $($elems:expr,)* ] true $(,)?) => {
        $crate::mkl_internal!(@array [ $($elems,)* $crate::Value::Bool(true), ])
    };
    (@array [ $($elems:expr,)* ] true, $($rest:tt)+) => {
        $crate::mkl_internal!(@array [ $($elems,)* $crate::Value::Bool(true), ] $($rest)+)
    };

    (@array [ $($elems:expr,)* ] false $(,)?) => {
        $crate::mkl_internal!(@array [ $($elems,)* $crate::Value::Bool(false), ])
    };
    (@array [ $($elems:expr,)* ] false, $($rest:tt)+) => {
        $crate::mkl_internal!(@array [ $($elems,)* $crate::Value::Bool(false), ] $($rest)+)
    };

    (@array [ $($elems:expr,)* ] [ $($nested:tt)* ] $(,)?) => {
        $crate::mkl_internal!(@array [ $($elems,)* $crate::mkl_internal!(@array [] $($nested)*), ])
    };
    (@array [ $($elems:expr,)* ] [ $($nested:tt)* ], $($rest:tt)+) => {
        $crate::mkl_internal!(@array [ $($elems,)* $crate::mkl_internal!(@array [] $($nested)*), ] $($rest)+)
    };

    (@array [ $($elems:expr,)* ] { $($nested:tt)* } $(,)?) => {
        $crate::mkl_internal!(@array [ $($elems,)* $crate::mkl_internal!(@map_start $($nested)*), ])
    };
    (@array [ $($elems:expr,)* ] { $($nested:tt)* }, $($rest:tt)+) => {
        $crate::mkl_internal!(@array [ $($elems,)* $crate::mkl_internal!(@map_start $($nested)*), ] $($rest)+)
    };

    (@array [ $($elems:expr,)* ] $next:expr $(,)?) => {
        $crate::mkl_internal!(@array [ $($elems,)* $crate::__private::to_value(&$next), ])
    };
    (@array [ $($elems:expr,)* ] $next:expr, $($rest:tt)+) => {
        $crate::mkl_internal!(@array [ $($elems,)* $crate::__private::to_value(&$next), ] $($rest)+)
    };

    // -------------------------------------------------------------------------
    // Maps: `{ ... }` and implicit top-level maps
    // -------------------------------------------------------------------------
    (@map_start) => {
        $crate::Value::empty_map()
    };
    (@map_start $($tt:tt)+) => {{
        let mut map = $crate::Map::new();
        $crate::mkl_internal!(@map_path_seg map [] $($tt)+);
        $crate::Value::Map(map)
    }};

    // Key path segments: bare ident (with optional hyphens), quoted string literal, or `(expr)`
    (@map_path_seg $map:ident [ $($segs:expr,)* ] $head:ident : $($rest:tt)*) => {
        $crate::mkl_internal!(
            @map_val $map [ $($segs,)* $crate::__private::bare_ident($crate::__private::stringify!($head)), ] $($rest)*
        )
    };
    (@map_path_seg $map:ident [ $($segs:expr,)* ] $head:ident . $($rest:tt)*) => {
        $crate::mkl_internal!(
            @map_path_seg $map [ $($segs,)* $crate::__private::bare_ident($crate::__private::stringify!($head)), ] $($rest)*
        )
    };
    (@map_path_seg $map:ident [ $($segs:expr,)* ] $head:ident - $($rest:tt)*) => {
        $crate::mkl_internal!(
            @map_bare_tail
            $map
            [ $($segs,)* ]
            [ $crate::__private::bare_ident_str($crate::__private::stringify!($head)), ]
            - $($rest)*
        )
    };

    (@map_path_seg $map:ident [ $($segs:expr,)* ] $lit:literal : $($rest:tt)*) => {
        $crate::mkl_internal!(
            @map_val
            $map
            [ $($segs,)* $crate::__private::String::from($crate::__private::check_str_key($lit)), ]
            $($rest)*
        )
    };
    (@map_path_seg $map:ident [ $($segs:expr,)* ] $lit:literal . $($rest:tt)*) => {
        $crate::mkl_internal!(
            @map_path_seg
            $map
            [ $($segs,)* $crate::__private::String::from($crate::__private::check_str_key($lit)), ]
            $($rest)*
        )
    };

    (@map_path_seg $map:ident [ $($segs:expr,)* ] ($key:expr) : $($rest:tt)*) => {
        $crate::mkl_internal!(
            @map_val $map [ $($segs,)* $crate::__private::key_to_string(&$key), ] $($rest)*
        )
    };
    (@map_path_seg $map:ident [ $($segs:expr,)* ] ($key:expr) . $($rest:tt)*) => {
        $crate::mkl_internal!(
            @map_path_seg $map [ $($segs,)* $crate::__private::key_to_string(&$key), ] $($rest)*
        )
    };

    // Hyphenated bare key continuation (e.g. `virtual-hosts`, `utf-8`, `http-2-proxy`)
    (@map_bare_tail $map:ident [ $($segs:expr,)* ] [ $($parts:expr,)* ] - $part:ident $($rest:tt)*) => {
        $crate::mkl_internal!(
            @map_bare_tail
            $map
            [ $($segs,)* ]
            [ $($parts,)* "-", $crate::__private::bare_ident_str($crate::__private::stringify!($part)), ]
            $($rest)*
        )
    };
    (@map_bare_tail $map:ident [ $($segs:expr,)* ] [ $($parts:expr,)* ] - - $($rest:tt)*) => {
        $crate::mkl_internal!(
            @map_bare_tail
            $map
            [ $($segs,)* ]
            [ $($parts,)* "-", ]
            - $($rest)*
        )
    };
    (@map_bare_tail $map:ident [ $($segs:expr,)* ] [ $($parts:expr,)* ] - : $($rest:tt)*) => {
        $crate::mkl_internal!(
            @map_val $map [ $($segs,)* $crate::__private::join_parts(&[ $($parts,)* "-" ]), ] $($rest)*
        )
    };
    (@map_bare_tail $map:ident [ $($segs:expr,)* ] [ $($parts:expr,)* ] - . $($rest:tt)*) => {
        $crate::mkl_internal!(
            @map_path_seg $map [ $($segs,)* $crate::__private::join_parts(&[ $($parts,)* "-" ]), ] $($rest)*
        )
    };
    (@map_bare_tail $map:ident [ $($segs:expr,)* ] [ $($parts:expr,)* ] - $part:literal $($rest:tt)*) => {
        $crate::mkl_internal!(
            @map_bare_tail
            $map
            [ $($segs,)* ]
            [ $($parts,)* "-", const { $crate::__private::check_hyphen_literal($crate::__private::stringify!($part)) }, ]
            $($rest)*
        )
    };
    (@map_bare_tail $map:ident [ $($segs:expr,)* ] [ $($parts:expr,)* ] : $($rest:tt)*) => {
        $crate::mkl_internal!(
            @map_val $map [ $($segs,)* $crate::__private::join_parts(&[ $($parts),* ]), ] $($rest)*
        )
    };
    (@map_bare_tail $map:ident [ $($segs:expr,)* ] [ $($parts:expr,)* ] . $($rest:tt)*) => {
        $crate::mkl_internal!(
            @map_path_seg $map [ $($segs,)* $crate::__private::join_parts(&[ $($parts),* ]), ] $($rest)*
        )
    };

    // Map entry values
    (@map_val $map:ident [ $($segs:expr,)+ ] null $(,)?) => {
        $crate::__private::insert_path(&mut $map, $crate::__private::vec![ $($segs),+ ], $crate::Value::Null)
    };
    (@map_val $map:ident [ $($segs:expr,)+ ] null, $($rest:tt)+) => {
        $crate::__private::insert_path(&mut $map, $crate::__private::vec![ $($segs),+ ], $crate::Value::Null);
        $crate::mkl_internal!(@map_path_seg $map [] $($rest)+)
    };

    (@map_val $map:ident [ $($segs:expr,)+ ] true $(,)?) => {
        $crate::__private::insert_path(&mut $map, $crate::__private::vec![ $($segs),+ ], $crate::Value::Bool(true))
    };
    (@map_val $map:ident [ $($segs:expr,)+ ] true, $($rest:tt)+) => {
        $crate::__private::insert_path(&mut $map, $crate::__private::vec![ $($segs),+ ], $crate::Value::Bool(true));
        $crate::mkl_internal!(@map_path_seg $map [] $($rest)+)
    };

    (@map_val $map:ident [ $($segs:expr,)+ ] false $(,)?) => {
        $crate::__private::insert_path(&mut $map, $crate::__private::vec![ $($segs),+ ], $crate::Value::Bool(false))
    };
    (@map_val $map:ident [ $($segs:expr,)+ ] false, $($rest:tt)+) => {
        $crate::__private::insert_path(&mut $map, $crate::__private::vec![ $($segs),+ ], $crate::Value::Bool(false));
        $crate::mkl_internal!(@map_path_seg $map [] $($rest)+)
    };

    (@map_val $map:ident [ $($segs:expr,)+ ] [ $($nested:tt)* ] $(,)?) => {
        $crate::__private::insert_path(
            &mut $map,
            $crate::__private::vec![ $($segs),+ ],
            $crate::mkl_internal!(@array [] $($nested)*),
        )
    };
    (@map_val $map:ident [ $($segs:expr,)+ ] [ $($nested:tt)* ], $($rest:tt)+) => {
        $crate::__private::insert_path(
            &mut $map,
            $crate::__private::vec![ $($segs),+ ],
            $crate::mkl_internal!(@array [] $($nested)*),
        );
        $crate::mkl_internal!(@map_path_seg $map [] $($rest)+)
    };

    (@map_val $map:ident [ $($segs:expr,)+ ] { $($nested:tt)* } $(,)?) => {
        $crate::__private::insert_path(
            &mut $map,
            $crate::__private::vec![ $($segs),+ ],
            $crate::mkl_internal!(@map_start $($nested)*),
        )
    };
    (@map_val $map:ident [ $($segs:expr,)+ ] { $($nested:tt)* }, $($rest:tt)+) => {
        $crate::__private::insert_path(
            &mut $map,
            $crate::__private::vec![ $($segs),+ ],
            $crate::mkl_internal!(@map_start $($nested)*),
        );
        $crate::mkl_internal!(@map_path_seg $map [] $($rest)+)
    };

    (@map_val $map:ident [ $($segs:expr,)+ ] $val:expr $(,)?) => {
        $crate::__private::insert_path(
            &mut $map,
            $crate::__private::vec![ $($segs),+ ],
            $crate::__private::to_value(&$val),
        )
    };
    (@map_val $map:ident [ $($segs:expr,)+ ] $val:expr, $($rest:tt)+) => {
        $crate::__private::insert_path(
            &mut $map,
            $crate::__private::vec![ $($segs),+ ],
            $crate::__private::to_value(&$val),
        );
        $crate::mkl_internal!(@map_path_seg $map [] $($rest)+)
    };
}

#[doc(hidden)]
pub mod __private {
    use crate::{
        ser::to_value as serialize_to_value,
        value::{Map, Value},
    };
    pub use core::stringify;
    use serde::Serialize;
    pub use std::{string::String, vec};

    /// Serializes a Rust expression into a [`Value`], panicking on serialization failure.
    ///
    /// # Panics
    ///
    /// Panics if `value` fails to serialize into a valid MKL [`Value`].
    #[must_use]
    pub fn to_value<T: Serialize + ?Sized>(value: &T) -> Value {
        serialize_to_value(value).unwrap_or_else(|err| panic!("mkl! failed to serialize value: {err}"))
    }

    #[must_use]
    pub const fn check_str_key(key: &'static str) -> &'static str {
        key
    }

    #[must_use]
    pub fn key_to_string<K: AsRef<str> + ?Sized>(key: &K) -> String {
        key.as_ref().to_owned()
    }

    #[must_use]
    pub fn bare_ident(raw: &str) -> String {
        bare_ident_str(raw).to_owned()
    }

    #[must_use]
    pub const fn bare_ident_str(raw: &str) -> &str {
        let bytes = raw.as_bytes();
        if bytes.len() >= 2 && bytes[0] == b'r' && bytes[1] == b'#' {
            raw.split_at(2).1
        } else {
            raw
        }
    }

    /// Validates a literal token appearing immediately after `-` in a bare key (e.g. `utf-8`).
    ///
    /// # Panics
    ///
    /// Panics if the literal contains characters outside `[A-Za-z0-9_-]`.
    #[must_use]
    pub const fn check_hyphen_literal(literal: &'static str) -> &'static str {
        let bytes = literal.as_bytes();
        assert!(!bytes.is_empty(), "mkl! invalid empty key segment after '-'");

        let mut i = 0;
        while i < bytes.len() {
            let byte = bytes[i];
            assert!(
                byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-',
                "mkl! invalid bare key segment after '-': only ASCII alphanumeric, '_', and '-' are allowed",
            );
            i += 1;
        }

        literal
    }

    #[must_use]
    pub fn join_parts(parts: &[&str]) -> String {
        let len = parts.iter().map(|part| part.len()).sum();
        let mut out = String::with_capacity(len);
        for part in parts {
            out.push_str(part);
        }
        out
    }

    /// Inserts a value at a dotted key path using MKL's recursive map-merging rules.
    ///
    /// # Panics
    ///
    /// Panics on duplicate keys or map/non-map type conflicts.
    pub fn insert_path(map: &mut Map, segments: Vec<String>, value: Value) {
        if let Err(message) = insert_path_checked(map, segments, value) {
            panic!("mkl! {message}");
        }
    }

    fn insert_path_checked(root: &mut Map, mut segments: Vec<String>, value: Value) -> Result<(), String> {
        let Some(leaf) = segments.pop() else {
            return Ok(());
        };

        let mut current = root;
        let mut prefix = String::new();

        for segment in segments {
            append_path_segment(&mut prefix, segment.as_str());

            let entry = current.entry(segment).or_insert_with(Value::empty_map);
            let Some(child_map) = entry.as_map_mut() else {
                return Err(format!(
                    "type conflict at \"{prefix}\": cannot assign nested key under non-map"
                ));
            };
            current = child_map;
        }

        append_path_segment(&mut prefix, leaf.as_str());
        merge_entry(current, leaf, value, prefix.as_str())
    }

    fn merge_entry(map: &mut Map, key: String, incoming: Value, path: &str) -> Result<(), String> {
        let Some(existing) = map.get_mut(&key) else {
            map.insert(key, incoming);
            return Ok(());
        };

        match (existing, incoming) {
            (Value::Map(existing_map), Value::Map(incoming_map)) => {
                for (child_key, child_value) in incoming_map {
                    let mut child_path = path.to_owned();
                    append_path_segment(&mut child_path, child_key.as_str());
                    merge_entry(existing_map, child_key, child_value, child_path.as_str())?;
                }
                Ok(())
            }
            (Value::Map(_), _) | (_, Value::Map(_)) => {
                Err(format!("type conflict at \"{path}\": cannot merge map with non-map"))
            }
            _ => Err(format!("duplicate key \"{path}\"")),
        }
    }

    fn append_path_segment(path: &mut String, segment: &str) {
        if !path.is_empty() {
            path.push('.');
        }
        path.push_str(segment);
    }
}
