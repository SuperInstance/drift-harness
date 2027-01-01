//! Unit tests for the std-only JSON reader and the frozen band rule.

use drift_harness::json::{self, Value};
use drift_harness::{declare_b_decl, sha256_hex, B_DESIGN, LADDER};

#[test]
fn json_parses_fixture_measurements_max_abs() {
    let text = include_str!("fixtures/measurements.json");
    let v = json::parse(text).expect("measurements parse");
    assert_eq!(
        v.get("max_abs_deviation_q16").and_then(Value::as_i64),
        Some(88)
    );
    assert_eq!(v.get("frame_count").and_then(Value::as_i64), Some(640));
    assert_eq!(v.get("channel_count").and_then(Value::as_i64), Some(31));
}

#[test]
fn json_parses_scientific_notation_and_rejects_trailing_junk() {
    let v = json::parse("{\"g\":6.0688e-08}").expect("sci");
    let g = v.get("g").and_then(Value::as_f64).expect("g");
    assert!((g - 6.0688e-08).abs() < 1e-20);
    assert!(json::parse("{\"a\":1} trailing").is_err());
    assert!(json::parse("{").is_err());
}

#[test]
fn json_roundtrip_preserves_integer_fields() {
    let text = include_str!("fixtures/band-declaration.json");
    let v = json::parse(text).expect("band parse");
    let pretty = json::to_pretty(&v);
    let again = json::parse(&pretty).expect("reparse");
    assert_eq!(again.get("b_design").and_then(Value::as_i64), Some(16));
    assert_eq!(again.get("b_decl").and_then(Value::as_i64), Some(128));
    assert_eq!(
        again.get("max_abs_deviation_q16").and_then(Value::as_i64),
        Some(88)
    );
}

#[test]
fn ladder_is_the_protocol_powers_of_two() {
    assert_eq!(B_DESIGN, 16);
    assert_eq!(LADDER.len(), 13);
    assert_eq!(LADDER[0], 1);
    assert_eq!(LADDER[12], 4096);
    for (i, step) in LADDER.iter().enumerate() {
        assert_eq!(*step, 1i64 << i);
    }
    assert_eq!(declare_b_decl(88), Some(128));
}

#[test]
fn sha256_of_empty_input() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}
