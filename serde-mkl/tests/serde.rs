use serde::{Deserialize, Serialize};
use serde_mkl::{
    ErrorKind, Map, Value, from_reader, from_slice, from_str, from_value, from_value_ref, to_string, to_value, to_vec,
    to_writer,
};
use std::{borrow::Cow, collections::BTreeMap, io::Cursor, str::FromStr};

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct AppConfig {
    name: String,
    server: ServerConfig,
    tags: Vec<String>,
    mode: Mode,
    extra: BTreeMap<String, i64>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct ServerConfig {
    host: String,
    port: u16,
    tls: TlsConfig,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct TlsConfig {
    enable: bool,
    cert: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
enum Mode {
    Dev,
    Prod { workers: u32 },
    Custom(String),
    Pair(i32, i32),
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum InternallyTagged {
    Http { port: u16 },
    Unix { path: String },
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct WithFlatten {
    name: String,
    #[serde(flatten)]
    attrs: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize, PartialEq)]
struct BorrowedConfig<'a> {
    name: &'a str,
    host: &'a str,
}

#[test]
fn round_trip_full_serde_struct_via_string_bytes_reader_writer_and_value() {
    let mut extra = BTreeMap::new();
    extra.insert("timeout".to_owned(), 30);
    extra.insert("retries".to_owned(), 3);

    let config = AppConfig {
        name: "demo".to_owned(),
        server: ServerConfig {
            host: "127.0.0.1".to_owned(),
            port: 8080,
            tls: TlsConfig {
                enable: true,
                cert: Some("./cert.pem".to_owned()),
            },
        },
        tags: vec!["alpha".to_owned(), "beta".to_owned()],
        mode: Mode::Prod { workers: 4 },
        extra,
    };

    let mkl_str = to_string(&config).unwrap();
    assert_eq!(from_str::<AppConfig>(&mkl_str).unwrap(), config);

    let bytes = to_vec(&config).unwrap();
    assert_eq!(from_slice::<AppConfig>(&bytes).unwrap(), config);

    let mut written = Vec::new();
    to_writer(&mut written, &config).unwrap();
    assert_eq!(from_reader::<_, AppConfig>(Cursor::new(written)).unwrap(), config);

    let value = to_value(&config).unwrap();
    assert_eq!(from_value::<AppConfig>(value).unwrap(), config);
}

#[test]
fn all_enum_variants_and_tagging_styles_round_trip() {
    #[derive(Debug, Deserialize, Serialize, PartialEq)]
    struct EnumHolder {
        unit: Mode,
        newtype: Mode,
        tuple: Mode,
        struct_var: Mode,
        tagged: InternallyTagged,
    }

    let holder = EnumHolder {
        unit: Mode::Dev,
        newtype: Mode::Custom("staging".to_owned()),
        tuple: Mode::Pair(10, 20),
        struct_var: Mode::Prod { workers: 8 },
        tagged: InternallyTagged::Http { port: 443 },
    };

    let text = to_string(&holder).unwrap();
    assert_eq!(from_str::<EnumHolder>(&text).unwrap(), holder);
}

#[test]
fn flatten_and_borrowed_from_value_ref() {
    let input = "name: \"app\"\nenv: \"prod\"\nregion: \"us-east\"\n";
    let parsed: WithFlatten = from_str(input).unwrap();

    assert_eq!(parsed.name, "app");
    assert_eq!(parsed.attrs.get("env").map(String::as_str), Some("prod"));
    assert_eq!(parsed.attrs.get("region").map(String::as_str), Some("us-east"));

    let value = Value::from_str("name: \"svc\"\nhost: \"0.0.0.0\"\n").unwrap();
    let borrowed: BorrowedConfig<'_> = from_value_ref(&value).unwrap();
    assert_eq!(
        borrowed,
        BorrowedConfig {
            name: "svc",
            host: "0.0.0.0",
        }
    );
}

#[test]
fn zero_copy_borrowed_deserialization_from_str_and_slice() {
    #[derive(Debug, Deserialize, PartialEq)]
    struct CowHolder<'a> {
        #[serde(borrow)]
        plain: Cow<'a, str>,
        #[serde(borrow)]
        escaped: Cow<'a, str>,
    }

    let input = "name: \"mkutils\"\r\nhost: ''127.0.0.1''\r\n";

    let from_text: BorrowedConfig<'_> = from_str(input).unwrap();
    assert_eq!(
        from_text,
        BorrowedConfig {
            name: "mkutils",
            host: "127.0.0.1",
        }
    );

    let from_bytes: BorrowedConfig<'_> = from_slice(input.as_bytes()).unwrap();
    assert_eq!(from_bytes, from_text);

    // Borrowed map keys and values across dotted paths
    let map_input = "labels.env: \"prod\"\nlabels.tier: \"edge\"\n";
    let parsed: BTreeMap<&str, BTreeMap<&str, &str>> = from_str(map_input).unwrap();
    assert_eq!(parsed["labels"]["env"], "prod");
    assert_eq!(parsed["labels"]["tier"], "edge");

    // Cow<'_, str> borrows unescaped strings and allocates only for escaped/multiline strings
    let cow_input = "plain: \"borrowed\"\nescaped: \"line1\\nline2\"\n";
    let holder: CowHolder<'_> = from_str(cow_input).unwrap();
    assert!(matches!(holder.plain, Cow::Borrowed("borrowed")));
    assert!(matches!(holder.escaped, Cow::Owned(ref s) if s == "line1\nline2"));

    // Plain &'a str rejects strings that require unescaping
    let err = from_str::<BorrowedConfig<'_>>("name: \"has\\nescape\"\nhost: \"ok\"\n").unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Serde);
}

#[test]
fn top_level_non_map_values_round_trip() {
    #[derive(Debug, Deserialize, Serialize, PartialEq)]
    struct Item {
        name: String,
    }

    assert_eq!(to_string(&42_i32).unwrap(), "42\n");
    assert_eq!(from_str::<i32>("42\n").unwrap(), 42);
    assert_eq!(from_str::<i64>("-7\n").unwrap(), -7);
    assert!(from_str::<bool>("true\n").unwrap());
    assert!(!from_str::<bool>("false\n").unwrap());
    assert_eq!(from_str::<Option<i32>>("null\n").unwrap(), None);
    assert_eq!(from_str::<&str>("\"hello\"\n").unwrap(), "hello");
    assert_eq!(to_string(&"hello").unwrap(), "\"hello\"\n");
    assert_eq!(to_string(&vec![1, 2, 3]).unwrap(), "[1, 2, 3]\n");
    assert_eq!(from_str::<Vec<i32>>("[1, 2, 3]\n").unwrap(), vec![1, 2, 3]);
    assert_eq!(from_str::<Vec<i32>>("- 1\n- 2\n- 3\n").unwrap(), vec![1, 2, 3]);

    // Top-level flow map
    let flow_map: BTreeMap<&str, i32> = from_str("{ a: 1, b: 2 }\n").unwrap();
    assert_eq!(flow_map["a"], 1);
    assert_eq!(flow_map["b"], 2);

    // Top-level list of structs renders as canonical block list and round-trips
    let items = vec![
        Item {
            name: "alpha".to_owned(),
        },
        Item {
            name: "beta".to_owned(),
        },
    ];
    let rendered = to_string(&items).unwrap();
    assert_eq!(rendered, "- name: \"alpha\"\n- name: \"beta\"\n");
    assert_eq!(from_str::<Vec<Item>>(&rendered).unwrap(), items);

    // Top-level multiline string round-trips
    let multiline = "line1\nline2\n";
    let rendered_str = to_string(&multiline).unwrap();
    assert_eq!(from_str::<String>(&rendered_str).unwrap(), multiline);

    // Trailing tokens or leading indentation at top level remain parse errors
    assert_eq!(Value::from_str("1 2\n").unwrap_err().kind(), ErrorKind::Parse);
    assert_eq!(Value::from_str("1\n2\n").unwrap_err().kind(), ErrorKind::Parse);
    assert_eq!(
        Value::from_str("{ a: 1 }\nb: 2\n").unwrap_err().kind(),
        ErrorKind::Parse
    );
    assert_eq!(Value::from_str("  42\n").unwrap_err().kind(), ErrorKind::Parse);
}

#[test]
fn to_string_rejects_non_finite_floats() {
    let nan_scalar = to_string(&f64::NAN).unwrap_err();
    assert_eq!(nan_scalar.kind(), ErrorKind::Serde);

    let mut map = BTreeMap::new();
    map.insert("bad", f64::NAN);
    let nan_err = to_string(&map).unwrap_err();
    assert_eq!(nan_err.kind(), ErrorKind::Serde);
}

#[test]
fn crlf_line_endings_parse_identically_to_lf() {
    let lf = "a.b: 1\na:\n  c: ''\n    hello\n    world\n  ''\n";
    let crlf = lf.replace('\n', "\r\n");

    assert_eq!(Value::from_str(lf).unwrap(), Value::from_str(&crlf).unwrap());
}

#[test]
fn error_kinds_and_source_rendering() {
    let lex_err = Value::from_str("a:\n\tb: 1\n").unwrap_err();
    assert_eq!(lex_err.kind(), ErrorKind::Lex);
    assert_eq!(lex_err.span().unwrap().start.line, 2);
    assert_eq!(lex_err.span().unwrap().start.col, 1);

    let merge_err = Value::from_str("a.b: 1\na.b: 2\n").unwrap_err();
    assert_eq!(merge_err.kind(), ErrorKind::Merge);
    assert!(merge_err.message().contains("a.b"));

    let rendered = merge_err.render_with_source(Some("config.mkl"), "a.b: 1\na.b: 2\n");
    assert!(rendered.contains("config.mkl:2:1"));
    assert!(rendered.contains("2 | a.b: 2"));
    assert!(rendered.contains("^^^"));
}

#[test]
fn formatter_preserves_tricky_multiline_strings_and_collapses_maps() {
    let tricky_values = [
        "  indented\n  both\n",
        "\n",
        "line1\nline2",
        "line1\nline2\n",
        "has '' ticks\nend'''",
        "line1\n  \nline2\n",
    ];

    for raw in tricky_values {
        let mut map = Map::new();
        map.insert("text".to_owned(), Value::String(raw.to_owned()));
        let doc = Value::Map(map);

        let formatted = doc.to_string();
        let reparsed = Value::from_str(&formatted).unwrap();

        assert_eq!(reparsed, doc, "round-trip failed for {raw:?}\nformatted:\n{formatted}");
    }

    let input = "services:\n  nginx:\n    enable: true\n    workers: 4\n";
    let expected = "services.nginx:\n  enable: true\n  workers: 4\n";
    assert_eq!(Value::from_str(input).unwrap().to_string(), expected);
}
