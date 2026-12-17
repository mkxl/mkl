use serde_json::Value as JsonValue;
use std::{fs, path::PathBuf};

fn fixtures_dir(subdir: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(subdir)
}

#[test]
fn valid_conformance_fixtures_parse_and_round_trip() {
    let dir = fixtures_dir("valid");
    let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("mkl"))
        .collect();

    entries.sort();
    assert!(
        !entries.is_empty(),
        "expected valid conformance fixtures in {}",
        dir.display()
    );

    for mkl_path in entries {
        let json_path = mkl_path.with_extension("json");
        let source = fs::read_to_string(&mkl_path).unwrap();
        let expected_json_str = fs::read_to_string(&json_path).unwrap();
        let expected_json: JsonValue = serde_json::from_str(&expected_json_str).unwrap();

        let parsed = serde_mkl::parse_str(&source).unwrap_or_else(|err| {
            panic!(
                "failed to parse valid fixture {}:\n{}",
                mkl_path.display(),
                err.render_with_source(mkl_path.to_str(), &source)
            )
        });
        let actual_json = serde_json::to_value(&parsed).unwrap();

        assert_eq!(actual_json, expected_json, "JSON mismatch for {}", mkl_path.display());

        // Formatter round-trip check: parse(format(v)) == v
        let formatted = serde_mkl::format_value(&parsed);
        let reparsed = serde_mkl::parse_str(&formatted).unwrap_or_else(|err| {
            panic!(
                "formatted output failed to reparse for {}:\n{}\n--- formatted ---\n{formatted}",
                mkl_path.display(),
                err.render_with_source(Some("<formatted>"), &formatted)
            )
        });
        assert_eq!(
            serde_json::to_value(&reparsed).unwrap(),
            expected_json,
            "formatter round-trip mismatch for {}\n--- formatted ---\n{formatted}",
            mkl_path.display()
        );

        // Idempotence check: format(parse(format(v))) == format(v)
        assert_eq!(
            serde_mkl::format_value(&reparsed),
            formatted,
            "formatter is not idempotent for {}",
            mkl_path.display()
        );
    }
}

#[test]
fn invalid_conformance_fixtures_fail_to_parse() {
    let dir = fixtures_dir("invalid");
    let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("mkl"))
        .collect();

    entries.sort();
    assert!(
        !entries.is_empty(),
        "expected invalid conformance fixtures in {}",
        dir.display()
    );

    for mkl_path in entries {
        let source = fs::read_to_string(&mkl_path).unwrap();
        let result = serde_mkl::parse_str(&source);

        assert!(
            result.is_err(),
            "expected invalid fixture {} to fail parsing, but got: {result:?}",
            mkl_path.display()
        );
    }
}
