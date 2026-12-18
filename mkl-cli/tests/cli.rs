use camino::Utf8PathBuf;
use mkutils::Utils;
use serde_json::Value as JsonValue;
use std::process::Command;

const fn mkl_bin() -> &'static str {
    env!("CARGO_BIN_EXE_mkl")
}

fn fixture(kind: &str, name: &str) -> Utf8PathBuf {
    Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join_path("..")
        .join_path("serde-mkl")
        .join_path("tests")
        .join_path("fixtures")
        .join_path(kind)
        .join_path(name)
}

#[test]
fn cli_to_json_and_check_succeed_on_valid_fixture() {
    let mkl_path = fixture("valid", "full_example.mkl");
    let json_path = fixture("valid", "full_example.json");

    let check_out = Command::new(mkl_bin())
        .args(["check", mkl_path.as_str()])
        .output()
        .unwrap();
    assert!(
        check_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&check_out.stderr)
    );

    let json_out = Command::new(mkl_bin())
        .args(["to-json", "--compact", mkl_path.as_str()])
        .output()
        .unwrap();
    assert!(
        json_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&json_out.stderr)
    );

    let actual: JsonValue = json_out.stdout.to_value_from_json_slice().unwrap();
    let expected: JsonValue = std::fs::read(&json_path).unwrap().to_value_from_json_slice().unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn cli_check_fails_with_diagnostic_on_invalid_fixture() {
    let bad_path = fixture("invalid", "duplicate_dotted_key.mkl");
    let out = Command::new(mkl_bin())
        .args(["check", bad_path.as_str()])
        .output()
        .unwrap();

    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("merge error"), "unexpected stderr: {stderr}");
    assert!(stderr.contains("a.b"), "unexpected stderr: {stderr}");
}

#[test]
fn cli_fmt_outputs_valid_canonical_mkl() {
    let mkl_path = fixture("valid", "merging.mkl");
    let fmt_out = Command::new(mkl_bin())
        .args(["fmt", mkl_path.as_str()])
        .output()
        .unwrap();

    assert!(
        fmt_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&fmt_out.stderr)
    );
    let formatted = String::from_utf8(fmt_out.stdout).unwrap();
    let original = std::fs::read_to_string(&mkl_path).unwrap();

    assert_eq!(
        formatted.parse::<serde_mkl::Value>().unwrap(),
        original.parse::<serde_mkl::Value>().unwrap()
    );
}
