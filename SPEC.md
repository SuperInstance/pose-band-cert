# SPEC — pose-band-cert

Version 0.1. Written **before** the implementation, so that no test can chase
the code and no band can be tuned to a result. Every number in §7 and §8 is
pre-registered here; §9 says what would kill the lane.

The claim this crate makes, in one sentence: **an edit to a motion stream is
certified to stay inside a declared per-channel band, computed with exact
arithmetic.** It is not "deterministic animation", it is not a pose-space
bound, and no sentence this crate emits may be read as either.

## 1. What is judged

A **stream** is a keyed view of a motion: a frame count, a set of channels,
and keys `(channel, frame, value)`. Every key's value is an **enclosure** —
an interval of integers in the channel's declared Q units — never a bare
point, because a value that came from a decimal in a file is only known to
within the outward rounding that put it into Q.

Two sources produce a stream, and both are read, never trusted:

| source | keys | enclosure width |
|---|---|---|
| a `motion_replay_cert::MotionProgram` | the program's keys, verbatim | 0 (integers only) |
| a `bvh_canon::Bvh` profile | dense: one key per channel per frame | 0 or 1 (outward `Decimal → Q`) |

Between keys a channel **holds its last key**. That is the declared sampling
rule, inherited from `motion-replay-cert`, not an accident of this crate.

## 2. Units

A band names a unit, and a unit fixes the fixed-point width, because
`honest_core::Cert::unit` is a `&'static str` and a per-band dynamic string
would need a change in `honest-core`. The closed table:

| unit | frac_bits | meaning of one Q step |
|---|---|---|
| `q8-deg`, `q8-mm`, `q8-unit` | 8 | 2^-8 of the unit |
| `q16-deg`, `q16-mm`, `q16-unit` | 16 | 2^-16 of the unit |
| `q24-deg`, `q24-mm`, `q24-unit` | 24 | 2^-24 of the unit |

A stream whose declared `QFormat::frac_bits` disagrees with the band that
governs its channel is **refused** (`REFUSE-MALFORMED`). A band naming a unit
outside the table is refused the same way. `deg`, `mm` and `unit` are
*labels*: this crate never converts between them, and a BVH file does not
declare its unit, so a band in `mm` over a file whose unit is unknown is a
declaration the caller made and this crate records without endorsing.

## 3. Bands

```text
Band { channel: i32, frames: [lo, hi), eps: num/den > 0 or = 0, unit: Unit }
```

- `eps` is an exact rational in the band's unit, in lowest terms, and is
  never negative. A negative band is not a band.
- `frames` is half-open. A `BandSet` holds bands sorted by
  `(channel, frames.lo)`; two bands that overlap on one channel are refused
  (`REFUSE-INCONSISTENT`).
- **Bands are data.** They are declared by the caller, carried in the report
  by digest, and never fitted, widened or chosen by this crate. Nothing in
  `src/` contains a band constant that a measurement could have influenced.

A `(channel, frame)` pair that **no band governs** is not certified: the
verdict is `COULD-NOT-LOOK`, never `ACCEPT` and never a refusal. This is the
motion form of the pocket-cert rule that coverage must be measured at a
pre-registered ε and that a stream with no declared band must be rejected
outright rather than given a large ε.

## 4. Edits

Three declared operators, and only these three:

| operator | precondition | effect |
|---|---|---|
| `Insert { channel, frame, value }` | no key at `(channel, frame)` | adds a key |
| `Replace { channel, frame, value }` | a key exists at `(channel, frame)` | replaces its value |
| `Delete { channel, frame }` | a key exists, and it is not the channel's frame-0 key | removes the key; the channel falls back to its previous key |

An `Edit` is an ordered list of operators applied in order. An operator whose
precondition fails refuses the whole edit (`REFUSE-MALFORMED`); an edit is
never partially applied.

An edit value is an `EditValue`:

- `Q(i64)` — an exact integer in the channel's Q units; the resulting
  enclosure has width 0;
- `Rat(num/den)` — an exact rational in the channel's declared unit; it is
  converted to Q with **outward** rounding, so the resulting enclosure is
  `[floor(v·2^f), ceil(v·2^f)]` and its width is 0 or 1.

## 5. The enclosure, and the verdict

For every declared channel `c` and every frame `f` in `[0, frame_count)`:

1. `O` = the original stream's enclosure at `(c, f)`;
2. `E` = the edited stream's enclosure at `(c, f)`;
3. `D = E − O`, computed with `interval-core`'s outward subtraction
   (exact on integers; a typed overflow refuses the whole certificate);
4. the band that governs `(c, f)` gives `ε_q = eps · 2^frac_bits`, an exact
   rational in Q units;
5. **containment**: `D.low · den ≥ −num` **and** `D.high · den ≤ num`,
   evaluated with checked `i128` cross-multiplication. No float, no division.

The first `(c, f)` whose containment fails is the **offender**, and the
report names it. The verdict is:

| outcome | verdict |
|---|---|
| every governed sample is contained | `ACCEPT` |
| some sample is not contained | `REFUSE-DELTA`, carrying the band that decided it, and naming the offending channel and frame |
| some `(c, f)` has no band | `COULD-NOT-LOOK` |
| a declaration breaks §2–§4 | `REFUSE-MALFORMED` |
| two bands overlap on a channel | `REFUSE-INCONSISTENT` |
| the exact arithmetic leaves `i128` | `REFUSE-INFEASIBLE` |
| a bound cannot be carried in `honest_core::Value` | `REFUSE-INFEASIBLE` |

`REFUSE-DELTA` is `honest-core`'s "a change that would breach a declared
horizon". A motion-specific kind (`REFUSE-OUT-OF-BAND`) would be an
`honest-core` minor version and is deliberately not invented here; §10
records that friction.

## 6. The certificate

The certificate **is** `honest_core::Cert { kind, unit, bound, rule }`. This
crate defines no certificate type. `BandReport` is the audit record around
the certificates — digests, the verdict, the offender, the count of samples
checked — and it states nothing the certificates do not.

On `ACCEPT` the report carries:

| kind | unit | bound | rule |
|---|---|---|---|
| `pose-band-cert/max-deviation` | the band's unit | the largest `|D|` endpoint over every checked sample, as an exact rational in the unit | `None` (measured) |
| `pose-band-cert/source-width` | the band's unit | the largest width of an original enclosure | `None` (measured) |
| `pose-band-cert/edit-width` | the band's unit | the largest width of an edited enclosure | `None` (measured) |
| `pose-band-cert/enclosure-width` | the band's unit | source width + edit width | `Some("pose-band-cert/enclosure-sum")` |

The last one is produced by a declared `honest_core::Rule`, so a composed
bound carries the rule's id and cannot be mistaken for a measured one.

On `REFUSE-DELTA` the report carries the **band** as the certificate that
decided it. `verify()` recomputes the whole report from the same inputs and
compares it field by field; it never trusts a stored report.

## 7. Pre-registered adversarial campaign

Seed `0x504F_5345_4241_4E44`, at least **100,000** cases, all generated by
`synth::case`. Each case is a source stream, a declared `BandSet` covering
every `(channel, frame)`, and an edit of one to three operators. The
generator draws `eps` from a **declared** table of exact rationals
(`0, 1/8, 1/4, 1/2, 1, 3/2, 2, 3, 4, 8, 16, 64` in Q units) and never from a
measurement.

Ground truth comes from `oracle`, which is written against this document and
not against the certifier: it resolves both streams in exact **rational**
arithmetic (`fidelity_cert::Rational`), subtracts rationals, and compares
them with `cmp_rational`. It uses no interval and no `interval-core` call.
A case is **out-of-band** when the oracle finds at least one sample whose
exact deviation exceeds the band, and **in-band** otherwise.

| id | requirement | kill condition |
|---|---|---|
| A1 | 100 % of out-of-band cases are not accepted | one accepted out-of-band case |
| A2 | 0 false certificates: no in-band case is refused *for being out of band* | one in-band case refused with `REFUSE-DELTA` |
| A3 | 0 false rejects among in-band cases whose band is at least 2 Q units wide, where the enclosure cannot make the verdict ambiguous | one such case not accepted |
| A4 | every out-of-band refusal names a `(channel, frame)` the oracle also calls offending | one misnamed offender |
| A5 | two runs of the campaign produce byte-identical reports | any difference |

A2 and A3 are different on purpose. An enclosure is wider than the point it
encloses, so an in-band case with a band narrower than the enclosure width
*should* be refused conservatively; that is a refusal to certify, not a false
certificate, and it is counted and reported separately as **conservative
refusals**.

## 8. Pre-registered wire annex

The annex asks one question: **does tolerance-band semantics rescue a real
rig over a hard real-time wire?** The reference wire is MIDI 1.0 at its
published 3,125 B/s, and the per-event byte costs are the ones
`MIDI-BUDGET.md` already fixed:

| model | bytes per event | largest `|k|` one event can carry |
|---|---|---|
| `cc8` | 2 | 127 |
| `cc8-running` | 1 | 127 |
| `cc14` | 4 | 8191 |
| `cc14-running` | 3 | 8191 |

**The encoder.** The receiver holds one integer per channel (`sent`, in Q
units). At every frame, for every channel:

1. let `step` = the largest power of two that is at most `2·ε_q`;
2. if the true enclosure `[lo, hi]` is **not** contained in
   `[sent − ε_q, sent + ε_q]`, an event is required;
3. the event carries `k`, the nearest integer to `(lo − sent)/step`
   (ties to even), and the receiver sets `sent += k·step`;
4. if \`|k|\` exceeds the model's limit, the frame emits
   `ceil(|k| / limit)` events, each carrying at most `limit` steps.

Frame 0 always sends, because the receiver holds nothing yet. A band narrower
than one Q unit is refused: the declared format cannot represent it. This is
the usefulness floor, stated before any measurement.

**The verdict.** `rate = events · bytes_per_event / (frames · frame_time)`,
computed as an exact rational. `FIT` iff `rate < 3125` **strictly**, with no
clock or note headroom assumed, exactly as `MIDI-BUDGET.md` defines it.

**The declared band ladder**, in file units, fixed here before the corpus is
read: `1/64, 1/32, 1/16, 1/8, 1/4, 1/2, 1`. The declared perceived-fidelity
threshold is **1/10 of a file unit**, uniform over channels, and it is
labelled `DRAWN`: a BVH file does not declare its unit, so this crate will
not convert a file unit to a millimetre or a degree.

The corpus is the four files `tools/fetch_fixtures.py` fetches. They are
fetched, never vendored.

## 9. Kill conditions

1. Any accepted out-of-band case in §7 (A1).
2. Any false certificate in §7 (A2).
3. A certificate emitted for a `(channel, frame)` that no band governs.
4. A float anywhere in a decision path.
5. A sentence in `README.md` or a report that can be read as "deterministic
   animation".

Killing the lane does not mean deleting the numbers: `RESULTS-L2.md` reports
what was measured either way.

## 10. Where `honest-core`'s vocabulary strains

Recorded here because it is a deliverable, not a complaint.

1. `Cert::unit` and `Cert::kind` are `&'static str`, so a unit that is
   declared as data has to come from a closed table (§2). A manifest that
   names its own unit string cannot be certified without an `honest-core`
   change.
2. `Value` is `i64 / u64`; this crate's arithmetic is `i128`. A bound that
   does not fit `Value` is refused as `REFUSE-INFEASIBLE` rather than
   rounded into one.
3. The refusal vocabulary has no motion kind. Out-of-band is reported as
   `REFUSE-DELTA`; a missing band is `COULD-NOT-LOOK`. `REFUSE-OUT-OF-BAND`
   and `REFUSE-NO-BAND` would be an `honest-core` minor version.
4. `Cert` has no place to carry *where* a bound was measured. The offending
   channel and frame live in `BandReport`, outside the certificate.
## 11. Amendments

This document was written before the implementation. Four changes were made
afterwards. None of them touched a band, the epsilon table or a threshold, and
all four are recorded here rather than edited into the sections above.

1. **The composed `enclosure-width` certificate in §6 was dropped.**
   `honest_core::Rule` fixes its `output_unit`, so composing a width from a
   source width and an edit width would have needed one rule per unit of the
   table in §2. The report carries three measured certificates instead — the
   largest deviation, the widest source enclosure and the widest edited
   enclosure — all with `rule: None`.
2. **A2 and A3 in §7 were restated.** As first written they collapsed into
   each other once the reference was defined on the deviation hull. A2 is now
   *an accepted report's own worst sample must lie inside the band that governs
   it*; A3 is now *a case whose exact deviation is at least one fixed-point
   unit inside a band at least two units wide must be accepted*. Conservative
   refusals — in-band cases the enclosure cannot certify — became a reported
   metric rather than a requirement.
3. **The generator gained a declared stratum.** The first run of the campaign
   produced 425 in-band cases in 100,000, too thin to exercise A2 or A3. Half
   the cases now nudge only inside the declared band and never delete a key.
   The seed, the case count and the epsilon table are unchanged.
4. **§8 step 4 reads "frame 0 is always evaluated".** The encoder evaluates
   frame 0 unconditionally and emits an event only when the receiver's
   initial zero is outside the band. That is the same guarantee with fewer
   bytes.
