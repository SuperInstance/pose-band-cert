//! Golden fixtures, pinned by digest.
//!
//! The pins are self-contained: each golden file's SHA-256 is recomputed here
//! with the family's own SHA-256, so if the emitted bytes move by a single bit
//! the digest moves and the test fails. Regenerating the files is a deliberate
//! act (`cargo run --release --example emit_goldens`), never something a test
//! does.

use honest_core::Sha256;
use motion_replay_cert::Json;
use pose_band_cert::band::BandSet;
use pose_band_cert::campaign;
use pose_band_cert::certify::certify;
use pose_band_cert::synth;

const ACCEPT: &str = include_str!("golden/report_accept.json");
const REFUSE: &str = include_str!("golden/report_refuse_delta.json");
const UNCOVERED: &str = include_str!("golden/report_could_not_look.json");
const CAMPAIGN: &str = include_str!("golden/campaign.json");

/// `SHA-256` of `tests/golden/report_accept.json`, byte for byte.
const ACCEPT_SHA256: &str = "a5a3230a8df903d2049db6e16973f93d34bc8c649edcf2efe005e76a1737f523";
/// `SHA-256` of `tests/golden/report_refuse_delta.json`.
const REFUSE_SHA256: &str = "6c1ef9b7ef0c543741f9805c0069b1c4a27daece1215c31c547781bbbf12680e";
/// `SHA-256` of `tests/golden/report_could_not_look.json`.
const UNCOVERED_SHA256: &str = "aa813bf085c63a185554817770211ef8eee878ecf421850d011272b7b1b92ce5";
/// `SHA-256` of `tests/golden/campaign.json`.
const CAMPAIGN_SHA256: &str = "045fa0ab0b79bfc789904601269289e1768a9dc18118597550e5e382d7f91251";

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest_parts(&[bytes]))
}

/// The first case of the campaign that reaches each verdict, rendered the way
/// `emit_goldens` renders it.
fn first_of_each() -> (String, String, String) {
    let mut accept: Option<String> = None;
    let mut refuse: Option<String> = None;
    let mut uncovered: Option<String> = None;
    for index in 0..synth::CASES {
        let case = match synth::case(synth::SEED, index) {
            Ok(case) => case,
            Err(_) => continue,
        };
        if let Ok(report) = certify(&case.source, &case.edit, &case.bands) {
            if accept.is_none() && report.verdict.code() == "ACCEPT" {
                accept = Some(document(index, report.to_json()));
            }
            if refuse.is_none() && report.verdict.code() == "REFUSE-DELTA" {
                refuse = Some(document(index, report.to_json()));
            }
        }
        if uncovered.is_none() && case.source.channels().len() > 1 {
            let first = case.source.channels()[0];
            if let Some(band) = case.bands.bands().iter().find(|b| b.channel == first) {
                if let Ok(partial) = BandSet::new(vec![*band]) {
                    if let Ok(report) = certify(&case.source, &case.edit, &partial) {
                        uncovered = Some(document(index, report.to_json()));
                    }
                }
            }
        }
        if accept.is_some() && refuse.is_some() && uncovered.is_some() {
            break;
        }
    }
    (
        accept.expect("the campaign accepts a case"),
        refuse.expect("the campaign refuses a case"),
        uncovered.expect("the campaign has a multi-channel case"),
    )
}

fn document(index: u64, report: Json) -> String {
    Json::object(vec![
        (
            "schema",
            Json::Str(String::from("pose-band-cert/golden/v0")),
        ),
        ("case", Json::Int(i128::from(index))),
        ("report", report),
    ])
    .render()
}

#[test]
fn the_golden_files_are_the_bytes_we_pinned() {
    assert_eq!(sha256_hex(ACCEPT.as_bytes()), ACCEPT_SHA256);
    assert_eq!(sha256_hex(REFUSE.as_bytes()), REFUSE_SHA256);
    assert_eq!(sha256_hex(UNCOVERED.as_bytes()), UNCOVERED_SHA256);
    assert_eq!(sha256_hex(CAMPAIGN.as_bytes()), CAMPAIGN_SHA256);
}

#[test]
fn the_reports_still_render_to_their_goldens() {
    let (accept, refuse, uncovered) = first_of_each();
    assert_eq!(format!("{accept}\n"), ACCEPT);
    assert_eq!(format!("{refuse}\n"), REFUSE);
    assert_eq!(format!("{uncovered}\n"), UNCOVERED);
}

#[test]
fn the_campaign_still_renders_to_its_golden() {
    let counts = campaign::preregistered();
    assert_eq!(
        format!("{}\n", counts.document(synth::SEED, synth::CASES)),
        CAMPAIGN
    );
}

#[test]
fn the_goldens_carry_no_determinism_claim_and_no_float() {
    // The writer has no float variant at all, so a '.' anywhere in a golden
    // would mean something other than this crate produced it.
    for body in [ACCEPT, REFUSE, UNCOVERED, CAMPAIGN] {
        assert!(!body.contains("deterministic"));
        assert!(
            !body.contains('.'),
            "a golden grew a decimal point, so it was not written by this crate"
        );
    }
}

#[test]
fn every_golden_names_the_verdict_it_pins() {
    assert!(ACCEPT.contains("\"code\":\"ACCEPT\""));
    assert!(REFUSE.contains("\"code\":\"REFUSE-DELTA\""));
    assert!(UNCOVERED.contains("\"code\":\"COULD-NOT-LOOK\""));
}
