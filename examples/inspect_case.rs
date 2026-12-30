//! Print one campaign case: the edit, the declared bands, the report and
//! what the independent reference says about the same case.
//!
//! ```sh
//! cargo run --release --example inspect_case -- 0
//! ```

use pose_band_cert::{certify, oracle, synth};

fn main() {
    let index: u64 = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(0);
    let case = match synth::case(synth::SEED, index) {
        Ok(case) => case,
        Err(error) => {
            eprintln!("case {index} could not be generated: {error}");
            std::process::exit(1);
        }
    };
    println!("case {index} of seed {:#018x}", synth::SEED);
    println!("edit: {:?}", case.edit.ops());
    for band in case.bands.bands() {
        println!(
            "band: channel {} frames [{}, {}) unit {}",
            band.channel,
            band.frames.lo,
            band.frames.hi,
            band.unit.name()
        );
    }
    match certify(&case.source, &case.edit, &case.bands) {
        Ok(report) => println!("report: {}", report.to_json().render()),
        Err(error) => println!("certify refused: {error}"),
    }
    match oracle::judge(&case.source, &case.edit, &case.bands) {
        Ok(truth) => println!(
            "reference: {} point offenders, {} hull offenders, margin {}",
            truth.point_offenders.len(),
            truth.hull_offenders.len(),
            truth.all_within_margin
        ),
        Err(error) => println!("reference refused: {error}"),
    }
}
