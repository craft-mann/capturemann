//! The level index: what the rest of the engine needs to know about the loudness of a whole
//! recording, kept small (A1, windowed audio). It is built in ONE streaming pass over the audio
//! ([`LevelBuilder`]), so the piece cutter, the window cutter, the room-level reference of the
//! shape check and the speech bounds never need the samples of the whole file at once.
//!
//! One entry per 20 ms frame (320 samples at 16 kHz): the mean square of the frame (the same
//! `f32` sum the other level code used, so the numbers are identical) and whether the frame is
//! digital silence. A 4 hour recording is 720,000 frames: about 3.6 MB. Runs of digital silence
//! are kept sample-exact. A trailing partial frame is dropped, as `as_chunks` always did.

use std::ops::Range;

use super::{DIGITAL_ZERO, SAMPLE_RATE};

/// Samples in one index frame (20 ms).
pub const FRAME: usize = (SAMPLE_RATE as usize) / 50;
/// Frames in the 100 ms block the piece cutter judges.
const BLOCK: usize = 5;
/// A run of digital silence at least this long is kept (seconds, see `pieces::MIN_ZERO_RUN_SECS`).
const MIN_ZERO_RUN: usize = SAMPLE_RATE as usize;

/// The levels of a recording. See the module.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LevelIndex {
    total: usize,
    ms: Vec<f32>,
    silent: Vec<bool>,
    zero_runs: Vec<Range<usize>>,
}

impl LevelIndex {
    /// The index of audio that is in memory (short audio, tests, the live path).
    pub fn from_samples(samples: &[f32]) -> LevelIndex {
        let mut b = LevelBuilder::new();
        b.push(samples);
        b.finish()
    }

    /// Samples the recording has.
    pub fn total(&self) -> usize {
        self.total
    }

    /// Mean square of every 20 ms frame.
    pub fn mean_squares(&self) -> &[f32] {
        &self.ms
    }

    /// For every 20 ms frame: all its samples are digital silence.
    pub fn silent_frames(&self) -> &[bool] {
        &self.silent
    }

    /// The runs of digital silence of one second or more, sample-exact.
    pub fn zero_runs(&self) -> &[Range<usize>] {
        &self.zero_runs
    }

    /// RMS of the samples `lo..hi` read from the frames (frame resolution: 20 ms).
    pub fn rms_between(&self, lo: usize, hi: usize) -> f32 {
        let (a, b) = (lo / FRAME, (hi / FRAME).min(self.ms.len()));
        if b <= a {
            return 0.0;
        }
        (self.ms[a..b].iter().sum::<f32>() / (b - a) as f32).sqrt()
    }

    /// The RMS of every 100 ms window (the last one may be shorter), from the frames.
    pub fn rms_100ms(&self) -> Vec<f32> {
        self.ms
            .chunks(BLOCK)
            .map(|c| (c.iter().sum::<f32>() / c.len() as f32).sqrt())
            .collect()
    }

    /// The centre of the quietest 100 ms block in `lo..hi` (smoothed over three blocks), at 20 ms
    /// steps. Falls back to the middle when the stretch holds fewer than three blocks.
    pub fn quietest(&self, lo: usize, hi: usize) -> usize {
        let hi = hi.min(self.total);
        let lo = lo.min(hi);
        let first = lo.div_ceil(FRAME);
        let last = hi / FRAME;
        // Block energy at frame i: frames i..i+BLOCK.
        let block = |i: usize| -> f64 {
            self.ms[i..i + BLOCK]
                .iter()
                .map(|v| f64::from(*v))
                .sum::<f64>()
                / BLOCK as f64
        };
        if last < first + 3 * BLOCK || last > self.ms.len() {
            return lo + (hi - lo) / 2;
        }
        let mut best = (f64::MAX, first + BLOCK);
        let mut i = first + BLOCK;
        while i + 2 * BLOCK <= last {
            let e = (block(i - BLOCK) + block(i) + block(i + BLOCK)) / 3.0;
            if e < best.0 {
                best = (e, i);
            }
            i += 1;
        }
        best.1 * FRAME + (BLOCK * FRAME) / 2
    }
}

/// Builds a [`LevelIndex`] from chunks of samples in order.
#[derive(Debug, Default)]
pub struct LevelBuilder {
    idx: LevelIndex,
    carry: Vec<f32>,
    zero_start: Option<usize>,
    pos: usize,
}

impl LevelBuilder {
    pub fn new() -> LevelBuilder {
        LevelBuilder::default()
    }

    /// Samples taken so far.
    pub fn samples(&self) -> usize {
        self.pos
    }

    pub fn push(&mut self, chunk: &[f32]) {
        self.track(chunk);
        let mut rest = chunk;
        if !self.carry.is_empty() {
            let take = (FRAME - self.carry.len()).min(rest.len());
            self.carry.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if self.carry.len() < FRAME {
                return;
            }
            let frame = std::mem::take(&mut self.carry);
            self.frame(&frame);
        }
        let (frames, tail) = rest.as_chunks::<FRAME>();
        for f in frames {
            self.frame(f);
        }
        self.carry.extend_from_slice(tail);
    }

    fn frame(&mut self, f: &[f32]) {
        self.idx
            .ms
            .push(f.iter().map(|s| s * s).sum::<f32>() / FRAME as f32);
        self.idx.silent.push(super::is_digital_silence(f));
    }

    /// Follows the sample-exact runs of digital silence.
    fn track(&mut self, s: &[f32]) {
        for (i, v) in s.iter().enumerate() {
            let zero = v.abs() < DIGITAL_ZERO;
            let at = self.pos + i;
            match (zero, self.zero_start) {
                (true, None) => self.zero_start = Some(at),
                (false, Some(a)) => {
                    if at - a >= MIN_ZERO_RUN {
                        self.idx.zero_runs.push(a..at);
                    }
                    self.zero_start = None;
                }
                _ => {}
            }
        }
        self.pos += s.len();
    }

    pub fn finish(mut self) -> LevelIndex {
        if let Some(a) = self.zero_start {
            if self.pos - a >= MIN_ZERO_RUN {
                self.idx.zero_runs.push(a..self.pos);
            }
        }
        self.idx.total = self.pos;
        self.idx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave(n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| ((i * 7919) % 1000) as f32 / 4000.0 - 0.125)
            .collect()
    }

    /// Any way of cutting the stream into chunks gives the same index.
    #[test]
    fn chunking_does_not_change_the_index() {
        let mut x = wave(16_000 * 6 + 123);
        x[20_000..20_000 + 24_000].iter_mut().for_each(|s| *s = 0.0);
        let whole = LevelIndex::from_samples(&x);
        for size in [1usize, 7, 319, 320, 321, 5_000, 99_999] {
            let mut b = LevelBuilder::new();
            for c in x.chunks(size) {
                b.push(c);
            }
            assert_eq!(b.finish(), whole, "chunk {size}");
        }
        assert_eq!(whole.total(), x.len());
        assert_eq!(whole.mean_squares().len(), x.len() / FRAME);
        assert_eq!(whole.zero_runs().len(), 1);
        assert_eq!(whole.zero_runs()[0], 20_000..44_000);
    }

    /// The quietest 100 ms is found where the dip is.
    #[test]
    fn quietest_finds_the_dip() {
        let mut x: Vec<f32> = vec![0.3; 16_000 * 30];
        let dip = 16_000 * 12 + 3_200;
        x[dip..dip + 4_000].iter_mut().for_each(|s| *s = 0.001);
        let idx = LevelIndex::from_samples(&x);
        let at = idx.quietest(16_000 * 10, 16_000 * 14);
        assert!((dip..dip + 4_000).contains(&at), "{at}");
    }

    #[test]
    fn short_stretches_fall_back_to_the_middle() {
        let idx = LevelIndex::from_samples(&wave(1_000));
        assert_eq!(idx.quietest(0, 1_000), 500);
    }
}
