//! Reading a `bvh_canon::Bvh` as a stream.
//!
//! A BVH file declares no units, so this crate does not invent any: a profile
//! reads every channel in `q16-unit` unless the caller's `ProfileSpec`
//! declares otherwise, and the report says so. `bvh-canon` parses the file;
//! this module only converts its exact decimals into exact rationals and
//! carries them into the keyed stream, with no floating point at any stage.

use alloc::string::String;
use alloc::vec::Vec;
use bvh_canon::{Bvh, Channel, Decimal, Node};
use fidelity_cert::Rational;

use crate::error::BandError;
use crate::stream::{Key, Stream};
use crate::unit::Unit;

/// What a channel of a profile is, by the table `bvh-canon` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChannelKind {
    /// `Xposition`, `Yposition`, `Zposition`.
    Position,
    /// `Xrotation`, `Yrotation`, `Zrotation`.
    Rotation,
    /// `Xscale`, `Yscale`, `Zscale`.
    Scale,
}

impl ChannelKind {
    /// The kind a channel is.
    pub const fn of(channel: Channel) -> ChannelKind {
        match channel {
            Channel::Xposition | Channel::Yposition | Channel::Zposition => ChannelKind::Position,
            Channel::Xrotation | Channel::Yrotation | Channel::Zrotation => ChannelKind::Rotation,
            Channel::Xscale | Channel::Yscale | Channel::Zscale => ChannelKind::Scale,
        }
    }

    /// A stable name, used in reports.
    pub const fn as_str(self) -> &'static str {
        match self {
            ChannelKind::Position => "position",
            ChannelKind::Rotation => "rotation",
            ChannelKind::Scale => "scale",
        }
    }
}

/// The declared format of one kind of channel: its unit and its fixed-point
/// range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelFormat {
    /// The unit the channel is read in.
    pub unit: Unit,
    /// The lowest value the channel may hold, in its unit.
    pub min: i64,
    /// The highest value the channel may hold, in its unit.
    pub max: i64,
}

impl ChannelFormat {
    /// Declare a format.
    pub const fn new(unit: Unit, min: i64, max: i64) -> Self {
        Self { unit, min, max }
    }

    /// The house default: Q16 over `[-32768, 32768]` unlabelled file units,
    /// which is `motion_replay_cert::QFormat::q16()`'s range.
    pub const fn house() -> Self {
        Self {
            unit: Unit::Q16_UNIT,
            min: -(1_i64 << 31),
            max: 1_i64 << 31,
        }
    }
}

/// The declared formats a profile is read with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfileSpec {
    /// The format of a position channel.
    pub position: ChannelFormat,
    /// The format of a rotation channel.
    pub rotation: ChannelFormat,
    /// The format of a scale channel.
    pub scale: ChannelFormat,
}

impl ProfileSpec {
    /// The house default: every kind of channel in `q16-unit` over the house
    /// range. A BVH file declares no unit, so no kind is given a physical
    /// one.
    pub const fn house() -> Self {
        Self {
            position: ChannelFormat::house(),
            rotation: ChannelFormat::house(),
            scale: ChannelFormat::house(),
        }
    }

    /// The format declared for one kind of channel.
    pub const fn format(&self, kind: ChannelKind) -> ChannelFormat {
        match kind {
            ChannelKind::Position => self.position,
            ChannelKind::Rotation => self.rotation,
            ChannelKind::Scale => self.scale,
        }
    }
}

/// One column of a profile's motion section: which joint, which channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// The joint the column belongs to, as the file named it.
    pub joint: String,
    /// The channel the column carries.
    pub channel: Channel,
}

impl Column {
    /// What kind of channel this column is.
    pub fn kind(&self) -> ChannelKind {
        ChannelKind::of(self.channel)
    }
}

/// The columns of a file, in file order.
pub fn columns(bvh: &Bvh) -> Vec<Column> {
    fn walk(node: &Node, out: &mut Vec<Column>) {
        if let Some(name) = &node.name {
            for channel in &node.channels {
                out.push(Column {
                    joint: name.clone(),
                    channel: *channel,
                });
            }
        }
        for child in &node.children {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    walk(&bvh.root, &mut out);
    out
}

/// The exact rational value of an exact decimal `mantissa * 10^exponent`.
///
/// Refuses rather than rounding when the decimal cannot be carried in an
/// `i128` rational; a file that needs that is outside every declared range.
pub fn decimal_to_rational(value: &Decimal) -> Result<Rational, BandError> {
    let mantissa = value.mantissa();
    let exponent = value.exponent();
    if exponent >= 0 {
        let pow = 10_i128
            .checked_pow(exponent as u32)
            .ok_or(BandError::Overflow)?;
        let num = mantissa.checked_mul(pow).ok_or(BandError::Overflow)?;
        Rational::new(num, 1).map_err(|_| BandError::Overflow)
    } else {
        let den = 10_i128
            .checked_pow(exponent.unsigned_abs())
            .ok_or(BandError::Overflow)?;
        Rational::new(mantissa, den).map_err(|_| BandError::Overflow)
    }
}

/// Read a parsed BVH file as a stream, with the declared `ProfileSpec`.
///
/// The stream is dense: every frame of every channel is a key, because a
/// profile's motion section holds a value for every column of every frame.
pub fn stream(bvh: &Bvh, spec: &ProfileSpec) -> Result<Stream, BandError> {
    let cols = columns(bvh);
    if cols.is_empty() || bvh.motion.frames == 0 {
        return Err(BandError::EmptyStream);
    }
    let frames = u64::from(bvh.motion.frames);
    let width = cols.len();
    let expected = (frames as usize)
        .checked_mul(width)
        .ok_or(BandError::TooLarge)?;
    if bvh.motion.values.len() != expected {
        return Err(BandError::BadProgram);
    }
    let samples = frames
        .checked_mul(width as u64)
        .ok_or(BandError::TooLarge)?;
    if samples > crate::stream::MAX_SAMPLES {
        return Err(BandError::TooLarge);
    }

    let mut channels = Vec::with_capacity(width);
    let mut units = Vec::with_capacity(width);
    let mut ranges = Vec::with_capacity(width);
    for (index, column) in cols.iter().enumerate() {
        let format = spec.format(column.kind());
        if format.max < format.min {
            return Err(BandError::BadBand);
        }
        channels.push(index as i32);
        units.push(format.unit);
        ranges.push((format.min, format.max));
    }

    let mut keys = Vec::with_capacity(expected);
    for frame in 0..frames {
        for (index, _column) in cols.iter().enumerate() {
            let value = bvh.motion.values[frame as usize * width + index];
            let exact = decimal_to_rational(&value)?;
            let enclosure = crate::stream::enclosure(&exact, units[index].frac_bits())?;
            let (min, max) = ranges[index];
            if enclosure.low < i128::from(min) || enclosure.high > i128::from(max) {
                return Err(BandError::ValueOutOfBand {
                    channel: index as i32,
                });
            }
            keys.push(Key {
                channel: index as i32,
                frame,
                exact,
            });
        }
    }

    Stream::new(
        frames,
        channels,
        units,
        ranges,
        keys,
        bvh.digest(),
        "bvh-canon/v1",
    )
}

/// The exact duration of a file in seconds: `frames * frame_time`, as a
/// rational. A BVH frame time is a decimal, so the duration is exact.
pub fn duration(bvh: &Bvh) -> Result<Rational, BandError> {
    let frame_time = decimal_to_rational(&bvh.motion.frame_time)?;
    frame_time
        .mul_int(i128::from(bvh.motion.frames))
        .map_err(|_| BandError::Overflow)
}
