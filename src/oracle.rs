//! The independent reference the adversarial campaign is judged against.
//!
//! This module is written against `SPEC.md` §4 and §5 and against nothing
//! else. It shares no code with `certify`: it resolves both streams itself,
//! applies the edit operators itself, and compares in **exact rational**
//! arithmetic instead of integer intervals. It is deliberately built in a
//! different shape — a `BTreeMap` of keys and a linear scan over the bands
//! where the certifier walks sorted bands — so that a shared mistake is
//! unlikely.
//!
//! It reports two things, because a certificate is about an enclosure and a
//! violation is about a value:
//!
//! - **point offenders**: samples whose exact deviation leaves the band;
//! - **hull offenders**: samples whose deviation *enclosure* leaves the band.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use fidelity_cert::Rational;

use crate::band::BandSet;
use crate::edit::{Edit, EditOp, EditValue};
use crate::error::BandError;
use crate::stream::Stream;
use crate::unit::Unit;

/// What the reference found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Oracle {
    /// Every `(channel, frame)` whose exact deviation leaves its band.
    pub point_offenders: Vec<(i32, u64)>,
    /// Every `(channel, frame)` whose deviation enclosure leaves its band.
    pub hull_offenders: Vec<(i32, u64)>,
    /// Whether every sample's exact deviation is at least one fixed-point
    /// unit inside its band, and every band is at least two units wide.
    pub all_within_margin: bool,
    /// The largest exact deviation over every sample, in the channel's unit.
    pub max_deviation: Rational,
}

type Keys = BTreeMap<(i32, u64), Rational>;

/// The enclosure of an exact value in fixed-point units, computed here and
/// not borrowed from the certifier.
fn q_hull(value: &Rational, unit: Unit) -> Result<(i128, i128), BandError> {
    let scale = 1_i128
        .checked_shl(u32::from(unit.frac_bits()))
        .ok_or(BandError::Overflow)?;
    let scaled = value.mul_int(scale).map_err(|_| BandError::Overflow)?;
    Ok((scaled.floor(), scaled.ceil()))
}

/// The value a channel holds at a frame: its last key at or before it.
fn held(keys: &Keys, channel: i32, frame: u64) -> Result<Rational, BandError> {
    keys.range((channel, 0)..=(channel, frame))
        .next_back()
        .map(|(_, value)| *value)
        .ok_or(BandError::NoKey { channel, frame })
}

/// The exact value an edit value denotes, in the channel's unit.
fn exact_of(value: &EditValue, unit: Unit) -> Result<Rational, BandError> {
    match value {
        EditValue::Q(q) => {
            let den = 1_i128
                .checked_shl(u32::from(unit.frac_bits()))
                .ok_or(BandError::Overflow)?;
            Rational::new(i128::from(*q), den).map_err(|_| BandError::Overflow)
        }
        EditValue::Rat(r) => Ok(*r),
    }
}

/// Apply an edit's operators to a key map, refusing any operator whose
/// precondition fails.
fn apply_ops(keys: &mut Keys, source: &Stream, edit: &Edit) -> Result<(), BandError> {
    for op in edit.ops() {
        let channel = op.channel();
        let frame = op.frame();
        let unit = source
            .unit_of(channel)
            .ok_or(BandError::UnknownChannel(channel))?;
        if frame >= source.frame_count() {
            return Err(BandError::FramePastEnd {
                frame,
                frame_count: source.frame_count(),
            });
        }
        let at = (channel, frame);
        match op {
            EditOp::Insert { value, .. } => {
                if keys.contains_key(&at) {
                    return Err(BandError::KeyExists { channel, frame });
                }
                keys.insert(at, exact_of(value, unit)?);
            }
            EditOp::Replace { value, .. } => {
                if !keys.contains_key(&at) {
                    return Err(BandError::NoKey { channel, frame });
                }
                keys.insert(at, exact_of(value, unit)?);
            }
            EditOp::Delete { .. } => {
                if !keys.contains_key(&at) {
                    return Err(BandError::NoKey { channel, frame });
                }
                if frame == 0 {
                    return Err(BandError::InitialKey { channel });
                }
                keys.remove(&at);
            }
        }
    }
    Ok(())
}

/// Judge one case: what the exact arithmetic says the edit did.
pub fn judge(source: &Stream, edit: &Edit, bands: &BandSet) -> Result<Oracle, BandError> {
    let mut original: Keys = BTreeMap::new();
    for key in source.keys() {
        original.insert((key.channel, key.frame), key.exact);
    }
    let mut edited = original.clone();
    apply_ops(&mut edited, source, edit)?;

    let mut point_offenders = Vec::new();
    let mut hull_offenders = Vec::new();
    let mut all_within_margin = true;
    let mut max_deviation = Rational::zero();

    for channel in source.channels() {
        let unit = source
            .unit_of(*channel)
            .ok_or(BandError::UnknownChannel(*channel))?;
        for frame in 0..source.frame_count() {
            let band = bands
                .bands()
                .iter()
                .find(|b| b.channel == *channel && b.frames.contains(frame))
                .ok_or(BandError::Uncovered {
                    channel: *channel,
                    frame,
                })?;

            let before = held(&original, *channel, frame)?;
            let after = held(&edited, *channel, frame)?;
            let deviation = after.sub(&before).map_err(|_| BandError::Overflow)?;
            let magnitude = deviation.abs();
            if magnitude.cmp_rational(&max_deviation) == core::cmp::Ordering::Greater {
                max_deviation = magnitude;
            }

            // The point test: does the exact deviation leave the band?
            if magnitude.cmp_rational(&band.eps) == core::cmp::Ordering::Greater {
                point_offenders.push((*channel, frame));
            }

            // The margin test, in fixed-point units.
            let scale = 1_i128
                .checked_shl(u32::from(unit.frac_bits()))
                .ok_or(BandError::Overflow)?;
            let eps_q = band.eps.mul_int(scale).map_err(|_| BandError::Overflow)?;
            let dev_q = deviation.mul_int(scale).map_err(|_| BandError::Overflow)?;
            let margin = eps_q
                .sub(&Rational::one())
                .map_err(|_| BandError::Overflow)?;
            let wide_enough =
                eps_q.cmp_rational(&Rational::from_i128(2)) != core::cmp::Ordering::Less;
            let inside = dev_q.abs().cmp_rational(&margin) != core::cmp::Ordering::Greater;
            if !(wide_enough && inside) {
                all_within_margin = false;
            }

            // The hull test: does the enclosure leave the band?
            let (before_lo, before_hi) = q_hull(&before, unit)?;
            let (after_lo, after_hi) = q_hull(&after, unit)?;
            let hull_low = Rational::from_i128(after_lo - before_hi);
            let hull_high = Rational::from_i128(after_hi - before_lo);
            let neg_eps = eps_q.neg();
            let contained = hull_low.cmp_rational(&neg_eps) != core::cmp::Ordering::Less
                && hull_high.cmp_rational(&eps_q) != core::cmp::Ordering::Greater;
            if !contained {
                hull_offenders.push((*channel, frame));
            }
        }
    }

    Ok(Oracle {
        point_offenders,
        hull_offenders,
        all_within_margin,
        max_deviation,
    })
}
