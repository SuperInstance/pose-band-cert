//! Run the pre-registered adversarial campaign and write its counts.
//!
//! ```sh
//! cargo run --release --bin campaign -- results/adversarial.json
//! ```

use std::env;
use std::fs;
use std::path::Path;

use pose_band_cert::campaign;
use pose_band_cert::synth;

fn main() {
    let out = env::args()
        .nth(1)
        .unwrap_or_else(|| String::from("results/adversarial.json"));
    let counts = campaign::preregistered();
    println!("{}", counts.document(synth::SEED, synth::CASES));
    if let Some(parent) = Path::new(&out).parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Err(error) = fs::write(
        &out,
        format!("{}\n", counts.document(synth::SEED, synth::CASES)),
    ) {
        eprintln!("cannot write {out}: {error}");
        std::process::exit(1);
    }
    if !counts.clean() {
        eprintln!("a pre-registered requirement failed; see the counts above");
        std::process::exit(2);
    }
}
