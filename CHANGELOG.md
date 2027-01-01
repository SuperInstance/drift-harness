# Changelog

## 0.1.1 (2027-01-01)

CI portability fix. No experiment, threshold, or verdict changes.

- `tests/integration.rs` wrote its scratch output under the `TMPDIR`
  environment variable with a hard-coded `/home/proart/tmp` fallback. On a
  CI runner that directory does not exist and is not writable, so the
  `declare-band` integration test aborted with `PermissionDenied` before
  it could assert anything. The scratch directory now comes from
  `std::env::temp_dir()`, which honours `TMPDIR` when set and falls back
  to the platform temporary directory otherwise.
- The frozen pre-registration, its sha256 sidecar, and the kill battery
  are untouched: the freeze test still pins
  `8d21aa083b2daf3ded2a7bd1bf526b685d9590314310a3a66e02f38b17039683`.

## 0.1.0 (2027-01-01)

First packaging of the engine-drift stage-1 harness.

- Library plus CLI for `measure`, `fingerprints`, `declare-band`, and
  `verdicts`, composing `bvh-canon` 0.1.0, `motion-replay-cert` 0.1.0, and
  `honest-core` 0.1.1 by version.
- Std-only JSON reader and writer. The 2026-12-30 experiment binary used
  `serde_json`; this packaging keeps the same documents readable with no
  third-party runtime dependency. Pretty emission sorts object keys.
- Frozen experiment fixtures and a kill battery that scores the measured
  verdicts. The experiment is not re-run and no threshold is retuned.
- `PRE-REGISTRATION.md` freezes the packaging kills and discloses that the
  experiment predates this freeze.
- `publish = false`. Root gates and publishes.
