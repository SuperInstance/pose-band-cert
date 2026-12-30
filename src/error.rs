//! Why this crate refused, and the `honest-core` vocabulary it maps onto.
//!
//! Every refusal here is computed from a declaration or from the exact
//! arithmetic, and names which kind of thing went wrong. The codes are
//! `honest-core`'s closed vocabulary, so a consumer that already reads
//! verdicts from the family reads these without a new parser.

use honest_core::Refusal;

/// A declaration, an edit or a measurement this crate could not honour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BandError {
    /// A band names a unit that is not in the closed table.
    UnknownUnit,
    /// A band declares a negative epsilon, a zero denominator or an empty
    /// frame range.
    BadBand,
    /// Two bands overlap on one channel.
    OverlappingBands {
        /// The channel both bands claim.
        channel: i32,
    },
    /// The bands are not sorted by `(channel, frames.lo)`.
    UnsortedBands,
    /// A band or an edit names a channel no stream declares.
    UnknownChannel(i32),
    /// A key or an edit names a frame at or past the frame count.
    FramePastEnd {
        /// The offending frame.
        frame: u64,
        /// The declared frame count.
        frame_count: u64,
    },
    /// A stream's declared fixed-point width disagrees with the unit of the
    /// band that governs its channel.
    FormatMismatch {
        /// The channel whose declarations disagree.
        channel: i32,
    },
    /// The unit list does not name one unit per declared stream.
    UnitCount,
    /// An `Insert` names a `(channel, frame)` that already carries a key.
    KeyExists {
        /// The channel.
        channel: i32,
        /// The frame.
        frame: u64,
    },
    /// A `Replace` or a `Delete` names a `(channel, frame)` with no key.
    NoKey {
        /// The channel.
        channel: i32,
        /// The frame.
        frame: u64,
    },
    /// A `Delete` names a channel's frame-0 key, which would leave the
    /// channel undefined before its next key.
    InitialKey {
        /// The channel.
        channel: i32,
    },
    /// An edit value's enclosure leaves the channel's declared range.
    ValueOutOfBand {
        /// The channel.
        channel: i32,
    },
    /// The stream declares no frames or no channels.
    EmptyStream,
    /// A band is narrower than one unit of the declared fixed-point format,
    /// so the format cannot represent it.
    BandBelowResolution {
        /// The channel the band governs.
        channel: i32,
    },
    /// The exact arithmetic left the range this crate can represent.
    Overflow,
    /// A bound cannot be carried in `honest_core::Value`, which is
    /// `i64 / u64` while this crate's arithmetic is `i128`.
    BoundNotRepresentable,
    /// A `motion_replay_cert::MotionProgram` breaks one of its own declared
    /// rules, so it was never a stream.
    BadProgram,
    /// Resolving the stream would need more samples than this crate will
    /// allocate for. The limit is declared, not discovered.
    TooLarge,
    /// A `(channel, frame)` the measurement needs is governed by no band, so
    /// there is nothing to measure it against.
    Uncovered {
        /// The channel.
        channel: i32,
        /// The frame.
        frame: u64,
    },
}

impl BandError {
    /// The `honest-core` refusal this maps to.
    ///
    /// `Malformed` covers every declaration that breaks a rule of
    /// `SPEC.md` §2-§4; `Inconsistent` covers two declarations that
    /// contradict each other; `Infeasible` covers arithmetic that cannot be
    /// represented at all. A motion-specific refusal kind would be a new
    /// `honest-core` variant, which is a minor version of that crate and not
    /// this one's to make.
    pub const fn refusal(self) -> Refusal {
        match self {
            Self::OverlappingBands { .. } => Refusal::Inconsistent,
            Self::Overflow | Self::BoundNotRepresentable | Self::TooLarge => Refusal::Infeasible,
            Self::Uncovered { .. } => Refusal::UncertifiedClaim,
            _ => Refusal::Malformed,
        }
    }

    /// The stable wire code of the refusal this maps to.
    pub const fn code(self) -> &'static str {
        self.refusal().code()
    }
}

impl core::fmt::Display for BandError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnknownUnit => f.write_str("the band names a unit outside the closed table"),
            Self::BadBand => {
                f.write_str("a band declares a negative epsilon or an empty frame range")
            }
            Self::OverlappingBands { channel } => {
                write!(f, "two bands claim channel {channel}")
            }
            Self::UnsortedBands => f.write_str("bands are not sorted by (channel, first frame)"),
            Self::UnknownChannel(c) => write!(f, "channel {c} is not declared"),
            Self::FramePastEnd { frame, frame_count } => {
                write!(
                    f,
                    "frame {frame} is at or past the frame count {frame_count}"
                )
            }
            Self::FormatMismatch { channel } => write!(
                f,
                "channel {channel} declares a fixed-point width its band does not name"
            ),
            Self::UnitCount => f.write_str("the unit list does not name one unit per stream"),
            Self::KeyExists { channel, frame } => {
                write!(
                    f,
                    "channel {channel} already carries a key at frame {frame}"
                )
            }
            Self::NoKey { channel, frame } => {
                write!(f, "channel {channel} carries no key at frame {frame}")
            }
            Self::InitialKey { channel } => {
                write!(f, "the frame-0 key of channel {channel} cannot be deleted")
            }
            Self::ValueOutOfBand { channel } => write!(
                f,
                "an edit value leaves the declared range of channel {channel}"
            ),
            Self::EmptyStream => f.write_str("the stream declares no frames or no channels"),
            Self::BandBelowResolution { channel } => write!(
                f,
                "the band on channel {channel} is narrower than one unit of its format"
            ),
            Self::Overflow => f.write_str("the exact arithmetic left the representable range"),
            Self::BoundNotRepresentable => {
                f.write_str("a bound does not fit honest-core's i64/u64 rational")
            }
            Self::BadProgram => f.write_str("the program breaks one of its own declared rules"),
            Self::TooLarge => f.write_str("resolving the stream exceeds the declared sample limit"),
            Self::Uncovered { channel, frame } => {
                write!(f, "no band governs channel {channel} at frame {frame}")
            }
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for BandError {}
