//! A1: where the 0.3.7 cutter (100 ms frames from the start of each search window, on the samples)
//! and the index cutter (20 ms steps in the level index) put the piece cuts of one file. Prints the
//! two lists side by side. Not shipped.
//!
//! `cargo run --release -p cm-ai --example a1_cuts -- <audio file>`

#![allow(clippy::unwrap_used)]

use std::path::Path;

use cm_ai::audio::{decode_16k_mono, LevelIndex, SAMPLE_RATE};
use cm_ai::pieces::plan_index;

const FRAME: usize = (SAMPLE_RATE as usize) / 10;

/// The 0.3.7 `quietest`, as it was.
fn quietest_old(samples: &[f32], lo: usize, hi: usize) -> usize {
    let hi = hi.min(samples.len());
    let lo = lo.min(hi);
    let frames: Vec<f64> = samples[lo..hi]
        .chunks(FRAME)
        .filter(|c| c.len() == FRAME)
        .map(|c| c.iter().map(|s| f64::from(*s) * f64::from(*s)).sum::<f64>() / FRAME as f64)
        .collect();
    if frames.len() < 3 {
        return lo + (hi - lo) / 2;
    }
    let mut best = (f64::MAX, 1usize);
    for i in 1..frames.len() - 1 {
        let e = (frames[i - 1] + frames[i] + frames[i + 1]) / 3.0;
        if e < best.0 {
            best = (e, i);
        }
    }
    lo + best.1 * FRAME + FRAME / 2
}

fn main() {
    let path = std::env::args().nth(1).expect("audio file");
    let samples = decode_16k_mono(Path::new(&path)).unwrap();
    let (piece, search) = (300 * SAMPLE_RATE as usize, 20 * SAMPLE_RATE as usize);
    let mut old = Vec::new();
    let mut from = 0usize;
    while samples.len() - from > piece + piece / 2 {
        let cut = quietest_old(&samples, from + piece - search, from + piece + search);
        old.push(cut);
        from = cut;
    }
    let new: Vec<usize> = plan_index(&LevelIndex::from_samples(&samples))
        .iter()
        .map(|r| r.end)
        .collect();
    for (i, (a, b)) in old.iter().zip(&new).enumerate() {
        println!(
            "cut {i}: 0.3.7 {:.2} s (sample {a}), index {:.2} s (sample {b}), difference {:+.2} s",
            *a as f64 / 16_000.0,
            *b as f64 / 16_000.0,
            (*b as f64 - *a as f64) / 16_000.0
        );
    }
}
