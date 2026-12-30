//! Measure the deadband wire annex on the fetched corpus.
//!
//! Reads every `.bvh` file in a directory, reads each one as a stream with
//! the declared house profile, and runs the deadband encoder over the
//! declared band ladder for every wire model `MIDI-BUDGET.md` fixed. The
//! corpus is fetched, never vendored: this binary reads what
//! `tools/fetch_fixtures.py` put on disk and writes a measurement, not a
//! copy of the data.
//!
//! ```sh
//! cargo run --release --bin wire-annex -- fixtures results/wire_annex.json
//! ```

use std::env;
use std::fs;
use std::path::Path;

use bvh_canon::parse;
use fidelity_cert::Rational;
use motion_replay_cert::Json;
use pose_band_cert::annex::{self, MODELS};
use pose_band_cert::band::{Band, BandSet, FrameRange};
use pose_band_cert::certify::hex;
use pose_band_cert::profile::{self, ProfileSpec};
use pose_band_cert::unit::Unit;

/// The schema of the measurement file.
const SCHEMA: &str = "pose-band-cert/wire-annex/v0";

fn rational_text(value: &Rational) -> String {
    format!("{}/{}", value.num(), value.den())
}

/// The rate as a whole number of thousandths of the budget, floored. No
/// float is used to render it.
fn permille(rate: &Rational) -> i128 {
    let scaled = match rate.mul_int(1000) {
        Ok(v) => v,
        Err(_) => return i128::MAX,
    };
    scaled
        .div(&Rational::from_i128(annex::BUDGET_BYTES_PER_SEC))
        .map(|v| v.floor())
        .unwrap_or(i128::MAX)
}

fn measure_file(path: &Path) -> Json {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| String::from("?"));
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            return Json::object(vec![
                ("file", Json::Str(name)),
                ("error", Json::Str(format!("read: {error}"))),
            ])
        }
    };
    let bvh = match parse(&bytes) {
        Ok(bvh) => bvh,
        Err(error) => {
            return Json::object(vec![
                ("file", Json::Str(name)),
                ("error", Json::Str(format!("parse: {error}"))),
            ])
        }
    };
    let spec = ProfileSpec::house();
    let stream = match profile::stream(&bvh, &spec) {
        Ok(stream) => stream,
        Err(error) => {
            return Json::object(vec![
                ("file", Json::Str(name)),
                ("digest", Json::Str(hex(&bvh.digest()))),
                ("frames", Json::Int(i128::from(bvh.motion.frames))),
                ("error", Json::Str(format!("stream: {error}"))),
            ])
        }
    };
    let sampled = match stream.sample() {
        Ok(sampled) => sampled,
        Err(error) => {
            return Json::object(vec![
                ("file", Json::Str(name)),
                ("digest", Json::Str(hex(&bvh.digest()))),
                ("frames", Json::Int(i128::from(bvh.motion.frames))),
                ("error", Json::Str(format!("sample: {error}"))),
            ])
        }
    };
    let duration = match profile::duration(&bvh) {
        Ok(duration) => duration,
        Err(error) => {
            return Json::object(vec![
                ("file", Json::Str(name)),
                ("digest", Json::Str(hex(&bvh.digest()))),
                ("error", Json::Str(format!("duration: {error}"))),
            ])
        }
    };

    let frames = stream.frame_count();
    let mut rows = Vec::new();
    for band_eps in annex::ladder() {
        let mut list = Vec::new();
        for channel in stream.channels() {
            match Band::new(
                *channel,
                FrameRange::new(0, frames).expect("a stream has frames"),
                band_eps,
                Unit::Q16_UNIT,
            ) {
                Ok(band) => list.push(band),
                Err(error) => {
                    return Json::object(vec![
                        ("file", Json::Str(name)),
                        ("error", Json::Str(format!("band: {error}"))),
                    ])
                }
            }
        }
        let bands = match BandSet::new(list) {
            Ok(bands) => bands,
            Err(error) => {
                return Json::object(vec![
                    ("file", Json::Str(name)),
                    ("error", Json::Str(format!("band set: {error}"))),
                ])
            }
        };
        for model in MODELS.iter() {
            match annex::row(&sampled, &bands, model, &duration) {
                Ok(row) => rows.push(Json::object(vec![
                    ("band", Json::Str(rational_text(&row.band))),
                    ("model", Json::Str(String::from(row.model))),
                    ("events", Json::Int(row.events as i128)),
                    ("bytes", Json::Int(row.bytes as i128)),
                    ("rate", Json::Str(rational_text(&row.rate))),
                    ("permille_of_budget", Json::Int(permille(&row.rate))),
                    (
                        "verdict",
                        Json::Str(String::from(if row.fits { "FIT" } else { "OVER" })),
                    ),
                ])),
                Err(error) => rows.push(Json::object(vec![
                    ("band", Json::Str(rational_text(&band_eps))),
                    ("model", Json::Str(String::from(model.name))),
                    ("error", Json::Str(format!("{error}"))),
                ])),
            }
        }
    }

    Json::object(vec![
        ("file", Json::Str(name)),
        ("digest", Json::Str(hex(&bvh.digest()))),
        ("frames", Json::Int(i128::from(frames))),
        ("channels", Json::Int(stream.channels().len() as i128)),
        (
            "frame_time",
            Json::Str(bvh.motion.frame_time.canonical_text()),
        ),
        ("duration", Json::Str(rational_text(&duration))),
        ("rows", Json::Array(rows)),
    ])
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let dir = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| String::from("fixtures"));
    let out = args
        .get(2)
        .cloned()
        .unwrap_or_else(|| String::from("results/wire_annex.json"));

    let mut names: Vec<_> = match fs::read_dir(&dir) {
        Ok(entries) => entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().map(|e| e == "bvh").unwrap_or(false))
            .collect(),
        Err(error) => {
            eprintln!("cannot read {dir}: {error}");
            std::process::exit(1);
        }
    };
    names.sort();
    if names.is_empty() {
        eprintln!("no .bvh files in {dir}; run tools/fetch_fixtures.py first");
        std::process::exit(1);
    }

    let mut files = Vec::new();
    for path in &names {
        let measured = measure_file(path);
        println!("{}", measured.render());
        files.push(measured);
    }

    let document = Json::object(vec![
        ("schema", Json::Str(String::from(SCHEMA))),
        (
            "budget_bytes_per_sec",
            Json::Int(annex::BUDGET_BYTES_PER_SEC),
        ),
        (
            "declared_threshold",
            Json::Str(rational_text(&annex::declared_threshold())),
        ),
        ("files", Json::Array(files)),
    ]);
    if let Some(parent) = Path::new(&out).parent() {
        let _ = fs::create_dir_all(parent);
    }
    match fs::write(&out, format!("{}\n", document.render())) {
        Ok(()) => eprintln!("wrote {out}"),
        Err(error) => {
            eprintln!("cannot write {out}: {error}");
            std::process::exit(1);
        }
    }
}
