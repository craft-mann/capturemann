//! Audio export (VOC-2): the recording's audio tracks with the edit list applied (trim, cuts,
//! speed, pauses), mixed or isolated, loudness-normalised and written as M4A or WAV. No video is
//! read or encoded, so the same code serves a `kind: "audio"` bundle and "Export audio only" of a
//! screen recording.
//!
//! * [`plan_audio`] reads the manifest and the bundle folder (which audio files exist decides what
//!   there is to export; it does not look at the capture kind) and builds an [`AudioPlan`]: the
//!   FFmpeg inputs, the cut/stretch/mix graph from [`crate::edit_plan::audio_graph`] (the very
//!   code the video export uses, so both cut identically) and the output length.
//! * [`measure_args`] and [`encode_args`] turn a plan into FFmpeg argument lists. They are pure and
//!   unit tested without FFmpeg.
//! * [`export_audio`] runs them: **two-pass `loudnorm`** (pass 1 measures the edited mix, pass 2
//!   applies the measured values in linear mode, so speech keeps its dynamics and the result lands
//!   within a fraction of a LU of the target), then writes through a `.part` file and renames.
//!   When the measurement cannot be read (silence, an FFmpeg without JSON output) the second
//!   pass falls back to the single-pass dynamic `loudnorm`.
//!
//! Mixing is `amix` with `normalize=0` (a plain sum, followed by `alimiter` at 0.97 so a loud sum
//! cannot clip; the loudness stage then sets the level), or the FFmpeg default when `normalize`
//! is unavailable. M4A is AAC-LC 48 kHz, 128 kbps mono or 192 kbps stereo; WAV is 48 kHz 24-bit.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use cm_core::{CmError, EditContext, EditList, MediaTime, PauseGap};
use serde_json::{json, Value};

use crate::edit_plan::{audio_graph, secs_of, AudioKind, AudioProcessor, AudioSource};
use crate::graph::{secs, AUDIO_BPS_MONO, AUDIO_BPS_STEREO, AUDIO_RATE};
use crate::quick::{file_stem, io_err, sweep_stale, Cleanup, ExportError, EXPORTS_DIR};
use crate::run::{failure_error, run_ffmpeg, RunError};
use crate::timeline::gaps_from_json;
use crate::tools::{probe_caps, Tools};

/// The default loudness target (LUFS) of an audio export.
pub const DEFAULT_LOUDNESS_LUFS: f64 = -16.0;
/// True-peak ceiling (dBTP) and loudness range handed to `loudnorm`.
const TRUE_PEAK_DBTP: f64 = -1.5;
/// Sample-peak ceiling (dBFS) of the limiter that lifts a quiet recording to the target when the
/// true-peak ceiling would stop `loudnorm` (about half a dB under the true-peak ceiling, for the
/// peaks the encoder adds).
const LIMITER_CEILING_DBFS: f64 = -2.0;
/// The most gain (dB) the limiter path applies: further up only noise comes up.
const MAX_LIMITER_GAIN_DB: f64 = 30.0;
/// How far under the target (LU) an export may land before the limiter path tries again.
const LIMITER_TOLERANCE_LU: f64 = 0.3;
const LOUDNESS_RANGE: f64 = 11.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AudioFormat {
    #[default]
    M4a,
    Wav,
}

impl AudioFormat {
    pub fn extension(self) -> &'static str {
        match self {
            AudioFormat::M4a => "m4a",
            AudioFormat::Wav => "wav",
        }
    }

    pub fn as_str(self) -> &'static str {
        self.extension()
    }

    pub fn parse(s: &str) -> Option<AudioFormat> {
        match s {
            "m4a" => Some(AudioFormat::M4a),
            "wav" => Some(AudioFormat::Wav),
            _ => None,
        }
    }

    /// The encoder FFmpeg needs.
    pub fn encoder(self) -> &'static str {
        match self {
            AudioFormat::M4a => "aac",
            AudioFormat::Wav => "pcm_s24le",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrackChoice {
    #[default]
    Mix,
    Mic,
    System,
}

impl TrackChoice {
    pub fn as_str(self) -> &'static str {
        match self {
            TrackChoice::Mix => "mix",
            TrackChoice::Mic => "mic",
            TrackChoice::System => "system",
        }
    }

    pub fn parse(s: &str) -> Option<TrackChoice> {
        match s {
            "mix" => Some(TrackChoice::Mix),
            "mic" => Some(TrackChoice::Mic),
            "system" => Some(TrackChoice::System),
            _ => None,
        }
    }
}

/// What to export. `loudness_lufs: None` leaves the level alone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioOptions {
    pub format: AudioFormat,
    pub tracks: TrackChoice,
    pub loudness_lufs: Option<f64>,
}

impl Default for AudioOptions {
    fn default() -> Self {
        AudioOptions {
            format: AudioFormat::M4a,
            tracks: TrackChoice::Mix,
            loudness_lufs: Some(DEFAULT_LOUDNESS_LUFS),
        }
    }
}

impl AudioOptions {
    /// The default loudness for a format: on for M4A, off for WAV (an archive copy), unless asked.
    pub fn default_loudness(format: AudioFormat) -> Option<f64> {
        match format {
            AudioFormat::M4a => Some(DEFAULT_LOUDNESS_LUFS),
            AudioFormat::Wav => None,
        }
    }
}

/// Everything decided before FFmpeg runs.
#[derive(Debug, Clone)]
pub struct AudioPlan {
    pub inputs: Vec<PathBuf>,
    /// The `-filter_complex` string ending in `[outa]` (without loudness).
    pub graph: String,
    pub channels: u32,
    /// Output length in seconds.
    pub duration_s: f64,
    pub title: String,
    /// `YYYY-MM-DD` of the recording, for the date tag.
    pub date: Option<String>,
    /// File names (in the bundle) that feed the export.
    pub files: Vec<String>,
    /// Chapters of an M4A export (0.3.9): the recording's markers on the output timeline, as
    /// `(start in seconds, title)`, sorted. Empty when the recording has none, or the edit list
    /// removed them all.
    pub chapters: Vec<(f64, String)>,
    /// The `ffmetadata` file [`export_audio`] writes for [`AudioPlan::chapters`] (a temporary
    /// file next to the output); `None` until then.
    pub chapters_file: Option<PathBuf>,
}

/// The text of an `ffmetadata` file that gives an M4A its chapters: `(start, title)` as made by
/// [`plan_audio`], `total_s` the output length. A chapter ends where the next starts, the last at
/// `total_s`; a recording that does not start with a marker gets a first chapter from 0
/// called `first_title`.
pub fn chapters_ffmetadata(chapters: &[(f64, String)], total_s: f64, first_title: &str) -> String {
    let mut list: Vec<(f64, String)> = chapters.to_vec();
    if list.first().is_none_or(|c| c.0 > 0.5) {
        list.insert(0, (0.0, first_title.to_owned()));
    }
    // FFmpeg's ffmetadata reader treats a backslash that ends a line as a continuation even
    // when it is itself escaped, which swallows the next chapter lines (Q-9): a title never
    // ends in one.
    let esc = |t: &str| {
        t.trim_end_matches('\\')
            .replace('\\', "\\\\")
            .replace('=', "\\=")
            .replace(';', "\\;")
            .replace('#', "\\#")
            .replace('\n', " ")
    };
    let mut out = String::from(";FFMETADATA1\n");
    for (i, (start, title)) in list.iter().enumerate() {
        let end = list.get(i + 1).map_or(total_s, |n| n.0);
        let (a, b) = (
            (start * 1000.0).round() as i64,
            (end * 1000.0).round() as i64,
        );
        if b <= a {
            continue;
        }
        out.push_str(&format!(
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART={a}\nEND={b}\ntitle={}\n",
            esc(title)
        ));
    }
    out
}

/// The markers of a manifest as chapters on the output timeline (see [`AudioPlan::chapters`]):
/// recorded time to session time through the pause gaps, then through the edit timeline; a marker in
/// cut-out material is dropped; two markers closer than 2 s keep the first.
fn marker_chapters(
    manifest: &Value,
    gaps: &[PauseGap],
    tl: &cm_core::Timeline,
) -> Vec<(f64, String)> {
    let Some(list) = manifest.get("markers").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut found: Vec<(f64, String)> = Vec::new();
    for (i, m) in list.iter().enumerate() {
        let Some(at) = m.get("at").and_then(Value::as_i64) else {
            continue;
        };
        let session = recorded_to_session(gaps, MediaTime::from_ticks(at));
        let Some(out) = tl.source_to_output(session) else {
            continue;
        };
        let title = m
            .get("label")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map_or_else(|| format!("Marker {}", i + 1), str::to_owned);
        found.push((secs_of(out), title));
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut kept: Vec<(f64, String)> = Vec::new();
    for c in found {
        if kept.last().is_none_or(|l| c.0 - l.0 >= 2.0) {
            kept.push(c);
        }
    }
    kept
}

/// Session time of a recorded time (the pauses taken out): each pause before it adds its length.
fn recorded_to_session(gaps: &[PauseGap], recorded: MediaTime) -> MediaTime {
    let mut sorted: Vec<&PauseGap> = gaps.iter().collect();
    sorted.sort_by_key(|g| g.from);
    let mut shift = 0i64;
    for g in sorted {
        if recorded.ticks() > g.from.ticks() - shift {
            shift += (g.to - g.from).ticks();
        } else {
            break;
        }
    }
    MediaTime::from_ticks(recorded.ticks() + shift)
}

struct Found {
    kind: AudioKind,
    file: String,
    start: i64,
    channels: u32,
}

fn track_entry(m: &Value, name: &str) -> Option<Value> {
    let t = m.get("tracks")?.get(name)?;
    if t.get("missing").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    Some(t.clone())
}

/// The audio file of a track: the manifest's, adjusted by the `denoise` choice of the edit list,
/// and only when it exists in the bundle. Without a manifest entry the conventional names are
/// tried (`mic.denoised.wav`, `mic.wav`, `system.wav`), so a bundle is recognised by its files.
fn find_track(bundle: &Path, m: &Value, kind: AudioKind, denoise: Option<bool>) -> Option<Found> {
    let (name, default_channels) = match kind {
        AudioKind::Mic => ("mic", 1u32),
        AudioKind::System => ("system", 2u32),
    };
    let entry = track_entry(m, name);
    let mut candidates: Vec<String> = Vec::new();
    if let Some(e) = &entry {
        let file = e.get("file").and_then(Value::as_str).map(str::to_owned);
        let raw = e.get("raw_file").and_then(Value::as_str).map(str::to_owned);
        match (kind, denoise) {
            (AudioKind::Mic, Some(false)) => candidates.extend(raw.clone()),
            (AudioKind::Mic, Some(true)) => candidates.push("mic.denoised.wav".into()),
            _ => {}
        }
        candidates.extend(file);
        candidates.extend(raw);
    }
    match kind {
        AudioKind::Mic => {
            candidates.push("mic.denoised.wav".into());
            candidates.push("mic.wav".into());
        }
        AudioKind::System => candidates.push("system.wav".into()),
    }
    let file = candidates.into_iter().find(|f| {
        !f.contains('/') && !f.contains('\\') && !f.contains("..") && bundle.join(f).is_file()
    })?;
    let t = entry.unwrap_or(Value::Null);
    Some(Found {
        kind,
        file,
        start: t.get("start").and_then(Value::as_i64).unwrap_or(0),
        channels: t
            .get("channels")
            .and_then(Value::as_u64)
            .and_then(|c| u32::try_from(c).ok())
            .filter(|c| (1..=2).contains(c))
            .unwrap_or(default_channels),
    })
}

/// Pause gaps in session time, from the manifest (top level, else a track's own list).
fn session_gaps(m: &Value) -> Vec<PauseGap> {
    let mut g = gaps_from_json(m.get("gaps"));
    if g.is_empty() {
        let tracks = m.get("tracks");
        'outer: for (track, keys) in [
            ("screen", ["pauses", "gaps"]),
            ("cursor", ["pauses", "pause_gaps"]),
            ("mic", ["pauses", "gaps"]),
        ] {
            for key in keys {
                let found =
                    gaps_from_json(tracks.and_then(|t| t.get(track)).and_then(|t| t.get(key)));
                if !found.is_empty() {
                    g = found;
                    break 'outer;
                }
            }
        }
    }
    g.into_iter()
        .map(|(a, b)| PauseGap {
            from: MediaTime::from_ticks(a),
            to: MediaTime::from_ticks(b),
        })
        .collect()
}

/// Gains and mutes of `edits[0].audio` as filters on each track, and `atempo` stretching.
struct MixProcessor {
    mic: Vec<String>,
    system: Vec<String>,
}

impl MixProcessor {
    fn new(a: &cm_core::edit::AudioMix) -> MixProcessor {
        let chain = |gain: f64, mute: bool| {
            if mute {
                vec!["volume=0".to_owned()]
            } else if gain.abs() > 1e-9 {
                vec![format!("volume={}dB", secs(gain))]
            } else {
                Vec::new()
            }
        };
        MixProcessor {
            mic: chain(a.mic_gain_db, a.mic_mute),
            system: chain(a.system_gain_db, a.system_mute),
        }
    }
}

impl AudioProcessor for MixProcessor {
    fn stretch(&self, factor: f64) -> Vec<String> {
        crate::edit_plan::FfmpegAudio.stretch(factor)
    }

    fn track(&self, kind: AudioKind) -> Vec<String> {
        match kind {
            AudioKind::Mic => self.mic.clone(),
            AudioKind::System => self.system.clone(),
        }
    }
}

/// Reads the manifest and the bundle folder and builds the audio graph. `amix_normalize` is
/// `Caps::amix_normalize` of the FFmpeg that will run it (`true` on FFmpeg 4.4+, where the sum is
/// requested with `normalize=0`).
pub fn plan_audio(
    bundle: &Path,
    manifest: &Value,
    opts: &AudioOptions,
    amix_normalize: bool,
) -> Result<AudioPlan, CmError> {
    let gaps = session_gaps(manifest);
    // The end of the recording is the last sample of any track, picture tracks included.
    let end = manifest
        .get("tracks")
        .and_then(Value::as_object)
        .map(|o| {
            o.values()
                .filter_map(|t| t.get("end").and_then(Value::as_i64))
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0)
        .max(
            manifest
                .get("duration")
                .and_then(Value::as_i64)
                .unwrap_or(0),
        );
    let cx = EditContext {
        end: MediaTime::from_ticks(end),
        live_at: manifest
            .get("live_at")
            .and_then(Value::as_i64)
            .map(MediaTime::from_ticks),
        gaps: &gaps,
    };
    let entry = manifest.get("edits").and_then(|e| e.get(0));
    let full = EditList::full(&cx);
    let list = entry.map_or_else(|| full.clone(), |e| EditList::from_json(e, &cx));
    let list = list.without_pauses(&gaps);

    let mut found: Vec<Found> = Vec::new();
    let want_mic = matches!(opts.tracks, TrackChoice::Mix | TrackChoice::Mic);
    let want_system = matches!(opts.tracks, TrackChoice::Mix | TrackChoice::System);
    if want_mic {
        found.extend(find_track(
            bundle,
            manifest,
            AudioKind::Mic,
            list.audio.denoise,
        ));
    }
    if want_system {
        found.extend(find_track(bundle, manifest, AudioKind::System, None));
    }
    if found.is_empty() {
        return Err(CmError::invalid_input(match opts.tracks {
            TrackChoice::Mix => "This capture has no audio track to export.",
            TrackChoice::Mic => "This capture has no microphone track to export.",
            TrackChoice::System => "This capture has no system audio track to export.",
        }));
    }

    let tl = list.timeline();
    if tl.duration() < cm_core::MIN_OUTPUT {
        return Err(CmError::invalid_input("Nothing left to export"));
    }
    let channels = found.iter().map(|f| f.channels).max().unwrap_or(1);
    let layout = if channels >= 2 { "stereo" } else { "mono" };
    let mut inputs = Vec::new();
    let mut sources = Vec::new();
    for f in &found {
        inputs.push(bundle.join(&f.file));
        sources.push(AudioSource {
            kind: f.kind,
            input: inputs.len() - 1,
            start: MediaTime::from_ticks(f.start),
        });
    }
    // Isolating a track is not muting the other one: a muted mic still counts when asked for.
    let proc = MixProcessor::new(&list.audio);
    let graph = audio_graph(&tl, &gaps, &sources, layout, amix_normalize, &proc)
        .ok_or_else(|| CmError::invalid_input("This capture has no audio track to export."))?;
    let date = manifest
        .get("created")
        .and_then(Value::as_str)
        .and_then(|c| c.get(..10))
        .filter(|d| d.len() == 10 && d.as_bytes()[4] == b'-' && d.as_bytes()[7] == b'-')
        .map(str::to_owned);
    Ok(AudioPlan {
        inputs,
        graph,
        channels,
        duration_s: secs_of(tl.duration()),
        title: manifest
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Recording")
            .to_owned(),
        date,
        files: found.into_iter().map(|f| f.file).collect(),
        chapters: if opts.format == AudioFormat::M4a {
            marker_chapters(manifest, &gaps, &tl)
        } else {
            Vec::new()
        },
        chapters_file: None,
    })
}

/// What pass 1 of `loudnorm` measured.
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    pub input_i: f64,
    pub input_tp: f64,
    pub input_lra: f64,
    pub input_thresh: f64,
    pub target_offset: f64,
}

/// Reads the JSON block `loudnorm=print_format=json` prints at the end of stderr. `None` when it
/// is missing or any value is not finite (digital silence measures as `-inf`).
pub fn parse_measured(stderr: &str) -> Option<Measured> {
    let end = stderr.rfind('}')?;
    let start = stderr[..end].rfind('{')?;
    let v: Value = serde_json::from_str(&stderr[start..=end]).ok()?;
    let num = |k: &str| -> Option<f64> {
        let x = v.get(k)?;
        let n = x
            .as_f64()
            .or_else(|| x.as_str().and_then(|s| s.trim().parse::<f64>().ok()))?;
        n.is_finite().then_some(n)
    };
    Some(Measured {
        input_i: num("input_i")?,
        input_tp: num("input_tp")?,
        input_lra: num("input_lra")?,
        input_thresh: num("input_thresh")?,
        target_offset: num("target_offset")?,
    })
}

/// The `loudnorm` filter for a target, with pass-1 values when available (linear mode).
pub fn loudnorm_filter(target: f64, measured: Option<&Measured>, json_print: bool) -> String {
    let mut f = format!(
        "loudnorm=I={}:TP={}:LRA={}",
        secs(target),
        secs(TRUE_PEAK_DBTP),
        secs(LOUDNESS_RANGE)
    );
    if let Some(m) = measured {
        f.push_str(&format!(
            ":measured_I={}:measured_TP={}:measured_LRA={}:measured_thresh={}:offset={}:linear=true",
            secs(m.input_i),
            secs(m.input_tp),
            secs(m.input_lra),
            secs(m.input_thresh),
            secs(m.target_offset)
        ));
    }
    if json_print {
        f.push_str(":print_format=json");
    }
    f
}

fn input_args(plan: &AudioPlan) -> Vec<String> {
    let mut args: Vec<String> = ["-hide_banner", "-nostdin", "-y", "-nostats"]
        .map(String::from)
        .to_vec();
    for p in &plan.inputs {
        args.push("-i".into());
        args.push(p.to_string_lossy().into_owned());
    }
    args
}

/// Pass 1: decode, cut, mix and measure; nothing is written.
pub fn measure_args(plan: &AudioPlan, target: f64) -> Vec<String> {
    let mut args = input_args(plan);
    args.extend(["-loglevel".into(), "info".into()]);
    args.extend([
        "-filter_complex".into(),
        format!(
            "{};[outa]{}[m]",
            plan.graph,
            loudnorm_filter(target, None, true)
        ),
    ]);
    args.extend(["-map", "[m]", "-f", "null", "-"].map(String::from));
    args
}

/// The encoding pass. `loudness` is the target with the pass-1 values, or `None` for no
/// normalisation; `out` is written as `format` whatever its extension.
pub fn encode_args(
    plan: &AudioPlan,
    opts: &AudioOptions,
    measured: Option<&Measured>,
    out: &Path,
) -> Vec<String> {
    encode_args_gain(plan, opts, measured, None, out)
}

/// The gain stage of a quiet recording whose peaks keep `loudnorm` from reaching the target
/// (Q-4): `gain_db` of plain gain, then a limiter at [`LIMITER_CEILING_DBFS`] that takes the
/// peaks down instead of leaving the whole recording below the target.
pub fn limited_gain_filter(gain_db: f64) -> String {
    format!(
        "volume={}dB,alimiter=limit={:.4}:attack=5:release=60:level=disabled",
        secs(gain_db),
        10f64.powf(LIMITER_CEILING_DBFS / 20.0)
    )
}

/// [`encode_args`] with `limit_gain_db`: the limiter path instead of `loudnorm` (see
/// [`limited_gain_filter`]); `None` is the normal path.
pub fn encode_args_gain(
    plan: &AudioPlan,
    opts: &AudioOptions,
    measured: Option<&Measured>,
    limit_gain_db: Option<f64>,
    out: &Path,
) -> Vec<String> {
    let mut args = input_args(plan);
    // The chapters come from one more input, an `ffmetadata` file (M4A only).
    let chapters_input = (opts.format == AudioFormat::M4a)
        .then_some(plan.chapters_file.as_ref())
        .flatten();
    if let Some(f) = chapters_input {
        args.extend([
            "-f".into(),
            "ffmetadata".into(),
            "-i".into(),
            f.to_string_lossy().into_owned(),
        ]);
    }
    args.extend(["-loglevel", "warning", "-progress", "pipe:1"].map(String::from));
    let tail = match opts.loudness_lufs {
        Some(_) if limit_gain_db.is_some() => format!(
            ";[outa]{},aresample={AUDIO_RATE}[fin]",
            limited_gain_filter(limit_gain_db.unwrap_or(0.0))
        ),
        // loudnorm resamples to 192 kHz internally: bring it back to 48 kHz after it.
        Some(t) => format!(
            ";[outa]{},aresample={AUDIO_RATE}[fin]",
            loudnorm_filter(t, measured, false)
        ),
        None => String::new(),
    };
    args.extend(["-filter_complex".into(), format!("{}{tail}", plan.graph)]);
    args.extend([
        "-map".into(),
        if opts.loudness_lufs.is_some() {
            "[fin]"
        } else {
            "[outa]"
        }
        .into(),
    ]);
    // `-map_metadata -1` would also empty the titles of the chapters; with chapters only the
    // global tags are dropped.
    args.extend(
        [
            if chapters_input.is_some() {
                "-map_metadata:g"
            } else {
                "-map_metadata"
            },
            "-1",
        ]
        .map(String::from),
    );
    // `-map_chapters` takes the input index: the audio files come first.
    args.extend([
        "-map_chapters".into(),
        chapters_input
            .map_or(-1, |_| plan.inputs.len() as i64)
            .to_string(),
    ]);
    args.extend(["-metadata".into(), format!("title={}", plan.title)]);
    if let Some(d) = &plan.date {
        args.extend(["-metadata".into(), format!("date={d}")]);
    }
    args.extend(
        [
            "-c:a",
            opts.format.encoder(),
            "-ar",
            &AUDIO_RATE.to_string(),
            "-ac",
            &plan.channels.to_string(),
        ]
        .map(String::from),
    );
    match opts.format {
        AudioFormat::M4a => {
            let bps = if plan.channels >= 2 {
                AUDIO_BPS_STEREO
            } else {
                AUDIO_BPS_MONO
            };
            args.extend(["-b:a".into(), bps.to_string()]);
            args.extend(["-movflags", "+faststart", "-f", "mp4"].map(String::from));
        }
        AudioFormat::Wav => args.extend(["-f", "wav"].map(String::from)),
    }
    args.push(out.to_string_lossy().into_owned());
    args
}

/// The integrated level (LUFS, rounded to 0.1) of a written file, `None` when it cannot be read.
fn measure_written_level(
    tools: &Tools,
    file: &Path,
    target: f64,
    cancel: &dyn Fn() -> bool,
) -> Option<f64> {
    let args: Vec<String> = [
        "-hide_banner",
        "-nostdin",
        "-nostats",
        "-loglevel",
        "info",
        "-i",
    ]
    .map(String::from)
    .into_iter()
    .chain([
        file.to_string_lossy().into_owned(),
        "-af".into(),
        loudnorm_filter(target, None, true),
        "-f".into(),
        "null".into(),
        "-".into(),
    ])
    .collect();
    let text = run_capture(&tools.ffmpeg, &args, cancel).ok()?;
    let m = parse_measured(&text)?;
    Some((m.input_i * 10.0).round() / 10.0)
}

/// The result of an audio export.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioOutcome {
    /// Path in the bundle, `exports/<name>` (as the video export records it).
    pub file: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub duration_s: f64,
    pub format: AudioFormat,
    pub tracks: TrackChoice,
    /// The integrated level of the written file (measured; the target when the check fails).
    pub loudness_lufs: Option<f64>,
    /// `two_pass`, `limited` (a quiet recording lifted with gain and a limiter), `single_pass` or `off`.
    pub loudness_mode: &'static str,
    /// The microphone was cleaned (Clear voice); the file name says so (`-clear`).
    pub clear_voice: bool,
    /// Markers written into the file as chapters (M4A only; the first chapter named after the
    /// recording is not counted).
    pub chapters: usize,
    /// Markers the export would have written as chapters but could not, because the FFmpeg in use has no
    /// `ffmetadata` demuxer (0.4.0 E2); the answer says so instead of staying silent.
    pub chapters_dropped: usize,
}

impl AudioOutcome {
    /// The manifest `exports[]` entry.
    pub fn to_entry(&self, created: &str) -> Value {
        json!({
            "file": self.file,
            "preset": format!(
                "audio-{}{}",
                self.tracks.as_str(),
                if self.clear_voice { "-clear" } else { "" }
            ),
            "kind": "audio",
            "created": created,
            "duration_ms": (self.duration_s * 1000.0).round() as i64,
            "size_bytes": self.size_bytes,
            "settings": {
                "format": self.format.as_str(),
                "tracks": self.tracks.as_str(),
                "loudness_lufs": self.loudness_lufs,
                "loudness_mode": self.loudness_mode,
                "sample_rate": AUDIO_RATE,
                "clear_voice": self.clear_voice,
                "chapters": self.chapters,
            },
        })
    }
}

/// `<title> - audio.m4a` (Mix) or `<title> - audio-mic.m4a`; with Clear voice
/// `<title> - audio-clear.m4a` or `<title> - audio-mic-clear.m4a`, so a cleaned export never
/// replaces a plain one of the same recording (0.4.0 E1).
pub fn audio_output_name(title: &str, tracks: TrackChoice, clear_voice: bool, ext: &str) -> String {
    let mut tag = match tracks {
        TrackChoice::Mix => "audio".to_owned(),
        t => format!("audio-{}", t.as_str()),
    };
    if clear_voice {
        tag.push_str("-clear");
    }
    format!("{} - {tag}.{ext}", file_stem(title))
}

/// The sentence an export answer carries when chapters could not be written (0.4.0 E2).
pub fn chapters_dropped_note(n: usize) -> String {
    format!(
        "{n} chapter(s) were not written: the FFmpeg in use has no ffmetadata demuxer. Install a current FFmpeg (or the app's own) to export chapters."
    )
}

/// A missing FFmpeg component is a failed job (`job_failed`), not an internal error: the reason
/// names the component. The job id is filled in by the daemon, which knows it.
fn missing_component(reason: impl Into<String>) -> CmError {
    let reason = reason.into();
    CmError::JobFailed {
        message: reason.clone(),
        job_id: String::new(),
        reason,
    }
}

/// Does `ffmpeg` have what this format needs? A `job_failed` error naming the missing component,
/// so a build without the `wav` muxer or `pcm_s24le` says so instead of failing in the middle of
/// the run.
pub fn check_components(tools: &Tools, opts: &AudioOptions) -> Result<(), CmError> {
    let run = |args: &[&str]| -> String {
        cm_platform::process::command(&tools.ffmpeg)
            .args(["-hide_banner"])
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    };
    let has = |out: &str, name: &str| {
        out.lines()
            .any(|l| l.split_whitespace().nth(1).is_some_and(|w| w == name))
    };
    let encoders = run(&["-encoders"]);
    if !has(&encoders, opts.format.encoder()) {
        return Err(missing_component(format!(
            "This FFmpeg has no `{}` encoder, needed for {} audio.",
            opts.format.encoder(),
            opts.format.as_str().to_uppercase()
        )));
    }
    if opts.format == AudioFormat::Wav && !has(&run(&["-muxers"]), "wav") {
        return Err(missing_component(
            "This FFmpeg has no `wav` muxer, needed for WAV audio.",
        ));
    }
    if opts.loudness_lufs.is_some() && !has(&run(&["-filters"]), "loudnorm") {
        return Err(missing_component(
            "This FFmpeg has no `loudnorm` filter, needed for loudness normalisation.",
        ));
    }
    Ok(())
}

/// Runs FFmpeg for pass 1 and returns its stderr; polls `cancel` every 50 ms.
fn run_capture(
    ffmpeg: &Path,
    args: &[String],
    cancel: &dyn Fn() -> bool,
) -> Result<String, ExportError> {
    let mut cmd = cm_platform::process::command(ffmpeg);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = cm_platform::process::spawn(&mut cmd)
        .map_err(|e| ExportError::Failed(crate::tools::spawn_error(ffmpeg, &e)))?;
    let mut err = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = err.as_mut() {
            let mut buf = Vec::new();
            let _ = e.read_to_end(&mut buf);
            s = String::from_utf8_lossy(&buf).into_owned();
        }
        s
    });
    loop {
        if cancel() {
            let _ = child.kill();
            let _ = child.wait();
            // Bounded: a holder of the pipe must not hold a cancel back (run::WIND_DOWN_WAIT).
            let _ = crate::run::join_within(reader, crate::run::WIND_DOWN_WAIT);
            return Err(ExportError::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                let text =
                    crate::run::join_within(reader, crate::run::WIND_DOWN_WAIT).unwrap_or_default();
                if !status.success() {
                    let tail: Vec<String> = text
                        .lines()
                        .rev()
                        .take(8)
                        .map(crate::run::cap_line)
                        .collect();
                    let tail: Vec<String> = tail.into_iter().rev().collect();
                    return Err(ExportError::Failed(failure_error(
                        &status.to_string(),
                        &tail,
                    )));
                }
                return Ok(text);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                return Err(ExportError::Failed(CmError::internal(format!(
                    "waiting for FFmpeg failed: {e}"
                ))))
            }
        }
    }
}

/// Whether this FFmpeg can read the demuxer `name` (`ffmpeg -demuxers`).
fn has_demuxer(tools: &Tools, name: &str) -> bool {
    cm_platform::process::command(&tools.ffmpeg)
        .args(["-hide_banner", "-demuxers"])
        .stdin(Stdio::null())
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .any(|l| l.split_whitespace().nth(1).is_some_and(|w| w == name))
        })
        .unwrap_or(false)
}

/// Exports the audio of the bundle in `bundle` into its `exports/` folder. `progress` gets 0..1
/// (1.0 after the rename). The masters are only read.
pub fn export_audio(
    tools: &Tools,
    bundle: &Path,
    manifest: &Value,
    opts: &AudioOptions,
    progress: &mut dyn FnMut(f64),
    cancel: &dyn Fn() -> bool,
) -> Result<AudioOutcome, ExportError> {
    export_audio_with(tools, bundle, manifest, opts, None, progress, cancel)
}

/// The bundle file that [`plan_audio`] takes as the microphone track of this export, if the
/// export has one (Clear voice enhances exactly this file).
pub fn mic_file(
    bundle: &Path,
    manifest: &Value,
    opts: &AudioOptions,
) -> Result<Option<PathBuf>, CmError> {
    let plan = plan_audio(bundle, manifest, opts, true)?;
    Ok(plan
        .files
        .iter()
        .position(|f| f.starts_with("mic"))
        .map(|i| plan.inputs[i].clone()))
}

/// [`export_audio`] with the microphone input replaced by `mic_override` (Clear voice, 0.3.9: an
/// enhanced copy of the microphone track in a temporary folder). Everything else, the edit list
/// and the system track included, is read from the bundle as before; the masters are never
/// written. Without a microphone track in the export, `mic_override` is an error.
pub fn export_audio_with(
    tools: &Tools,
    bundle: &Path,
    manifest: &Value,
    opts: &AudioOptions,
    mic_override: Option<&Path>,
    progress: &mut dyn FnMut(f64),
    cancel: &dyn Fn() -> bool,
) -> Result<AudioOutcome, ExportError> {
    let caps = probe_caps(tools)?;
    check_components(tools, opts)?;
    let mut plan = plan_audio(bundle, manifest, opts, caps.amix_normalize())?;
    if let Some(over) = mic_override {
        let i = plan
            .files
            .iter()
            .position(|f| f.starts_with("mic"))
            .ok_or_else(|| {
                CmError::invalid_input("This export has no microphone track to clear.")
            })?;
        plan.inputs[i] = over.to_path_buf();
    }
    let exports = bundle.join(EXPORTS_DIR);
    fs::create_dir_all(&exports).map_err(|e| io_err("create", &exports, &e))?;
    sweep_stale(&exports);
    let name = audio_output_name(
        &plan.title,
        opts.tracks,
        mic_override.is_some(),
        opts.format.extension(),
    );
    let final_path = exports.join(&name);
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let part = exports.join(format!("{name}.{}-{nonce}.part", std::process::id()));
    let mut cleanup = Cleanup {
        paths: vec![part.clone()],
        dirs: Vec::new(),
    };
    // Chapters need the `ffmetadata` demuxer; an older bundled FFmpeg without it exports without.
    let mut chapters_dropped = 0;
    if !plan.chapters.is_empty() && !has_demuxer(tools, "ffmetadata") {
        chapters_dropped = plan.chapters.len();
        plan.chapters.clear();
    }
    if !plan.chapters.is_empty() {
        let meta = exports.join(format!(
            "{name}.{}-{nonce}.chapters.part",
            std::process::id()
        ));
        let text = chapters_ffmetadata(&plan.chapters, plan.duration_s, &plan.title);
        fs::write(&meta, text).map_err(|e| io_err("write", &meta, &e))?;
        cleanup.paths.push(meta.clone());
        plan.chapters_file = Some(meta);
    }
    progress(0.0);

    // Pass 1 (only with a loudness target).
    let mut measured: Option<Measured> = None;
    let mut mode = "off";
    let mut opts = *opts;
    if let Some(target) = opts.loudness_lufs {
        mode = "single_pass";
        let text = run_capture(&tools.ffmpeg, &measure_args(&plan, target), cancel)?;
        measured = parse_measured(&text);
        if measured.is_some() {
            mode = "two_pass";
        } else if text.contains("-inf") {
            // Digital silence: there is no level to normalise.
            opts.loudness_lufs = None;
            mode = "off";
        }
        progress(0.4);
    }
    let base = if mode == "off" && opts.loudness_lufs.is_none() {
        0.0
    } else if measured.is_some() || mode == "single_pass" {
        0.4
    } else {
        0.0
    };
    if cancel() {
        return Err(ExportError::Cancelled);
    }

    // A quiet recording whose peaks would pass the true-peak ceiling at the gain the target
    // needs makes `loudnorm` give up its linear mode and land under the target (Q-4): lift it
    // with plain gain and a limiter instead, and correct once or twice from the measured level.
    let mut limit_gain: Option<f64> = None;
    if let (Some(target), Some(m)) = (opts.loudness_lufs, measured.as_ref()) {
        let needed = target - m.input_i;
        if needed > 0.0 && m.input_tp + needed > TRUE_PEAK_DBTP + 0.05 {
            limit_gain = Some(needed.min(MAX_LIMITER_GAIN_DB));
            mode = "limited";
        }
    }
    let mut last = base;
    let mut tries = 0;
    let (size_bytes, achieved) = loop {
        tries += 1;
        let args = encode_args_gain(&plan, &opts, measured.as_ref(), limit_gain, &part);
        let res = run_ffmpeg(
            &tools.ffmpeg,
            &args,
            plan.duration_s,
            &mut |p| {
                let f = (base + (1.0 - base) * p.fraction).clamp(base, 0.99);
                if f > last {
                    last = f;
                    progress(f);
                }
            },
            cancel,
        );
        match res {
            Ok(()) => {}
            Err(RunError::Cancelled) => return Err(ExportError::Cancelled),
            Err(RunError::Failed(e)) => return Err(ExportError::Failed(e)),
        }
        let size_bytes = fs::metadata(&part)
            .map_err(|e| io_err("read", &part, &e))?
            .len();
        if size_bytes == 0 {
            return Err(CmError::internal("FFmpeg wrote an empty audio file").into());
        }
        // The level the file really has: a true-peak ceiling can hold a quiet recording below
        // the target, and the answer says what was written. When the check fails, the target
        // stays as the answer.
        let achieved = opts
            .loudness_lufs
            .and_then(|target| measure_written_level(tools, &part, target, cancel));
        if let (Some(g), Some(target), Some(got)) = (limit_gain, opts.loudness_lufs, achieved) {
            // The limiter takes some loudness back: add what is missing, within the cap.
            if tries < 3 && got < target - LIMITER_TOLERANCE_LU && g < MAX_LIMITER_GAIN_DB {
                limit_gain = Some((g + (target - got)).min(MAX_LIMITER_GAIN_DB));
                continue;
            }
        }
        break (size_bytes, achieved);
    };
    fs::rename(&part, &final_path).map_err(|e| io_err("rename", &part, &e))?;
    // The chapters file was only an input; `Cleanup` is told to keep the renamed output.
    if let Some(f) = &plan.chapters_file {
        let _ = fs::remove_file(f);
    }
    cleanup.paths.clear();
    progress(1.0);
    Ok(AudioOutcome {
        file: format!("{EXPORTS_DIR}/{name}"),
        path: final_path,
        size_bytes,
        duration_s: plan.duration_s,
        format: opts.format,
        tracks: opts.tracks,
        loudness_lufs: achieved.or(opts.loudness_lufs),
        loudness_mode: mode,
        clear_voice: mic_override.is_some(),
        chapters: plan.chapters.len(),
        chapters_dropped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TPS: i64 = 120_000;

    /// A missing FFmpeg component is `job_failed` with a reason naming it, never `internal`.
    #[cfg(unix)]
    #[test]
    fn missing_component_is_job_failed() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let fake = d.path().join("ffmpeg");
        // Lists no encoders, muxers or filters.
        fs::write(&fake, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
        let tools = Tools {
            ffmpeg: fake,
            ffprobe: None,
        };
        for opts in [
            AudioOptions::default(),
            AudioOptions {
                format: AudioFormat::Wav,
                loudness_lufs: None,
                ..AudioOptions::default()
            },
        ] {
            let e = check_components(&tools, &opts).unwrap_err();
            assert_eq!(e.code().as_str(), "job_failed", "{e}");
            match e {
                CmError::JobFailed { reason, .. } => {
                    assert!(reason.contains("This FFmpeg has no"), "{reason}");
                }
                other => panic!("{other:?}"),
            }
        }
    }

    fn bundle_with(files: &[&str]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for f in files {
            fs::write(d.path().join(f), b"x").unwrap();
        }
        d
    }

    fn manifest() -> Value {
        json!({
            "title": "Weekly sync", "created": "2026-10-26T09:00:00Z",
            "tracks": {
                "mic": {"file": "mic.denoised.wav", "raw_file": "mic.wav", "channels": 1,
                        "start": 0, "end": 120 * TPS},
                "system": {"file": "system.wav", "channels": 2, "start": 0, "end": 120 * TPS}
            },
            "edits": [{"version": 2, "in": 0, "out": 120 * TPS,
                       "cuts": [[60 * TPS, 90 * TPS]]}]
        })
    }

    fn plan(m: &Value, files: &[&str], opts: &AudioOptions) -> Result<AudioPlan, CmError> {
        let d = bundle_with(files);
        plan_audio(d.path(), m, opts, true)
    }

    #[test]
    fn a_cut_shortens_every_track_together() {
        let p = plan(
            &manifest(),
            &["mic.denoised.wav", "system.wav"],
            &AudioOptions::default(),
        )
        .unwrap();
        assert!((p.duration_s - 90.0).abs() < 0.001, "{}", p.duration_s);
        assert_eq!(p.inputs.len(), 2);
        assert_eq!(p.channels, 2);
        // Both tracks are cut into the same two pieces and mixed as a sum.
        assert_eq!(p.graph.matches("concat=n=2").count(), 2);
        assert!(p.graph.contains("amix=inputs=2"));
        assert!(p.graph.contains("normalize=0"));
        assert!(p.graph.ends_with("[outa]"));
        assert_eq!(p.date.as_deref(), Some("2026-10-26"));
    }

    #[test]
    fn mic_only_reads_only_the_mic_file() {
        let o = AudioOptions {
            tracks: TrackChoice::Mic,
            ..AudioOptions::default()
        };
        let p = plan(&manifest(), &["mic.denoised.wav", "system.wav"], &o).unwrap();
        assert_eq!(p.files, vec!["mic.denoised.wav"]);
        assert_eq!(p.channels, 1);
        assert!(!p.graph.contains("amix"));
    }

    #[test]
    fn system_only_and_missing_files() {
        let o = AudioOptions {
            tracks: TrackChoice::System,
            ..AudioOptions::default()
        };
        let p = plan(&manifest(), &["system.wav"], &o).unwrap();
        assert_eq!(p.files, vec!["system.wav"]);
        // The mic file is not on disk: Mix falls back to what exists; nothing at all is an error.
        let p = plan(&manifest(), &["mic.wav"], &AudioOptions::default()).unwrap();
        assert_eq!(p.files, vec!["mic.wav"]);
        let e = plan(&manifest(), &[], &AudioOptions::default()).unwrap_err();
        assert!(e.to_string().contains("no audio track"), "{e}");
    }

    #[test]
    fn bundles_are_recognised_by_their_files_without_track_entries() {
        let m = json!({"title": "Note", "duration": 10 * TPS});
        let p = plan(&m, &["mic.wav"], &AudioOptions::default()).unwrap();
        assert!((p.duration_s - 10.0).abs() < 0.001);
    }

    #[test]
    fn denoise_choice_picks_the_raw_file() {
        let mut m = manifest();
        m["edits"][0]["audio"] = json!({"denoise": false});
        let o = AudioOptions {
            tracks: TrackChoice::Mic,
            ..AudioOptions::default()
        };
        let p = plan(&m, &["mic.denoised.wav", "mic.wav"], &o).unwrap();
        assert_eq!(p.files, vec!["mic.wav"]);
    }

    #[test]
    fn pauses_are_removed_and_speed_applies() {
        let mut m = manifest();
        m["gaps"] = json!([{"from": 10 * TPS, "to": 20 * TPS}]);
        let p = plan(
            &m,
            &["mic.denoised.wav", "system.wav"],
            &AudioOptions::default(),
        )
        .unwrap();
        assert!((p.duration_s - 80.0).abs() < 0.001, "{}", p.duration_s);
        let mut m = manifest();
        m["edits"][0]["speed"] = json!(2.0);
        let p = plan(
            &m,
            &["mic.denoised.wav", "system.wav"],
            &AudioOptions::default(),
        )
        .unwrap();
        assert!(p.graph.contains("atempo=2"), "{}", p.graph);
        assert!((p.duration_s - 45.0).abs() < 0.01, "{}", p.duration_s);
    }

    #[test]
    fn gains_and_mutes_become_volume_filters() {
        let mut m = manifest();
        m["edits"][0]["audio"] = json!({"mic_gain_db": 3.0, "system_mute": true});
        let p = plan(
            &m,
            &["mic.denoised.wav", "system.wav"],
            &AudioOptions::default(),
        )
        .unwrap();
        assert!(p.graph.contains("volume=3dB"), "{}", p.graph);
        assert!(p.graph.contains("volume=0"), "{}", p.graph);
    }

    fn sample_plan() -> AudioPlan {
        plan(
            &manifest(),
            &["mic.denoised.wav", "system.wav"],
            &AudioOptions::default(),
        )
        .unwrap()
    }

    #[test]
    fn m4a_args_are_aac_48k_stereo_192k_with_tags_and_loudnorm() {
        let m = Measured {
            input_i: -23.5,
            input_tp: -4.0,
            input_lra: 3.2,
            input_thresh: -34.0,
            target_offset: 0.4,
        };
        let a = encode_args(
            &sample_plan(),
            &AudioOptions::default(),
            Some(&m),
            Path::new("/x/out.part"),
        );
        let s = a.join(" ");
        assert!(s.contains("-c:a aac"), "{s}");
        assert!(s.contains("-ar 48000"), "{s}");
        assert!(s.contains("-ac 2"), "{s}");
        assert!(s.contains("-b:a 192000"), "{s}");
        assert!(s.contains("-f mp4"), "{s}");
        assert!(s.contains("title=Weekly sync"), "{s}");
        assert!(s.contains("date=2026-10-26"), "{s}");
        assert!(
            s.contains("loudnorm=I=-16:TP=-1.5:LRA=11:measured_I=-23.5"),
            "{s}"
        );
        assert!(s.contains("linear=true"), "{s}");
        assert!(s.contains("aresample=48000[fin]"), "{s}");
        assert!(s.contains("-map [fin]"), "{s}");
        assert!(a.last().unwrap().ends_with("out.part"));
    }

    #[test]
    fn the_limiter_path_replaces_loudnorm_for_a_quiet_recording() {
        let s = encode_args_gain(
            &sample_plan(),
            &AudioOptions::default(),
            None,
            Some(18.5),
            Path::new("/x/out.part"),
        )
        .join(" ");
        assert!(
            s.contains("volume=18.5dB,alimiter=limit=0.7943:attack=5:release=60:level=disabled"),
            "{s}"
        );
        assert!(s.contains("aresample=48000[fin]"), "{s}");
        assert!(!s.contains("loudnorm"), "{s}");
    }

    #[test]
    fn mono_m4a_is_128k_and_wav_is_24_bit_without_loudness_by_choice() {
        let o = AudioOptions {
            tracks: TrackChoice::Mic,
            ..AudioOptions::default()
        };
        let p = plan(&manifest(), &["mic.denoised.wav", "system.wav"], &o).unwrap();
        let s = encode_args(&p, &o, None, Path::new("o.part")).join(" ");
        assert!(s.contains("-b:a 128000"), "{s}");
        assert!(s.contains("-ac 1"), "{s}");
        // No measurement: the single-pass dynamic filter.
        assert!(
            s.contains("loudnorm=I=-16:TP=-1.5:LRA=11,aresample=48000[fin]"),
            "{s}"
        );

        let w = AudioOptions {
            format: AudioFormat::Wav,
            loudness_lufs: None,
            ..AudioOptions::default()
        };
        let s = encode_args(&sample_plan(), &w, None, Path::new("o.part")).join(" ");
        assert!(s.contains("-c:a pcm_s24le"), "{s}");
        assert!(s.contains("-f wav"), "{s}");
        assert!(!s.contains("loudnorm"), "{s}");
        assert!(!s.contains("-b:a"), "{s}");
        assert!(s.contains("-map [outa]"), "{s}");
    }

    #[test]
    fn measure_pass_writes_nothing_and_prints_json() {
        let s = measure_args(&sample_plan(), -16.0).join(" ");
        assert!(s.contains("print_format=json"), "{s}");
        assert!(s.contains("-f null -"), "{s}");
        assert!(!s.contains("-progress"), "{s}");
    }

    #[test]
    fn measured_values_are_read_from_the_json_block() {
        let text = "[Parsed_loudnorm_0 @ 0x1] \n{\n\t\"input_i\" : \"-23.54\",\n\t\"input_tp\" : \"-5.10\",\n\t\"input_lra\" : \"2.10\",\n\t\"input_thresh\" : \"-33.9\",\n\t\"output_i\" : \"-16.2\",\n\t\"target_offset\" : \"0.20\"\n}\n";
        let m = parse_measured(text).unwrap();
        assert_eq!(m.input_i, -23.54);
        assert_eq!(m.target_offset, 0.2);
        let silent = text.replace("-23.54", "-inf");
        assert_eq!(parse_measured(&silent), None);
        assert_eq!(parse_measured("no json here"), None);
    }

    #[test]
    fn option_parsing_and_names() {
        assert_eq!(AudioFormat::parse("wav"), Some(AudioFormat::Wav));
        assert_eq!(AudioFormat::parse("mp3"), None);
        assert_eq!(TrackChoice::parse("system"), Some(TrackChoice::System));
        assert_eq!(
            audio_output_name("A/B", TrackChoice::Mic, false, "m4a"),
            "A_B - audio-mic.m4a".replace("A_B", &file_stem("A/B"))
        );
        // 0.4.0 E1: a Clear voice export has its own name, so it never replaces a plain one.
        assert_eq!(
            audio_output_name("A", TrackChoice::Mix, true, "m4a"),
            "A - audio-clear.m4a"
        );
        assert_eq!(
            audio_output_name("A", TrackChoice::Mic, true, "wav"),
            "A - audio-mic-clear.wav"
        );
        assert_ne!(
            audio_output_name("A", TrackChoice::Mix, true, "m4a"),
            audio_output_name("A", TrackChoice::Mix, false, "m4a")
        );
        assert_eq!(AudioOptions::default_loudness(AudioFormat::Wav), None);
        assert_eq!(
            AudioOptions::default_loudness(AudioFormat::M4a),
            Some(-16.0)
        );
    }

    #[test]
    fn chapters_text_ends_each_chapter_where_the_next_begins_and_escapes() {
        let c = vec![(5.0, "Intro".to_owned()), (15.25, "A=b; #1\nx".to_owned())];
        let t = chapters_ffmetadata(&c, 30.0, "Title");
        assert!(t.starts_with(";FFMETADATA1\n"));
        // From 0 to the first marker, then the two markers, the last to the end.
        assert!(t.contains("START=0\nEND=5000\ntitle=Title"), "{t}");
        assert!(t.contains("START=5000\nEND=15250\ntitle=Intro"), "{t}");
        assert!(
            t.contains("START=15250\nEND=30000\ntitle=A\\=b\\; \\#1 x"),
            "{t}"
        );
        // A first marker at the very start is the first chapter: no extra one.
        let t = chapters_ffmetadata(&[(0.2, "Start".to_owned())], 10.0, "Title");
        assert_eq!(t.matches("[CHAPTER]").count(), 1, "{t}");
        assert!(t.contains("title=Start"));
        // A title ending in a backslash would continue onto the next line in FFmpeg (Q-9).
        let t = chapters_ffmetadata(&[(5.0, "C:\\dir\\".to_owned())], 10.0, "T");
        assert!(t.contains("title=C:\\\\dir\n"), "{t}");
    }

    #[test]
    fn recorded_time_moves_past_the_pauses_before_it() {
        let g = [PauseGap {
            from: MediaTime::from_ticks(10 * 120_000),
            to: MediaTime::from_ticks(14 * 120_000),
        }];
        let at =
            |s: i64| recorded_to_session(&g, MediaTime::from_ticks(s * 120_000)).ticks() / 120_000;
        assert_eq!(at(5), 5, "before the pause");
        assert_eq!(at(12), 16, "after a 4 s pause");
    }
}
