//! Certify a declared edit on the fetched corpus.
//!
//! The edit is declared here and nowhere else: **replace every channel's
//! frame-0 key with that channel's frame-1 value**, which is what a tool that
//! drops one frame of lead-in would do. It is certified against two rungs of
//! the declared band ladder, and the verdicts are written out.
//!
//! ```sh
//! cargo run --release --example certify_corpus -- fixtures results/corpus_cert.json
//! ```

use std::env;
use std::fs;
use std::path::Path;

use bvh_canon::parse;
use motion_replay_cert::Json;
use pose_band_cert::annex::ladder;
use pose_band_cert::band::{Band, BandSet, FrameRange};
use pose_band_cert::certify::{certify, hex};
use pose_band_cert::edit::{Edit, EditOp, EditValue};
use pose_band_cert::profile::{self, ProfileSpec};
use pose_band_cert::unit::Unit;

fn main() {
    let args: Vec<String> = env::args().collect();
    let dir = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| String::from("fixtures"));
    let out = args
        .get(2)
        .cloned()
        .unwrap_or_else(|| String::from("results/corpus_cert.json"));

    let mut paths: Vec<_> = match fs::read_dir(&dir) {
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
    paths.sort();

    let rungs: Vec<_> = vec![ladder()[0], ladder()[6]];
    let mut files = Vec::new();
    for path in &paths {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| String::from("?"));
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                files.push(Json::object(vec![
                    ("file", Json::Str(name)),
                    ("error", Json::Str(format!("read: {error}"))),
                ]));
                continue;
            }
        };
        let bvh = match parse(&bytes) {
            Ok(bvh) => bvh,
            Err(error) => {
                files.push(Json::object(vec![
                    ("file", Json::Str(name)),
                    ("error", Json::Str(format!("parse: {error}"))),
                ]));
                continue;
            }
        };
        let stream = match profile::stream(&bvh, &ProfileSpec::house()) {
            Ok(stream) => stream,
            Err(error) => {
                files.push(Json::object(vec![
                    ("file", Json::Str(name)),
                    ("error", Json::Str(format!("stream: {error}"))),
                ]));
                continue;
            }
        };
        if stream.frame_count() < 2 {
            files.push(Json::object(vec![
                ("file", Json::Str(name)),
                ("error", Json::Str(String::from("fewer than two frames"))),
            ]));
            continue;
        }

        // The declared edit.
        let mut ops = Vec::new();
        for channel in stream.channels() {
            let at_one = stream
                .keys()
                .iter()
                .find(|k| k.channel == *channel && k.frame == 1);
            if let Some(key) = at_one {
                ops.push(EditOp::Replace {
                    channel: *channel,
                    frame: 0,
                    value: EditValue::Rat(key.exact),
                });
            }
        }
        let edit = Edit::new(ops);

        let mut rows = Vec::new();
        for eps in &rungs {
            let mut list = Vec::new();
            for channel in stream.channels() {
                match Band::new(
                    *channel,
                    FrameRange::new(0, stream.frame_count()).expect("a stream has frames"),
                    *eps,
                    Unit::Q16_UNIT,
                ) {
                    Ok(band) => list.push(band),
                    Err(error) => {
                        rows.push(Json::object(vec![(
                            "error",
                            Json::Str(format!("band: {error}")),
                        )]));
                        break;
                    }
                }
            }
            let bands = match BandSet::new(list) {
                Ok(bands) => bands,
                Err(error) => {
                    rows.push(Json::object(vec![(
                        "error",
                        Json::Str(format!("band set: {error}")),
                    )]));
                    continue;
                }
            };
            match certify(&stream, &edit, &bands) {
                Ok(report) => rows.push(Json::object(vec![
                    ("band", Json::Str(format!("{}/{}", eps.num(), eps.den()))),
                    ("verdict", Json::Str(String::from(report.verdict.code()))),
                    ("checked", Json::Int(i128::from(report.checked))),
                    (
                        "offender",
                        match report.offender {
                            Some(o) => Json::object(vec![
                                ("channel", Json::Int(i128::from(o.channel))),
                                ("frame", Json::Int(i128::from(o.frame))),
                                ("low", Json::Int(o.low)),
                                ("high", Json::Int(o.high)),
                            ]),
                            None => Json::Null,
                        },
                    ),
                ])),
                Err(error) => rows.push(Json::object(vec![(
                    "error",
                    Json::Str(format!("certify: {error}")),
                )])),
            }
        }

        files.push(Json::object(vec![
            ("file", Json::Str(name)),
            ("digest", Json::Str(hex(&stream.digest()))),
            ("frames", Json::Int(i128::from(stream.frame_count()))),
            ("channels", Json::Int(stream.channels().len() as i128)),
            (
                "edit",
                Json::Str(String::from(
                    "replace every channel's frame-0 key with its frame-1 value",
                )),
            ),
            ("rows", Json::Array(rows)),
        ]));
    }

    let document = Json::object(vec![
        (
            "schema",
            Json::Str(String::from("pose-band-cert/corpus-cert/v0")),
        ),
        ("files", Json::Array(files)),
    ]);
    println!("{}", document.render());
    if let Some(parent) = Path::new(&out).parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Err(error) = fs::write(&out, format!("{}\n", document.render())) {
        eprintln!("cannot write {out}: {error}");
        std::process::exit(1);
    }
}
