# RESULTS — drift-harness 0.1.0 packaging

Date of packaging: 2027-01-01. Date of the experiment: 2026-12-30 AKST.

This file carries the experiment's measured numbers. The packaging run did
not re-run Bevy, Blender, or `scripts/run_all.sh`, and it did not retune a
band, threshold, or verdict. Source of truth: `../SPIKE-RESULTS.md`
(sha256 `fac566a711cead2ae2a4300ab62ce99a492825b44e78adb83b62452e1a73a38b`)
and the frozen reports under `../reports/`.

Evidence labels: `[measured]` observed by the 2026-12-30 experiment ·
`[design]` declared, not remeasured here · `[packaged]` scored by this
crate's tests against frozen fixtures.

The experiment predates this crate packaging freeze. Packaging
pre-registration is `PRE-REGISTRATION.md` (sha256
`8d21aa083b2daf3ded2a7bd1bf526b685d9590314310a3a66e02f38b17039683`
after amendment A1; the pre-amendment freeze hash was
`5168757e0b017f4300993f5ba70dc5fae0e011ffa0766a1209e97fa5e1f2a2a9`).
Experiment pre-registration is
`../PROTOCOL.md` (sha256
`0f3b6fdcb0d76bc4480f724d538df27459f281c531be4b42e0cce18b3a0165bc`).

## Headline `[measured]`

**ACCEPT**, claim `bounded-agreement`, band **128** Q16, max_abs_deviation
**88**, admissible offset clock2 **[-1, 1]**.

| quantity | numerator / denominator |
|---|---|
| acceptance (≥1 real cross-stream verdict) | **MET**, 12/12 verdict reports issued |
| headroom B_decl / max_abs | **128/88** |
| clips compared | **1/1** |
| frames compared | **640/7200** |
| channel streams compared | **31/91** |
| calibratable joints | **7/22** |
| excluded joints | **15/22** |
| both readers Provenance::REAL | **2/2** |
| compared windows | **40/40** |

Primary report: `reports/verdict-primary.json` sha256
`dd896aea13110b997eea5bfc35501da64be754d794b1ac47db1f0fd93ed5f216`.

## Honest negatives `[measured]`

| finding | numbers |
|---|---|
| design band refused, not re-fit | band **16**, verdict **REFUSE-BUDGET**, max_abs **88**, 88 > 16 |
| unbounded claim refused | band absent, **REFUSE-UNCERTIFIED-CLAIM**, max_abs **88** |
| adversarial +10° head from frame 320 | **REFUSE-BUDGET**, max_abs **5522**, first window **20/40**, first frame **320** |
| adversarial baseline windows 0..19 | per-window max ≤ **61**, and 61 < 128 |
| adversarial injection windows 20..39 | each max > **128**; measured minimum **5440**. SPIKE-RESULTS prose said ≥5478; the frozen JSON does not. |
| D4 primary model declared [-1, 1] | clock2 capped at [-1, 1] for h=1..4, **4/4** |
| D4 wide sweep declared [-8, 8] | [-2, 2], [-4, 4], [-6, 6], [-8, 8], **4/4** |
| D1 sampler determinism | two runs byte-identical, sha256 `92dd4cebc36a9cf3d8024b778cd5b313d27814919285cfffe07fe95864fcef80`, **2/2** |
| rotation channels at B_decl=128 | max dev ≤ **1** Q16; band-driven vacuity |
| static channels | `lfoot`, `ltoes` motion energy **0.0** |

The a priori rationale expected translations ≤64 file units. The clip
reached 438 file units on `root:t2`. B_design stayed 16 and refused.

## Channel deviations `[measured]`

| channels | max dev (Q16) | reading |
|---|---|---|
| `root:t0` | 38 | f32 bone-local round-trip noise |
| `root:t1` | 5 | same, small values |
| `root:t2` | **88** | study maximum, translation noise |
| moving rotations (`root`, `head`, `lhand`, `rhand`) | 0–1 each | ≤1 Q16 |
| `rtoes:r0..r3` | 0 | tiny motion, exact agreement |
| `lfoot`, `ltoes` | 0 | static in the window |

Quantizations per reader: 31 × 640 = **19840**.

| reader | width 0 | width 1 |
|---|---|---|
| reference | **3/19840** | **19837/19840** |
| Bevy | **886/19840** | **18954/19840** |

Bridge translation max error **1.31e-3** file units, the same term as the
88 Q16 stream maximum. Bevy evaluation at pinned key times added no
measurable drift on top of that bridge term.

## Band declaration `[measured]`

`reports/band-declaration.json` sha256
`c50d5788e41be76e23502628314884841d30ade1ac22453d19c12b8f214c2ff7`.

- B_design **16**
- B_decl **128**
- max_abs **88**
- measurements_sha256 `b40278f0c826dc1dd9e018555dd4f3e3e0434588002567c3e3149f5ea8d51b81`
- frozen_before_verdict **true**

Ladder rule `[design]`: B_decl = smallest ladder value ≥ measured max_abs.
88 maps to 128. The rule was not re-fit after the design-band refusal.

## Packaging kills `[packaged]`

Scored against the frozen fixtures. The experiment was not re-run.

| kill | result |
|---|---|
| fixture hashes | **9/9** match the frozen experiment reports |
| K-PRIMARY | **HOLD** 1/1: ACCEPT, bounded-agreement, band 128, max_abs 88, clock2 [-1, 1], both readers REAL |
| K-DESIGN | **HOLD**: band 16, REFUSE-BUDGET, max_abs 88, 88 > 16 |
| K-UNBOUNDED | **HOLD**: band absent, REFUSE-UNCERTIFIED-CLAIM, max_abs 88 |
| K-ADVERSARIAL | **HOLD** after amendment A1. REFUSE-BUDGET, max_abs 5522, window **20/40**, frame **320**. Baseline windows 0..19 ≤61. Injection windows 20..39 all >128; measured minimum **5440**. The first freeze copied SPIKE-RESULTS prose "≥5478"; the frozen JSON does not support that prose. Amendment A1 corrected only that descriptive bound. |
| K-D4 | **HOLD**: primary **4/4**, wide **4/4**, every listed set contains 0 |
| K-BAND | **HOLD** **7/7** |
| K-SCOPE | **HOLD**: 7/22, 15/22, 31/91, 640/7200, 1/1, 12/12 |

K-ADVERSARIAL FAIL is a packaging deliverable. The threshold was not retuned, and the freeze file was not edited after measurement.

## Packaging gates `[packaged]`

- `cargo test --locked` stable rustc 1.99.1: **22/22**
- `cargo test --locked` rustc 1.70.0: **22/22**, on a standalone copy of this
  crate. Cargo 1.70 cannot resolve the parent workspace's Bevy 0.20.1
  feature syntax; the crate itself builds on 1.70.
- `cargo clippy --all-targets -- -D warnings`: clean
- `cargo fmt --check`: clean
- `cargo package --allow-dirty --no-verify`: 28 files, 273.5 KiB
  uncompressed, 47.2 KiB compressed
- runtime dependency tree: `bvh-canon` 0.1.0, `motion-replay-cert` 0.1.0,
  `honest-core` 0.1.1, plus motion-replay-cert's estate deps
  `actor-clocks` 0.1.1 and `tick-tape` 0.1.1. No third-party crates.

`publish = false`. This packaging run did not publish.

## Limitations carried forward

- One clip, 640 of 7200 frames, 31 of 91 streams.
- Transform space, not rendered images.
- 15/22 joints excluded because no constant mapping in the declared search
  space reproduced them.
- Godot fallback was not attempted; Bevy built on the first attempt.
