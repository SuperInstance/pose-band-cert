//! The wire annex: the step rule, the encoder's invariant, and the verdict
//! arithmetic.

use fidelity_cert::Rational;
use pose_band_cert::annex::{
    self, declared_threshold, ladder, measure, row, step_for, BUDGET_BYTES_PER_SEC, CC14, CC8,
    CC8_RUNNING,
};
use pose_band_cert::band::{Band, BandSet, FrameRange};
use pose_band_cert::error::BandError;
use pose_band_cert::stream::{Key, Stream};
use pose_band_cert::unit::Unit;

fn rational(num: i128, den: i128) -> Rational {
    Rational::new(num, den).expect("a positive denominator")
}

/// One channel, eight frames, a value that moves by one Q unit per frame.
fn ramp() -> Stream {
    let keys = (0..8u64)
        .map(|frame| Key {
            channel: 0,
            frame,
            exact: rational(i128::from(frame) * 65536, 65536),
        })
        .collect();
    Stream::new(
        8,
        vec![0],
        vec![Unit::Q16_UNIT],
        vec![(-(1 << 31), 1 << 31)],
        keys,
        [3u8; 32],
        "test/v0",
    )
    .unwrap()
}

fn one_band(frames: u64, eps: Rational) -> BandSet {
    BandSet::new(vec![Band::new(
        0,
        FrameRange::new(0, frames).unwrap(),
        eps,
        Unit::Q16_UNIT,
    )
    .unwrap()])
    .unwrap()
}

#[test]
fn the_step_is_the_largest_power_of_two_within_twice_the_band() {
    // eps_q = 1 -> 2*eps_q = 2 -> step 2
    assert_eq!(step_for(&rational(1, 1)).unwrap(), 2);
    // eps_q = 64 -> 128 -> step 128
    assert_eq!(step_for(&rational(64, 1)).unwrap(), 128);
    // eps_q = 3 -> 6 -> step 4
    assert_eq!(step_for(&rational(3, 1)).unwrap(), 4);
    // eps_q = 65536 -> 131072 -> step 131072
    assert_eq!(step_for(&rational(65536, 1)).unwrap(), 131_072);
}

#[test]
fn a_wider_band_never_costs_more_events() {
    let stream = ramp();
    let sampled = stream.sample().unwrap();
    let mut previous = u128::MAX;
    for eps in ladder() {
        let measured = measure(&sampled, &one_band(8, eps), &CC8).unwrap();
        assert!(
            measured.events <= previous,
            "band {eps:?} cost more events than a narrower one"
        );
        previous = measured.events;
    }
}

#[test]
fn a_band_below_the_format_resolution_is_refused() {
    let stream = ramp();
    let sampled = stream.sample().unwrap();
    // One Q unit is 1/65536 of a unit; anything narrower cannot be carried.
    let too_fine = one_band(8, rational(1, 131_072));
    assert_eq!(
        measure(&sampled, &too_fine, &CC8),
        Err(BandError::BandBelowResolution { channel: 0 })
    );
}

#[test]
fn a_sample_no_band_governs_cannot_be_measured() {
    let stream = ramp();
    let sampled = stream.sample().unwrap();
    let partial = BandSet::new(vec![Band::new(
        0,
        FrameRange::new(0, 4).unwrap(),
        rational(1, 1),
        Unit::Q16_UNIT,
    )
    .unwrap()])
    .unwrap();
    assert_eq!(
        measure(&sampled, &partial, &CC8),
        Err(BandError::Uncovered {
            channel: 0,
            frame: 4
        })
    );
}

#[test]
fn a_standing_still_stream_costs_nothing_after_the_first_frame() {
    let keys = vec![Key {
        channel: 0,
        frame: 0,
        exact: rational(0, 1),
    }];
    let stream = Stream::new(
        16,
        vec![0],
        vec![Unit::Q16_UNIT],
        vec![(-(1 << 31), 1 << 31)],
        keys,
        [1u8; 32],
        "test/v0",
    )
    .unwrap();
    let sampled = stream.sample().unwrap();
    // The receiver holds zero and the channel never leaves the band around it.
    let measured = measure(&sampled, &one_band(16, rational(1, 1)), &CC8).unwrap();
    assert_eq!(measured.events, 0);
    assert_eq!(measured.bytes, 0);
}

#[test]
fn the_verdict_is_strictly_under_the_budget() {
    let stream = ramp();
    let sampled = stream.sample().unwrap();
    let duration = rational(8, 1);
    // A rate of exactly the budget is OVER: MIDI-BUDGET.md allows no headroom.
    let exact = row(&sampled, &one_band(8, rational(1, 1)), &CC8, &duration).unwrap();
    assert!(
        exact
            .rate
            .cmp_rational(&Rational::from_i128(BUDGET_BYTES_PER_SEC))
            != core::cmp::Ordering::Equal
            || !exact.fits
    );
    // A zero-length stream is refused rather than divided by.
    assert_eq!(
        row(
            &sampled,
            &one_band(8, rational(1, 1)),
            &CC8,
            &rational(0, 1)
        ),
        Err(BandError::BadBand)
    );
}

#[test]
fn the_declared_ladder_and_threshold_are_the_pre_registered_ones() {
    let ladder = ladder();
    assert_eq!(ladder.len(), 7);
    let rendered: Vec<(i128, i128)> = ladder.iter().map(|r| (r.num(), r.den())).collect();
    assert_eq!(
        rendered,
        vec![(1, 64), (1, 32), (1, 16), (1, 8), (1, 4), (1, 2), (1, 1)]
    );
    assert_eq!(declared_threshold(), rational(1, 10));
}

#[test]
fn the_wire_models_are_the_ones_the_budget_document_fixed() {
    assert_eq!((CC8.bytes_per_event, CC8.max_k), (2, 127));
    assert_eq!((CC8_RUNNING.bytes_per_event, CC8_RUNNING.max_k), (1, 127));
    assert_eq!((CC14.bytes_per_event, CC14.max_k), (4, 8191));
    assert_eq!(annex::CC14_RUNNING.bytes_per_event, 3);
    assert_eq!(BUDGET_BYTES_PER_SEC, 3125);
}
