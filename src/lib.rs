//! # pose-band-cert
//!
//! Tolerance-band certificates for motion and pose edits.
//!
//! An edit to a declared quantised motion stream is **certified to stay
//! inside a declared per-channel band**, computed with exact arithmetic. The
//! claim is *certified agreement within a declared band*; it is not
//! "deterministic animation", and no report this crate emits says so.
//!
//! ## What the crate does
//!
//! - [`band`]: declared bands — a channel, a frame range, an exact rational
//!   epsilon and a unit from a closed table. Bands are data; nothing here
//!   fits one to a measurement.
//! - [`stream`]: the keyed stream a certificate is about, read either from a
//!   `motion_replay_cert::MotionProgram` or from a `bvh_canon::Bvh` profile.
//! - [`edit`]: three declared operators — insert a key, replace a key's
//!   value, delete a key — and nothing else.
//! - [`certify`]: the enclosure and the verdict. The deviation between the
//!   edited and the original stream is an interval, computed with
//!   `interval-core`'s outward subtraction; containment in the band is an
//!   exact cross-multiplication.
//! - [`annex`]: deadband-gated delta encoding over the same declared bands,
//!   measured against MIDI 1.0's 3,125 bytes per second.
//! - [`synth`] and [`oracle`]: the pre-registered adversarial generator and
//!   the independent exact-rational reference it is judged against.
//!
//! ## What the crate does not claim
//!
//! It does not certify a *pose-space* deviation: a per-channel band on Euler
//! angles is not a bound on where a joint ends up, and no sound rule in this
//! crate relates the two. It certifies no retargeting, no IK, no skinning, no
//! contact and no physics, and it does not judge whether an edit looks good.
//! It does not read or write a file format of its own: a BVH file is read by
//! `bvh-canon` and a quantised program by `motion-replay-cert`.
//!
//! ## Example
//!
//! ```
//! use pose_band_cert::{certify, Band, BandSet, Edit, EditOp, EditValue, FrameRange, Unit};
//! use pose_band_cert::synth;
//! use fidelity_cert::Rational;
//!
//! let case = synth::case(synth::SEED, 0).unwrap();
//! let report = certify(&case.source, &case.edit, &case.bands).unwrap();
//! // The verdict is one of ACCEPT, REFUSE-DELTA, COULD-NOT-LOOK — never a
//! // bare number and never a claim about determinism.
//! assert!(matches!(report.verdict.code(), "ACCEPT" | "REFUSE-DELTA"));
//! # let _ = (Band::new(0, FrameRange::new(0, 1).unwrap(), Rational::zero(), Unit::Q16_UNIT).unwrap(),
//! #           BandSet::new(vec![]).unwrap(), Edit::new(vec![EditOp::Delete { channel: 0, frame: 1 }]),
//! #           EditValue::Q(0));
//! ```
//!
//! `no_std` with `alloc`, `#![forbid(unsafe_code)]`, no floating point in
//! any decision path, and no dependency outside the family's own crates.
#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(clippy::float_arithmetic)]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

pub mod annex;
pub mod band;
pub mod campaign;
pub mod certify;
pub mod edit;
pub mod error;
pub mod oracle;
pub mod profile;
pub mod stream;
pub mod synth;
pub mod unit;

pub use crate::band::{Band, BandSet, FrameRange, BAND_DOMAIN};
pub use crate::campaign::CampaignCounts;
pub use crate::certify::{
    certify, contained, coverage_gap, verify, BandReport, Offender, Worst, KIND_BAND,
    KIND_EDIT_WIDTH, KIND_MAX_DEVIATION, KIND_SOURCE_WIDTH, REPORT_SCHEMA,
};
pub use crate::edit::{apply, Edit, EditOp, EditValue, EDIT_DOMAIN};
pub use crate::error::BandError;
pub use crate::profile::{ChannelFormat, ChannelKind, Column, ProfileSpec};
pub use crate::stream::{enclosure, Key, Sampled, Stream, EDITED_DOMAIN, MAX_SAMPLES};
pub use crate::unit::Unit;

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;
