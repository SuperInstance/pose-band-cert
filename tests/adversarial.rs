//! The pre-registered adversarial campaign, and its requirements.
//!
//! The counts are results. A requirement that fails is a finding, not
//! something to repair by re-tuning a band.

use pose_band_cert::campaign;
use pose_band_cert::synth;

#[test]
fn the_preregistered_campaign_holds_every_requirement() {
    let counts = campaign::preregistered();
    assert_eq!(counts.cases, synth::CASES);
    assert!(
        counts.cases >= 100_000,
        "the campaign must be at least 10^5 cases"
    );
    assert_eq!(
        counts.malformed, 0,
        "the generator produces valid edits by construction"
    );
    assert_eq!(counts.uncovered, 0, "the generator governs every sample");
    assert_eq!(
        counts.inconclusive, 0,
        "this crate has no inconclusive path"
    );
    assert!(counts.violators > 0, "the campaign must exercise violators");
    assert!(
        counts.in_band > 0,
        "the campaign must exercise in-band cases"
    );
    assert_eq!(
        counts.accepted_violators, 0,
        "A1: an out-of-band case was certified"
    );
    assert_eq!(
        counts.worst_not_contained, 0,
        "A2: a certificate claimed more than its own band allows"
    );
    assert_eq!(
        counts.margin_not_accepted, 0,
        "A3: a case with a declared margin was refused"
    );
    assert_eq!(
        counts.offenders_misnamed, 0,
        "A4: a refusal named a sample the reference does not call offending"
    );
    assert_eq!(
        counts.refusals_without_offender, 0,
        "A4: a refusal named no offender"
    );
    assert!(counts.clean());
}

#[test]
fn the_campaign_is_deterministic() {
    let first = campaign::run(synth::SEED, 2_000);
    let second = campaign::run(synth::SEED, 2_000);
    assert_eq!(first, second, "A5: two runs of the same seed disagree");
    assert_eq!(
        first.document(synth::SEED, 2_000),
        second.document(synth::SEED, 2_000)
    );
}

#[test]
fn a_different_seed_gives_a_different_campaign() {
    let house = campaign::run(synth::SEED, 500);
    let other = campaign::run(synth::SEED ^ 1, 500);
    assert_ne!(house, other, "the seed is not part of the contract");
}

#[test]
fn the_conservative_refusals_are_counted_not_hidden() {
    let counts = campaign::preregistered();
    // An enclosure is wider than the value it encloses, so a case whose exact
    // deviation is inside the band can still be refused. That is a refusal to
    // certify, not a false certificate, and the campaign counts it.
    assert_eq!(
        counts.conservative_refusals + counts.accepted,
        counts.in_band,
        "every in-band case is either accepted or conservatively refused"
    );
}
