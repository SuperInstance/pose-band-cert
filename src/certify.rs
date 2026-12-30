//! The enclosure, the verdict, and the certificates.
//!
//! For every declared channel and every frame, the deviation between the
//! edited stream and the original is an **interval**: the edited enclosure
//! minus the original enclosure, computed with `interval-core`'s outward
//! subtraction. Containment in the declared band is then an exact
//! cross-multiplication against the band's rational epsilon. No float, no
//! division, and no rounding of a decision anywhere in this module.
//!
//! The certificate is `honest_core::Cert`. This crate defines no certificate
//! type: `BandReport` is the audit record around the certificates, and it
//! states nothing the certificates do not.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use fidelity_cert::Rational;
use honest_core::{Cert, Digest, Refusal, Value, Verdict};
use interval_core::Interval;
use motion_replay_cert::Json;

use crate::band::BandSet;
use crate::edit::{self, Edit};
use crate::error::BandError;
use crate::stream::{Sampled, Stream};
use crate::unit::Unit;

/// The schema tag every report carries.
pub const REPORT_SCHEMA: &str = "pose-band-cert/report/v0";

/// The kind of the certificate that bounds the largest deviation.
pub const KIND_MAX_DEVIATION: &str = "pose-band-cert/max-deviation";
/// The kind of the certificate that bounds the widest original enclosure.
pub const KIND_SOURCE_WIDTH: &str = "pose-band-cert/source-width";
/// The kind of the certificate that bounds the widest edited enclosure.
pub const KIND_EDIT_WIDTH: &str = "pose-band-cert/edit-width";
/// The kind of the certificate that carries a declared band.
pub const KIND_BAND: &str = "pose-band-cert/band";

/// The sample with the largest certified deviation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Worst {
    /// The channel.
    pub channel: i32,
    /// The frame.
    pub frame: u64,
    /// The lower end of the deviation interval, in the channel's Q units.
    pub low: i128,
    /// The upper end of the deviation interval, in the channel's Q units.
    pub high: i128,
}

/// The sample that left its band.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offender {
    /// The channel.
    pub channel: i32,
    /// The frame.
    pub frame: u64,
    /// The lower end of the deviation interval, in the channel's Q units.
    pub low: i128,
    /// The upper end of the deviation interval, in the channel's Q units.
    pub high: i128,
    /// The declared band the sample left, in the channel's Q units.
    pub eps_q: Rational,
    /// The unit the band is declared in.
    pub unit: Unit,
}

/// The audit record around the certificates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BandReport {
    /// The report schema.
    pub schema: &'static str,
    /// The digest of the bytes the original stream was read from.
    pub source_digest: Digest,
    /// The digest of the edit.
    pub edit_digest: Digest,
    /// The digest of the edited stream.
    pub edited_digest: Digest,
    /// The digest of the declared bands.
    pub bands_digest: Digest,
    /// The decision.
    pub verdict: Verdict,
    /// The certificates. On a refusal the last one is the band that decided
    /// it.
    pub certs: Vec<Cert>,
    /// How many samples were checked.
    pub checked: u64,
    /// The sample with the largest certified deviation, if any was checked.
    pub worst: Option<Worst>,
    /// The first sample that left its band, if one did.
    pub offender: Option<Offender>,
    /// The first `(channel, frame)` no band governs, if one exists.
    pub uncovered: Option<(i32, u64)>,
}

/// The first `(channel, frame)` no band governs, walking each channel's
/// bands in frame order.
pub fn coverage_gap(sampled: &Sampled, bands: &BandSet) -> Option<(i32, u64)> {
    for channel in &sampled.channels {
        let mut frame = 0u64;
        while frame < sampled.frame_count {
            match bands.lookup(*channel, frame) {
                None => return Some((*channel, frame)),
                Some(band) => frame = band.frames.hi,
            }
        }
    }
    None
}

/// Whether `deviation` lies inside `[-eps, eps]` for an exact rational
/// `eps = num / den` with `den > 0`: `low * den >= -num` and
/// `high * den <= num`, with checked cross-multiplication.
pub fn contained(deviation: &Interval, eps: &Rational) -> Result<bool, BandError> {
    let num = eps.num();
    let den = eps.den();
    let neg_num = num.checked_neg().ok_or(BandError::Overflow)?;
    let low = deviation.low.checked_mul(den).ok_or(BandError::Overflow)?;
    let high = deviation.high.checked_mul(den).ok_or(BandError::Overflow)?;
    Ok(low >= neg_num && high <= num)
}

/// A bound in `honest_core::Value`: an exact rational in the band's unit.
/// Refuses rather than rounding when the bound does not fit `i64 / u64`.
fn value_in_unit(q_units: i128, unit: Unit) -> Result<Value, BandError> {
    let num = i64::try_from(q_units).map_err(|_| BandError::BoundNotRepresentable)?;
    let den = 1_u64
        .checked_shl(u32::from(unit.frac_bits()))
        .ok_or(BandError::BoundNotRepresentable)?;
    Value::ratio(num, den).ok_or(BandError::BoundNotRepresentable)
}

/// The band as a certificate, when it fits `honest_core::Value`.
fn band_cert(band: &crate::band::Band) -> Option<Cert> {
    let num = i64::try_from(band.eps.num()).ok()?;
    let den = u64::try_from(band.eps.den()).ok()?;
    Some(Cert::new(
        KIND_BAND,
        band.unit.name(),
        Value::ratio(num, den)?,
    ))
}

/// Certify an edit against a source stream and a declared band set.
///
/// An out-of-band edit is a **verdict**, not an error: the report says
/// `REFUSE-DELTA` and names the offending channel and frame. An error means
/// a declaration broke a rule of `SPEC.md` and no verdict was reachable.
pub fn certify(source: &Stream, edit: &Edit, bands: &BandSet) -> Result<BandReport, BandError> {
    for band in bands.bands() {
        let unit = source
            .unit_of(band.channel)
            .ok_or(BandError::UnknownChannel(band.channel))?;
        if unit.frac_bits() != band.unit.frac_bits() {
            return Err(BandError::FormatMismatch {
                channel: band.channel,
            });
        }
    }

    let edited = edit::apply(source, edit)?;
    let original = source.sample()?;
    let result = edited.sample()?;

    let mut report = BandReport {
        schema: REPORT_SCHEMA,
        source_digest: source.digest(),
        edit_digest: edit.digest(),
        edited_digest: edited.digest(),
        bands_digest: bands.digest(),
        verdict: Verdict::CouldNotLook,
        certs: Vec::new(),
        checked: 0,
        worst: None,
        offender: None,
        uncovered: None,
    };

    if let Some(gap) = coverage_gap(&original, bands) {
        report.uncovered = Some(gap);
        return Ok(report);
    }

    struct Acc {
        unit: Unit,
        max_dev: i128,
        source_width: i128,
        edit_width: i128,
    }
    let mut accs: Vec<Acc> = Vec::new();
    let mut offender: Option<Offender> = None;
    let mut offender_band: Option<crate::band::Band> = None;

    for (index, channel) in original.channels.iter().enumerate() {
        for frame in 0..original.frame_count {
            let band = bands.lookup(*channel, frame).ok_or(BandError::Uncovered {
                channel: *channel,
                frame,
            })?;
            let before = original.values[index][frame as usize];
            let after = result.values[index][frame as usize];
            let deviation = after.sub(before).map_err(|_| BandError::Overflow)?;
            let eps_q = band.eps_q()?;

            let magnitude = deviation
                .low
                .checked_abs()
                .ok_or(BandError::Overflow)?
                .max(deviation.high.checked_abs().ok_or(BandError::Overflow)?);
            let slot = match accs.iter_mut().find(|a| a.unit == band.unit) {
                Some(slot) => slot,
                None => {
                    accs.push(Acc {
                        unit: band.unit,
                        max_dev: 0,
                        source_width: 0,
                        edit_width: 0,
                    });
                    accs.last_mut().expect("just pushed")
                }
            };
            if magnitude > slot.max_dev {
                slot.max_dev = magnitude;
            }
            slot.source_width = slot.source_width.max(before.high - before.low);
            slot.edit_width = slot.edit_width.max(after.high - after.low);

            if report.worst.is_none() || magnitude > worst_magnitude(&report.worst) {
                report.worst = Some(Worst {
                    channel: *channel,
                    frame,
                    low: deviation.low,
                    high: deviation.high,
                });
            }

            if offender.is_none() && !contained(&deviation, &eps_q)? {
                offender = Some(Offender {
                    channel: *channel,
                    frame,
                    low: deviation.low,
                    high: deviation.high,
                    eps_q,
                    unit: band.unit,
                });
                offender_band = Some(*band);
            }
            report.checked += 1;
        }
    }

    accs.sort_by_key(|a| a.unit.index());
    for acc in &accs {
        report.certs.push(Cert::new(
            KIND_MAX_DEVIATION,
            acc.unit.name(),
            value_in_unit(acc.max_dev, acc.unit)?,
        ));
        report.certs.push(Cert::new(
            KIND_SOURCE_WIDTH,
            acc.unit.name(),
            value_in_unit(acc.source_width, acc.unit)?,
        ));
        report.certs.push(Cert::new(
            KIND_EDIT_WIDTH,
            acc.unit.name(),
            value_in_unit(acc.edit_width, acc.unit)?,
        ));
    }

    match (offender, offender_band) {
        (Some(offender), band) => {
            report.offender = Some(offender);
            let cert = band.as_ref().and_then(band_cert);
            report.verdict = match cert {
                Some(cert) => Verdict::refuse_with(Refusal::Delta, cert),
                None => Verdict::refuse(Refusal::Delta),
            };
        }
        (None, _) => report.verdict = Verdict::Accept,
    }
    Ok(report)
}

/// The larger end of a worst sample's deviation interval.
fn worst_magnitude(worst: &Option<Worst>) -> i128 {
    match worst {
        Some(w) => w.low.abs().max(w.high.abs()),
        None => -1,
    }
}

/// Re-check a report against the same inputs. The check is complete: the
/// fresh report must equal the stored one field by field. Nothing is trusted.
pub fn verify(
    report: &BandReport,
    source: &Stream,
    edit: &Edit,
    bands: &BandSet,
) -> Result<bool, BandError> {
    let fresh = certify(source, edit, bands)?;
    Ok(fresh == *report)
}

/// Lower-case hexadecimal, for reports.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

fn cert_json(cert: &Cert) -> Json {
    Json::object(vec![
        ("kind", Json::Str(String::from(cert.kind))),
        ("unit", Json::Str(String::from(cert.unit))),
        ("num", Json::Int(i128::from(cert.bound.num()))),
        ("den", Json::Int(i128::from(cert.bound.den()))),
        (
            "rule",
            match cert.rule {
                Some(rule) => Json::Str(String::from(rule)),
                None => Json::Null,
            },
        ),
    ])
}

impl BandReport {
    /// The report as JSON, in the family's shared shapes: a verdict is
    /// `{"code", "cert"}` and a certificate is
    /// `{"kind", "unit", "num", "den", "rule"}`.
    pub fn to_json(&self) -> Json {
        let verdict = match &self.verdict {
            Verdict::Refuse { cert, .. } => Json::object(vec![
                ("code", Json::Str(String::from(self.verdict.code()))),
                (
                    "cert",
                    match cert {
                        Some(cert) => cert_json(cert),
                        None => Json::Null,
                    },
                ),
            ]),
            other => Json::object(vec![
                ("code", Json::Str(String::from(other.code()))),
                ("cert", Json::Null),
            ]),
        };
        let worst = match &self.worst {
            Some(w) => Json::object(vec![
                ("channel", Json::Int(i128::from(w.channel))),
                ("frame", Json::Int(i128::from(w.frame))),
                ("low", Json::Int(w.low)),
                ("high", Json::Int(w.high)),
            ]),
            None => Json::Null,
        };
        let offender = match &self.offender {
            Some(o) => Json::object(vec![
                ("channel", Json::Int(i128::from(o.channel))),
                ("frame", Json::Int(i128::from(o.frame))),
                ("low", Json::Int(o.low)),
                ("high", Json::Int(o.high)),
                ("eps_num", Json::Int(o.eps_q.num())),
                ("eps_den", Json::Int(o.eps_q.den())),
                ("unit", Json::Str(String::from(o.unit.name()))),
            ]),
            None => Json::Null,
        };
        let uncovered = match &self.uncovered {
            Some((channel, frame)) => Json::object(vec![
                ("channel", Json::Int(i128::from(*channel))),
                ("frame", Json::Int(i128::from(*frame))),
            ]),
            None => Json::Null,
        };
        Json::object(vec![
            ("schema", Json::Str(String::from(self.schema))),
            ("verdict", verdict),
            ("source_digest", Json::Str(hex(&self.source_digest))),
            ("edit_digest", Json::Str(hex(&self.edit_digest))),
            ("edited_digest", Json::Str(hex(&self.edited_digest))),
            ("bands_digest", Json::Str(hex(&self.bands_digest))),
            ("checked", Json::Int(i128::from(self.checked))),
            ("worst", worst),
            ("offender", offender),
            ("uncovered", uncovered),
            (
                "certs",
                Json::Array(self.certs.iter().map(cert_json).collect()),
            ),
        ])
    }
}
