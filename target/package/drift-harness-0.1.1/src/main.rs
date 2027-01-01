//! CLI entry for drift-harness. The library owns the measure, declare-band,
//! fingerprints, and verdicts machinery.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: drift-harness <measure|declare-band|fingerprints|verdicts> [args]");
        std::process::exit(2);
    }
    if let Err(msg) = drift_harness::run_cli(&args) {
        eprintln!("drift-harness: ERROR: {msg}");
        std::process::exit(1);
    }
}
