//! Audio post-processing for editing and export (AUD-4, EDT-2): per-track gain and mute, the edit
//! timeline applied to audio (cuts skipped, speed changes time-stretched with the pitch kept,
//! muted above 2x), the mix on the session clock, EBU R128 loudness normalisation and a -1 dBTP
//! limiter. Pure and headless: samples in, samples out.
//!
//! The export pipeline calls [`mix_tracks`] with the tracks, `manifest.gaps` and the
//! [`Timeline`] of the edit list; the result is on the *output* timeline, ready to encode.
//! Pauses are not part of the output (REC-4): build the timeline from
//! `EditList::without_pauses(gaps)`, as the export does. A timeline that still contains a pause
//! gets silence there, so audio and video would drift against a picture that skips it.
//!
//! # Time
//!
//! A track's file starts at its first sample (`TrackInfo.start`, session time) and is compacted
//! at pauses (REC-4). Sample positions therefore come from [`cm_core::edit::session_to_file`]
//! of the session time minus that of the track start, never from "file time 0 is session 0".
//! A piece that starts before the track's first sample gets silence there.
//!
//! Whole tracks are held in memory (about 11 MB per minute of 48 kHz stereo f32).

mod limiter;
mod loudness;
mod stretch;

use cm_core::edit::{session_to_file, Timeline};
use cm_core::{CmError, MediaTime, PauseGap, TICKS_PER_SECOND};

pub use limiter::limit_true_peak;
pub use loudness::{integrated_lufs, true_peak_db, SILENCE_DB};
pub use stretch::stretch;

/// Gain range of the editor (AUD-4: -inf to +12 dB; -inf is `mute`).
pub const GAIN_DB_RANGE: (f64, f64) = cm_core::edit::AUDIO_GAIN_DB_RANGE;
/// Platform presets normalise to this (AUD-4).
pub const PLATFORM_LUFS: f64 = -14.0;
/// True-peak ceiling of the limiter (AUD-4).
pub const TRUE_PEAK_CEILING_DBTP: f64 = -1.0;

/// One audio file as read from the bundle: interleaved f32 samples.
#[derive(Debug, Clone, Copy)]
pub struct TrackAudio<'a> {
    pub samples: &'a [f32],
    pub channels: u16,
    pub sample_rate: u32,
    /// `TrackInfo.start`: session time of the file's first sample.
    pub start: MediaTime,
    pub gain_db: f64,
    pub mute: bool,
}

/// What the mix is rendered to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MixParams {
    pub sample_rate: u32,
    /// 1 or 2. Mono sources are duplicated to stereo, stereo sources averaged to mono.
    pub out_channels: u16,
    /// Integrated loudness target (`-14` for platform presets); `None` leaves the level alone
    /// (the "Source" preset). The limiter always runs.
    pub loudness_lufs: Option<f64>,
    pub true_peak_dbtp: f64,
    /// A mix that is only listened to (the editor's preview) and never measured or written: the
    /// loudness and true-peak measurements are skipped (`integrated_lufs` is `None` and
    /// `true_peak_dbtp` is the sample peak in dBFS) and the true-peak limiter is replaced by a
    /// soft clip that only touches samples above [`SOFT_KNEE`] and never passes the ceiling.
    /// On a long recording the limiter's oversampling and the measurements took 45 s and 12 GB
    /// for 88 minutes of speech, and until the mix was ready Play was silent. The exporter leaves
    /// this off.
    pub preview: bool,
    /// Length of the crossfade at a cut, ms (AU-4, 0.3.8): the two sides of a cut are joined by a
    /// crossfade centred on the join, made from the material on both sides of the cut, so the
    /// output is exactly as long as before and the transcript and the picture keep their times.
    /// It applies to the preview and to the export alike, because both are this mix. 0 gives the
    /// short fade out and in of every join that earlier versions had. Speed changes and joins of
    /// pieces that follow each other in the source keep that short fade (or none).
    pub join_crossfade_ms: f64,
}

/// The crossfade a cut gets unless the caller says otherwise.
pub const JOIN_CROSSFADE_MS: f64 = 12.0;

impl Default for MixParams {
    fn default() -> Self {
        MixParams {
            sample_rate: crate::TRACK_RATE,
            out_channels: 2,
            loudness_lufs: None,
            true_peak_dbtp: TRUE_PEAK_CEILING_DBTP,
            preview: false,
            join_crossfade_ms: JOIN_CROSSFADE_MS,
        }
    }
}

/// Linear level above which a preview mix is soft-clipped (about -2 dBFS).
pub const SOFT_KNEE: f32 = 0.8;

/// Keeps `samples` under `ceiling` (linear) without a true-peak limiter: levels up to
/// [`SOFT_KNEE`] pass unchanged, louder ones bend smoothly towards the ceiling.
fn soft_clip(samples: &mut [f32], ceiling: f32) {
    if ceiling <= SOFT_KNEE {
        samples
            .iter_mut()
            .for_each(|v| *v = v.clamp(-ceiling, ceiling));
        return;
    }
    let room = ceiling - SOFT_KNEE;
    for v in samples.iter_mut() {
        let a = v.abs();
        if a > SOFT_KNEE {
            *v = v.signum() * (SOFT_KNEE + room * ((a - SOFT_KNEE) / room).tanh());
        }
    }
}

/// The finished mix on the output timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct MixedAudio {
    /// Interleaved samples, `out_channels` per frame.
    pub samples: Vec<f32>,
    pub channels: u16,
    pub sample_rate: u32,
    /// Gain added to reach the loudness target, in dB (0 when not normalising).
    pub normalise_gain_db: f64,
    /// Measured after normalising and limiting; `None` for silence.
    pub integrated_lufs: Option<f64>,
    pub true_peak_dbtp: f64,
}

/// Linear gain of a level in dB; at or below the range floor is silence.
pub fn db_to_gain(db: f64) -> f32 {
    if db <= GAIN_DB_RANGE.0 {
        0.0
    } else {
        10f64.powf(db / 20.0) as f32
    }
}

fn frames_at(t_ticks: i64, rate: u32) -> i64 {
    (t_ticks as f64 * f64::from(rate) / TICKS_PER_SECOND as f64).round() as i64
}

fn convert_channels(x: &[f32], from: usize, to: usize) -> Vec<f32> {
    match (from, to) {
        (a, b) if a == b => x.to_vec(),
        (1, 2) => x.iter().flat_map(|v| [*v, *v]).collect(),
        (2, 1) => x.chunks(2).map(|f| (f[0] + f[1]) * 0.5).collect(),
        _ => Vec::new(),
    }
}

/// `frames` frames of `x` from signed frame position `at`, zeros outside the file.
fn extract(x: &[f32], channels: usize, at: i64, frames: usize) -> Vec<f32> {
    let total = (x.len() / channels) as i64;
    let mut out = vec![0f32; frames * channels];
    let from = at.max(0);
    let to = (at + frames as i64).min(total);
    if to > from {
        let dst = ((from - at) as usize) * channels;
        let src = &x[from as usize * channels..to as usize * channels];
        out[dst..dst + src.len()].copy_from_slice(src);
    }
    out
}

fn fade(buf: &mut [f32], channels: usize, rate: u32, fade_in: bool, fade_out: bool) {
    let frames = buf.len() / channels;
    let n = ((f64::from(rate) * 0.002) as usize).min(frames / 2);
    for i in 0..n {
        let g = i as f32 / n as f32;
        for c in 0..channels {
            if fade_in {
                buf[i * channels + c] *= g;
            }
            if fade_out {
                buf[(frames - 1 - i) * channels + c] *= g;
            }
        }
    }
}

fn check_track(t: &TrackAudio<'_>, p: &MixParams) -> Result<(), CmError> {
    if !(1..=2).contains(&p.out_channels) {
        return Err(CmError::invalid_input("out_channels must be 1 or 2"));
    }
    if !(1..=2).contains(&t.channels) {
        return Err(CmError::invalid_input(format!(
            "an audio track has {} channels; only mono and stereo are supported",
            t.channels
        )));
    }
    if t.sample_rate != p.sample_rate {
        return Err(CmError::invalid_input(format!(
            "an audio track is {} Hz but the mix is {} Hz",
            t.sample_rate, p.sample_rate
        )));
    }
    if !t.gain_db.is_finite() || t.gain_db > GAIN_DB_RANGE.1 {
        return Err(CmError::invalid_input(format!(
            "gain must be at most {} dB",
            GAIN_DB_RANGE.1
        )));
    }
    Ok(())
}

/// `from..to` (session time) of a track on the output: read through the pause gaps, stretched
/// to `out_frames`.
fn render_range(
    t: &TrackAudio<'_>,
    gaps: &[PauseGap],
    (from, to): (MediaTime, MediaTime),
    out_frames: usize,
    out_channels: usize,
) -> Vec<f32> {
    let channels = usize::from(t.channels);
    let origin = session_to_file(gaps, t.start).ticks();
    let a = frames_at(session_to_file(gaps, from).ticks() - origin, t.sample_rate);
    let b = frames_at(session_to_file(gaps, to).ticks() - origin, t.sample_rate);
    let in_frames = (b - a).max(0) as usize;
    if in_frames == 0 {
        return vec![0.0; out_frames * out_channels];
    }
    let src = convert_channels(
        &extract(t.samples, channels, a, in_frames),
        channels,
        out_channels,
    );
    // Same length in and out is speed 1, where `stretch` only copies: keep the buffer.
    if src.len() == out_frames * out_channels {
        return src;
    }
    stretch(
        &src,
        out_channels,
        in_frames as f64 / out_frames.max(1) as f64,
        out_frames,
    )
}

/// The parts of `from..to` outside the pause gaps. A pause has no samples in any media file, so
/// it stays silent on the output while the timeline keeps its length.
fn outside_gaps(gaps: &[PauseGap], from: MediaTime, to: MediaTime) -> Vec<(MediaTime, MediaTime)> {
    let mut parts = vec![(from, to)];
    for g in gaps {
        parts = parts
            .into_iter()
            .flat_map(|(a, b)| {
                if g.to <= a || g.from >= b {
                    vec![(a, b)]
                } else {
                    let mut v = Vec::new();
                    if g.from > a {
                        v.push((a, g.from));
                    }
                    if g.to < b {
                        v.push((g.to, b));
                    }
                    v
                }
            })
            .collect();
    }
    parts
}

/// Renders one track onto the output timeline: pieces in order, cuts skipped, each at its speed
/// (muted where the timeline says so or `mute` is set), `gain_db` applied, `out_channels` wide.
/// The result is as long as the timeline and silent where the track has no samples.
pub fn render_track(
    track: &TrackAudio<'_>,
    gaps: &[PauseGap],
    timeline: &Timeline,
    params: &MixParams,
) -> Result<Vec<f32>, CmError> {
    check_track(track, params)?;
    let out_channels = usize::from(params.out_channels);
    let rate = params.sample_rate;
    let total = frames_at(timeline.duration().ticks(), rate).max(0) as usize;
    let mut out = vec![0f32; total * out_channels];
    let gain = db_to_gain(track.gain_db);
    if track.mute || gain == 0.0 {
        return Ok(out);
    }
    let pieces = timeline.pieces();
    let xfade = crossfade_joins(pieces, gaps, params);
    for (i, piece) in pieces.iter().enumerate() {
        if !piece.audio {
            continue;
        }
        // A jump in the source (a cut, a speed change) gets a short fade so it does not click.
        let joins_prev = i > 0
            && pieces[i - 1].audio
            && pieces[i - 1].source.to == piece.source.from
            && (pieces[i - 1].factor - piece.factor).abs() < 1e-9;
        let joins_next = pieces.get(i + 1).is_some_and(|n| {
            n.audio && n.source.from == piece.source.to && (n.factor - piece.factor).abs() < 1e-9
        });
        let parts = outside_gaps(gaps, piece.source.from, piece.source.to);
        for (a, b) in &parts {
            let at = |t: MediaTime| {
                piece.out_start
                    + MediaTime::from_ticks(
                        ((t - piece.source.from).ticks() as f64 / piece.factor).round() as i64,
                    )
            };
            let n0 = frames_at(at(*a).ticks(), rate).max(0) as usize;
            let n1 = (frames_at(at(*b).ticks(), rate).max(0) as usize).min(total);
            if n1 <= n0 {
                continue;
            }
            let mut buf = render_range(track, gaps, (*a, *b), n1 - n0, out_channels);
            let whole = parts.len() == 1;
            // A cut that is crossfaded is faded by the crossfade, not by the short fade.
            let xf_prev = xfade.get(i).copied().unwrap_or(false);
            let xf_next = xfade.get(i + 1).copied().unwrap_or(false);
            fade(
                &mut buf,
                out_channels,
                rate,
                !(whole && joins_prev) && !xf_prev,
                !(whole && joins_next) && !xf_next,
            );
            for (o, v) in out[n0 * out_channels..n1 * out_channels]
                .iter_mut()
                .zip(&buf)
            {
                *o = v * gain;
            }
        }
    }
    // The cuts: each join is a crossfade centred on it.
    let half = crossfade_half_frames(rate, params);
    for (i, on) in xfade.iter().enumerate() {
        if !*on || i == 0 {
            continue;
        }
        let (a, b) = (&pieces[i - 1], &pieces[i]);
        let join = frames_at(b.out_start.ticks(), rate).max(0) as usize;
        let a_len = frames_at(a.out_len.ticks(), rate).max(0) as usize;
        let b_len = frames_at(b.out_len.ticks(), rate).max(0) as usize;
        let h = half
            .min(join)
            .min(total.saturating_sub(join))
            .min(a_len / 2)
            .min(b_len / 2);
        if h == 0 {
            continue;
        }
        let dur = MediaTime::from_ticks(
            (h as f64 / f64::from(rate) * TICKS_PER_SECOND as f64).round() as i64,
        );
        // Nothing to read before the start of the recording.
        if b.source.from < dur {
            continue;
        }
        // What the first piece would have played had the cut not been made, and what the second
        // would have played before it began.
        let a_ext = render_range(
            track,
            gaps,
            (a.source.to, a.source.to + dur),
            h,
            out_channels,
        );
        let b_pre = render_range(
            track,
            gaps,
            (b.source.from - dur, b.source.from),
            h,
            out_channels,
        );
        for k in 0..2 * h {
            // Raised cosine: the two gains add up to one, so a join between identical material
            // is not heard at all.
            let x = (k as f32 + 0.5) / (2 * h) as f32;
            let g_in = 0.5 - 0.5 * (std::f32::consts::PI * x).cos();
            let g_out = 1.0 - g_in;
            let frame = join - h + k;
            for c in 0..out_channels {
                let at = frame * out_channels + c;
                let (from_a, from_b) = if k < h {
                    (out[at], b_pre[k * out_channels + c] * gain)
                } else {
                    (a_ext[(k - h) * out_channels + c] * gain, out[at])
                };
                out[at] = from_a * g_out + from_b * g_in;
            }
        }
    }
    Ok(out)
}

/// Half the crossfade, in frames.
fn crossfade_half_frames(rate: u32, params: &MixParams) -> usize {
    if params.join_crossfade_ms.is_finite() && params.join_crossfade_ms > 0.0 {
        (f64::from(rate) * params.join_crossfade_ms / 1000.0 / 2.0).round() as usize
    } else {
        0
    }
}

/// For each piece, whether its start is a cut that gets a crossfade: both sides play audio at
/// normal speed, the source jumps (a cut, not two pieces that follow each other), no pause gap
/// splits either of them, and the output is contiguous. Index 0 is never a join.
fn crossfade_joins(
    pieces: &[cm_core::edit::Piece],
    gaps: &[PauseGap],
    params: &MixParams,
) -> Vec<bool> {
    let enabled = crossfade_half_frames(params.sample_rate, params) > 0;
    let whole =
        |p: &cm_core::edit::Piece| outside_gaps(gaps, p.source.from, p.source.to).len() == 1;
    pieces
        .iter()
        .enumerate()
        .map(|(i, b)| {
            enabled && i > 0 && {
                let a = &pieces[i - 1];
                a.audio
                    && b.audio
                    && a.source.to != b.source.from
                    && (a.factor - 1.0).abs() < 1e-9
                    && (b.factor - 1.0).abs() < 1e-9
                    && a.out_start + a.out_len == b.out_start
                    && whole(a)
                    && whole(b)
            }
        })
        .collect()
}

/// Mixes `tracks` on the output timeline, then normalises to `params.loudness_lufs` (if set) and
/// limits to `params.true_peak_dbtp`. Tracks shorter than the video are padded with silence.
pub fn mix_tracks(
    tracks: &[TrackAudio<'_>],
    gaps: &[PauseGap],
    timeline: &Timeline,
    params: &MixParams,
) -> Result<MixedAudio, CmError> {
    let channels = usize::from(params.out_channels);
    let total = frames_at(timeline.duration().ticks(), params.sample_rate).max(0) as usize;
    // The first track's render is the mix (no second buffer of the whole recording); the others
    // are added to it.
    let mut mix: Option<Vec<f32>> = None;
    for t in tracks {
        let rendered = render_track(t, gaps, timeline, params)?;
        match mix.as_mut() {
            None => mix = Some(rendered),
            Some(m) => {
                for (m, v) in m.iter_mut().zip(&rendered) {
                    *m += v;
                }
            }
        }
    }
    let mut mix = mix.unwrap_or_else(|| vec![0f32; total * channels]);
    let rate = params.sample_rate;
    let mut applied = 0.0;
    // Measure only when there is a target (the measurement is a full pass over the mix).
    let measured = params
        .loudness_lufs
        .and_then(|target| integrated_lufs(&mix, channels, rate).map(|now| (target, now)));
    if let Some((target, now)) = measured {
        // Limiting lowers the level a little, so close the gap in up to three rounds.
        let mut current = now;
        for _ in 0..3 {
            let step = target - current;
            if step.abs() < 0.1 {
                break;
            }
            let g = 10f64.powf(step / 20.0) as f32;
            mix.iter_mut().for_each(|v| *v *= g);
            applied += step;
            limit_true_peak(&mut mix, channels, rate, params.true_peak_dbtp);
            match integrated_lufs(&mix, channels, rate) {
                Some(l) => current = l,
                None => break,
            }
        }
    }
    if params.preview {
        let peak = mix.iter().fold(0f32, |p, v| p.max(v.abs()));
        let ceiling = 10f64.powf(params.true_peak_dbtp / 20.0) as f32;
        if peak > SOFT_KNEE {
            soft_clip(&mut mix, ceiling);
        }
        let peak = mix.iter().fold(0f32, |p, v| p.max(v.abs()));
        return Ok(MixedAudio {
            integrated_lufs: None,
            true_peak_dbtp: if peak > 0.0 {
                20.0 * f64::from(peak).log10()
            } else {
                SILENCE_DB
            },
            samples: mix,
            channels: params.out_channels,
            sample_rate: rate,
            normalise_gain_db: applied,
        });
    }
    limit_true_peak(&mut mix, channels, rate, params.true_peak_dbtp);
    Ok(MixedAudio {
        integrated_lufs: integrated_lufs(&mix, channels, rate),
        true_peak_dbtp: true_peak_db(&mix, channels),
        samples: mix,
        channels: params.out_channels,
        sample_rate: rate,
        normalise_gain_db: applied,
    })
}

#[cfg(test)]
mod tests;
