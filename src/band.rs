//! Declared bands: per channel, per frame range, an exact epsilon in a
//! declared unit.
//!
//! A band is data. Nothing in this module fits a band to a measurement, and
//! nothing in this crate widens one: the bands a caller declares are the
//! bands a certificate is issued against, and the report carries their
//! digest.

use alloc::vec::Vec;
use fidelity_cert::Rational;
use honest_core::{Digest, Sha256};

use crate::error::BandError;
use crate::unit::Unit;

/// The domain tag hashed into every band-set digest.
pub const BAND_DOMAIN: &[u8] = b"pose-band-cert/bands/v0";

/// A half-open frame range `[lo, hi)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FrameRange {
    /// The first frame the range governs.
    pub lo: u64,
    /// One past the last frame the range governs.
    pub hi: u64,
}

impl FrameRange {
    /// Declare `[lo, hi)`. Refuses an empty range: a band that governs no
    /// frame is not a band.
    pub const fn new(lo: u64, hi: u64) -> Result<Self, BandError> {
        if hi <= lo {
            return Err(BandError::BadBand);
        }
        Ok(Self { lo, hi })
    }

    /// Whether `frame` is governed.
    pub const fn contains(&self, frame: u64) -> bool {
        frame >= self.lo && frame < self.hi
    }

    /// How many frames the range governs.
    pub const fn len(&self) -> u64 {
        self.hi - self.lo
    }

    /// Whether the range governs no frame. Always false for a declared
    /// range, which construction refuses to build empty.
    pub const fn is_empty(&self) -> bool {
        self.hi <= self.lo
    }
}

/// One declared band.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Band {
    /// The channel the band governs.
    pub channel: i32,
    /// The frames the band governs.
    pub frames: FrameRange,
    /// The tolerance, as an exact rational in the band's unit. Never negative.
    pub eps: Rational,
    /// The unit `eps` is expressed in.
    pub unit: Unit,
}

impl Band {
    /// Declare a band. Refuses a negative epsilon and an empty frame range.
    pub fn new(
        channel: i32,
        frames: FrameRange,
        eps: Rational,
        unit: Unit,
    ) -> Result<Self, BandError> {
        if eps.is_negative() {
            return Err(BandError::BadBand);
        }
        Ok(Self {
            channel,
            frames,
            eps,
            unit,
        })
    }

    /// The band's tolerance in the channel's fixed-point units: `eps * 2^f`,
    /// exact. This is the quantity the enclosure is compared against.
    pub fn eps_q(&self) -> Result<Rational, BandError> {
        let scale = 1_i128
            .checked_shl(u32::from(self.unit.frac_bits()))
            .ok_or(BandError::Overflow)?;
        self.eps.mul_int(scale).map_err(|_| BandError::Overflow)
    }

    /// The band's canonical bytes.
    pub fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.channel.to_le_bytes());
        out.extend_from_slice(&self.frames.lo.to_le_bytes());
        out.extend_from_slice(&self.frames.hi.to_le_bytes());
        out.extend_from_slice(&self.eps.num().to_le_bytes());
        out.extend_from_slice(&self.eps.den().to_le_bytes());
        let name = self.unit.name().as_bytes();
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name);
    }
}

/// A declared set of bands, sorted by `(channel, frames.lo)`, with no two
/// bands overlapping on one channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BandSet {
    bands: Vec<Band>,
}

impl BandSet {
    /// Declare a band set. Refuses unsorted bands and bands that overlap on
    /// one channel: two bands claiming the same `(channel, frame)` would
    /// make the tolerance a matter of iteration order.
    pub fn new(bands: Vec<Band>) -> Result<Self, BandError> {
        for pair in bands.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if (a.channel, a.frames.lo) > (b.channel, b.frames.lo) {
                return Err(BandError::UnsortedBands);
            }
            if a.channel == b.channel && b.frames.lo < a.frames.hi {
                return Err(BandError::OverlappingBands { channel: a.channel });
            }
        }
        Ok(Self { bands })
    }

    /// The declared bands, in order.
    pub fn bands(&self) -> &[Band] {
        &self.bands
    }

    /// The band that governs `(channel, frame)`, if one does.
    pub fn lookup(&self, channel: i32, frame: u64) -> Option<&Band> {
        self.bands
            .iter()
            .find(|b| b.channel == channel && b.frames.contains(frame))
    }

    /// The bands that govern `channel`, in frame order.
    pub fn for_channel(&self, channel: i32) -> impl Iterator<Item = &Band> {
        self.bands.iter().filter(move |b| b.channel == channel)
    }

    /// `SHA-256` over the canonical bytes of every band, in order. The
    /// digest is carried by every report, so a verdict is tied to the
    /// declarations it was issued against.
    pub fn digest(&self) -> Digest {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(BAND_DOMAIN);
        bytes.extend_from_slice(&(self.bands.len() as u64).to_le_bytes());
        for band in &self.bands {
            band.encode(&mut bytes);
        }
        Sha256::digest_parts(&[&bytes])
    }
}
