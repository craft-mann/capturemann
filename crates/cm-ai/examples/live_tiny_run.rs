//! Feeds audio files through the live reader's fast engine (`cm_ai::live_tiny`) in 200 ms blocks,
//! as the recording would, and prints the lines and the language it chose (0.4.2 N1).
//!
//! `cargo run --release -p cm-ai --example live_tiny_run -- --dir <live models dir> [--languages en,vi] <audio>...`
//! Several files are joined in order (to try a change of language).
use cm_ai::audio::{decode_16k_mono, SAMPLE_RATE};
use cm_ai::live_tiny::{TinyModels, TinyReader};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut dir = cm_ai::live_tiny::live_dir();
    let mut languages: Vec<String> = Vec::new();
    let mut files = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" => {
                dir = args[i + 1].clone().into();
                i += 2;
            }
            "--languages" => {
                languages = args[i + 1].split(',').map(str::to_owned).collect();
                i += 2;
            }
            f => {
                files.push(f.to_owned());
                i += 1;
            }
        }
    }
    let mut samples: Vec<f32> = Vec::new();
    for f in &files {
        samples.extend(decode_16k_mono(std::path::Path::new(f)).expect("decode"));
        samples.extend(std::iter::repeat_n(0.0, SAMPLE_RATE as usize));
    }
    let set = TinyModels::load(&dir, &languages).expect("load");
    if std::env::var_os("LID_ONLY").is_some() {
        for w in samples.chunks(SAMPLE_RATE as usize * 8) {
            println!("{:?}", set.detect(w));
        }
        return;
    }
    let mut reader = TinyReader::new(&set);
    let block = SAMPLE_RATE as usize / 5;
    let mut seen = 0;
    for (n, chunk) in samples.chunks(block).enumerate() {
        reader.push(chunk);
        while seen < reader.finals().len() {
            let l = &reader.finals()[seen];
            println!(
                "[{:6.1}-{:6.1}] ({}) at {:5.1}s: {}",
                l.start_s,
                l.end_s,
                reader.language().unwrap_or("?"),
                (n + 1) as f64 * 0.2,
                l.text
            );
            seen += 1;
        }
    }
    if let Some(o) = reader.open_line() {
        println!("[open] {}", o.text);
    }
    let (spent, fed) = reader.totals();
    println!(
        "read {fed:.1}s of sound in {spent:.1}s (load {:.2})",
        spent / fed
    );
}
