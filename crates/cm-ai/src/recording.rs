//! Transcribing a recording bundle: pick the audio tracks, decode them, run a [`Transcriber`], and
//! put the words on the session clock (every edit time is session time). Also reads and writes
//! `transcript.json` in the bundle.
//!
//! Media files have continuous timestamps; pauses are removed from them, so a position in a file
//! is not a session time once the recording was paused (REC-4). The mic file starts at
//! `tracks.mic.start`; [`file_to_session`] adds back the pause time before each word.

pub mod live;

use std::fs;
use std::path::{Path, PathBuf};

use cm_core::edit::session_to_file;
use cm_core::{CmError, MediaTime, PauseGap};
use serde_json::Value;

use crate::audio::stream::index_of;
use crate::audio::{
    decode_16k_mono, mix_at, AudioSource, LevelIndex, MixStream, StreamSource, SAMPLE_RATE,
};
use crate::transcribe::{Pcm16k, Transcriber, Transcript, Word, TRANSCRIPT_VERSION};

/// The transcript file inside a bundle.
pub const TRANSCRIPT_FILE: &str = "transcript.json";

/// Choices for one transcription.
#[derive(Debug, Clone, Default)]
pub struct TranscribeOptions<'a> {
    /// `None` or `"auto"` detects the language.
    pub language: Option<&'a str>,
    /// Mix the system-audio track in with the microphone (it is also used alone when the
    /// recording has no microphone).
    pub include_system: bool,
    /// Model id recorded in the transcript when the transcriber does not set one.
    pub model_id: Option<&'a str>,
    /// Whisper's `initial_prompt` (the glossary's terms, see [`crate::glossary::initial_prompt`]).
    pub prompt: Option<&'a str>,
    /// Read the microphone as it was recorded (`raw_file`) instead of the noise-reduced copy a
    /// recording stores by default. Noise reduction can remove soft consonants that Whisper
    /// needs, so the original sometimes reads better; it makes no difference to a recording
    /// made without noise reduction.
    pub original_audio: bool,
    /// The decoder options of the run, as text (see `LiveKey::variant`).
    pub variant: &'a str,
    /// Drop the lines the audio does not support (`ai.drop_unsupported_lines`, AI-1.AC12). Off
    /// by default here; the daemon passes the setting, which is on unless the user turned it off.
    pub drop_unsupported_lines: bool,
}

/// Path of `transcript.json` in a bundle folder.
pub fn transcript_path(bundle: &Path) -> PathBuf {
    bundle.join(TRANSCRIPT_FILE)
}

/// Reads the bundle's transcript; `None` when it has none yet.
pub fn read_transcript(bundle: &Path) -> Result<Option<Transcript>, CmError> {
    let path = transcript_path(bundle);
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(CmError::internal(format!("{}: {e}", path.display()))),
    };
    let t: Transcript = serde_json::from_str(&text)
        .map_err(|e| CmError::internal(format!("{} is damaged: {e}", path.display())))?;
    if t.version > TRANSCRIPT_VERSION {
        return Err(CmError::invalid_input(format!(
            "{} was written by a newer CaptureMann (format {})",
            path.display(),
            t.version
        )));
    }
    Ok(Some(t))
}

/// Writes the bundle's transcript atomically (a temporary file, then a rename).
pub fn write_transcript(bundle: &Path, t: &Transcript) -> Result<(), CmError> {
    let path = transcript_path(bundle);
    let tmp = bundle.join(format!("{TRANSCRIPT_FILE}.tmp"));
    let body =
        serde_json::to_vec_pretty(t).map_err(|e| CmError::internal(format!("transcript: {e}")))?;
    fs::write(&tmp, body).map_err(|e| CmError::internal(format!("{}: {e}", tmp.display())))?;
    fs::rename(&tmp, &path).map_err(|e| CmError::internal(format!("{}: {e}", path.display())))
}

/// Deletes the bundle's transcript. Returns whether there was one.
pub fn remove_transcript(bundle: &Path) -> Result<bool, CmError> {
    match fs::remove_file(transcript_path(bundle)) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(CmError::internal(format!("transcript: {e}"))),
    }
}

/// The partial transcript file inside a bundle: the words of the finished pieces of a long
/// transcription that is still running (AI-1.AC6). Derived data, not a revision.
pub const PARTIAL_FILE: &str = "transcript.partial.json";

/// `transcript.partial.json`: a [`Transcript`] of the first part of the recording, marked
/// `partial: true`, with how much of the audio it covers.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PartialTranscript {
    #[serde(flatten)]
    pub transcript: Transcript,
    /// Always true; a reader that finds it knows this is not the final transcript.
    pub partial: bool,
    /// Seconds of audio the finished pieces cover, and the length of all of it.
    pub covered_secs: f64,
    pub total_secs: f64,
}

/// The partial transcript of a [`crate::pieces::Checkpoint`] (the value a job saves after every
/// finished piece), with the word times on the session clock like the final transcript. `None`
/// for a value that is not a checkpoint or has no finished piece.
pub fn partial_from_checkpoint(bundle: &Path, checkpoint: &Value) -> Option<PartialTranscript> {
    let c: crate::pieces::Checkpoint = serde_json::from_value(checkpoint.clone()).ok()?;
    if c.done == 0 || c.pieces == 0 {
        return None;
    }
    let rate = f64::from(SAMPLE_RATE);
    let total_secs = c.total_samples as f64 / rate;
    let covered = if c.covered_samples > 0 {
        c.covered_samples as f64 / rate
    } else {
        total_secs * c.done as f64 / c.pieces as f64
    };
    let gaps = cm_library::rec::read_manifest(bundle).ok()?.gaps;
    let (language, model, note) = c.first.unwrap_or_default();
    let words: Vec<Word> = c
        .words
        .into_iter()
        .map(|w| Word {
            start: file_to_session(&gaps, w.start, false),
            end: file_to_session(&gaps, w.end, true),
            ..w
        })
        .collect();
    let sounds = c
        .sounds
        .into_iter()
        .map(|s| crate::transcribe::Sound {
            start: file_to_session(&gaps, s.start, false),
            end: file_to_session(&gaps, s.end, true),
            ..s
        })
        .collect();
    Some(PartialTranscript {
        transcript: Transcript {
            version: TRANSCRIPT_VERSION,
            language: c.language.unwrap_or(language),
            model,
            note: if words.is_empty() { note } else { None },
            words,
            sounds,
            segments: Vec::new(),
            dropped: Vec::new(),
        },
        partial: true,
        covered_secs: covered.min(total_secs),
        total_secs,
    })
}

/// Reads the bundle's partial transcript; `None` when there is none or it cannot be read.
pub fn read_partial(bundle: &Path) -> Option<PartialTranscript> {
    let text = fs::read_to_string(bundle.join(PARTIAL_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Writes the bundle's partial transcript atomically (a temporary file, then a rename).
pub fn write_partial(bundle: &Path, p: &PartialTranscript) -> Result<(), CmError> {
    let tmp = bundle.join(format!(".{PARTIAL_FILE}.tmp"));
    let body =
        serde_json::to_vec_pretty(p).map_err(|e| CmError::internal(format!("partial: {e}")))?;
    let target = bundle.join(PARTIAL_FILE);
    let done = fs::write(&tmp, body).and_then(|()| fs::rename(&tmp, &target));
    if let Err(e) = done {
        let _ = fs::remove_file(&tmp);
        return Err(CmError::internal(format!("{}: {e}", target.display())));
    }
    Ok(())
}

/// Deletes the bundle's partial transcript. Returns whether there was one.
pub fn remove_partial(bundle: &Path) -> bool {
    fs::remove_file(bundle.join(PARTIAL_FILE)).is_ok()
}

/// Session time of a position in a media file (file time).
///
/// `gaps` are the pause gaps in session time, sorted. A position exactly at a pause belongs
/// before it when `is_end` (a word that ended as the pause began) and after it otherwise (a word
/// that began as the recording resumed).
pub fn file_to_session(gaps: &[PauseGap], file: MediaTime, is_end: bool) -> MediaTime {
    let mut sorted: Vec<&PauseGap> = gaps.iter().collect();
    sorted.sort_by_key(|g| g.from);
    let mut shift = 0i64;
    for g in sorted {
        // Where the pause happened in file time: the pauses before it are not in the file.
        let at = g.from.ticks() - shift;
        let after = file.ticks() > at || (!is_end && file.ticks() == at);
        if !after {
            break;
        }
        shift += (g.to - g.from).ticks();
    }
    MediaTime::from_ticks(file.ticks() + shift)
}

#[derive(Clone)]
struct AudioTrack {
    file: PathBuf,
    start: MediaTime,
}

fn audio_track(
    bundle: &Path,
    tracks: &serde_json::Map<String, Value>,
    name: &str,
    original: bool,
) -> Option<AudioTrack> {
    let t = tracks.get(name)?;
    if t.get("missing").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let key = |k: &str| t.get(k).and_then(Value::as_str);
    // By default the noise-reduced copy, when a recording stores one; with `original`, the
    // microphone as recorded (`raw_file`, or the track's own file when it has no copy).
    let file = if original {
        key("raw_file").or_else(|| key("file"))?
    } else {
        key("denoised_file").or_else(|| key("file"))?
    };
    let path = bundle.join(file);
    path.is_file().then(|| AudioTrack {
        file: path,
        start: MediaTime::from_ticks(t.get("start").and_then(Value::as_i64).unwrap_or(0)),
    })
}

/// Transcribes a recording bundle and returns the transcript with word times in session time. It
/// does **not** store it: call [`write_transcript`] (the daemon job does, then publishes
/// `transcript.ready`). `progress` gets 0.0 to 1.0 and may return `false` to cancel
/// ([`crate::transcribe::is_cancelled`] on the error).
///
/// Errors: `invalid_input` when the recording has no microphone or system-audio track.
pub fn transcribe_recording(
    bundle: &Path,
    transcriber: &dyn Transcriber,
    opts: &TranscribeOptions<'_>,
    progress: &mut dyn FnMut(f32) -> bool,
) -> Result<Transcript, CmError> {
    run_recording(
        bundle,
        transcriber,
        opts,
        false,
        None,
        &mut |_| {},
        progress,
    )
}

/// [`transcribe_recording`] that goes on from `resume` (the last value `on_checkpoint` got, see
/// [`crate::pieces::Checkpoint`]) and calls `on_checkpoint` with a new one after every finished
/// piece, so a held or interrupted job does not start over. A `resume` that does not fit (or
/// cannot be read) is ignored.
pub fn transcribe_recording_resumable(
    bundle: &Path,
    transcriber: &dyn Transcriber,
    opts: &TranscribeOptions<'_>,
    resume: Option<&Value>,
    on_checkpoint: &mut dyn FnMut(Value),
    progress: &mut dyn FnMut(f32) -> bool,
) -> Result<Transcript, CmError> {
    run_recording(
        bundle,
        transcriber,
        opts,
        false,
        resume,
        on_checkpoint,
        progress,
    )
}

/// The same audio and the same time mapping as [`transcribe_recording`], but with the Whisper
/// *translate* task (AI-5): the words are English (`language == "en"`). `opts.language` is the
/// spoken language (a hint); `opts.prompt` is not used. Nothing is stored.
pub fn translate_recording(
    bundle: &Path,
    transcriber: &dyn Transcriber,
    opts: &TranscribeOptions<'_>,
    progress: &mut dyn FnMut(f32) -> bool,
) -> Result<Transcript, CmError> {
    run_recording(bundle, transcriber, opts, true, None, &mut |_| {}, progress)
}

/// Where the tracks sit on one timeline: each file with its offset in samples, and the file time of
/// sample 0 (the earliest track).
fn mix_plan(tracks: &[AudioTrack], gaps: &[PauseGap]) -> (Vec<(PathBuf, usize)>, MediaTime) {
    let starts: Vec<MediaTime> = tracks
        .iter()
        .map(|t| session_to_file(gaps, t.start))
        .collect();
    let base = starts.iter().copied().min().unwrap_or(MediaTime::ZERO);
    let files = tracks
        .iter()
        .zip(&starts)
        .map(|(t, start)| {
            let offset = ((*start - base).as_secs_f64() * f64::from(SAMPLE_RATE)).round() as usize;
            (t.file.clone(), offset)
        })
        .collect();
    (files, base)
}

fn run_recording(
    bundle: &Path,
    transcriber: &dyn Transcriber,
    opts: &TranscribeOptions<'_>,
    translate: bool,
    resume: Option<&Value>,
    on_checkpoint: &mut dyn FnMut(Value),
    progress: &mut dyn FnMut(f32) -> bool,
) -> Result<Transcript, CmError> {
    let manifest = cm_library::rec::read_manifest(bundle)?;
    let pick = |original: bool| -> Option<Vec<AudioTrack>> {
        let mic = audio_track(bundle, &manifest.tracks, "mic", original);
        let system = audio_track(bundle, &manifest.tracks, "system", original);
        match (mic, system) {
            (Some(m), Some(s)) if opts.include_system => Some(vec![m, s]),
            (Some(m), _) => Some(vec![m]),
            (None, Some(s)) => Some(vec![s]),
            (None, None) => None,
        }
    };
    let Some(chosen) = pick(opts.original_audio) else {
        return Err(CmError::invalid_input(
            "This recording has no microphone or system-audio track to transcribe",
        ));
    };
    // The same recording read from the other file (the original microphone when the noise-reduced
    // copy is read, and the reverse), when there is one: a piece that comes out as a repetition
    // loop from one is read again from the other (`crate::pieces`).
    let other_tracks =
        pick(!opts.original_audio).filter(|o| o.iter().zip(&chosen).any(|(a, b)| a.file != b.file));
    if !progress(0.0) {
        return Err(crate::transcribe::cancelled());
    }
    let gaps = &manifest.gaps;
    let (files, base) = mix_plan(&chosen, gaps);
    // The recording is never held whole (A1): one streaming pass makes the level index, and the
    // audio is then read one piece with its margin at a time. Translation is the one task that
    // still reads the whole mix (the engine translates one block).
    let (mut t, levels) = if translate {
        let mut mixed: Vec<f32> = Vec::new();
        for (file, offset) in &files {
            let samples = decode_16k_mono(file)?;
            mix_at(&mut mixed, &samples, *offset);
        }
        let audio = Pcm16k {
            samples: &mixed,
            start: base,
        };
        let t = transcriber.translate_to_english(audio, opts.language, progress)?;
        (t, LevelIndex::from_samples(&mixed))
    } else {
        let open = MixStream::opener(files.clone());
        let levels = {
            let mut s = open()?;
            index_of(&mut *s, &mut |_| progress(0.0))?
        };
        let mut source = StreamSource::new(open, levels.total(), None);
        // A job with no checkpoint of its own may go on from the pieces read while the recording
        // ran (`live`), when they were made with the same model, language, prompt and file.
        let from_live;
        let resume = match (resume, opts.model_id, chosen.as_slice()) {
            (None, Some(model), [only]) => {
                let key = live::LiveKey {
                    model: model.to_owned(),
                    language: opts.language.map(str::to_owned),
                    prompt: opts.prompt.map(str::to_owned),
                    original_audio: opts.original_audio,
                    file: only
                        .file
                        .file_name()
                        .map(|f| f.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    base: base.ticks(),
                    variant: opts.variant.to_owned(),
                };
                from_live = live::resume_from_live_idx(bundle, &key, &levels);
                from_live.as_ref()
            }
            (r, _, _) => r,
        };
        let resume = resume.and_then(|v| serde_json::from_value(v.clone()).ok());
        let mut other = || -> Option<Box<dyn AudioSource>> {
            let (other_files, other_base) = mix_plan(other_tracks.as_deref()?, gaps);
            // Only the same timeline can stand in for it.
            if other_base != base {
                return None;
            }
            let open = MixStream::opener(other_files);
            let len = {
                let mut s = open().ok()?;
                index_of(&mut *s, &mut |_| true).ok()?.total()
            };
            Some(Box::new(StreamSource::new(open, len, None)) as Box<dyn AudioSource>)
        };
        let t = crate::pieces::transcribe_source_resumable(
            transcriber,
            &mut source,
            &levels,
            base,
            opts.language,
            opts.prompt,
            resume,
            &mut |c| {
                if let Ok(v) = serde_json::to_value(c) {
                    on_checkpoint(v);
                }
            },
            other_tracks
                .is_some()
                .then_some(&mut other as &mut dyn FnMut() -> Option<Box<dyn AudioSource>>),
            progress,
        )?
        .0;
        (t, levels)
    };
    // The shape check against text nobody said (AI-1.AC12): on the words in file time, with the
    // levels of the audio they were read from. The lines it drops are kept in the transcript.
    if opts.drop_unsupported_lines && !translate && crate::guard::applies_to(&t.language) {
        let reference = crate::guard::Reference::from_levels(&levels);
        let (kept, mut dropped) = crate::guard::drop_unsupported_with(
            std::mem::take(&mut t.words),
            reference.as_ref(),
            base,
        );
        // Lines the decoder doubts over audio that is not speech-like become `[unclear]` sounds.
        let (kept, sounds, doubtful) =
            crate::guard::drop_doubtful_with(kept, reference.as_ref(), base);
        t.words = kept;
        t.sounds.extend(sounds);
        t.sounds.sort_by_key(|s| s.start);
        dropped.extend(doubtful);
        dropped.sort_by_key(|d| d.start);
        t.dropped = dropped
            .into_iter()
            .map(|d| crate::guard::DroppedLine {
                start: file_to_session(gaps, d.start, false),
                end: file_to_session(gaps, d.end, true),
                ..d
            })
            .collect();
    }
    t.words = t
        .words
        .into_iter()
        .map(|w| Word {
            start: file_to_session(gaps, w.start, false),
            end: file_to_session(gaps, w.end, true),
            ..w
        })
        .collect();
    t.sounds = t
        .sounds
        .into_iter()
        .map(|s| crate::transcribe::Sound {
            start: file_to_session(gaps, s.start, false),
            end: file_to_session(gaps, s.end, true),
            ..s
        })
        .collect();
    // The model cannot place a word before the sound begins: whatever it timed earlier (words of
    // a clip that opens with silence are pegged to its start) is moved up to the first speech.
    if let Some((from, _)) = crate::vad::speech_bounds_levels(&levels) {
        let onset_file = base + crate::transcribe::media_secs(from as f64 / f64::from(SAMPLE_RATE));
        let onset = file_to_session(gaps, onset_file, false);
        for w in &mut t.words {
            if w.start < onset {
                w.start = onset;
                w.end = w.end.max(onset + crate::transcribe::media_secs(0.05));
            }
        }
    }
    if t.model.is_empty() {
        if let Some(id) = opts.model_id {
            t.model = id.to_owned();
        }
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AI-1.AC6: the partial file round-trips, is atomic (no temp file left), and a value that is
    /// not a checkpoint gives none.
    #[test]
    fn the_partial_transcript_round_trips_and_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let p = PartialTranscript {
            transcript: Transcript {
                version: TRANSCRIPT_VERSION,
                language: "en".into(),
                model: "small".into(),
                words: vec![],
                note: None,
                sounds: vec![],
                segments: vec![],
                dropped: Vec::new(),
            },
            partial: true,
            covered_secs: 300.0,
            total_secs: 3000.0,
        };
        write_partial(dir.path(), &p).unwrap();
        assert_eq!(read_partial(dir.path()), Some(p));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "no temp file");
        assert!(remove_partial(dir.path()));
        assert!(read_partial(dir.path()).is_none());
        assert!(!remove_partial(dir.path()));
        assert!(
            partial_from_checkpoint(dir.path(), &serde_json::json!({"fake_step": 1})).is_none()
        );
    }

    fn gap(from: f64, to: f64) -> PauseGap {
        PauseGap {
            from: crate::transcribe::media_secs(from),
            to: crate::transcribe::media_secs(to),
        }
    }

    fn secs(t: MediaTime) -> f64 {
        t.as_secs_f64()
    }

    #[test]
    fn file_time_maps_back_through_pauses() {
        let g = [gap(5.0, 6.0)];
        let m =
            |f: f64, end: bool| secs(file_to_session(&g, crate::transcribe::media_secs(f), end));
        assert_eq!(m(4.0, false), 4.0);
        assert_eq!(m(7.0, false), 8.0);
        // Exactly at the pause: an end stays before it, a start moves after it.
        assert_eq!(m(5.0, true), 5.0);
        assert_eq!(m(5.0, false), 6.0);
    }

    #[test]
    fn two_pauses_accumulate_in_file_coordinates() {
        // Pauses at session 5-6 and 10-12: in file time they are at 5 and 9.
        let g = [gap(10.0, 12.0), gap(5.0, 6.0)];
        let m =
            |f: f64, end: bool| secs(file_to_session(&g, crate::transcribe::media_secs(f), end));
        assert_eq!(m(8.0, false), 9.0);
        assert_eq!(m(9.0, true), 10.0);
        assert_eq!(m(9.0, false), 12.0);
        assert_eq!(m(10.0, false), 13.0);
        assert_eq!(m(2.0, false), 2.0);
    }

    #[test]
    fn it_inverts_session_to_file() {
        let g = [gap(5.0, 6.0), gap(10.0, 12.0)];
        for s in [0.0, 1.5, 4.9, 6.0, 7.25, 9.9, 12.0, 20.0] {
            let session = crate::transcribe::media_secs(s);
            let back = file_to_session(&g, session_to_file(&g, session), false);
            assert_eq!(back, session, "{s}");
        }
    }

    #[test]
    fn transcript_round_trips_in_the_bundle() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read_transcript(dir.path()).unwrap().is_none());
        let t = Transcript {
            version: TRANSCRIPT_VERSION,
            language: "en".into(),
            model: "small".into(),
            words: vec![Word {
                text: "hi".into(),
                start: MediaTime::from_secs(1),
                end: MediaTime::from_secs(2),
                confidence: 0.5,
            }],
            note: None,
            sounds: Vec::new(),
            segments: Vec::new(),
            dropped: Vec::new(),
        };
        write_transcript(dir.path(), &t).unwrap();
        assert_eq!(read_transcript(dir.path()).unwrap().unwrap(), t);
        assert!(!dir.path().join("transcript.json.tmp").exists());
        assert!(remove_transcript(dir.path()).unwrap());
        assert!(!remove_transcript(dir.path()).unwrap());
    }

    #[test]
    fn a_damaged_or_newer_transcript_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(transcript_path(dir.path()), "{ nope").unwrap();
        assert!(read_transcript(dir.path())
            .unwrap_err()
            .to_string()
            .contains("damaged"));
        fs::write(
            transcript_path(dir.path()),
            r#"{"version":99,"language":"en","model":"x","words":[],"note":null}"#,
        )
        .unwrap();
        assert_eq!(
            read_transcript(dir.path()).unwrap_err().code().as_str(),
            "invalid_input"
        );
    }
}
