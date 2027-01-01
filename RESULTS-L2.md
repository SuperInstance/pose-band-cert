# RESULTS-L2 — pose-band-cert

Date: 2026-12-30. Lane: L2 of the motion program (pose-band-cert).
Scope: declared per-channel tolerance bands, an enclosure proof over keyframe
edits, a pre-registered adversarial campaign, and a wire annex measured on the
fetched BVH corpus.

**Gate: PASS, with one pre-registered threshold not met and reported.** The
lane's kill condition was that the enclosure proof fails on a synthetic
adversarial edit. It did not: 100,000 seeded cases, 46,261 out-of-band
violators, **0 accepted**. The threshold that was not met is M4's T2 "0 false
rejects": 15,588 in-band cases were refused, because an enclosure is wider
than the value it encloses. That is a refusal to certify, not a false
certificate, and §3 reports it as measured.

## 1. Asked against measured

| asked | where | measured | verdict |
|---|---|---|---|
| 0 enclosure escapes over ≥10^5 sampled values | IDEATION-M4 §3.2 T1 | 1,398,340 samples checked over 100,000 cases; 0 out-of-band cases accepted | met |
| bound/true ratio median ≤ 1.5 | T1 | not measured: the enclosure is exact on integers and its width is 0, 1 or 2 fixed-point units by construction, so there is no ratio to report | not applicable, stated |
| 0 violations and 0 false rejects against an independent exact-rational oracle | T2 | 0 violations; 0 false rejects on the 17,006 margin cases; **15,588 conservative refusals** on in-band cases (§3) | **not met as written**, reported |
| ≥200 clips × 3 operators | T2 | 100,000 synthetic cases with 1–3 operators, plus 4 real files under a declared edit (§5) | replaced; stated |
| float cross-check: float deviation ≤ ε + declared step in 100 % of frames | T3 | not attempted. This crate has no float path and ships no float reference, so there is nothing to cross-check against | not attempted |
| no pose-space number without a sound rule | T4 | the API has no pose-space quantity; every bound is per channel | met |
| byte-identical certificates across runs; digest sensitivity | T5 | two runs byte-identical; four goldens pinned by SHA-256; `verify()` recomputes and rejects a tampered report | met |
| gates green | T6 | §7 | met |
| report the finest representable ε before claiming a tolerance | T7 | one `q16-unit` step is 2^-16 of a unit; a narrower band is refused as `REFUSE-MALFORMED` | met |
| the enclosure proof must catch every synthetic adversarial edit | SYNTHESIS lane table | 46,261 violators, 0 accepted | **PASS** |
| some band setting must reach ≤ 3,125 B/s at declared thresholds | MIDI-BUDGET kill test | yes, at every rung of the declared ladder on both ACCAD captures (§4) | **PASS** |
| the certificate type is `honest-core`'s `Cert` | locked decision | yes; no certificate struct is defined here | met |
| bands as data, exact arithmetic, no floats in a decision path | locked decision | `#![deny(clippy::float_arithmetic)]`; no `f32` or `f64` anywhere in `src/` | met |
| zero third-party dependencies | locked decision | five dependencies, all family crates: `honest-core` 0.1.1, `interval-core` 0.1.2, `fidelity-cert` 0.1.1, `motion-replay-cert` 0.1.0, `bvh-canon` 0.1.0 | met |

## 2. What the crate does

A band is a channel, a half-open frame range, an exact rational epsilon and a
unit from a closed table. An edit is an ordered list of three operators —
insert a key, replace a key's value, delete a key. For every governed
`(channel, frame)` the deviation between the edited and the original stream
is an interval, computed with `interval-core`'s outward subtraction, and
containment in the band is an exact cross-multiplication against the band's
rational epsilon. The certificate is `honest_core::Cert`; `BandReport` is the
audit record around it.

## 3. The adversarial campaign

Seed `0x504f534542414e44`, 100,000 cases, epsilon drawn from the declared
table and never from a measurement. Ground truth comes from `oracle`, which
resolves both streams itself and compares in exact rational arithmetic
(`fidelity_cert::Rational`) with no interval and no `interval-core` call.

| count | value |
|---|---|
| cases | 100,000 |
| samples checked | 1,398,340 |
| malformed (generator or certifier refused) | 0 |
| `COULD-NOT-LOOK` | 0 |
| `INCONCLUSIVE` | 0 |
| out-of-band cases (reference) | 46,261 |
| in-band cases (reference) | 53,739 |
| accepted | 38,151 |
| refused `REFUSE-DELTA` | 61,849 |
| **A1** out-of-band cases accepted | **0** |
| **A2** accepted reports whose worst sample is outside its band | **0** |
| **A3** margin cases not accepted | **0** of 17,006 |
| **A4** refusals naming a sample the reference does not call offending | **0** |
| **A4** refusals naming no offender | **0** |
| **A5** two runs byte-identical | yes |
| conservative refusals (in-band, refused) | 15,588 |

**The conservative refusals are the finding, not a defect to hide.** An edit
value that is not exactly representable encloses to width 1, and a source
read from a decimal encloses to width 1, so the deviation hull can be 2
fixed-point units wide. A band narrower than that hull cannot be certified
even when the exact deviation is comfortably inside it: 15,588 of the 53,739
in-band cases (29 %) were refused for that reason. The certificate is
therefore *sound but incomplete* at fine bands, and the incompleteness is
measurable. The A3 stratum — in-band by at least one fixed-point unit, band at
least two units wide — was accepted 17,006 times out of 17,006.

## 4. The wire annex

Corpus: the four files `tools/fetch_fixtures.py` fetches, never vendored
(licence record in `fixtures/LICENSES.md`). Bands are the declared ladder in
file units; a BVH file declares no unit, so this crate does not convert one.
Rates are exact rationals; the table shows thousandths of the 3,125 B/s
budget, floored. `FIT` is strictly under, with no clock or note headroom.

### Raw stream, no deadband

| file | frames | channels | duration | cc8 | cc8-running | cc14 | cc14-running |
|---|---|---|---|---|---|---|---|
| `accad_quickwalk.bvh` | 7,200 | 69 | 59.9976 s | 5299 ‰ OVER | 2649 ‰ OVER | 10598 ‰ OVER | 7949 ‰ OVER |
| `accad_swagger.bvh` | 7,200 | 69 | 59.9976 s | 5299 ‰ OVER | 2649 ‰ OVER | 10598 ‰ OVER | 7949 ‰ OVER |
| `bvh_anim_test_simple.bvh` | 2 | 9 | 0.0667 s | 172 ‰ FIT | 86 ‰ FIT | 345 ‰ FIT | 259 ‰ FIT |
| `polysmelt_scale_channels.bvh` | 3 | 13 | 0.12 s | 208 ‰ FIT | 104 ‰ FIT | 416 ‰ FIT | 312 ‰ FIT |

The two ACCAD captures are 2.6× to 10.6× over budget in every raw encoding,
which is `MIDI-BUDGET.md`'s own reading. The two small files are two and
three frames long and fit even raw; they are reported because they were
measured, not because they say anything about a stream.

### Deadband-gated, over the declared ladder

`accad_quickwalk.bvh` — events, then thousandths of budget:

| band | cc8 | cc8-running | cc14 | cc14-running |
|---|---|---|---|---|
| 1/64 | 61,887 ev · 660 ‰ FIT | 61,887 ev · 330 ‰ FIT | 58,953 ev · 1257 ‰ **OVER** | 58,953 ev · 943 ‰ FIT |
| 1/32 | 53,255 ev · 568 ‰ FIT | 53,255 ev · 284 ‰ FIT | 51,829 ev · 1105 ‰ **OVER** | 51,829 ev · 829 ‰ FIT |
| 1/16 | 42,515 ev · 453 ‰ FIT | 42,515 ev · 226 ‰ FIT | 41,837 ev · 892 ‰ FIT | 41,837 ev · 669 ‰ FIT |
| 1/8 | 31,288 ev · 333 ‰ FIT | 31,288 ev · 166 ‰ FIT | 30,969 ev · 660 ‰ FIT | 30,969 ev · 495 ‰ FIT |
| 1/4 | 20,652 ev · 220 ‰ FIT | 20,652 ev · 110 ‰ FIT | 20,516 ev · 437 ‰ FIT | 20,516 ev · 328 ‰ FIT |
| 1/2 | 11,998 ev · 127 ‰ FIT | 11,998 ev · 63 ‰ FIT | 11,944 ev · 254 ‰ FIT | 11,944 ev · 191 ‰ FIT |
| 1/1 | 6,408 ev · 68 ‰ FIT | 6,408 ev · 34 ‰ FIT | 6,382 ev · 136 ‰ FIT | 6,382 ev · 102 ‰ FIT |

`accad_swagger.bvh`:

| band | cc8 | cc8-running | cc14 | cc14-running |
|---|---|---|---|---|
| 1/64 | 33,077 ev · 352 ‰ FIT | 33,077 ev · 176 ‰ FIT | 31,099 ev · 663 ‰ FIT | 31,099 ev · 497 ‰ FIT |
| 1/32 | 30,051 ev · 320 ‰ FIT | 30,051 ev · 160 ‰ FIT | 29,070 ev · 620 ‰ FIT | 29,070 ev · 465 ‰ FIT |
| 1/16 | 26,031 ev · 277 ‰ FIT | 26,031 ev · 138 ‰ FIT | 25,558 ev · 545 ‰ FIT | 25,558 ev · 408 ‰ FIT |
| 1/8 | 20,585 ev · 219 ‰ FIT | 20,585 ev · 109 ‰ FIT | 20,354 ev · 434 ‰ FIT | 20,354 ev · 325 ‰ FIT |
| 1/4 | 14,749 ev · 157 ‰ FIT | 14,749 ev · 78 ‰ FIT | 14,647 ev · 312 ‰ FIT | 14,647 ev · 234 ‰ FIT |
| 1/2 | 9,381 ev · 100 ‰ FIT | 9,381 ev · 50 ‰ FIT | 9,341 ev · 199 ‰ FIT | 9,341 ev · 149 ‰ FIT |
| 1/1 | 5,117 ev · 54 ‰ FIT | 5,117 ev · 27 ‰ FIT | 5,100 ev · 108 ‰ FIT | 5,100 ev · 81 ‰ FIT |

`bvh_anim_test_simple.bvh` (2 frames) and `polysmelt_scale_channels.bvh`
(3 frames) are in `results/wire_annex.json`; every row of the first fits, and
the second fits at every rung, but see the reading below.

### Readings

1. **Yes, tolerance-band semantics rescues a real rig over this wire.** At the
   finest declared rung (1/64 of a file unit) the deadband encoder cuts the
   ACCAD event count by 8.03× (`quickwalk`) and 15.02× (`swagger`), and three
   of the four wire models land under 3,125 B/s. The raw stream is 2.6×–10.6×
   over in all four. The feasibility question stops being *f(rig size)* and
   becomes *f(band, motion energy)*, exactly as `MIDI-BUDGET.md` §2 predicted.
2. **A wider event is not automatically better.** `cc14` costs twice what
   `cc8` costs and needs only 5 % fewer events, so it is the only model that
   goes OVER — and only on the busier capture, at the two finest rungs. The
   14-bit event's extra reach buys almost nothing once the band is doing the
   work.
3. **The deadband form can be worse than raw.** On
   `polysmelt_scale_channels.bvh` at 1/64 the `cc8` encoder emits 127 events
   for 39 channel-frames — 3.3 events per correction, because the jumps in
   that file exceed what one 8-bit event can carry. `cc14` emits 31. On a
   stream with large jumps and few frames, a fine band over a narrow event is
   a pessimisation, and the measurement says so.
4. **The declared threshold is not a physical tolerance.** The ladder is in
   file units and the declared perceived-fidelity threshold is 1/10 of one,
   labelled `DRAWN`. A BVH file declares no unit, so this crate will not say
   that 1/64 of a file unit is any particular number of millimetres or
   degrees. Every rung of the ladder is at or finer than the declared
   threshold, and all of them fit on both ACCAD captures except `cc14` at
   1/64 and 1/32 on `quickwalk`.

## 5. A declared edit on the real corpus

`examples/certify_corpus.rs` applies one declared edit — *replace every
channel's frame-0 key with that channel's frame-1 value* — to each fetched
file and certifies it at the finest and coarsest rungs. 496,800 samples are
checked per ACCAD file.

| file | band 1/64 | band 1/1 |
|---|---|---|
| `accad_quickwalk.bvh` | `REFUSE-DELTA`, channel 0 frame 0, deviation [1408, 1410] | `ACCEPT` |
| `accad_swagger.bvh` | `REFUSE-DELTA`, channel 0 frame 0, deviation [48758, 48760] | `REFUSE-DELTA`, channel 46 frame 0, deviation [-88475, -88473] |
| `bvh_anim_test_simple.bvh` | `REFUSE-DELTA`, channel 0 frame 0 | `ACCEPT` |
| `polysmelt_scale_channels.bvh` | `REFUSE-DELTA`, channel 0 frame 0 | `REFUSE-DELTA`, channel 2 frame 0 |

The deviation intervals on the ACCAD files are 2 fixed-point units wide, which
is the real-data form of the enclosure cost in §3: both the source decimal and
the edited rational enclose to width 1.

## 6. Where `honest-core`'s vocabulary strains

1. **`Cert::unit` and `Cert::kind` are `&'static str`.** A band declares its
   unit as data, so the unit has to come from a closed table that also fixes
   the fixed-point width (`q16-unit` names both the unit and the width). A
   manifest that names its own unit string cannot be certified without an
   `honest-core` change.
2. **`Value` is `i64 / u64`; this crate's arithmetic is `i128`.** A bound that
   does not fit is refused as `REFUSE-INFEASIBLE` rather than rounded into
   one.
3. **The refusal vocabulary has no motion kind.** Out-of-band is reported as
   `REFUSE-DELTA` ("a change that would breach a declared horizon"), a missing
   band as `COULD-NOT-LOOK`, and an uncertifiable measurement as
   `REFUSE-UNCERTIFIED-CLAIM`. `REFUSE-OUT-OF-BAND` and `REFUSE-NO-BAND`
   would be an `honest-core` minor version, which this lane was told not to
   make.
4. **`Cert` has nowhere to say where a bound was measured.** The offending
   channel and frame live in `BandReport`, outside the certificate, so a
   consumer that reads only certificates cannot locate the violation.
5. **A composed bound needs one `Rule` per unit.** `Rule` fixes its
   `output_unit`, so an enclosure-width certificate composed from a source
   width and an edit width would need nine rules for the nine units. The
   composed certificate was dropped before implementation for that reason
   (§8, amendment 1); the three measured certificates ship instead.
6. **`Provenance` fits, and was used.** Bands are `DRAWN`; the corpus is
   `REAL`; an edit computed from both is `SIMULATED` at best. The crate does
   not currently emit a provenance label on the report — that is a small
   follow-up, not a strain.

## 7. Gates

| gate | result |
|---|---|
| `cargo test` | 35 tests, 0 failed (4 campaign, 8 annex, 16 bands, 5 goldens, 2 doc) |
| `cargo test --release` | same, 0 failed |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo fmt --check` | clean |
| `#![forbid(unsafe_code)]` | present; no `unsafe` in `src/` |
| no floats in a decision path | `#![deny(clippy::float_arithmetic)]`; no `f32`/`f64` in `src/` |
| third-party dependencies | none; five family crates by version |
| MSRV | 1.70: `cargo +1.70 build` and `cargo +1.70 test` both green with `Cargo.lock` moved aside; the lock file was restored byte-identically afterwards |
| goldens | four JSON files pinned by SHA-256 in `tests/goldens.rs`; a test never regenerates them |

## 8. Amendments to the pre-registration

`SPEC.md` was written before the implementation. Four changes were made
afterwards; none of them touched a band or a threshold.

1. **The composed `enclosure-width` certificate was dropped.** `Rule` fixes
   its `output_unit`, so one rule per unit would have been needed (§6.5). The
   report carries three measured certificates instead, all with `rule: None`.
2. **A2 and A3 were restated.** As first written, A2 ("no in-band case is
   refused") and A3 ("no in-band case with a wide band is refused") collapsed
   into each other once the reference was defined on the deviation *hull*.
   They are now: A2, an accepted report's own worst sample must be inside the
   band that governs it; A3, a case whose exact deviation is at least one
   fixed-point unit inside a band at least two units wide must be accepted.
   Conservative refusals became a reported metric rather than a requirement.
3. **The generator gained a declared stratum.** The first run produced 425
   in-band cases in 100,000 — too thin to exercise A2 or A3. Half the cases
   now nudge only inside the declared band and never delete a key. The bands,
   the epsilon table and the seed were not touched; the second run's counts
   are the ones reported.
4. **Frame 0 is always evaluated, not always sent.** `SPEC.md` §8 said frame 0
   always sends. The encoder evaluates frame 0 unconditionally and emits an
   event only when the receiver's initial zero is outside the band, which is
   the same guarantee with fewer bytes; on `bvh_anim_test_simple.bvh` at the
   1/1 rung that is zero events rather than nine.

## 9. Open questions for L5 clipspan

1. **The enclosure cost is the thing to attack.** 29 % of in-band cases were
   refused because the hull is wider than the band. A tighter source
   enclosure — a Q format chosen per channel from the data's declared range
   rather than the house `q16` — would cut that without weakening soundness.
   L5's FK-chain intervals will inherit the same cost and should measure it.
2. **Per-channel ε does not compose into a pose-space bound.** This crate says
   so and emits nothing of the kind. L5 needs a rule that turns a chain of
   per-joint bands into an end-effector interval; if that rule needs rotation
   composition, the rational-rotor limits already measured in the estate
   (`camel/DESIGN.md` §2.2) apply to it.
3. **The wire annex's band ladder is in file units.** A clipspan certificate
   that could state a band in millimetres would let the annex report a
   physical tolerance instead of a declared one.
4. **`BandReport` is not a chain row.** Every report is digest-bound to the
   bytes it judged, but reports are not yet appended to a
   `honest_core::Chain`. L5 and any fleet telemetry would want that.
5. **A real edit corpus is still missing.** The campaign is synthetic and the
   corpus leg is four files under one declared edit. A licensed set of real
   edit pairs — before and after — would let T2's original "≥200 clips" leg be
   run as written.

## 10. Packaging patch 0.1.1

The crate was root-gated and published as **0.1.0** on crates.io. Published
0.1.0 declared `MIT OR Apache-2.0` and shipped no crate license text. This
packaging patch is **0.1.1**: it ships `LICENSE-MIT` and `LICENSE-APACHE`
(Copyright (c) 2026 Casey DiGennaro / SuperInstance) and leaves the
manifest license field unchanged. The README already carried a `## Licence`
section. No behavior changed. Published 0.1.0 measured **35/35** tests on
stable and on MSRV 1.70; this patch must match that count.
