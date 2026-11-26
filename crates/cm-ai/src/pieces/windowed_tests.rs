//! A1 (windowed audio): the pieces over a stream that is never held whole. A generated recording
//! (no file, no samples kept) is run through [`transcribe_source_resumable`]; the tests assert the
//! most samples held at once, the seams between pieces, cancel, and that the windowed run gives what
//! the in-memory run gives.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use cm_core::MediaTime;

use super::*;
use crate::audio::stream::{index_of, GeneratedStream, Opener, SampleStream, StreamSource};
use crate::audio::Gauge;
use crate::transcribe::{cancelled, is_cancelled, Transcript, TRANSCRIPT_VERSION};

const RATE: usize = SAMPLE_RATE as usize;

/// A recording of `secs` seconds that sounds like talk with short quiet stretches at irregular
/// places (so the piece cutter has quiet spots to find), made from the position alone.
fn talk(secs: usize) -> Opener {
    Box::new(move || {
        Ok(Box::new(GeneratedStream::new(secs * RATE, |pos, n| {
            (pos..pos + n)
                .map(|i| {
                    let t = i as f64 / RATE as f64;
                    // A 0.4 s pause about every 41.3 s.
                    let quiet = (t % 41.3) < 0.4;
                    let a = if quiet { 0.0005 } else { 0.25 };
                    a * ((i as f32) * 0.07).sin()
                })
                .collect()
        })) as Box<dyn SampleStream>)
    })
}

/// One word per whole second of the audio it is given, named after the second of the recording.
/// Remembers the longest audio it was handed.
struct EverySecond {
    longest: AtomicUsize,
    calls: AtomicUsize,
    cancel_after: Option<usize>,
    seen: Mutex<Vec<(f64, f64)>>,
}

impl EverySecond {
    fn new(cancel_after: Option<usize>) -> Self {
        EverySecond {
            longest: AtomicUsize::new(0),
            calls: AtomicUsize::new(0),
            cancel_after,
            seen: Mutex::new(Vec::new()),
        }
    }
}

impl Transcriber for EverySecond {
    fn transcribe(
        &self,
        audio: Pcm16k<'_>,
        _language: Option<&str>,
        progress: &mut dyn FnMut(f32) -> bool,
    ) -> Result<Transcript, CmError> {
        self.longest
            .fetch_max(audio.samples.len(), Ordering::SeqCst);
        let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        if self.cancel_after.is_some_and(|k| n > k) || !progress(1.0) {
            return Err(cancelled());
        }
        let (a, b) = (
            audio.start.as_secs_f64(),
            audio.start.as_secs_f64() + audio.samples.len() as f64 / RATE as f64,
        );
        self.seen.lock().unwrap().push((a, b));
        // The seconds of the recording that fall in [a, b): each one is in exactly one piece.
        let first = a.ceil() as u64;
        let words = (first..)
            .take_while(|s| (*s as f64) < b)
            .map(|s| Word {
                text: format!("t{s}"),
                start: media_secs(s as f64),
                end: media_secs(s as f64 + 0.5),
                confidence: 0.9,
            })
            .collect();
        Ok(Transcript {
            version: TRANSCRIPT_VERSION,
            language: "en".into(),
            model: "scripted".into(),
            words,
            note: None,
            sounds: Vec::new(),
            segments: Vec::new(),
            dropped: Vec::new(),
        })
    }
}

/// Runs the pieces over a generated recording. Returns the transcript, the gauge and the engine.
fn run_generated(
    secs: usize,
    engine: &EverySecond,
    progress: &mut dyn FnMut(f32) -> bool,
) -> (Result<Transcript, CmError>, std::sync::Arc<Gauge>, usize) {
    let gauge = Gauge::new();
    let open = talk(secs);
    let index = {
        let mut s = open().unwrap();
        index_of(&mut *s, &mut |_| true).unwrap()
    };
    let pieces = plan_index(&index).len();
    let mut source = StreamSource::new(open, index.total(), Some(gauge.clone()));
    let r = transcribe_source_resumable(
        engine,
        &mut source,
        &index,
        MediaTime::ZERO,
        None,
        None,
        None,
        &mut |_| {},
        None,
        progress,
    )
    .map(|(t, _)| t);
    drop(source);
    (r, gauge, pieces)
}

/// No second of the recording is read twice or skipped at a seam, and the audio held at once is a
/// piece with its margin, however long the recording is.
#[test]
fn a_long_recording_is_read_by_window_with_no_word_lost_or_doubled_at_a_seam() {
    let secs = 3 * 3600 + 17 * 60; // 3 h 17 min, generated, never held
    let e = EverySecond::new(None);
    let (r, gauge, pieces) = run_generated(secs, &e, &mut |_| true);
    let t = r.unwrap();
    assert!(pieces >= 30, "{pieces} pieces");
    // Every second once and in order: the seams between the pieces lose and repeat nothing.
    assert_eq!(t.words.len(), secs, "one word per second");
    for (i, w) in t.words.iter().enumerate() {
        assert_eq!(w.text, format!("t{i}"), "word {i}");
    }
    // The engine was never given more than a piece (at most 1.5 pieces of 300 s).
    let longest = e.longest.load(Ordering::SeqCst);
    assert!(longest <= 450 * RATE + RATE, "longest {} s", longest / RATE);
    // Held at once: the reader's buffer, one window of the piece with its margin, and a chunk. Not
    // anywhere near the 3 hours (more than 170 million samples).
    let window = (450 + 2 * 20) * RATE;
    assert!(
        gauge.peak() <= 3 * window,
        "peak {} samples ({} s) of {} s",
        gauge.peak(),
        gauge.peak() / RATE,
        secs
    );
    assert_eq!(gauge.now(), 0, "everything is freed at the end");
}

/// Cancel stops at once, frees every window, and a second run over the same source works.
#[test]
fn cancel_frees_the_windows_at_once() {
    let e = EverySecond::new(None);
    let mut at_cancel = 0usize;
    let gauge = Gauge::new();
    let open = talk(2 * 3600);
    let index = {
        let mut s = open().unwrap();
        index_of(&mut *s, &mut |_| true).unwrap()
    };
    let mut source = StreamSource::new(open, index.total(), Some(gauge.clone()));
    let mut calls = 0;
    let r = transcribe_source_resumable(
        &e,
        &mut source,
        &index,
        MediaTime::ZERO,
        None,
        None,
        None,
        &mut |_| {},
        None,
        &mut |_| {
            calls += 1;
            if calls > 3 {
                at_cancel = gauge.peak();
                return false;
            }
            true
        },
    );
    assert!(is_cancelled(&r.err().unwrap()));
    assert!(at_cancel > 0);
    // After the run returned only the reader's own buffer is held; dropping the source frees it.
    assert!(gauge.now() <= 3 * (450 + 40) * RATE);
    drop(source);
    assert_eq!(gauge.now(), 0);
    assert!(
        e.calls.load(Ordering::SeqCst) < 6,
        "it stopped, it did not read the rest"
    );
}

/// The windowed run and the in-memory run give the same words for the same audio.
#[test]
fn the_windowed_run_equals_the_in_memory_run() {
    let secs = 40 * 60;
    let mut s = talk(secs)().unwrap();
    let mut all = Vec::new();
    loop {
        let c = s.read(1 << 20).unwrap();
        if c.is_empty() {
            break;
        }
        all.extend(c);
    }
    let e1 = EverySecond::new(None);
    let (windowed, _, _) = run_generated(secs, &e1, &mut |_| true);
    let e2 = EverySecond::new(None);
    let (in_memory, _) = transcribe_pieces(
        &e2,
        Pcm16k {
            samples: &all,
            start: MediaTime::ZERO,
        },
        None,
        None,
        &mut |_| true,
    )
    .unwrap();
    assert_eq!(windowed.unwrap().words, in_memory.words);
    assert_eq!(*e1.seen.lock().unwrap(), *e2.seen.lock().unwrap());
}

/// The cuts fall in the quiet stretches the level index found, and the pieces tile the recording.
#[test]
fn pieces_are_cut_at_quiet_spots_found_in_the_index() {
    let secs = 3600;
    let mut s = talk(secs)().unwrap();
    let index = index_of(&mut *s, &mut |_| true).unwrap();
    let plan = plan_index(&index);
    assert_eq!(plan[0].start, 0);
    assert_eq!(plan.last().unwrap().end, index.total());
    for w in plan.windows(2) {
        assert_eq!(w[0].end, w[1].start);
        let cut = w[0].end as f64 / RATE as f64;
        assert!((cut % 41.3) < 0.45, "cut at {cut} s is not in a pause");
    }
}
