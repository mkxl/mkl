use serde::{Deserialize, Serialize};
use serde_mkl::{Index, Number, Value, from_reader, from_slice, mkl, to_vec, to_writer};
use std::{io::Cursor, str::FromStr};

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct Server {
    host: String,
    port: u16,
}

#[derive(Debug, Deserialize, PartialEq)]
struct BorrowedServer<'a> {
    host: &'a str,
    port: u16,
}

fn take_at<T: serde::de::DeserializeOwned>(value: &mut Value, index: impl Index) -> T {
    value
        .get_mut(index)
        .map_or(Value::Null, Value::take)
        .try_into()
        .unwrap()
}

#[test]
fn value_associated_serde_and_io_methods() {
    let server = Server {
        host: "127.0.0.1".to_owned(),
        port: 8080,
    };

    // Value::try_from accepts both references and owned values (matching toml::Value::try_from)
    let from_ref = Value::try_from(&server).unwrap();
    let from_owned = Value::try_from(server).unwrap();
    assert_eq!(from_ref, from_owned);

    // Value::try_into_ref borrows strings zero-copy
    let borrowed: BorrowedServer<'_> = from_ref.try_into_ref().unwrap();
    assert_eq!(
        borrowed,
        BorrowedServer {
            host: "127.0.0.1",
            port: 8080,
        }
    );

    // Display + FromStr + from_slice + from_reader + to_vec + to_writer round-trip
    let rendered = from_ref.to_string();
    assert_eq!(Value::from_str(&rendered).unwrap(), from_ref);
    assert_eq!(rendered.parse::<Value>().unwrap(), from_ref);

    let bytes = to_vec(&from_ref).unwrap();
    assert_eq!(bytes, rendered.as_bytes());
    assert_eq!(from_slice::<Value>(&bytes).unwrap(), from_ref);

    let mut buf = Vec::new();
    to_writer(&mut buf, &from_ref).unwrap();
    assert_eq!(from_reader::<_, Value>(Cursor::new(buf)).unwrap(), from_ref);

    // Value::try_into consumes Value into typed struct
    let round_tripped: Server = from_owned.try_into().unwrap();
    assert_eq!(
        round_tripped,
        Server {
            host: "127.0.0.1".to_owned(),
            port: 8080,
        }
    );
}

#[test]
fn value_indexing_get_get_mut_and_take() {
    let mut doc = mkl! {
        server.host: "0.0.0.0",
        server.port: 8080,
        items: ["alpha", "beta", "gamma"],
    };

    let host_key = String::from("host");
    assert_eq!(doc["server"]["host"], mkl!("0.0.0.0"));
    assert_eq!(doc["server"][&host_key], mkl!("0.0.0.0"));
    assert_eq!(doc["items"][1], mkl!("beta"));
    assert_eq!(doc.get("missing"), None);
    assert_eq!(doc["items"].get(99), None);
    assert_eq!(doc["items"].get("not_a_map"), None);
    assert_eq!(doc.get(0), None);

    doc["server"]["port"] = Value::from(9090u16);
    assert_eq!(doc["server"]["port"].as_i64(), Some(9090));

    doc["items"][0] = Value::from("first");
    assert_eq!(doc["items"][0].as_str(), Some("first"));

    let taken_port: u16 = take_at(&mut doc["server"], "port");
    assert_eq!(taken_port, 9090);
    assert!(doc["server"]["port"].is_null());

    let missing_opt: Option<u16> = take_at(&mut doc["server"], "nonexistent");
    assert_eq!(missing_opt, None);
}

#[test]
#[should_panic(expected = "index not found in MKL Value")]
fn value_index_panics_on_missing_key() {
    let doc = mkl!({ a: 1 });
    let _ = &doc["missing"];
}

#[test]
fn value_type_predicates_accessors_and_conversions() {
    let null = Value::default();
    assert!(null.is_null());
    assert_eq!(null.type_str(), "null");

    let flag = Value::from(true);
    assert!(flag.is_bool());
    assert_eq!(flag.as_bool(), Some(true));
    assert_eq!(flag.type_str(), "boolean");

    let neg = Value::from(-5i8);
    assert!(neg.is_number());
    assert!(neg.is_i64());
    assert!(!neg.is_u64());
    assert!(!neg.is_f64());
    assert_eq!(neg.as_i64(), Some(-5));
    assert_eq!(neg.as_u64(), None);
    assert_eq!(neg.as_f64(), Some(-5.0));
    assert_eq!(neg.type_str(), "number");

    let big = Value::from(u64::MAX);
    assert!(big.is_u64());
    assert!(!big.is_i64());
    assert_eq!(big.as_u64(), Some(u64::MAX));

    let float = Value::from(Number::from_f64(2.5).unwrap());
    assert!(float.is_f64());
    assert!(!float.is_i64());
    assert_eq!(float.as_f64(), Some(2.5));

    let text = Value::from("hi");
    assert!(text.is_str());
    assert_eq!(text.as_str(), Some("hi"));
    assert_eq!(text.type_str(), "string");

    let mut list = mkl!([1, 2]);
    assert!(list.is_list());
    assert_eq!(list.type_str(), "list");
    list.as_list_mut().unwrap().push(Value::from(3i32));
    assert_eq!(list.as_list().unwrap().len(), 3);

    let map = mkl!({ a: 1 });
    assert!(map.is_map());
    assert_eq!(map.type_str(), "map");

    assert!(neg.same_type(&big));
    assert!(neg.same_type(&float));
    assert!(!neg.same_type(&text));
}
