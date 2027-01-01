# Changelog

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
