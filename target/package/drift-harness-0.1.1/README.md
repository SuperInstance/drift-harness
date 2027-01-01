# drift-harness

`drift-harness` is the reference reader and verdict machinery from the
engine-drift stage-1 study. It reads a BVH file through `bvh-canon` 0.1.0,
applies a frozen per-joint mapping, quantizes both that stream and a Bevy
headless sample stream to Q16, and asks `motion-replay-cert` 0.1.0 for an
agreement report. The report is an admissible clock-offset set inside a
declared band, or a typed refusal.

The crate does not sample Bevy, export glTF, or invent a band after seeing
the verdict. Those steps belong to the completed experiment under
`breakthroughs/rnd/engine-drift/`. This package carries the harness and the
frozen reports that experiment already measured.

`#![forbid(unsafe_code)]`, edition 2021, MSRV 1.70, license MIT OR
Apache-2.0. Runtime dependencies are the published estate crates only:
`bvh-canon =0.1.0`, `motion-replay-cert =0.1.0`, `honest-core =0.1.1`.
`publish = false`.

## What the experiment measured

Headline, from the frozen 2026-12-30 run (`SPIKE-RESULTS.md`,
`reports/summary.json`):

**ACCEPT**, claim `bounded-agreement`, band **128** Q16 units, max absolute
deviation **88**, admissible offset set clock2 **[-1, 1]**. Both readers
are `Provenance::REAL`. Acceptance asked for at least one real cross-stream
verdict; the run issued **12/12** verdict reports.

Headroom is **128/88**. The compared scope is **1/1** clip, **640/7200**
frames, and **31/91** channel streams.

Honest negatives stay in the record:

- The a priori design band **16** refused: `REFUSE-BUDGET`, because 88 > 16.
  The band was not re-fit.
- An unbounded claim (`band = None`) refused: `REFUSE-UNCERTIFIED-CLAIM`.
- A +10° local-Z injection on `head` from frame 320 refused:
  `REFUSE-BUDGET`, max_abs **5522**, localized at window **20/40** (frame
  320).
- Calibration kept **7/22** joints and excluded **15/22**.
- The primary offset model declared [-1, 1], so D4 widening is capped on
  that model (**4/4**). The wide sweep [-8, 8] widens [-2, 2] → [-8, 8]
  (**4/4**).
- At band 128 the rotation channels agree to ≤1 Q16 unit, so their
  agreement is band-driven vacuity. `lfoot` and `ltoes` are static in the
  window.

The measured drift is the Blender bridge translation round-trip
(1.31e-3 file units, about 86–88 Q16). Rotations agree to ≤1 Q16.

Full denominators: [RESULTS.md](RESULTS.md). Kill text:
[PRE-REGISTRATION.md](PRE-REGISTRATION.md).

## Band rule

PROTOCOL.md §6, frozen before measurement:

- ladder `{1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096}`
- `B_design = 16`
- `B_decl` = smallest ladder value ≥ measured `max_abs_deviation`

For the measured max 88, `B_decl` is 128.

```rust
use drift_harness::{declare_b_decl, B_DESIGN, LADDER};

assert_eq!(B_DESIGN, 16);
assert_eq!(LADDER[7], 128);
assert_eq!(declare_b_decl(88), Some(128));
assert_eq!(declare_b_decl(16), Some(16));
```

## CLI

The binary is the same four-step harness the experiment ran. It refuses to
start a step whose frozen inputs are missing.

```text
drift-harness measure       --bvh FILE --bevy-stream FILE --calibration FILE --glb FILE --frames N --out measurements.json
drift-harness fingerprints  --bvh FILE --bevy-stream FILE --calibration FILE --frames N --out fingerprints.json
drift-harness declare-band  --measurements measurements.json --out band-declaration.json
drift-harness verdicts      --bvh FILE --bevy-stream FILE --calibration FILE --glb FILE --band-decl FILE --frames N --out-dir DIR
```

`measure` writes deviations and quantization widths and no verdict fields.
`declare-band` writes `B_design`, `B_decl`, and the measurements digest.
`verdicts` issues the primary, design-band, unbounded, D4, and adversarial
reports against that frozen declaration.

The crate tests score the packaged fixtures. They do not re-run Bevy or
Blender, and they do not move a threshold.

## What this crate does not claim

Agreement is over joint transform values, not rendered images. The stage-1
scope is one clip. Fifteen joints never entered the certificate comparison.
A band that covers the measured maximum certifies that measurement; it does
not certify a tighter a priori budget. The design-band refusal is the
record of that limit.
