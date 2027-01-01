# PRE-REGISTRATION — drift-harness 0.1.0 packaging kills

**Frozen:** 2027-01-01T00:20Z, before the first crate `cargo test`.
**Status:** kill text and fixtures below are not moved after measurement. A failed kill is a deliverable. Thresholds are not retuned.

## Disclosure: the experiment predates this freeze

The P2-A engine-drift experiment ran on 2026-12-30 AKST. Its pre-registration is `../PROTOCOL.md` (sha256 `0f3b6fdcb0d76bc4480f724d538df27459f281c531be4b42e0cce18b3a0165bc`), frozen before any experiment run. `../SPIKE-RESULTS.md` (sha256 `fac566a711cead2ae2a4300ab62ce99a492825b44e78adb83b62452e1a73a38b`) records the measured outcomes.

This file freezes the **crate packaging** kill battery only. It does not re-register the experiment, does not re-run Bevy or Blender, and does not move any experiment threshold, band, or verdict. The experiment findings are the source of truth. Packaging reports those findings; it does not retune them.

## Frozen experiment artifacts (sha256)

- `reports/summary.json` `db6388de10e295daf1252a3d587106c38e1cfa43be639d76d107d70a501fb275`
- `reports/band-declaration.json` `c50d5788e41be76e23502628314884841d30ade1ac22453d19c12b8f214c2ff7`
- `reports/measurements.json` `b40278f0c826dc1dd9e018555dd4f3e3e0434588002567c3e3149f5ea8d51b81`
- `reports/verdict-primary.json` `dd896aea13110b997eea5bfc35501da64be754d794b1ac47db1f0fd93ed5f216`
- `reports/verdict-design-band.json` `749abcf50cc57ed8a464c4900e4dec88ccf03404d55c4348d4fefc1d82da2c50`
- `reports/verdict-unbounded.json` `130b3c5ef6461a054ee3924e594db705ed77ea8f02fe9e650e79d203c5cf41ab`
- `reports/adversarial-verdict.json` `1891abf19e1c536db0a5090ae733704b5def87b2ded1a037b7fb126f75d7c022`
- `reports/adversarial-localization.json` `81d53def59f1cd0aba583a1e75d1195248484deff825bbc234708f821277be00`
- `reports/convention-calibration.json` `ca6b01151b18180ce602a8cd886f424f0f6aeb6de16b097f0b6af0ba897e8c47`

`band-declaration.json` records `measurements_sha256` equal to the measurements hash above. That equality is part of the freeze.

## Experiment numbers frozen for packaging (not remeasured)

Headline, from `SPIKE-RESULTS.md` and `summary.json`:

- Primary verdict: **ACCEPT**, claim `bounded-agreement`, band **128** Q16, max_abs_deviation **88**, admissible offset clock2 **[-1, 1]**.
- Design band **16** (a priori, PROTOCOL §6): **REFUSE-BUDGET**, max_abs 88. The a priori band was not re-fit after the refusal.
- Unbounded (`band = None`): **REFUSE-UNCERTIFIED-CLAIM**.
- Adversarial +10° local-Z on `head` from frame 320: **REFUSE-BUDGET**, max_abs **5522**, first window above B_decl **20**, first frame **320**.
- D1: two sampler runs byte-identical, sha256 `92dd4cebc36a9cf3d8024b778cd5b313d27814919285cfffe07fe95864fcef80`.
- D4 primary model declared range [-1, 1]: h=1..4 all capped at clock2 [-1, 1] (4/4).
- D4 wide sweep declared range [-8, 8]: clock2 [-2, 2], [-4, 4], [-6, 6], [-8, 8] (4/4).
- Calibration: **7/22** joints calibratable, **15/22** excluded.
- Compared streams: **31/91** potential channels, **640/7200** frames, **1/1** clip.
- Verdict reports issued: **12/12**.
- Headroom ratio B_decl / max_abs = **128/88**.
- Quantizations per reader: 31 × 640 = **19840**. Reference width0 **3/19840**, width1 **19837/19840**. Bevy width0 **886/19840**, width1 **18954/19840**.

Honest negatives stay in the record: design-band refusal, 15/22 uncalibratable joints, D4 cap on the primary model, rotation-channel vacuity at B_decl=128, static `lfoot`/`ltoes` channels.

## Band rule frozen from PROTOCOL §6 and the harness

Ladder: `{1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096}`.
`B_design = 16`, frozen before measurement.
`B_decl` = smallest ladder value ≥ measured `max_abs_deviation`.
For the measured max 88, `B_decl` must be **128**. The rule is not re-fit.

## Kill battery (frozen)

A kill HOLDS only when every clause of that kill is true. Partial success is FAIL.

### K-PRIMARY — headline verdict kill

Read the frozen primary report fields (packaged fixture copied from the experiment, hash-checked against `verdict-primary.json`):

- verdict = ACCEPT
- claim = bounded-agreement
- band = 128
- max_abs_deviation = 88
- clock2 offsets = [-1, 1]
- both readers provenance REAL

K-PRIMARY HOLDS iff every field matches. 1/1 report.

### K-DESIGN — a priori band refusal kill

Frozen design-band report:

- band = 16
- verdict = REFUSE-BUDGET
- max_abs_deviation = 88
- 88 > 16

K-DESIGN HOLDS iff the refusal stands and the band remains 16. The packaging must not rewrite this as ACCEPT.

### K-UNBOUNDED — uncertified-claim kill

Frozen unbounded report: band absent, verdict REFUSE-UNCERTIFIED-CLAIM, max_abs 88.

K-UNBOUNDED HOLDS iff that refusal stands.

### K-ADVERSARIAL — injection refusal and localization kill

- adversarial verdict = REFUSE-BUDGET
- max_abs_deviation = 5522
- first_window_above_b_decl = 20
- first_frame_above_b_decl = 320
- baseline windows 0..19 all have per-window max ≤ 61, and 61 < 128
- injection windows 20..39 each have per-window max > B_decl 128
- the measured minimum per-window max on windows 20..39 is 5440

K-ADVERSARIAL HOLDS iff refusal, max_abs, and localization all match. Localization denominator: window 20/40.

### K-D4 — offset-set honesty kill

- Primary h1..h4: each clock2 set is [-1, 1] (capped). Match count must be **4/4**.
- Wide h1..h4: clock2 sets are [-2, 2], [-4, 4], [-6, 6], [-8, 8]. Match count must be **4/4**.
- Every listed set contains the declared generation offset 0.

K-D4 HOLDS iff both 4/4 counts hold and every set contains 0.

### K-BAND — ladder rule kill

- `declare_b_decl(88)` = 128
- `declare_b_decl(16)` = 16
- `declare_b_decl(1)` = 1
- `declare_b_decl(89)` = 128
- `declare_b_decl(128)` = 128
- `declare_b_decl(129)` = 256
- B_design remains 16

K-BAND HOLDS iff every clause matches. 7/7.

### K-SCOPE — measured-scope kill

- calibratable joints 7/22
- excluded joints 15/22
- compared channels 31/91
- frames 640/7200
- clips 1/1
- verdict reports 12/12

K-SCOPE HOLDS iff every denominator pair matches the frozen reports.

## Amendment A1 — first crate test, 2027-01-01

The freeze above was written before the first crate `cargo test`. That first
test scored K-ADVERSARIAL against the frozen
`tests/fixtures/adversarial-localization.json` (sha256
`81d53def59f1cd0aba583a1e75d1195248484deff825bbc234708f821277be00`).

The original freeze copied `SPIKE-RESULTS.md` prose that injection windows
have per-window max ≥ 5478. The frozen JSON does not say that. Windows
20..39 all exceed B_decl 128. Window 23 is 5478. Later windows fall to a
measured minimum of **5440**. The SPIKE-RESULTS list elided those later
windows with an ellipsis.

This amendment corrects only that descriptive bound to the frozen JSON. It
does not change B_design 16, B_decl 128, REFUSE-BUDGET, max_abs 5522,
window 20, or frame 320. No experiment threshold was re-tuned.

The pre-amendment freeze hash was
`5168757e0b017f4300993f5ba70dc5fae0e011ffa0766a1209e97fa5e1f2a2a9`.
The hash of this file after the amendment is recorded in
`PRE-REGISTRATION.sha256`.

## What this packaging run does not do

- Re-run Bevy sampling, Blender export, or the full `run_all.sh` pipeline
- Re-fit B_design, B_decl, D1–D5, or any verdict
- Publish to crates.io
