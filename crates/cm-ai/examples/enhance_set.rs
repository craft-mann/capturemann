//! 0.3.9 Clear voice check (not shipped): writes an enhanced copy of the clips of a gate set, as a
//! new sets folder, so that `gate_run --system asr` can measure the word error of the enhanced
//! audio against the same references.
//!
//! ```text
//! enhance_set --sets <dir with manifest.json> --set <name> --model <onnx> --kind gtcrn|dpdfnet --out <dir> [--limit-db 0]
//! ```

#![allow(clippy::unwrap_used)]

use std::io::Write;
use std::path::Path;
use std::time::Instant;

use cm_ai::audio::decode_16k_mono;
use cm_ai::enhance::{enhance_16k, Enhancer};
use serde_json::{json, Value};

fn option(args: &[String], flag: &str) -> Option<String> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).cloned()
}

fn write_wav(path: &Path, samples: &[f32]) {
    let data: Vec<u8> = samples
        .iter()
        .flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
        .collect();
    let mut f = std::fs::File::create(path).unwrap();
    let n = data.len() as u32;
    f.write_all(b"RIFF").unwrap();
    f.write_all(&(36 + n).to_le_bytes()).unwrap();
    f.write_all(b"WAVEfmt ").unwrap();
    f.write_all(&16u32.to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap();
    f.write_all(&16_000u32.to_le_bytes()).unwrap();
    f.write_all(&32_000u32.to_le_bytes()).unwrap();
    f.write_all(&2u16.to_le_bytes()).unwrap();
    f.write_all(&16u16.to_le_bytes()).unwrap();
    f.write_all(b"data").unwrap();
    f.write_all(&n.to_le_bytes()).unwrap();
    f.write_all(&data).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let sets = std::path::PathBuf::from(option(&args, "--sets").expect("--sets"));
    let set = option(&args, "--set").expect("--set");
    let model = std::path::PathBuf::from(option(&args, "--model").expect("--model"));
    let out = std::path::PathBuf::from(option(&args, "--out").expect("--out"));
    let limit: f32 = option(&args, "--limit-db").map_or(0.0, |v| v.parse().unwrap());
    let kind = match option(&args, "--kind").expect("--kind").as_str() {
        "gtcrn" => Enhancer::Gtcrn,
        "dpdfnet" => Enhancer::DpdfNet {
            attenuation_limit_db: limit,
        },
        k => panic!("unknown kind {k}"),
    };
    std::fs::create_dir_all(&out).unwrap();
    let m: Value =
        serde_json::from_str(&std::fs::read_to_string(sets.join("manifest.json")).unwrap())
            .unwrap();
    let mut clips = Vec::new();
    let (mut audio, mut took) = (0.0, 0.0);
    for c in m["clips"].as_array().unwrap() {
        if c["set"] != set.as_str() {
            continue;
        }
        let samples = decode_16k_mono(&sets.join(c["wav"].as_str().unwrap())).unwrap();
        let began = Instant::now();
        let mut y = enhance_16k(kind, &model, &samples).unwrap();
        took += began.elapsed().as_secs_f64();
        audio += samples.len() as f64 / 16_000.0;
        y.resize(samples.len(), 0.0);
        let name = c["wav"].as_str().unwrap();
        let dst_wav = out.join(name);
        std::fs::create_dir_all(dst_wav.parent().unwrap()).unwrap();
        write_wav(&dst_wav, &y);
        for key in ["reference", "rttm"] {
            if let Some(f) = c[key].as_str() {
                let dst = out.join(f);
                std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
                let _ = std::fs::remove_file(&dst);
                std::os::unix::fs::symlink(sets.join(f).canonicalize().unwrap(), dst).unwrap();
            }
        }
        clips.push(c.clone());
    }
    let mut manifest = m.clone();
    manifest["clips"] = json!(clips);
    std::fs::write(out.join("manifest.json"), manifest.to_string()).unwrap();
    eprintln!(
        "{} clips, {:.0} s of audio in {:.1} s ({:.1}x real time)",
        clips.len(),
        audio,
        took,
        audio / took.max(1e-9)
    );
}
