//! The packaging pre-registration freeze must stay intact.

use drift_harness::sha256_hex;

#[test]
fn pre_registration_hash_matches_freeze_file() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let body = std::fs::read(format!("{manifest}/PRE-REGISTRATION.md")).expect("read freeze");
    let recorded = std::fs::read_to_string(format!("{manifest}/PRE-REGISTRATION.sha256"))
        .expect("read freeze hash");
    let expect = recorded.split_whitespace().next().expect("hash token");
    assert_eq!(
        sha256_hex(&body),
        expect,
        "PRE-REGISTRATION.md moved after freeze"
    );
    assert_eq!(
        expect,
        "8d21aa083b2daf3ded2a7bd1bf526b685d9590314310a3a66e02f38b17039683"
    );
}

#[test]
fn pre_registration_discloses_experiment_predate() {
    let text = std::fs::read_to_string(format!(
        "{}/PRE-REGISTRATION.md",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("read freeze");
    assert!(text.contains("the experiment predates this freeze"));
    assert!(text.contains("does not move any experiment threshold"));
    assert!(text.contains("B_design = 16"));
    assert!(text.contains("Amendment A1"));
    assert!(text.contains("No experiment threshold was re-tuned"));
}
