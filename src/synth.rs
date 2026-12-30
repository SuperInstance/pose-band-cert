//! The seeded adversarial generator.
//!
//! Every case is a source stream, a declared band set that governs every
//! `(channel, frame)`, and an edit of one to three operators that is valid
//! by construction. Nothing here reads a file, a clock or a random device,
//! and nothing here fits a band to a measurement: the epsilon comes from the
//! declared table below and from nowhere else.
//!
//! The case seed is derived as
//! `seed * 0x9E37_79B9_7F4A_7C15 + index * 0xD1B5_4A32_D192_ED03`, fed to
//! `motion_replay_cert::SplitMix64`. The derivation is part of the
//! contract: changing it changes every case and therefore every count.

use alloc::vec;
use alloc::vec::Vec;
use fidelity_cert::Rational;
use honest_core::{Digest, Sha256};
use motion_replay_cert::SplitMix64;

use crate::band::{Band, BandSet, FrameRange};
use crate::edit::{Edit, EditOp, EditValue};
use crate::error::BandError;
use crate::stream::{Key, Stream};
use crate::unit::Unit;

/// The campaign seed.
pub const SEED: u64 = 0x504F_5345_4241_4E44;

/// How many cases the pre-registered campaign runs.
pub const CASES: u64 = 100_000;

/// The fixed-point width every synthetic channel declares.
pub const FRAC_BITS: u8 = 16;

/// The largest absolute value a synthetic key or edit carries, in Q units.
pub const MAX_ABS_Q: i64 = 1 << 20;

/// The widest nudge, in Q units, an edit may apply to a held value.
pub const MAX_NUDGE_Q: i64 = 256;

/// The largest numerator a fresh rational edit value may carry. With a
/// denominator of at least 1 the value stays inside the declared range of
/// every synthetic channel, so no case is malformed by construction.
pub const MAX_ABS_RAT: i64 = 1 << 14;

/// The domain tag hashed into a synthetic source digest.
pub const SYNTH_DOMAIN: &[u8] = b"pose-band-cert/synthetic/v0";

/// The declared epsilon table, in fixed-point units. Never fitted.
pub fn eps_table() -> Vec<Rational> {
    vec![
        Rational::new(0, 1).expect("a positive denominator"),
        Rational::new(1, 8).expect("a positive denominator"),
        Rational::new(1, 4).expect("a positive denominator"),
        Rational::new(1, 2).expect("a positive denominator"),
        Rational::new(1, 1).expect("a positive denominator"),
        Rational::new(3, 2).expect("a positive denominator"),
        Rational::new(2, 1).expect("a positive denominator"),
        Rational::new(3, 1).expect("a positive denominator"),
        Rational::new(4, 1).expect("a positive denominator"),
        Rational::new(8, 1).expect("a positive denominator"),
        Rational::new(16, 1).expect("a positive denominator"),
        Rational::new(64, 1).expect("a positive denominator"),
    ]
}

/// One generated case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    /// The original stream.
    pub source: Stream,
    /// The edit applied to it.
    pub edit: Edit,
    /// The declared bands, governing every `(channel, frame)`.
    pub bands: BandSet,
    /// The declared epsilon in fixed-point units, for reporting.
    pub eps_q: Rational,
}

/// The seed one case is generated from.
pub fn case_seed(seed: u64, index: u64) -> u64 {
    seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(index.wrapping_mul(0xD1B5_4A32_D192_ED03))
}

/// The value a channel holds at a frame in the original key list, in Q
/// units.
fn held_q(original: &[(i32, u64, i64)], channel: i32, frame: u64) -> Result<i64, BandError> {
    original
        .iter()
        .filter(|(c, f, _)| *c == channel && *f <= frame)
        .max_by_key(|(_, f, _)| *f)
        .map(|(_, _, v)| *v)
        .ok_or(BandError::NoKey { channel, frame })
}

/// The digest of a synthetic key list.
fn synth_digest(keys: &[Key]) -> Digest {
    let mut hasher = Sha256::new();
    hasher.update(SYNTH_DOMAIN);
    hasher.update(&(keys.len() as u64).to_le_bytes());
    for key in keys {
        hasher.update(&key.frame.to_le_bytes());
        hasher.update(&key.channel.to_le_bytes());
        hasher.update(&key.exact.num().to_le_bytes());
        hasher.update(&key.exact.den().to_le_bytes());
    }
    hasher.finalize()
}

/// Generate case `index` of the campaign that starts at `seed`.
pub fn case(seed: u64, index: u64) -> Result<Case, BandError> {
    let mut rng = SplitMix64::new(case_seed(seed, index));
    let table = eps_table();

    let channel_count = 1 + rng.next_i64_in(0, 2) as usize;
    let frames = (2 + rng.next_i64_in(0, 10)) as u64;

    // Which frames carry a key on which channel. Frame 0 always does.
    let mut key_frames: Vec<Vec<u64>> = Vec::with_capacity(channel_count);
    let mut key_values: Vec<Vec<i64>> = Vec::with_capacity(channel_count);
    for _ in 0..channel_count {
        let mut at = vec![0u64];
        for frame in 1..frames {
            if rng.next_i64_in(0, 1) == 1 {
                at.push(frame);
            }
        }
        let mut values = Vec::with_capacity(at.len());
        for _ in 0..at.len() {
            values.push(rng.next_i64_in(-MAX_ABS_Q, MAX_ABS_Q));
        }
        key_frames.push(at);
        key_values.push(values);
    }

    let den = 1_i128
        .checked_shl(u32::from(FRAC_BITS))
        .ok_or(BandError::Overflow)?;
    let mut keys: Vec<Key> = Vec::new();
    let mut original: Vec<(i32, u64, i64)> = Vec::new();
    for frame in 0..frames {
        for channel in 0..channel_count {
            if let Some(position) = key_frames[channel].iter().position(|f| *f == frame) {
                let value = key_values[channel][position];
                keys.push(Key {
                    channel: channel as i32,
                    frame,
                    exact: Rational::new(i128::from(value), den)
                        .map_err(|_| BandError::Overflow)?,
                });
                original.push((channel as i32, frame, value));
            }
        }
    }

    let digest = synth_digest(&keys);
    let units = vec![Unit::Q16_UNIT; channel_count];
    let ranges = vec![(-(1_i64 << 31), 1_i64 << 31); channel_count];
    let source = Stream::new(
        frames,
        (0..channel_count as i32).collect(),
        units,
        ranges,
        keys,
        digest,
        "pose-band-cert/synthetic/v0",
    )?;

    // One declared band per channel, governing every frame, drawn from the
    // declared table and never from a measurement.
    let eps_q = table[rng.next_i64_in(0, table.len() as i64 - 1) as usize];
    let eps = eps_q.div_int(den).map_err(|_| BandError::Overflow)?;
    let mut band_list = Vec::with_capacity(channel_count);
    for channel in 0..channel_count as i32 {
        band_list.push(Band::new(
            channel,
            FrameRange::new(0, frames)?,
            eps,
            Unit::Q16_UNIT,
        )?);
    }
    let bands = BandSet::new(band_list)?;

    // A declared stratum: half the cases nudge only inside the declared
    // band and never delete a key, so that both classes are exercised at
    // scale. The bands themselves are untouched.
    let in_band_stratum = rng.next_i64_in(0, 1) == 1;

    let mut ops: Vec<EditOp> = Vec::new();
    let mut touched: Vec<(i32, u64)> = Vec::new();
    let op_count = 1 + rng.next_i64_in(0, 2) as usize;
    for _ in 0..op_count {
        for _ in 0..8 {
            let channel = rng.next_i64_in(0, channel_count as i64 - 1) as i32;
            let roll = if in_band_stratum {
                rng.next_i64_in(0, 1)
            } else {
                rng.next_i64_in(0, 2)
            };
            let existing = &key_frames[channel as usize];
            let pick = |candidates: &[u64], rng: &mut SplitMix64| -> u64 {
                candidates[rng.next_i64_in(0, candidates.len() as i64 - 1) as usize]
            };
            let (frame, op) = match roll {
                0 => {
                    let free: Vec<u64> = (0..frames).filter(|f| !existing.contains(f)).collect();
                    if free.is_empty() {
                        continue;
                    }
                    let frame = pick(&free, &mut rng);
                    (frame, 0u8)
                }
                1 => (pick(existing, &mut rng), 1u8),
                _ => {
                    let removable: Vec<u64> = existing.iter().copied().filter(|f| *f > 0).collect();
                    if removable.is_empty() {
                        continue;
                    }
                    (pick(&removable, &mut rng), 2u8)
                }
            };
            if touched.contains(&(channel, frame)) {
                continue;
            }
            touched.push((channel, frame));

            if op == 2 {
                ops.push(EditOp::Delete { channel, frame });
                break;
            }
            let value_roll = if in_band_stratum {
                3
            } else {
                rng.next_i64_in(0, 3)
            };
            let value = match value_roll {
                // A fresh exact integer, anywhere in the declared range.
                0 => EditValue::Q(rng.next_i64_in(-MAX_ABS_Q, MAX_ABS_Q)),
                // A fresh exact rational, bounded so that it stays inside
                // the declared range of the channel.
                1 => EditValue::Rat(
                    Rational::new(
                        i128::from(rng.next_i64_in(-MAX_ABS_RAT, MAX_ABS_RAT)),
                        i128::from(1 + rng.next_i64_in(0, 999)),
                    )
                    .map_err(|_| BandError::Overflow)?,
                ),
                // A nudge of the held value by a fixed width, in Q units.
                2 => {
                    let held = held_q(&original, channel, frame)?;
                    let nudged = held + rng.next_i64_in(-MAX_NUDGE_Q, MAX_NUDGE_Q);
                    EditValue::Rat(
                        Rational::new(i128::from(nudged), den).map_err(|_| BandError::Overflow)?,
                    )
                }
                // A nudge scaled to the declared band itself, so that the
                // campaign exercises in-band cases at scale. The band is
                // declared data; nothing here fits it to a measurement.
                // `eps_q` is in fixed-point units and the edit value is in
                // the channel's unit, so the band is converted first.
                _ => {
                    let held = held_q(&original, channel, frame)?;
                    let held =
                        Rational::new(i128::from(held), den).map_err(|_| BandError::Overflow)?;
                    let eighths = rng.next_i64_in(-8, 8);
                    let eps_units = eps_q.div_int(den).map_err(|_| BandError::Overflow)?;
                    let delta = eps_units
                        .mul_int(i128::from(eighths))
                        .map_err(|_| BandError::Overflow)?
                        .div_int(8)
                        .map_err(|_| BandError::Overflow)?;
                    EditValue::Rat(held.add(&delta).map_err(|_| BandError::Overflow)?)
                }
            };
            ops.push(if op == 0 {
                EditOp::Insert {
                    channel,
                    frame,
                    value,
                }
            } else {
                EditOp::Replace {
                    channel,
                    frame,
                    value,
                }
            });
            break;
        }
    }

    Ok(Case {
        source,
        edit: Edit::new(ops),
        bands,
        eps_q,
    })
}
