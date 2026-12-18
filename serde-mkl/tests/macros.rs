use serde::Serialize;
use serde_mkl::{Number, Value, mkl};
use std::{borrow::Cow, str::FromStr};

#[test]
fn primitives_and_expressions() {
    assert_eq!(mkl!(), Value::empty_map());
    assert_eq!(mkl! {}, Value::empty_map());
    assert_eq!(mkl!({}), Value::empty_map());
    assert_eq!(mkl!(null), Value::Null);
    assert_eq!(mkl!(true), Value::Bool(true));
    assert_eq!(mkl!(false), Value::Bool(false));
    assert_eq!(mkl!(42), Value::Number(Number::Int(42)));
    assert_eq!(mkl!(-7), Value::Number(Number::Int(-7)));
    assert_eq!(mkl!(u64::MAX), Value::Number(Number::Uint(u64::MAX)));
    assert_eq!(mkl!(3.5), Value::Number(Number::Float(3.5)));
    assert_eq!(mkl!("hello"), Value::String("hello".to_owned()));
    assert_eq!(mkl!(()), Value::Null);
    assert_eq!(mkl!(Option::<i32>::None), Value::Null);
    assert_eq!(mkl!(Some(99)), Value::Number(Number::Int(99)));
}

#[test]
fn top_level_rust_expressions_are_not_misread_as_maps() {
    #[derive(Serialize)]
    struct Inner {
        value: i64,
    }

    #[derive(Serialize)]
    struct Outer {
        inner: Inner,
    }

    impl Outer {
        const fn total(&self) -> i64 {
            self.inner.value + 1
        }
    }

    #[derive(Serialize)]
    enum Mode {
        Fast,
    }

    let outer = Outer {
        inner: Inner { value: 41 },
    };
    let a = 10;
    let b = 3;
    let b_ref = &b;
    let flag = true;

    assert_eq!(mkl!(outer.inner.value), mkl!(41));
    assert_eq!(mkl!(outer.total()), mkl!(42));
    assert_eq!(mkl!(a - b), mkl!(7));
    assert_eq!(mkl!(a - 1), mkl!(9));
    assert_eq!(mkl!(a - -1), mkl!(11));
    assert_eq!(mkl!(a - -b), mkl!(13));
    assert_eq!(mkl!(a - -(b)), mkl!(13));
    assert_eq!(mkl!(a - (b + 1)), mkl!(6));
    assert_eq!(mkl!(a - *b_ref), mkl!(7));
    assert_eq!(mkl!(a - outer.inner.value), mkl!(-31));
    assert_eq!(mkl!((1 + 2)), mkl!(3));
    assert_eq!(mkl!((1 + 2) * 4), mkl!(12));
    assert_eq!(mkl!("hello".len()), mkl!(5));
    assert_eq!(mkl!(vec![1, 2, 3]), mkl!([1, 2, 3]));
    assert_eq!(mkl!(Inner { value: 5 }), mkl!({ value: 5 }));
    assert_eq!(mkl!(if flag { 1 } else { 2 }), mkl!(1));
    assert_eq!(mkl!([1, 2, 3].len()), mkl!(3));
    assert_eq!(mkl!(true ^ flag), mkl!(false));
    assert_eq!(mkl!(Mode::Fast), mkl!("Fast"));
    assert_eq!(
        mkl!(std::f64::consts::LN_2),
        Value::Number(Number::Float(std::f64::consts::LN_2))
    );
}

#[test]
fn lists_with_nested_values_and_expressions() {
    let x = 10;
    let flag = true;
    let list = mkl!([
        null,
        true,
        false,
        true ^ flag,
        x + 5,
        [1, 2,].len(),
        [1, 2],
        { a: "b", c.d: 3 },
    ]);

    let expected = Value::from_str(
        r#"
items: [
  null,
  true,
  false,
  false,
  15,
  2,
  [1, 2],
  { a: "b", c.d: 3 },
]
"#,
    )
    .unwrap();

    assert_eq!(list, expected.as_map().unwrap()["items"]);
    assert_eq!(mkl!([]), Value::List(Vec::new()));
}

#[test]
fn maps_bare_hyphenated_quoted_dynamic_keys_and_hygiene() {
    let domain = "example.com";
    let owned_key = String::from("owned-key");
    let cow_key = Cow::Borrowed("cow-key");
    let map = "hygiene-ok";
    let flag = false;

    let value = mkl! {
        host: "0.0.0.0",
        true: 1,
        false: 2,
        null: 3,
        type: "http",
        match: "/api",
        r#in: "raw",
        force-ssl: true,
        utf-8: "yes",
        http-2-proxy: true,
        double--dash: 4,
        trailing-: 5,
        "quoted.key": "literal",
        "": null,
        (domain): "by-str",
        (&owned_key): "by-ref-string",
        (cow_key): "by-cow",
        (format!("dyn-{}", 7)): "by-format",
        map: map,
        expr_bool: true ^ flag,
        expr_len: [1, 2, 3].len(),
        expr_macro: format!("hello {domain}"),
        nested_macro: mkl!({ ok: true }),
    };

    let entries = value.as_map().unwrap();
    assert_eq!(entries["host"], mkl!("0.0.0.0"));
    assert_eq!(entries["true"], mkl!(1));
    assert_eq!(entries["false"], mkl!(2));
    assert_eq!(entries["null"], mkl!(3));
    assert_eq!(entries["type"], mkl!("http"));
    assert_eq!(entries["match"], mkl!("/api"));
    assert_eq!(entries["in"], mkl!("raw"));
    assert_eq!(entries["force-ssl"], mkl!(true));
    assert_eq!(entries["utf-8"], mkl!("yes"));
    assert_eq!(entries["http-2-proxy"], mkl!(true));
    assert_eq!(entries["double--dash"], mkl!(4));
    assert_eq!(entries["trailing-"], mkl!(5));
    assert_eq!(entries["quoted.key"], mkl!("literal"));
    assert_eq!(entries[""], Value::Null);
    assert_eq!(entries["example.com"], mkl!("by-str"));
    assert_eq!(entries["owned-key"], mkl!("by-ref-string"));
    assert_eq!(entries["cow-key"], mkl!("by-cow"));
    assert_eq!(entries["dyn-7"], mkl!("by-format"));
    assert_eq!(entries["map"], mkl!("hygiene-ok"));
    assert_eq!(entries["expr_bool"], mkl!(true));
    assert_eq!(entries["expr_len"], mkl!(3));
    assert_eq!(entries["expr_macro"], mkl!("hello example.com"));
    assert_eq!(entries["nested_macro"], mkl!({ ok: true }));
}

#[test]
fn implicit_top_level_maps_starting_with_all_key_kinds() {
    let dyn_key = "dynamic";

    assert_eq!(mkl! { force-ssl: true }, mkl!({ force-ssl: true }));
    assert_eq!(mkl! { a--b: 1 }, mkl!({ a--b: 1 }));
    assert_eq!(mkl! { a-: 1 }, mkl!({ a-: 1 }));
    assert_eq!(mkl! { utf-8: true }, mkl!({ utf-8: true }));
    assert_eq!(mkl! { "example.com": true }, mkl!({ "example.com": true }));
    assert_eq!(mkl! { (dyn_key): 42 }, mkl!({ dynamic: 42 }));
    assert_eq!(mkl! { "a.b".c: 1 }, mkl!({ "a.b": { c: 1 } }));
    assert_eq!(mkl! { (dyn_key).sub: 1 }, mkl!({ dynamic: { sub: 1 } }));
    assert_eq!(mkl! { a-.c: 1 }, mkl!({ a-: { c: 1 } }));
    assert_eq!(mkl! { true.false: null }, mkl!({ true: { false: null } }));
}

mod no_imports_hygiene {
    #[test]
    fn works_without_importing_value_or_map() {
        let value = ::serde_mkl::mkl! {
            a.b-c: [1, true, null, { "d": "e" }],
        };
        assert_eq!(
            value,
            "a.b-c: [1, true, null, { d: \"e\" }]\n"
                .parse::<::serde_mkl::Value>()
                .unwrap()
        );
    }
}

#[test]
fn dotted_paths_and_recursive_map_merging_match_parser() {
    let extra_tls = mkl!({
        key: "./certs/privkey.pem",
    });
    let host = "example.com";

    let built = mkl! {
        name: "web-stack",
        version: "2.4.0",
        server.host: "0.0.0.0",
        server.port: 8080,
        server: {
            tls: { enable: true, cert: "./certs/fullchain.pem" },
        },
        server.tls: extra_tls,
        services.nginx: {
            enable: true,
            workers: 4,
            virtual-hosts.(host).root: "/var/www/example",
            virtual-hosts."example.com".force-ssl: true,
        },
        routes: [
            {
                match.path: "/api",
                backend.host: "127.0.0.1",
                backend.port: 3000,
                methods: ["GET", "POST"],
            },
            {
                match.path: "/static",
                root: "./public",
            },
        ],
    };

    let parsed = Value::from_str(
        r#"
name: "web-stack"
version: "2.4.0"
server.host: "0.0.0.0"
server.port: 8080
server:
  tls:
    enable: true
    cert: "./certs/fullchain.pem"
    key: "./certs/privkey.pem"
services.nginx:
  enable: true
  workers: 4
  virtual-hosts."example.com":
    root: "/var/www/example"
    force-ssl: true
routes:
  - match.path: "/api"
    backend.host: "127.0.0.1"
    backend.port: 3000
    methods: ["GET", "POST"]
  - match.path: "/static"
    root: "./public"
"#,
    )
    .unwrap();

    assert_eq!(built, parsed);
}

#[test]
#[should_panic(expected = "duplicate key \"a\"")]
fn duplicate_scalar_key_panics() {
    let _ = mkl!({ a: 1, a: 2 });
}

#[test]
#[should_panic(expected = "duplicate key \"a.b\"")]
fn duplicate_dotted_key_panics() {
    let _ = mkl!({ a.b: 1, a: { b: 2 } });
}

#[test]
#[should_panic(expected = "duplicate key \"items\"")]
fn merging_lists_panics() {
    let _ = mkl!({ items: [1], items: [2] });
}

#[test]
#[should_panic(expected = "type conflict at \"a\"")]
fn assigning_nested_key_under_non_map_panics() {
    let _ = mkl!({ a: 1, a.b: 2 });
}

#[test]
#[should_panic(expected = "type conflict at \"a\"")]
fn merging_map_with_non_map_panics() {
    let _ = mkl!({ a: { b: 1 }, a: 2 });
}

#[test]
#[should_panic(expected = "non-finite float")]
fn non_finite_float_panics() {
    let _ = mkl!({ x: f64::NAN });
}
