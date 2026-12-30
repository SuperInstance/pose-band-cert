//! The wire annex: deadband-gated delta encoding over the declared bands,
//! measured against MIDI 1.0's 3,125 bytes per second.
//!
//! The encoder sends an event only when the receiver's held value can no
//! longer be within the declared band of the true value. The band is the
//! same declared band a certificate is issued against, so the wire question
//! and the certificate question are the same question asked twice: what does
//! a tolerance buy?
//!
//! The byte costs are the ones `MIDI-BUDGET.md` fixed, and the verdict rule
//! is that document's: `FIT` only when the rate is strictly under 3,125
//! bytes per second, with no clock or note headroom assumed.

use alloc::vec::Vec;
use fidelity_cert::Rational;

use crate::band::BandSet;
use crate::certify::coverage_gap;
use crate::error::BandError;
use crate::stream::Sampled;

/// MIDI 1.0's serial budget: 31,250 bits per second, 10 bits per byte.
pub const BUDGET_BYTES_PER_SEC: i128 = 3125;

/// One wire model: what an event costs and how much it can carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WireModel {
    /// The model's name, as `MIDI-BUDGET.md` names it.
    pub name: &'static str,
    /// What one event costs on the wire.
    pub bytes_per_event: u32,
    /// The largest `|k|` one event can carry, in steps.
    pub max_k: i128,
}

/// 8-bit controller, status byte per event.
pub const CC8: WireModel = WireModel {
    name: "cc8",
    bytes_per_event: 2,
    max_k: 127,
};
/// 8-bit controller, running status.
pub const CC8_RUNNING: WireModel = WireModel {
    name: "cc8-running",
    bytes_per_event: 1,
    max_k: 127,
};
/// 14-bit controller, status byte per event.
pub const CC14: WireModel = WireModel {
    name: "cc14",
    bytes_per_event: 4,
    max_k: 8191,
};
/// 14-bit controller, running status.
pub const CC14_RUNNING: WireModel = WireModel {
    name: "cc14-running",
    bytes_per_event: 3,
    max_k: 8191,
};

/// Every wire model, in the order `MIDI-BUDGET.md` tabulates them.
pub const MODELS: [WireModel; 4] = [CC8, CC8_RUNNING, CC14, CC14_RUNNING];

/// What one run of the encoder over one stream produced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Measurement {
    /// The wire model that was measured.
    pub model: &'static str,
    /// How many events the encoder emitted.
    pub events: u128,
    /// How many bytes those events cost.
    pub bytes: u128,
    /// How many frames were walked.
    pub frames: u64,
    /// How many channels were walked.
    pub channels: u64,
}

/// One measured row: a model, a band, a rate and a verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnnexRow {
    /// The wire model.
    pub model: &'static str,
    /// The declared band, in the channel's unit, that was measured.
    pub band: Rational,
    /// How many events the encoder emitted.
    pub events: u128,
    /// How many bytes those events cost.
    pub bytes: u128,
    /// The achieved rate in bytes per second, exact.
    pub rate: Rational,
    /// Whether the rate is strictly under the budget.
    pub fits: bool,
}

/// The largest power of two that is at most `2 * eps_q`.
///
/// The step is the wire's grid: a correction rounded to it lands at most
/// `step / 2` away from the value it corrects, and `step / 2 <= eps_q`, so
/// the receiver is inside the band after every event.
pub fn step_for(eps_q: &Rational) -> Result<i128, BandError> {
    let twice = eps_q.mul_int(2).map_err(|_| BandError::Overflow)?;
    let mut exponent = 0u32;
    loop {
        let next = exponent + 1;
        if next > 120 {
            return Err(BandError::Overflow);
        }
        let candidate = 1_i128.checked_shl(next).ok_or(BandError::Overflow)?;
        let candidate = Rational::from_i128(candidate);
        if candidate.cmp_rational(&twice) == core::cmp::Ordering::Greater {
            break;
        }
        exponent = next;
    }
    1_i128.checked_shl(exponent).ok_or(BandError::Overflow)
}

/// The nearest integer to `num / step`, ties to even.
fn nearest(num: i128, step: i128) -> Result<i128, BandError> {
    let quotient = num.div_euclid(step);
    let remainder = num.rem_euclid(step);
    let twice = remainder.checked_mul(2).ok_or(BandError::Overflow)?;
    if twice < step {
        Ok(quotient)
    } else if twice > step {
        quotient.checked_add(1).ok_or(BandError::Overflow)
    } else if quotient % 2 == 0 {
        Ok(quotient)
    } else {
        quotient.checked_add(1).ok_or(BandError::Overflow)
    }
}

/// Whether the receiver's held value is within `eps` of every value in
/// `[lo, hi]`: `(sent - lo) * den >= -num` and `(hi - sent) * den >= -num`.
fn within(sent: i128, lo: i128, hi: i128, eps: &Rational) -> Result<bool, BandError> {
    let num = eps.num();
    let den = eps.den();
    let neg_num = num.checked_neg().ok_or(BandError::Overflow)?;
    let below = sent
        .checked_sub(lo)
        .ok_or(BandError::Overflow)?
        .checked_mul(den)
        .ok_or(BandError::Overflow)?;
    let above = hi
        .checked_sub(sent)
        .ok_or(BandError::Overflow)?
        .checked_mul(den)
        .ok_or(BandError::Overflow)?;
    Ok(below >= neg_num && above >= neg_num)
}

/// Run the deadband encoder over a resolved stream and count its events.
///
/// Every `(channel, frame)` must be governed by a band; one that is not is
/// `REFUSE-UNCERTIFIED-CLAIM`, because a wire rate measured against no band
/// is not a measurement.
pub fn measure(
    sampled: &Sampled,
    bands: &BandSet,
    model: &WireModel,
) -> Result<Measurement, BandError> {
    if let Some((channel, frame)) = coverage_gap(sampled, bands) {
        return Err(BandError::Uncovered { channel, frame });
    }
    let mut events: u128 = 0;
    for (index, channel) in sampled.channels.iter().enumerate() {
        let mut sent: i128 = 0;
        let mut first = true;
        for frame in 0..sampled.frame_count {
            let band = bands.lookup(*channel, frame).ok_or(BandError::Uncovered {
                channel: *channel,
                frame,
            })?;
            let eps_q = band.eps_q()?;
            if eps_q.num() < eps_q.den() {
                return Err(BandError::BandBelowResolution { channel: *channel });
            }
            let step = step_for(&eps_q)?;
            let enclosure = sampled.values[index][frame as usize];
            if first || !within(sent, enclosure.low, enclosure.high, &eps_q)? {
                first = false;
                let delta = enclosure.low.checked_sub(sent).ok_or(BandError::Overflow)?;
                let k = nearest(delta, step)?;
                let magnitude = k.checked_abs().ok_or(BandError::Overflow)?;
                let per_event = if magnitude == 0 {
                    0
                } else {
                    (magnitude + model.max_k - 1) / model.max_k
                };
                events = events
                    .checked_add(per_event as u128)
                    .ok_or(BandError::Overflow)?;
                sent = sent
                    .checked_add(k.checked_mul(step).ok_or(BandError::Overflow)?)
                    .ok_or(BandError::Overflow)?;
                if !within(sent, enclosure.low, enclosure.high, &eps_q)? {
                    // The construction guarantees this; a failure here is an
                    // arithmetic fault, not a result.
                    return Err(BandError::Overflow);
                }
            }
        }
    }
    let bytes = events
        .checked_mul(u128::from(model.bytes_per_event))
        .ok_or(BandError::Overflow)?;
    Ok(Measurement {
        model: model.name,
        events,
        bytes,
        frames: sampled.frame_count,
        channels: sampled.channels.len() as u64,
    })
}

/// Measure one row: the encoder's events, the achieved rate, and the
/// verdict against the budget.
pub fn row(
    sampled: &Sampled,
    bands: &BandSet,
    model: &WireModel,
    duration: &Rational,
) -> Result<AnnexRow, BandError> {
    if duration.is_zero() || duration.is_negative() {
        return Err(BandError::BadBand);
    }
    let measured = measure(sampled, bands, model)?;
    let bytes = i128::try_from(measured.bytes).map_err(|_| BandError::Overflow)?;
    let rate = Rational::from_i128(bytes)
        .div(duration)
        .map_err(|_| BandError::Overflow)?;
    let budget = Rational::from_i128(BUDGET_BYTES_PER_SEC);
    Ok(AnnexRow {
        model: model.name,
        band: bands
            .bands()
            .first()
            .map(|b| b.eps)
            .unwrap_or_else(Rational::zero),
        events: measured.events,
        bytes: measured.bytes,
        rate,
        fits: rate.cmp_rational(&budget) == core::cmp::Ordering::Less,
    })
}

/// The declared band ladder, in file units, fixed before the corpus was
/// read: `1/64, 1/32, 1/16, 1/8, 1/4, 1/2, 1`.
pub fn ladder() -> Vec<Rational> {
    [64i128, 32, 16, 8, 4, 2, 1]
        .iter()
        .map(|den| Rational::new(1, *den).expect("a positive denominator"))
        .collect()
}

/// The declared perceived-fidelity threshold: one tenth of a file unit,
/// uniform over channels, labelled `DRAWN`. A BVH file declares no unit, so
/// this crate will not convert a file unit to a millimetre or a degree.
pub fn declared_threshold() -> Rational {
    Rational::new(1, 10).expect("a positive denominator")
}
