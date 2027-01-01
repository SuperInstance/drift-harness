//! Integration: the declare-band CLI reads the frozen measurements fixture
//! and writes B_decl without retuning B_design.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use drift_harness::json::{self, Value};
use drift_harness::sha256_hex;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn declare_band_cli_on_frozen_measurements() {
    let meas = fixture("measurements.json");
    let meas_bytes = fs::read(&meas).expect("read measurements fixture");
    assert_eq!(
        sha256_hex(&meas_bytes),
        "b40278f0c826dc1dd9e018555dd4f3e3e0434588002567c3e3149f5ea8d51b81"
    );

    let out_dir =
        PathBuf::from(std::env::var("TMPDIR").unwrap_or_else(|_| "/home/proart/tmp".into()))
            .join("drift-harness-declare-band");
    fs::create_dir_all(&out_dir).expect("scratch dir");
    let out = out_dir.join("band-declaration.json");

    let status = Command::new(env!("CARGO_BIN_EXE_drift-harness"))
        .args([
            "declare-band",
            "--measurements",
            meas.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ])
        .status()
        .expect("spawn declare-band");
    assert!(status.success(), "declare-band exited {status}");

    let text = fs::read_to_string(&out).expect("read declaration");
    let v = json::parse(&text).expect("parse declaration");
    assert_eq!(v.get("b_design").and_then(Value::as_i64), Some(16));
    assert_eq!(v.get("b_decl").and_then(Value::as_i64), Some(128));
    assert_eq!(
        v.get("max_abs_deviation_q16").and_then(Value::as_i64),
        Some(88)
    );
    assert_eq!(
        v.get("measurements_sha256").and_then(Value::as_str),
        Some("b40278f0c826dc1dd9e018555dd4f3e3e0434588002567c3e3149f5ea8d51b81")
    );
    assert_eq!(
        v.get("frozen_before_verdict").and_then(Value::as_bool),
        Some(true)
    );
}

#[test]
fn cli_refuses_missing_subcommand_args() {
    let status = Command::new(env!("CARGO_BIN_EXE_drift-harness"))
        .arg("declare-band")
        .status()
        .expect("spawn");
    assert!(!status.success());
}

#[test]
fn frozen_band_declaration_fixture_matches_rule() {
    let text = include_str!("fixtures/band-declaration.json");
    let v = json::parse(text).expect("parse");
    assert_eq!(v.get("b_design").and_then(Value::as_i64), Some(16));
    assert_eq!(v.get("b_decl").and_then(Value::as_i64), Some(128));
    assert_eq!(
        v.get("measurements_sha256").and_then(Value::as_str),
        Some("b40278f0c826dc1dd9e018555dd4f3e3e0434588002567c3e3149f5ea8d51b81")
    );
}
