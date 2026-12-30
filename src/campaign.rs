//! The pre-registered adversarial campaign, as a function.
//!
//! `SPEC.md` §7 fixes the seed, the case count, the epsilon table and the
//! requirements. This module runs it and counts what happened. The counts are
//! results: a requirement that fails is reported as a failure, never fixed by
//! re-tuning a band.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use honest_core::Verdict;
use interval_core::Interval;
use motion_replay_cert::Json;

use crate::certify::{certify, contained};
use crate::oracle;
use crate::synth;

/// What one run of the campaign counted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CampaignCounts {
    /// How many cases were generated and judged.
    pub cases: u64,
    /// How many samples the certifier checked, over every case.
    pub samples_checked: u64,
    /// Cases the generator or the certifier refused as malformed. Expected 0
    /// by construction; counted, not assumed.
    pub malformed: u64,
    /// Cases that ended `COULD-NOT-LOOK` because a `(channel, frame)` had
    /// no band. Expected 0, because the generator governs every sample.
    pub uncovered: u64,
    /// Cases that ended `INCONCLUSIVE`. This crate has no such path, so the
    /// count is 0 by construction and is counted anyway.
    pub inconclusive: u64,
    /// Cases the reference calls out of band.
    pub violators: u64,
    /// Cases the reference calls in band.
    pub in_band: u64,
    /// Cases the certifier accepted.
    pub accepted: u64,
    /// Cases the certifier refused with `REFUSE-DELTA`.
    pub refused: u64,
    /// **A1.** Out-of-band cases the certifier accepted. Must be 0.
    pub accepted_violators: u64,
    /// **A2.** Accepted reports whose own worst sample is not inside the band
    /// that governs it. Must be 0.
    pub worst_not_contained: u64,
    /// In-band cases the certifier refused. An enclosure is wider than the
    /// value it encloses, so this is a refusal to certify, not a false
    /// certificate; it is reported, not hidden.
    pub conservative_refusals: u64,
    /// In-band cases whose deviation is at least one fixed-point unit inside
    /// the band, and whose band is at least two units wide.
    pub margin_cases: u64,
    /// **A3.** Margin cases the certifier did not accept. Must be 0.
    pub margin_not_accepted: u64,
    /// Refusals that named an offender.
    pub refusals_with_offender: u64,
    /// **A4.** Refusals whose named offender is not one the reference also
    /// computes as leaving its band. Must be 0.
    pub offenders_misnamed: u64,
    /// Refusals that named no offender. Must be 0.
    pub refusals_without_offender: u64,
}

impl CampaignCounts {
    /// Whether every pre-registered requirement held.
    pub fn clean(&self) -> bool {
        self.accepted_violators == 0
            && self.worst_not_contained == 0
            && self.margin_not_accepted == 0
            && self.offenders_misnamed == 0
            && self.refusals_without_offender == 0
    }

    /// The counts as JSON, in a fixed key order.
    pub fn to_json(&self) -> Json {
        Json::object(vec![
            ("cases", Json::Int(i128::from(self.cases))),
            (
                "samples_checked",
                Json::Int(i128::from(self.samples_checked)),
            ),
            ("malformed", Json::Int(i128::from(self.malformed))),
            ("uncovered", Json::Int(i128::from(self.uncovered))),
            ("inconclusive", Json::Int(i128::from(self.inconclusive))),
            ("violators", Json::Int(i128::from(self.violators))),
            ("in_band", Json::Int(i128::from(self.in_band))),
            ("accepted", Json::Int(i128::from(self.accepted))),
            ("refused", Json::Int(i128::from(self.refused))),
            (
                "accepted_violators",
                Json::Int(i128::from(self.accepted_violators)),
            ),
            (
                "worst_not_contained",
                Json::Int(i128::from(self.worst_not_contained)),
            ),
            (
                "conservative_refusals",
                Json::Int(i128::from(self.conservative_refusals)),
            ),
            ("margin_cases", Json::Int(i128::from(self.margin_cases))),
            (
                "margin_not_accepted",
                Json::Int(i128::from(self.margin_not_accepted)),
            ),
            (
                "refusals_with_offender",
                Json::Int(i128::from(self.refusals_with_offender)),
            ),
            (
                "offenders_misnamed",
                Json::Int(i128::from(self.offenders_misnamed)),
            ),
            (
                "refusals_without_offender",
                Json::Int(i128::from(self.refusals_without_offender)),
            ),
            ("clean", Json::Bool(self.clean())),
        ])
    }

    /// The counts as a JSON document, with the seed and the case count.
    pub fn document(&self, seed: u64, cases: u64) -> String {
        Json::object(vec![
            ("schema", Json::Str(String::from(SCHEMA))),
            ("seed", Json::Str(format!("{seed:#018x}"))),
            ("cases_declared", Json::Int(i128::from(cases))),
            ("counts", self.to_json()),
        ])
        .render()
    }
}

/// The schema of a campaign report.
pub const SCHEMA: &str = "pose-band-cert/campaign/v0";

/// Run `cases` cases from `seed` and count what happened.
pub fn run(seed: u64, cases: u64) -> CampaignCounts {
    let mut counts = CampaignCounts {
        cases,
        ..CampaignCounts::default()
    };
    for index in 0..cases {
        let case = match synth::case(seed, index) {
            Ok(case) => case,
            Err(_) => {
                counts.malformed += 1;
                continue;
            }
        };
        let truth = match oracle::judge(&case.source, &case.edit, &case.bands) {
            Ok(truth) => truth,
            Err(_) => {
                counts.malformed += 1;
                continue;
            }
        };
        let report = match certify(&case.source, &case.edit, &case.bands) {
            Ok(report) => report,
            Err(_) => {
                counts.malformed += 1;
                continue;
            }
        };

        counts.samples_checked += report.checked;

        let violator = !truth.point_offenders.is_empty();
        if violator {
            counts.violators += 1;
        } else {
            counts.in_band += 1;
        }

        match report.verdict {
            Verdict::Accept => {
                counts.accepted += 1;
                if violator {
                    counts.accepted_violators += 1;
                }
                if let Some(worst) = report.worst {
                    if let Some(band) = case.bands.lookup(worst.channel, worst.frame) {
                        let deviation = match Interval::new(worst.low, worst.high) {
                            Ok(deviation) => deviation,
                            Err(_) => {
                                counts.worst_not_contained += 1;
                                continue;
                            }
                        };
                        let eps_q = match band.eps_q() {
                            Ok(eps_q) => eps_q,
                            Err(_) => {
                                counts.worst_not_contained += 1;
                                continue;
                            }
                        };
                        match contained(&deviation, &eps_q) {
                            Ok(true) => {}
                            _ => counts.worst_not_contained += 1,
                        }
                    } else {
                        counts.worst_not_contained += 1;
                    }
                }
            }
            Verdict::Refuse { .. } => {
                counts.refused += 1;
                if !violator {
                    counts.conservative_refusals += 1;
                }
                match report.offender {
                    Some(offender) => {
                        counts.refusals_with_offender += 1;
                        let named = (offender.channel, offender.frame);
                        if !truth.hull_offenders.contains(&named) {
                            counts.offenders_misnamed += 1;
                        }
                    }
                    None => counts.refusals_without_offender += 1,
                }
            }
            Verdict::Inconclusive => counts.inconclusive += 1,
            Verdict::CouldNotLook => counts.uncovered += 1,
        }

        if truth.all_within_margin {
            counts.margin_cases += 1;
            if !report.verdict.accepted() {
                counts.margin_not_accepted += 1;
            }
        }
    }
    counts
}

/// The pre-registered campaign: the house seed, the declared case count.
pub fn preregistered() -> CampaignCounts {
    run(synth::SEED, synth::CASES)
}
