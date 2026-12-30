//! Write the golden files. Regenerating them is a deliberate act; a test
//! never does it.
//!
//! ```sh
//! cargo run --release --example emit_goldens
//! ```

use std::fs;
use std::path::Path;

use motion_replay_cert::Json;
use pose_band_cert::band::BandSet;
use pose_band_cert::campaign;
use pose_band_cert::certify::certify;
use pose_band_cert::synth;

fn write(name: &str, body: &str) {
    let path = Path::new("tests/golden").join(name);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(&path, format!("{body}\n")).expect("the golden directory is writable");
    println!("wrote {}", path.display());
}

fn main() {
    let mut accept: Option<(u64, Json)> = None;
    let mut refuse: Option<(u64, Json)> = None;
    let mut uncovered: Option<(u64, Json)> = None;

    for index in 0..synth::CASES {
        let case = match synth::case(synth::SEED, index) {
            Ok(case) => case,
            Err(_) => continue,
        };
        if let Ok(report) = certify(&case.source, &case.edit, &case.bands) {
            if accept.is_none() && report.verdict.code() == "ACCEPT" {
                accept = Some((index, report.to_json()));
            }
            if refuse.is_none() && report.verdict.code() == "REFUSE-DELTA" {
                refuse = Some((index, report.to_json()));
            }
        }
        if uncovered.is_none() && case.source.channels().len() > 1 {
            let first = case.source.channels()[0];
            if let Some(band) = case.bands.bands().iter().find(|b| b.channel == first) {
                if let Ok(partial) = BandSet::new(vec![*band]) {
                    if let Ok(report) = certify(&case.source, &case.edit, &partial) {
                        uncovered = Some((index, report.to_json()));
                    }
                }
            }
        }
        if accept.is_some() && refuse.is_some() && uncovered.is_some() {
            break;
        }
    }

    let document = |entry: Option<(u64, Json)>| {
        let (index, report) = entry.expect("the campaign exercises every verdict");
        Json::object(vec![
            (
                "schema",
                Json::Str(String::from("pose-band-cert/golden/v0")),
            ),
            ("case", Json::Int(i128::from(index))),
            ("report", report),
        ])
        .render()
    };

    write("report_accept.json", &document(accept));
    write("report_refuse_delta.json", &document(refuse));
    write("report_could_not_look.json", &document(uncovered));

    let counts = campaign::preregistered();
    write("campaign.json", &counts.document(synth::SEED, synth::CASES));
}
