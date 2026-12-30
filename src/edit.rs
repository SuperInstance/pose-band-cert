//! The declared edit operators, and their application to a stream.
//!
//! Three operators, no others: insert a key, replace a key's value, delete a
//! key. An edit is an ordered list, applied in order, and an operator whose
//! precondition fails refuses the whole edit — an edit is never partly
//! applied, because a certificate about half an edit would be a certificate
//! about a stream nobody wrote.

use alloc::vec::Vec;
use fidelity_cert::Rational;
use honest_core::{Digest, Sha256};

use crate::error::BandError;
use crate::stream::{enclosure, Key, Stream};

/// The domain tag hashed into every edit digest.
pub const EDIT_DOMAIN: &[u8] = b"pose-band-cert/edit/v0";

/// The value an operator writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditValue {
    /// An exact integer in the channel's fixed-point units.
    Q(i64),
    /// An exact rational in the channel's declared unit. It is converted to
    /// fixed point with outward rounding, so the resulting enclosure has
    /// width 0 or 1.
    Rat(Rational),
}

/// One declared edit operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditOp {
    /// Add a key where none exists.
    Insert {
        /// The channel.
        channel: i32,
        /// The frame.
        frame: u64,
        /// The value the key takes.
        value: EditValue,
    },
    /// Replace the value of a key that exists.
    Replace {
        /// The channel.
        channel: i32,
        /// The frame.
        frame: u64,
        /// The value the key takes.
        value: EditValue,
    },
    /// Remove a key that exists and is not the channel's frame-0 key.
    Delete {
        /// The channel.
        channel: i32,
        /// The frame.
        frame: u64,
    },
}

impl EditOp {
    /// The channel the operator names.
    pub const fn channel(&self) -> i32 {
        match self {
            EditOp::Insert { channel, .. }
            | EditOp::Replace { channel, .. }
            | EditOp::Delete { channel, .. } => *channel,
        }
    }

    /// The frame the operator names.
    pub const fn frame(&self) -> u64 {
        match self {
            EditOp::Insert { frame, .. }
            | EditOp::Replace { frame, .. }
            | EditOp::Delete { frame, .. } => *frame,
        }
    }

    /// The operator's canonical bytes.
    pub fn encode(&self, out: &mut Vec<u8>) {
        let tag = match self {
            EditOp::Insert { .. } => 0u8,
            EditOp::Replace { .. } => 1u8,
            EditOp::Delete { .. } => 2u8,
        };
        out.push(tag);
        out.extend_from_slice(&self.channel().to_le_bytes());
        out.extend_from_slice(&self.frame().to_le_bytes());
        let value = match self {
            EditOp::Insert { value, .. } | EditOp::Replace { value, .. } => Some(value),
            EditOp::Delete { .. } => None,
        };
        match value {
            None => out.push(0u8),
            Some(EditValue::Q(q)) => {
                out.push(1u8);
                out.extend_from_slice(&q.to_le_bytes());
            }
            Some(EditValue::Rat(r)) => {
                out.push(2u8);
                out.extend_from_slice(&r.num().to_le_bytes());
                out.extend_from_slice(&r.den().to_le_bytes());
            }
        }
    }
}

/// An ordered list of edit operators.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    ops: Vec<EditOp>,
}

impl Edit {
    /// Declare an edit.
    pub fn new(ops: Vec<EditOp>) -> Self {
        Self { ops }
    }

    /// The operators, in application order.
    pub fn ops(&self) -> &[EditOp] {
        &self.ops
    }

    /// The edit's canonical bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(EDIT_DOMAIN);
        out.extend_from_slice(&(self.ops.len() as u64).to_le_bytes());
        for op in &self.ops {
            op.encode(&mut out);
        }
        out
    }

    /// `SHA-256` of the canonical bytes. Every report carries it, so a
    /// verdict is tied to the edit it was issued about.
    pub fn digest(&self) -> Digest {
        let bytes = self.encode();
        Sha256::digest_parts(&[&bytes])
    }
}

/// Apply an edit to a stream, returning the edited stream.
///
/// An operator whose precondition fails refuses the whole edit.
pub fn apply(stream: &Stream, edit: &Edit) -> Result<Stream, BandError> {
    let mut keys: Vec<Key> = stream.keys().to_vec();
    for op in edit.ops() {
        let channel = op.channel();
        let frame = op.frame();
        let unit = stream
            .unit_of(channel)
            .ok_or(BandError::UnknownChannel(channel))?;
        if frame >= stream.frame_count() {
            return Err(BandError::FramePastEnd {
                frame,
                frame_count: stream.frame_count(),
            });
        }
        let position = keys
            .binary_search_by(|k| (k.frame, k.channel).cmp(&(frame, channel)))
            .map_err(|_| BandError::NoKey { channel, frame });
        match op {
            EditOp::Insert { value, .. } => {
                if position.is_ok() {
                    return Err(BandError::KeyExists { channel, frame });
                }
                let at = position_err_index(&keys, frame, channel);
                keys.insert(
                    at,
                    Key {
                        channel,
                        frame,
                        exact: exact_of(value, unit.frac_bits())?,
                    },
                );
            }
            EditOp::Replace { value, .. } => {
                let at = position?;
                keys[at].exact = exact_of(value, unit.frac_bits())?;
            }
            EditOp::Delete { .. } => {
                let at = position?;
                if frame == 0 {
                    return Err(BandError::InitialKey { channel });
                }
                keys.remove(at);
            }
        }
        let (min, max) = stream
            .range_of(channel)
            .ok_or(BandError::UnknownChannel(channel))?;
        if let Some(key) = keys
            .iter()
            .find(|k| k.channel == channel && k.frame == frame)
        {
            let enclosure = enclosure(&key.exact, unit.frac_bits())?;
            if enclosure.low < i128::from(min) || enclosure.high > i128::from(max) {
                return Err(BandError::ValueOutOfBand { channel });
            }
        }
    }
    let digest = stream.edited_digest(&edit.digest(), &keys);
    Stream::new(
        stream.frame_count(),
        stream.channels().to_vec(),
        stream.units().to_vec(),
        stream.ranges().to_vec(),
        keys,
        digest,
        "pose-band-cert/edited/v0",
    )
}

/// The index a `(frame, channel)` would be inserted at, keeping the keys
/// sorted by `(frame, channel)`.
fn position_err_index(keys: &[Key], frame: u64, channel: i32) -> usize {
    match keys.binary_search_by(|k| (k.frame, k.channel).cmp(&(frame, channel))) {
        Ok(at) => at,
        Err(at) => at,
    }
}

/// The exact value an `EditValue` denotes, in the channel's unit.
fn exact_of(value: &EditValue, frac_bits: u8) -> Result<Rational, BandError> {
    match value {
        EditValue::Q(q) => {
            let den = 1_i128
                .checked_shl(u32::from(frac_bits))
                .ok_or(BandError::Overflow)?;
            Rational::new(i128::from(*q), den).map_err(|_| BandError::Overflow)
        }
        EditValue::Rat(r) => Ok(*r),
    }
}
