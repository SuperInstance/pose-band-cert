//! Declarations, operators and verdicts.

use fidelity_cert::Rational;
use pose_band_cert::band::{Band, BandSet, FrameRange};
use pose_band_cert::certify::{certify, verify};
use pose_band_cert::edit::{apply, Edit, EditOp, EditValue};
use pose_band_cert::error::BandError;
use pose_band_cert::stream::{enclosure, Key, Stream};
use pose_band_cert::synth;
use pose_band_cert::unit::Unit;

fn rational(num: i128, den: i128) -> Rational {
    Rational::new(num, den).expect("a positive denominator")
}

/// A two-channel, four-frame stream with one key per channel at frame 0 and
/// one more at frame 2.
fn stream() -> Stream {
    // Sorted by (frame, channel), as every stream's keys are.
    let keys = vec![
        Key {
            channel: 0,
            frame: 0,
            exact: rational(0, 1),
        },
        Key {
            channel: 1,
            frame: 0,
            exact: rational(-1, 2),
        },
        Key {
            channel: 0,
            frame: 2,
            exact: rational(1, 1),
        },
        Key {
            channel: 1,
            frame: 2,
            exact: rational(0, 1),
        },
    ];
    Stream::new(
        4,
        vec![0, 1],
        vec![Unit::Q16_UNIT, Unit::Q16_UNIT],
        vec![(-(1 << 31), 1 << 31), (-(1 << 31), 1 << 31)],
        keys,
        [7u8; 32],
        "test/v0",
    )
    .expect("a valid stream")
}

fn bands(eps: Rational) -> BandSet {
    BandSet::new(vec![
        Band::new(0, FrameRange::new(0, 4).unwrap(), eps, Unit::Q16_UNIT).unwrap(),
        Band::new(1, FrameRange::new(0, 4).unwrap(), eps, Unit::Q16_UNIT).unwrap(),
    ])
    .unwrap()
}

#[test]
fn the_unit_table_round_trips() {
    for unit in Unit::ALL {
        assert_eq!(Unit::from_name(unit.name()), Some(unit));
        assert!(unit.index() < Unit::ALL.len());
    }
    assert_eq!(Unit::from_name("q16-furlong"), None);
    assert_eq!(Unit::Q16_DEG.frac_bits(), 16);
    assert_eq!(Unit::Q24_MM.frac_bits(), 24);
}

#[test]
fn a_band_refuses_a_negative_epsilon_and_an_empty_range() {
    let range = FrameRange::new(0, 4).unwrap();
    assert!(Band::new(0, range, rational(-1, 2), Unit::Q16_UNIT).is_err());
    assert!(FrameRange::new(2, 2).is_err());
    assert!(FrameRange::new(3, 1).is_err());
}

#[test]
fn two_bands_may_not_claim_the_same_sample() {
    let a = Band::new(
        0,
        FrameRange::new(0, 4).unwrap(),
        rational(1, 1),
        Unit::Q16_UNIT,
    )
    .unwrap();
    let b = Band::new(
        0,
        FrameRange::new(2, 6).unwrap(),
        rational(1, 1),
        Unit::Q16_UNIT,
    )
    .unwrap();
    assert_eq!(
        BandSet::new(vec![a, b]),
        Err(BandError::OverlappingBands { channel: 0 })
    );
    let c = Band::new(
        0,
        FrameRange::new(4, 6).unwrap(),
        rational(1, 1),
        Unit::Q16_UNIT,
    )
    .unwrap();
    assert!(BandSet::new(vec![a, c]).is_ok());
}

#[test]
fn a_band_set_must_be_sorted() {
    let a = Band::new(
        1,
        FrameRange::new(0, 4).unwrap(),
        rational(1, 1),
        Unit::Q16_UNIT,
    )
    .unwrap();
    let b = Band::new(
        0,
        FrameRange::new(0, 4).unwrap(),
        rational(1, 1),
        Unit::Q16_UNIT,
    )
    .unwrap();
    assert_eq!(BandSet::new(vec![a, b]), Err(BandError::UnsortedBands));
}

#[test]
fn a_sample_no_band_governs_is_never_certified() {
    let source = stream();
    let edit = Edit::new(vec![]);
    let partial = BandSet::new(vec![Band::new(
        0,
        FrameRange::new(0, 4).unwrap(),
        rational(1, 1),
        Unit::Q16_UNIT,
    )
    .unwrap()])
    .unwrap();
    let report = certify(&source, &edit, &partial).unwrap();
    assert_eq!(report.verdict.code(), "COULD-NOT-LOOK");
    assert_eq!(report.uncovered, Some((1, 0)));
    assert!(report.certs.is_empty());
    assert_eq!(report.checked, 0);
}

#[test]
fn an_identity_edit_is_accepted_inside_any_band() {
    let source = stream();
    let report = certify(&source, &Edit::new(vec![]), &bands(rational(0, 1))).unwrap();
    assert_eq!(report.verdict.code(), "ACCEPT");
    assert_eq!(report.checked, 8);
    assert!(report.offender.is_none());
    let worst = report.worst.expect("a worst sample");
    assert_eq!((worst.low, worst.high), (0, 0));
}

#[test]
fn an_out_of_band_edit_names_the_offending_channel_and_frame() {
    let source = stream();
    let edit = Edit::new(vec![EditOp::Replace {
        channel: 1,
        frame: 2,
        value: EditValue::Q(1 << 20),
    }]);
    let report = certify(&source, &edit, &bands(rational(1, 1024))).unwrap();
    assert_eq!(report.verdict.code(), "REFUSE-DELTA");
    let offender = report.offender.expect("an offender");
    assert_eq!((offender.channel, offender.frame), (1, 2));
    assert_eq!(offender.unit, Unit::Q16_UNIT);
    // The refusal carries the band that decided it.
    match report.verdict {
        honest_core::Verdict::Refuse { cert, .. } => {
            let cert = cert.expect("the deciding band");
            assert_eq!(cert.kind, "pose-band-cert/band");
            assert_eq!(cert.unit, "q16-unit");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn the_operators_refuse_what_they_must() {
    let source = stream();
    let insert_on_a_key = Edit::new(vec![EditOp::Insert {
        channel: 0,
        frame: 0,
        value: EditValue::Q(0),
    }]);
    assert_eq!(
        apply(&source, &insert_on_a_key),
        Err(BandError::KeyExists {
            channel: 0,
            frame: 0
        })
    );

    let replace_without_a_key = Edit::new(vec![EditOp::Replace {
        channel: 0,
        frame: 1,
        value: EditValue::Q(0),
    }]);
    assert_eq!(
        apply(&source, &replace_without_a_key),
        Err(BandError::NoKey {
            channel: 0,
            frame: 1
        })
    );

    let delete_the_initial_key = Edit::new(vec![EditOp::Delete {
        channel: 0,
        frame: 0,
    }]);
    assert_eq!(
        apply(&source, &delete_the_initial_key),
        Err(BandError::InitialKey { channel: 0 })
    );

    let unknown_channel = Edit::new(vec![EditOp::Delete {
        channel: 9,
        frame: 1,
    }]);
    assert_eq!(
        apply(&source, &unknown_channel),
        Err(BandError::UnknownChannel(9))
    );

    let past_the_end = Edit::new(vec![EditOp::Insert {
        channel: 0,
        frame: 4,
        value: EditValue::Q(0),
    }]);
    assert_eq!(
        apply(&source, &past_the_end),
        Err(BandError::FramePastEnd {
            frame: 4,
            frame_count: 4
        })
    );

    let out_of_range = Edit::new(vec![EditOp::Replace {
        channel: 0,
        frame: 0,
        value: EditValue::Q(i64::MAX),
    }]);
    assert_eq!(
        apply(&source, &out_of_range),
        Err(BandError::ValueOutOfBand { channel: 0 })
    );
}

#[test]
fn an_edit_is_never_partly_applied() {
    let source = stream();
    let edit = Edit::new(vec![
        EditOp::Replace {
            channel: 0,
            frame: 2,
            value: EditValue::Q(4),
        },
        EditOp::Delete {
            channel: 0,
            frame: 0,
        },
    ]);
    assert!(apply(&source, &edit).is_err());
    // The source is untouched: an edit that refuses changes nothing.
    assert_eq!(source.keys().len(), 4);
}

#[test]
fn a_delete_falls_back_to_the_previous_key() {
    let source = stream();
    let edit = Edit::new(vec![EditOp::Delete {
        channel: 0,
        frame: 2,
    }]);
    let edited = apply(&source, &edit).unwrap();
    let before = source.sample().unwrap();
    let after = edited.sample().unwrap();
    // Frames 2 and 3 now hold the frame-0 value, which is 0.
    assert_eq!(after.at(0, 2), before.at(0, 0));
    assert_eq!(after.at(0, 3), before.at(0, 0));
}

#[test]
fn a_unit_must_match_the_width_the_stream_declares() {
    let source = stream();
    let wrong = BandSet::new(vec![Band::new(
        0,
        FrameRange::new(0, 4).unwrap(),
        rational(1, 1),
        Unit::Q8_UNIT,
    )
    .unwrap()])
    .unwrap();
    assert_eq!(
        certify(&source, &Edit::new(vec![]), &wrong),
        Err(BandError::FormatMismatch { channel: 0 })
    );
}

#[test]
fn the_enclosure_is_outward_and_never_rounds_inward() {
    // 1/3 of a unit at Q16 is 21845.33..., so the enclosure is [21845, 21846].
    let value = rational(1, 3);
    let interval = enclosure(&value, 16).unwrap();
    assert_eq!((interval.low, interval.high), (21845, 21846));
    // A value that is exactly representable has width 0.
    let exact = enclosure(&rational(1, 2), 16).unwrap();
    assert_eq!((exact.low, exact.high), (32768, 32768));
}

#[test]
fn a_report_is_recomputable_and_tamper_evident() {
    let source = stream();
    let edit = Edit::new(vec![EditOp::Replace {
        channel: 0,
        frame: 2,
        value: EditValue::Q(1 << 16),
    }]);
    let declared = bands(rational(1, 1));
    let report = certify(&source, &edit, &declared).unwrap();
    assert!(verify(&report, &source, &edit, &declared).unwrap());

    let mut tampered = report.clone();
    tampered.checked += 1;
    assert!(!verify(&tampered, &source, &edit, &declared).unwrap());

    let mut tampered = report.clone();
    tampered.bands_digest[0] ^= 1;
    assert!(!verify(&tampered, &source, &edit, &declared).unwrap());
}

#[test]
fn the_verdict_is_tied_to_the_bytes_it_judged() {
    let source = stream();
    let edit = Edit::new(vec![EditOp::Replace {
        channel: 0,
        frame: 2,
        value: EditValue::Q(1 << 16),
    }]);
    let declared = bands(rational(1, 1));
    let report = certify(&source, &edit, &declared).unwrap();

    let other = Edit::new(vec![EditOp::Replace {
        channel: 0,
        frame: 2,
        value: EditValue::Q(1 << 17),
    }]);
    assert_ne!(report.edit_digest, other.digest());
    assert_ne!(
        report.edited_digest,
        certify(&source, &other, &declared).unwrap().edited_digest
    );
    assert_ne!(report.bands_digest, bands(rational(2, 1)).digest());
}

#[test]
fn two_runs_produce_byte_identical_reports() {
    let case = synth::case(synth::SEED, 7).unwrap();
    let first = certify(&case.source, &case.edit, &case.bands).unwrap();
    let second = certify(&case.source, &case.edit, &case.bands).unwrap();
    assert_eq!(first.to_json().render(), second.to_json().render());
}

#[test]
fn no_report_claims_determinism_or_carries_a_float() {
    for index in 0..200u64 {
        let case = synth::case(synth::SEED, index).unwrap();
        let report = certify(&case.source, &case.edit, &case.bands).unwrap();
        let text = report.to_json().render();
        assert!(
            !text.contains("deterministic"),
            "case {index} claims determinism"
        );
        assert!(!text.contains('.'), "case {index} carries a decimal point");
    }
}
