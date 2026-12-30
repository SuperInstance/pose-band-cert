# pose-band-cert

Tolerance-band certificates for motion and pose edits. An edit to a declared
quantised motion stream is **certified to stay inside a declared per-channel
band**, computed with exact arithmetic.

The claim is *certified agreement within a declared band*. It is not
"deterministic animation", and no report this crate emits says so.

`no_std` + `alloc`, `#![forbid(unsafe_code)]`, MSRV 1.70, no floating point
in any decision path. Depends only on the family's own crates:
`honest-core`, `interval-core`, `fidelity-cert`, `motion-replay-cert` and
`bvh-canon`.

## What it is for

An animation edit — nudge a key, drop a key, overwrite a key — moves the
values a rig will play. How far it may move them is a *tolerance*, and a
tolerance is only worth something if somebody checks it. This crate checks it
exactly, per channel and per frame, and either issues a certificate or names
the channel and the frame that broke the band.

```rust
use pose_band_cert::{certify, Band, BandSet, Edit, EditOp, EditValue, FrameRange, Unit};
use pose_band_cert::synth;
use fidelity_cert::Rational;

let case = synth::case(synth::SEED, 6).unwrap();
let report = certify(&case.source, &case.edit, &case.bands).unwrap();

assert_eq!(report.verdict.code(), "REFUSE-DELTA");
let offender = report.offender.unwrap();
println!("channel {} frame {} left its band", offender.channel, offender.frame);
# let _ = (Band::new(0, FrameRange::new(0, 1).unwrap(), Rational::zero(), Unit::Q16_UNIT).unwrap(),
#           BandSet::new(vec![]).unwrap(),
#           Edit::new(vec![EditOp::Insert { channel: 0, frame: 0, value: EditValue::Q(0) }]));
```

## Band semantics

A **band** is four things and nothing else:

| part | meaning |
|---|---|
| channel | which channel the band governs |
| frame range | `[lo, hi)`, half-open |
| epsilon | an exact rational in the band's unit, never negative |
| unit | one entry of a closed table: `q8-`, `q16-`, `q24-` × `deg`, `mm`, `unit` |

Bands are **data**. They are declared by the caller, carried in every report
by digest, and never fitted, widened or chosen by this crate. Nothing in
`src/` contains a band constant that a measurement could have influenced.

A unit fixes the fixed-point width as well as the name, because
`honest_core::Cert::unit` is a `&'static str`: a certificate that carries
`"q16-unit"` over a stream that declares 12 fraction bits would describe a
quantity nobody wrote down. A stream whose declared width disagrees with the
band that governs its channel is refused.

A **stream** is a keyed view of a motion: channels, a frame count, and keys
`(channel, frame, exact value)`. Every key carries the exact rational value
in the channel's declared unit; the enclosure in fixed-point units is derived
from it by outward rounding. Between keys a channel holds its last key. A
stream is read either from a `motion_replay_cert::MotionProgram` or from a
`bvh_canon::Bvh` profile.

An **edit** is an ordered list of three declared operators — insert a key,
replace a key's value, delete a key — and nothing else. An operator whose
precondition fails refuses the whole edit; an edit is never partly applied.

## The verdict

For every declared channel and every frame, the deviation between the edited
and the original stream is an interval, computed with `interval-core`'s
outward subtraction. Containment in the band is an exact cross-multiplication
against the band's rational epsilon.

| outcome | verdict |
|---|---|
| every governed sample is inside its band | `ACCEPT` |
| a sample is outside | `REFUSE-DELTA`, naming the channel and frame |
| a sample has no band | `COULD-NOT-LOOK` |
| a declaration breaks a rule | `REFUSE-MALFORMED` |
| two bands claim the same sample | `REFUSE-INCONSISTENT` |
| the arithmetic leaves `i128` | `REFUSE-INFEASIBLE` |

A sample that no band governs is never certified, and never given a wide
band instead: `COULD-NOT-LOOK` is neither a pass nor a fail, and it is not
merged with either.

The certificate is `honest_core::Cert { kind, unit, bound, rule }`. This
crate defines no certificate type. `BandReport` is the audit record around
the certificates — digests, the verdict, the offender, the count of samples
checked — and it states nothing the certificates do not. `verify()` recomputes
a report from the same inputs and compares it field by field; it never trusts
a stored one.

## What it refuses

- **Pose space.** A per-channel band on Euler angles is not a bound on where
  a joint ends up, and no rule in this crate relates the two. It certifies
  per-channel deviation only.
- **Retargeting, IK, skinning, contact, physics.** None of them are in scope,
  and none of them are certified.
- **Whether an edit looks good.** A band is a declared tolerance, not a
  judgement.
- **Units it was not told.** A BVH file declares no unit, so a profile reads
  every channel in `q16-unit` and the report says so. This crate will not
  convert a file unit to a millimetre or a degree.
- **A band narrower than its format can carry.** A band below one fixed-point
  unit is refused, not rounded up.
- **A claim about determinism.** Nothing here says two engines will play the
  same motion.

## The wire annex

`annex` answers one question: does tolerance-band semantics rescue a real
rig over a hard real-time wire? It runs a deadband-gated delta encoder over
the same declared bands and measures the achieved rate against MIDI 1.0's
3,125 bytes per second, using the per-event byte costs `MIDI-BUDGET.md`
fixed. `FIT` means strictly under the budget, with no clock or note headroom
assumed.

```sh
python3 tools/fetch_fixtures.py                       # fetch the corpus, never vendored
cargo run --release --bin wire-annex -- fixtures results/wire_annex.json
```

Measured on the two ACCAD captures (69 channels, 7,200 frames, 120 Hz): the
raw stream is 2.6× to 10.6× over budget in every encoding. A declared band of
1/64 of a file unit brings three of the four wire models under the budget on
the busier capture and all four on the calmer one. The full table is in
[RESULTS-L2.md](RESULTS-L2.md).

## Checks

```sh
cargo test
cargo run --release --bin campaign -- results/adversarial.json
cargo run --release --example emit_goldens   # only when a golden must move
```

## Licence

MIT OR Apache-2.0, as the rest of the fleet.
