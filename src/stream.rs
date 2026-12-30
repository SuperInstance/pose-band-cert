//! The keyed stream: what a certificate is issued about.
//!
//! A stream is a frame count, a set of channels with their declared units
//! and ranges, and keys `(channel, frame, exact value)`. Every key carries
//! the **exact rational** value in the channel's declared unit, and the
//! enclosure in fixed-point units is derived from it by outward rounding.
//! Keeping the exact value is what lets an independent reference compute the
//! true deviation instead of an enclosure of it.
//!
//! Between keys a channel holds its last key. That is the declared sampling
//! rule, inherited from `motion-replay-cert`.

use alloc::vec;
use alloc::vec::Vec;
use fidelity_cert::Rational;
use honest_core::{Digest, Sha256};
use interval_core::Interval;
use motion_replay_cert::MotionProgram;

use crate::error::BandError;
use crate::unit::Unit;

/// The domain tag hashed into every edited-stream digest.
pub const EDITED_DOMAIN: &[u8] = b"pose-band-cert/edited/v0";

/// The most samples `sample()` will resolve. Declared, not discovered:
/// a program may declare up to `2^32` frames, and this crate refuses to
/// allocate for that rather than aborting.
pub const MAX_SAMPLES: u64 = 1 << 28;

/// One key: a channel, a frame, and the exact value in the channel's unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// The channel.
    pub channel: i32,
    /// The frame the value takes effect on.
    pub frame: u64,
    /// The exact value, in the channel's declared unit.
    pub exact: Rational,
}

/// The enclosure of an exact value in a channel's fixed-point units:
/// `[floor(v * 2^f), ceil(v * 2^f)]`, with no rounding of the endpoints
/// themselves and no floating point anywhere.
pub fn enclosure(exact: &Rational, frac_bits: u8) -> Result<Interval, BandError> {
    let scale = 1_i128
        .checked_shl(u32::from(frac_bits))
        .ok_or(BandError::Overflow)?;
    let scaled = exact.mul_int(scale).map_err(|_| BandError::Overflow)?;
    Interval::new(scaled.floor(), scaled.ceil()).map_err(|_| BandError::Overflow)
}

/// A keyed motion stream with its declared units, ranges and digest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream {
    frame_count: u64,
    channels: Vec<i32>,
    units: Vec<Unit>,
    ranges: Vec<(i64, i64)>,
    keys: Vec<Key>,
    digest: Digest,
    origin: &'static str,
}

impl Stream {
    /// Build a stream from parts. The keys must be sorted by
    /// `(frame, channel)`, every channel must carry a key at frame 0, and
    /// the three parallel vectors must name one channel each.
    pub fn new(
        frame_count: u64,
        channels: Vec<i32>,
        units: Vec<Unit>,
        ranges: Vec<(i64, i64)>,
        keys: Vec<Key>,
        digest: Digest,
        origin: &'static str,
    ) -> Result<Self, BandError> {
        if frame_count == 0 || channels.is_empty() {
            return Err(BandError::EmptyStream);
        }
        if channels.len() != units.len() || channels.len() != ranges.len() {
            return Err(BandError::UnitCount);
        }
        for pair in channels.windows(2) {
            if pair[0] >= pair[1] {
                return Err(BandError::BadProgram);
            }
        }
        for pair in keys.windows(2) {
            if (pair[0].frame, pair[0].channel) >= (pair[1].frame, pair[1].channel) {
                return Err(BandError::BadProgram);
            }
        }
        for channel in channels.iter() {
            if !keys.iter().any(|k| k.channel == *channel && k.frame == 0) {
                return Err(BandError::NoKey {
                    channel: *channel,
                    frame: 0,
                });
            }
        }
        Ok(Self {
            frame_count,
            channels,
            units,
            ranges,
            keys,
            digest,
            origin,
        })
    }

    /// Read a `motion_replay_cert::MotionProgram` as a stream.
    ///
    /// `units` must name one unit per declared stream, and each unit's
    /// fixed-point width must be the width the stream declares: a
    /// certificate that carries `"q16-unit"` over a stream that declares 12
    /// fraction bits would describe a quantity nobody wrote down.
    pub fn from_program(program: &MotionProgram, units: &[Unit]) -> Result<Self, BandError> {
        program.validate().map_err(|_| BandError::BadProgram)?;
        if units.len() != program.streams.len() {
            return Err(BandError::UnitCount);
        }
        let mut channels = Vec::with_capacity(program.streams.len());
        let mut ranges = Vec::with_capacity(program.streams.len());
        let mut owned_units = Vec::with_capacity(program.streams.len());
        for (stream, unit) in program.streams.iter().zip(units.iter()) {
            if stream.q.frac_bits != unit.frac_bits() {
                return Err(BandError::FormatMismatch {
                    channel: stream.channel,
                });
            }
            channels.push(stream.channel);
            ranges.push((stream.q.min, stream.q.max));
            owned_units.push(*unit);
        }
        let mut keys = Vec::with_capacity(program.keys.len());
        for key in &program.keys {
            let index = channels
                .iter()
                .position(|c| *c == key.channel)
                .ok_or(BandError::UnknownChannel(key.channel))?;
            let den = 1_i128
                .checked_shl(u32::from(owned_units[index].frac_bits()))
                .ok_or(BandError::Overflow)?;
            let exact =
                Rational::new(i128::from(key.value), den).map_err(|_| BandError::Overflow)?;
            keys.push(Key {
                channel: key.channel,
                frame: key.frame,
                exact,
            });
        }
        let digest = program.digest().map_err(|_| BandError::BadProgram)?;
        Self::new(
            program.frame_count,
            channels,
            owned_units,
            ranges,
            keys,
            digest,
            "motion-replay-cert/program/v0",
        )
    }

    /// How many frames the stream runs for.
    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    /// The declared channels, in increasing order.
    pub fn channels(&self) -> &[i32] {
        &self.channels
    }

    /// The declared unit of every channel, parallel to `channels()`.
    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    /// The declared fixed-point range of every channel, parallel to
    /// `channels()`.
    pub fn ranges(&self) -> &[(i64, i64)] {
        &self.ranges
    }

    /// The keys, sorted by `(frame, channel)`.
    pub fn keys(&self) -> &[Key] {
        &self.keys
    }

    /// The digest of the bytes this stream was read from.
    pub fn digest(&self) -> Digest {
        self.digest
    }

    /// What the digest is a digest of.
    pub fn origin(&self) -> &'static str {
        self.origin
    }

    /// The unit of one channel.
    pub fn unit_of(&self, channel: i32) -> Option<Unit> {
        self.channels
            .iter()
            .position(|c| *c == channel)
            .map(|i| self.units[i])
    }

    /// The declared fixed-point range of one channel.
    pub fn range_of(&self, channel: i32) -> Option<(i64, i64)> {
        self.channels
            .iter()
            .position(|c| *c == channel)
            .map(|i| self.ranges[i])
    }

    /// Resolve the stream to one enclosure per channel per frame.
    ///
    /// A channel holds its last key between keys, so every frame has a
    /// defined enclosure for every channel.
    pub fn sample(&self) -> Result<Sampled, BandError> {
        let samples = self
            .frame_count
            .checked_mul(self.channels.len() as u64)
            .ok_or(BandError::TooLarge)?;
        if samples > MAX_SAMPLES {
            return Err(BandError::TooLarge);
        }
        let mut values: Vec<Vec<Interval>> = self
            .channels
            .iter()
            .map(|_| Vec::with_capacity(self.frame_count as usize))
            .collect();
        let mut current: Vec<Option<Interval>> = vec![None; self.channels.len()];
        let mut keys = self.keys.iter().peekable();
        for frame in 0..self.frame_count {
            while let Some(key) = keys.peek() {
                if key.frame != frame {
                    break;
                }
                let key = keys.next().expect("peeked");
                let index = self
                    .channels
                    .iter()
                    .position(|c| *c == key.channel)
                    .ok_or(BandError::UnknownChannel(key.channel))?;
                current[index] = Some(enclosure(&key.exact, self.units[index].frac_bits())?);
            }
            for (index, slot) in values.iter_mut().enumerate() {
                let value = current[index].ok_or(BandError::NoKey {
                    channel: self.channels[index],
                    frame: 0,
                })?;
                slot.push(value);
            }
        }
        Ok(Sampled {
            frame_count: self.frame_count,
            channels: self.channels.clone(),
            units: self.units.clone(),
            values,
        })
    }

    /// The digest of an edited copy of this stream: the source digest, the
    /// edit digest, and every key of the result.
    pub fn edited_digest(&self, edit_digest: &Digest, keys: &[Key]) -> Digest {
        let mut hasher = Sha256::new();
        hasher.update(EDITED_DOMAIN);
        hasher.update(&self.digest);
        hasher.update(edit_digest);
        hasher.update(&(keys.len() as u64).to_le_bytes());
        for key in keys {
            hasher.update(&key.frame.to_le_bytes());
            hasher.update(&key.channel.to_le_bytes());
            hasher.update(&key.exact.num().to_le_bytes());
            hasher.update(&key.exact.den().to_le_bytes());
        }
        hasher.finalize()
    }
}

/// A resolved stream: one enclosure per channel per frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sampled {
    /// How many frames were resolved.
    pub frame_count: u64,
    /// The channels, in increasing order.
    pub channels: Vec<i32>,
    /// The unit of every channel, parallel to `channels`.
    pub units: Vec<Unit>,
    /// `values[channel][frame]`, an enclosure in the channel's Q units.
    pub values: Vec<Vec<Interval>>,
}

impl Sampled {
    /// The enclosure of one channel at one frame.
    pub fn at(&self, channel: usize, frame: u64) -> Option<Interval> {
        self.values
            .get(channel)
            .and_then(|v| v.get(frame as usize))
            .copied()
    }
}
