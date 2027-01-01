//! Frozen packaging kill battery. Thresholds come from PRE-REGISTRATION.md.
//! The experiment is not re-run. A failed kill is a deliverable.

use drift_harness::json::{self, Value};
use drift_harness::{declare_b_decl, sha256_hex, B_DESIGN};

fn parse_fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    json::parse(&text).unwrap_or_else(|e| panic!("parse {name}: {e}"))
}

fn fixture_bytes(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

fn i64_field(v: &Value, key: &str) -> i64 {
    v.get(key)
        .and_then(Value::as_i64)
        .unwrap_or_else(|| panic!("missing integer {key}"))
}

fn str_field<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("missing string {key}"))
}

fn clock2(report: &Value) -> (i64, i64) {
    let offsets = report
        .get("offsets")
        .and_then(Value::as_array)
        .expect("offsets");
    let clock2 = offsets
        .iter()
        .find(|o| o.get("clock").and_then(Value::as_i64) == Some(2))
        .expect("clock2");
    (
        clock2.get("lo").and_then(Value::as_i64).expect("lo"),
        clock2.get("hi").and_then(Value::as_i64).expect("hi"),
    )
}

fn readers_real(report: &Value) -> bool {
    let readers = report
        .get("readers")
        .and_then(Value::as_array)
        .expect("readers");
    readers.len() == 2
        && readers
            .iter()
            .all(|r| r.get("provenance").and_then(Value::as_str) == Some("REAL"))
}

#[test]
fn fixture_hashes_match_frozen_experiment_reports() {
    let cases = [
        (
            "summary.json",
            "db6388de10e295daf1252a3d587106c38e1cfa43be639d76d107d70a501fb275",
        ),
        (
            "band-declaration.json",
            "c50d5788e41be76e23502628314884841d30ade1ac22453d19c12b8f214c2ff7",
        ),
        (
            "measurements.json",
            "b40278f0c826dc1dd9e018555dd4f3e3e0434588002567c3e3149f5ea8d51b81",
        ),
        (
            "verdict-primary.json",
            "dd896aea13110b997eea5bfc35501da64be754d794b1ac47db1f0fd93ed5f216",
        ),
        (
            "verdict-design-band.json",
            "749abcf50cc57ed8a464c4900e4dec88ccf03404d55c4348d4fefc1d82da2c50",
        ),
        (
            "verdict-unbounded.json",
            "130b3c5ef6461a054ee3924e594db705ed77ea8f02fe9e650e79d203c5cf41ab",
        ),
        (
            "adversarial-verdict.json",
            "1891abf19e1c536db0a5090ae733704b5def87b2ded1a037b7fb126f75d7c022",
        ),
        (
            "adversarial-localization.json",
            "81d53def59f1cd0aba583a1e75d1195248484deff825bbc234708f821277be00",
        ),
        (
            "convention-calibration.json",
            "ca6b01151b18180ce602a8cd886f424f0f6aeb6de16b097f0b6af0ba897e8c47",
        ),
    ];
    let mut matched = 0usize;
    for (name, expect) in cases {
        let got = sha256_hex(&fixture_bytes(name));
        assert_eq!(got, expect, "fixture hash mismatch for {name}");
        matched += 1;
    }
    assert_eq!(matched, 9, "fixture hash battery 9/9");

    let band = parse_fixture("band-declaration.json");
    assert_eq!(
        str_field(&band, "measurements_sha256"),
        "b40278f0c826dc1dd9e018555dd4f3e3e0434588002567c3e3149f5ea8d51b81"
    );
}

#[test]
fn k_primary_headline_verdict() {
    let report = parse_fixture("verdict-primary.json");
    assert_eq!(str_field(&report, "verdict"), "ACCEPT");
    assert_eq!(str_field(&report, "claim"), "bounded-agreement");
    assert_eq!(i64_field(&report, "band"), 128);
    assert_eq!(i64_field(&report, "max_abs_deviation"), 88);
    assert_eq!(clock2(&report), (-1, 1));
    assert!(readers_real(&report));
}

#[test]
fn k_design_a_priori_band_refusal() {
    let report = parse_fixture("verdict-design-band.json");
    assert_eq!(i64_field(&report, "band"), 16);
    assert_eq!(str_field(&report, "verdict"), "REFUSE-BUDGET");
    let max_abs = i64_field(&report, "max_abs_deviation");
    let band = i64_field(&report, "band");
    assert_eq!(max_abs, 88);
    assert!(
        max_abs > band,
        "design-band refusal requires max_abs > band"
    );
    assert_eq!(B_DESIGN, 16);
}

#[test]
fn k_unbounded_uncertified_claim() {
    let report = parse_fixture("verdict-unbounded.json");
    assert!(report
        .get("band")
        .map(|b| matches!(b, Value::Null))
        .unwrap_or(false));
    assert_eq!(str_field(&report, "verdict"), "REFUSE-UNCERTIFIED-CLAIM");
    assert_eq!(i64_field(&report, "max_abs_deviation"), 88);
}

#[test]
fn k_adversarial_injection_and_localization() {
    let report = parse_fixture("adversarial-verdict.json");
    assert_eq!(str_field(&report, "verdict"), "REFUSE-BUDGET");
    assert_eq!(i64_field(&report, "max_abs_deviation"), 5522);

    let loc = parse_fixture("adversarial-localization.json");
    assert_eq!(i64_field(&loc, "first_window_above_b_decl"), 20);
    assert_eq!(i64_field(&loc, "first_frame_above_b_decl"), 320);
    assert_eq!(i64_field(&loc, "b_decl"), 128);

    let windows = loc
        .get("per_window_max_q16")
        .and_then(Value::as_array)
        .expect("windows");
    assert_eq!(windows.len(), 40, "localization denominator 40 windows");
    let mut injection_min = i64::MAX;
    for (i, w) in windows.iter().enumerate() {
        let max = w.as_i64().expect("window max");
        if i < 20 {
            assert!(max <= 61, "baseline window {i} max {max} > 61");
            assert!(max < 128, "baseline window {i} reached B_decl");
        } else {
            assert!(max > 128, "injection window {i} did not exceed B_decl");
            if max < injection_min {
                injection_min = max;
            }
        }
    }
    assert_eq!(injection_min, 5440, "measured injection-window minimum");
}

#[test]
fn k_d4_offset_set_honesty() {
    let summary = parse_fixture("summary.json");
    let verdicts = summary
        .get("verdicts")
        .and_then(Value::as_array)
        .expect("verdicts");
    assert_eq!(verdicts.len(), 12, "verdict reports 12/12");

    let primary = [
        "reports/verdict-offsets-h1.json",
        "reports/verdict-offsets-h2.json",
        "reports/verdict-offsets-h3.json",
        "reports/verdict-offsets-h4.json",
    ];
    let mut primary_hits = 0usize;
    for file in primary {
        let row = verdicts
            .iter()
            .find(|r| r.get("file").and_then(Value::as_str) == Some(file))
            .unwrap_or_else(|| panic!("missing {file}"));
        let offsets = str_field(row, "offsets");
        assert_eq!(offsets, "clock1:[0,0] clock2:[-1,1]", "{file}");
        assert!(offsets.contains("clock2:[-1,1]"));
        primary_hits += 1;
    }
    assert_eq!(primary_hits, 4, "D4 primary 4/4");

    let wide = [
        (
            "reports/verdict-offsets-wide-h1.json",
            "clock1:[0,0] clock2:[-2,2]",
        ),
        (
            "reports/verdict-offsets-wide-h2.json",
            "clock1:[0,0] clock2:[-4,4]",
        ),
        (
            "reports/verdict-offsets-wide-h3.json",
            "clock1:[0,0] clock2:[-6,6]",
        ),
        (
            "reports/verdict-offsets-wide-h4.json",
            "clock1:[0,0] clock2:[-8,8]",
        ),
    ];
    let mut wide_hits = 0usize;
    for (file, expect) in wide {
        let row = verdicts
            .iter()
            .find(|r| r.get("file").and_then(Value::as_str) == Some(file))
            .unwrap_or_else(|| panic!("missing {file}"));
        assert_eq!(str_field(row, "offsets"), expect, "{file}");
        wide_hits += 1;
    }
    assert_eq!(wide_hits, 4, "D4 wide 4/4");

    // Every listed set contains the declared generation offset 0.
    for row in verdicts {
        let offsets = str_field(row, "offsets");
        assert!(
            offsets.contains("clock1:[0,0]"),
            "offset set missing 0: {offsets}"
        );
        assert!(
            offsets.contains("clock2:[-") && offsets.contains(","),
            "clock2 set missing: {offsets}"
        );
        // clock2 ranges in this experiment are symmetric around 0.
        let start = offsets.find("clock2:[").expect("clock2");
        let body = &offsets[start + "clock2:[".len()..];
        let end = body.find(']').expect("close");
        let pair = &body[..end];
        let mut parts = pair.split(',');
        let lo: i64 = parts.next().unwrap().parse().unwrap();
        let hi: i64 = parts.next().unwrap().parse().unwrap();
        assert!(lo <= 0 && 0 <= hi, "set [{lo},{hi}] does not contain 0");
    }
}

#[test]
fn k_band_ladder_rule() {
    let mut hits = 0usize;
    let cases = [
        (88, 128),
        (16, 16),
        (1, 1),
        (89, 128),
        (128, 128),
        (129, 256),
    ];
    for (max_abs, expect) in cases {
        assert_eq!(declare_b_decl(max_abs), Some(expect));
        hits += 1;
    }
    assert_eq!(B_DESIGN, 16);
    hits += 1;
    assert_eq!(hits, 7, "K-BAND 7/7");
}

#[test]
fn k_scope_measured_denominators() {
    let calib = parse_fixture("convention-calibration.json");
    let calibratable = calib
        .get("calibratable_joints")
        .and_then(Value::as_array)
        .expect("calibratable");
    let excluded = calib
        .get("rotation_excluded")
        .and_then(Value::as_object)
        .expect("excluded");
    assert_eq!(calibratable.len(), 7);
    assert_eq!(excluded.len(), 15);
    assert_eq!(calibratable.len() + excluded.len(), 22);
    assert_eq!(i64_field(&calib, "bvh_frames"), 7200);
    assert_eq!(i64_field(&calib, "comparison_window_frames"), 640);

    let meas = parse_fixture("measurements.json");
    assert_eq!(i64_field(&meas, "channel_count"), 31);
    assert_eq!(i64_field(&meas, "frame_count"), 640);

    let summary = parse_fixture("summary.json");
    let verdicts = summary
        .get("verdicts")
        .and_then(Value::as_array)
        .expect("verdicts");
    assert_eq!(verdicts.len(), 12);

    // Compared streams 31/91, frames 640/7200, clips 1/1, reports 12/12.
    assert_eq!((31, 91), (i64_field(&meas, "channel_count") as usize, 91));
    assert_eq!((640, 7200), (i64_field(&meas, "frame_count"), 7200));
}
