//! Audio by window (A1): a stream of 16 kHz mono samples, a mix of tracks on one timeline, and a
//! reader that hands out one window at a time. The whole recording is never held: the reader keeps
//! only the part between the window it was asked for and the end of that window.
//!
//! * [`SampleStream`] is a forward-only source. [`FfmpegStream`] reads a file through the FFmpeg
//!   sidecar (as `decode_16k_mono` does) and kills the process when dropped, so a cancel frees at
//!   once; [`GeneratedStream`] makes samples from a function (tests, no file).
//! * [`MixStream`] puts several streams on one timeline (each starts at its offset) and adds them
//!   with the same clamping as [`super::mix_at`].
//! * [`WindowReader`] answers "the samples `a..b`" for ranges that move forward (a piece after
//!   another, a little overlap allowed), starting the stream again only if a range lies before
//!   what it still has.
//! * [`Window`] is one answer. Every held buffer is counted in a [`Gauge`], which the tests read to
//!   show the most samples that were held at once.

use std::io::Read;
use std::ops::Range;
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use cm_core::CmError;

use super::SAMPLE_RATE;

/// A forward-only source of 16 kHz mono samples.
pub trait SampleStream: Send {
    /// Up to `max` more samples; an empty answer is the end.
    fn read(&mut self, max: usize) -> Result<Vec<f32>, CmError>;
}

/// Opens a stream from its start (a reader opens it again when asked for something it passed).
pub type Opener = Box<dyn Fn() -> Result<Box<dyn SampleStream>, CmError> + Send + Sync>;

/// How many samples are held, now and at most (an accounting hook for tests and for the memory
/// figure of a job).
#[derive(Debug, Default)]
pub struct Gauge {
    now: AtomicUsize,
    peak: AtomicUsize,
}

impl Gauge {
    pub fn new() -> Arc<Gauge> {
        Arc::new(Gauge::default())
    }

    fn add(&self, n: usize) {
        let now = self.now.fetch_add(n, Ordering::SeqCst) + n;
        self.peak.fetch_max(now, Ordering::SeqCst);
    }

    fn sub(&self, n: usize) {
        self.now.fetch_sub(n, Ordering::SeqCst);
    }

    /// Samples held right now.
    pub fn now(&self) -> usize {
        self.now.load(Ordering::SeqCst)
    }

    /// The most samples held at one time.
    pub fn peak(&self) -> usize {
        self.peak.load(Ordering::SeqCst)
    }
}

/// One window of audio: `samples` start at sample `start` of the recording.
#[derive(Debug)]
pub struct Window {
    pub start: usize,
    pub samples: Vec<f32>,
    gauge: Option<Arc<Gauge>>,
}

impl Window {
    pub fn new(start: usize, samples: Vec<f32>) -> Window {
        Window {
            start,
            samples,
            gauge: None,
        }
    }

    fn counted(start: usize, samples: Vec<f32>, gauge: &Option<Arc<Gauge>>) -> Window {
        if let Some(g) = gauge {
            g.add(samples.len());
        }
        Window {
            start,
            samples,
            gauge: gauge.clone(),
        }
    }

    /// The samples, handed over (the gauge counts them as released).
    pub fn into_samples(mut self) -> Vec<f32> {
        if let Some(g) = self.gauge.take() {
            g.sub(self.samples.len());
        }
        std::mem::take(&mut self.samples)
    }

    pub fn end(&self) -> usize {
        self.start + self.samples.len()
    }

    /// Whether the window holds all of `r` (a range past the end of the recording is held when the
    /// window reaches the end).
    pub fn covers(&self, r: &Range<usize>, total: usize) -> bool {
        self.start <= r.start && (self.end() >= r.end || self.end() >= total)
    }

    /// The samples of `r`, cut to what the window holds.
    pub fn slice(&self, r: Range<usize>) -> &[f32] {
        let a = r.start.clamp(self.start, self.end()) - self.start;
        let b = r.end.clamp(self.start, self.end()) - self.start;
        &self.samples[a..b.max(a)]
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if let Some(g) = &self.gauge {
            g.sub(self.samples.len());
        }
    }
}

/// Audio a job reads by window: its length and any range of it (the pieces run forward, so a
/// [`WindowReader`] serves them without holding the rest).
pub trait AudioSource {
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn window(&mut self, range: Range<usize>) -> Result<Window, CmError>;
}

/// Audio in memory (short audio, tests): a window is a copy of the range.
pub struct SliceSource<'a>(pub &'a [f32]);

impl AudioSource for SliceSource<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn window(&mut self, r: Range<usize>) -> Result<Window, CmError> {
        let b = r.end.min(self.0.len());
        let a = r.start.min(b);
        Ok(Window::new(a, self.0[a..b].to_vec()))
    }
}

/// Audio read from a stream by window.
pub struct StreamSource {
    reader: WindowReader,
    len: usize,
}

impl StreamSource {
    pub fn new(open: Opener, len: usize, gauge: Option<Arc<Gauge>>) -> StreamSource {
        StreamSource {
            reader: WindowReader::new(open, gauge),
            len,
        }
    }
}

impl AudioSource for StreamSource {
    fn len(&self) -> usize {
        self.len
    }

    fn window(&mut self, r: Range<usize>) -> Result<Window, CmError> {
        self.reader
            .window(r.start.min(self.len)..r.end.min(self.len))
    }
}

/// Chunk size of a read from a stream (about 1 s of audio).
const CHUNK: usize = SAMPLE_RATE as usize;

/// Windows over a stream that moves forward.
pub struct WindowReader {
    open: Opener,
    stream: Option<Box<dyn SampleStream>>,
    /// Samples from `buf_start`, read and not yet dropped.
    buf: Vec<f32>,
    buf_start: usize,
    ended: bool,
    held: usize,
    gauge: Option<Arc<Gauge>>,
}

impl WindowReader {
    pub fn new(open: Opener, gauge: Option<Arc<Gauge>>) -> WindowReader {
        WindowReader {
            open,
            stream: None,
            buf: Vec::new(),
            buf_start: 0,
            ended: false,
            held: 0,
            gauge,
        }
    }

    fn account(&mut self) {
        if let Some(g) = &self.gauge {
            let now = self.buf.len();
            if now >= self.held {
                g.add(now - self.held);
            } else {
                g.sub(self.held - now);
            }
            self.held = now;
        }
    }

    fn restart(&mut self) -> Result<(), CmError> {
        self.stream = None;
        self.buf.clear();
        self.buf.shrink_to_fit();
        self.account();
        self.buf_start = 0;
        self.ended = false;
        self.stream = Some((self.open)()?);
        Ok(())
    }

    /// The samples of `r` (shorter at the end of the stream). A stream that fails (an FFmpeg that
    /// was killed, which a job that holds one for hours can meet) is opened again once and read
    /// up to `r`; a second failure is the error.
    pub fn window(&mut self, r: Range<usize>) -> Result<Window, CmError> {
        if let Err(first) = self.fill(&r) {
            if self.stream.is_none() {
                return Err(first);
            }
            log::warn!("the audio stream failed ({first}); reading it again from its start");
            self.stream = None;
            self.fill(&r)?;
        }
        let a = r.start.max(self.buf_start);
        let b = r.end.min(self.buf_start + self.buf.len());
        let samples = if b > a {
            self.buf[a - self.buf_start..b - self.buf_start].to_vec()
        } else {
            Vec::new()
        };
        Ok(Window::counted(a, samples, &self.gauge))
    }

    /// Reads until the buffer holds `r` (or the stream ends).
    fn fill(&mut self, r: &Range<usize>) -> Result<(), CmError> {
        if self.stream.is_none() || r.start < self.buf_start {
            self.restart()?;
        }
        // Drop what is before the range.
        let drop = r.start.saturating_sub(self.buf_start).min(self.buf.len());
        self.buf.drain(..drop);
        self.buf_start += drop;
        self.account();
        // Skip, without keeping, what lies between the end of the buffer and the range.
        while self.buf_start < r.start && !self.ended {
            let chunk = self
                .stream
                .as_mut()
                .map_or(Ok(Vec::new()), |s| s.read(CHUNK))?;
            if chunk.is_empty() {
                self.ended = true;
                break;
            }
            let skip = (r.start - self.buf_start).min(chunk.len());
            self.buf_start += skip;
            self.buf.extend_from_slice(&chunk[skip..]);
            self.account();
        }
        while self.buf_start + self.buf.len() < r.end && !self.ended {
            let chunk = self
                .stream
                .as_mut()
                .map_or(Ok(Vec::new()), |s| s.read(CHUNK))?;
            if chunk.is_empty() {
                self.ended = true;
                break;
            }
            self.buf.extend_from_slice(&chunk);
            self.account();
        }
        Ok(())
    }
}

impl Drop for WindowReader {
    fn drop(&mut self) {
        self.buf.clear();
        self.account();
    }
}

/// Samples made by a function of the position, for tests and measurements: no file, no memory.
pub struct GeneratedStream<F: FnMut(usize, usize) -> Vec<f32> + Send> {
    pos: usize,
    total: usize,
    make: F,
}

impl<F: FnMut(usize, usize) -> Vec<f32> + Send> GeneratedStream<F> {
    /// `make(position, count)` returns exactly `count` samples.
    pub fn new(total: usize, make: F) -> Self {
        GeneratedStream {
            pos: 0,
            total,
            make,
        }
    }
}

impl<F: FnMut(usize, usize) -> Vec<f32> + Send> SampleStream for GeneratedStream<F> {
    fn read(&mut self, max: usize) -> Result<Vec<f32>, CmError> {
        let n = max.min(self.total - self.pos);
        let out = (self.make)(self.pos, n);
        self.pos += n;
        Ok(out)
    }
}

/// A file decoded by the FFmpeg sidecar to 16 kHz mono `f32`. Dropping it stops FFmpeg.
pub struct FfmpegStream {
    child: Child,
    out: std::process::ChildStdout,
    carry: Vec<u8>,
    file: std::path::PathBuf,
    done: bool,
}

impl FfmpegStream {
    pub fn open(file: &Path) -> Result<FfmpegStream, CmError> {
        let tools = cm_media::tools::locate()?;
        let mut child = cm_platform::process::command(&tools.ffmpeg)
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(file)
            .args(["-vn", "-ac", "1", "-ar"])
            .arg(SAMPLE_RATE.to_string())
            .args(["-f", "f32le", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| CmError::internal(format!("cannot run FFmpeg: {e}")))?;
        let out = child
            .stdout
            .take()
            .ok_or_else(|| CmError::internal("FFmpeg has no output"))?;
        Ok(FfmpegStream {
            child,
            out,
            carry: Vec::new(),
            file: file.to_path_buf(),
            done: false,
        })
    }

    /// An [`Opener`] for `file`.
    pub fn opener(file: &Path) -> Opener {
        let file = file.to_path_buf();
        Box::new(move || Ok(Box::new(FfmpegStream::open(&file)?) as Box<dyn SampleStream>))
    }
}

impl SampleStream for FfmpegStream {
    fn read(&mut self, max: usize) -> Result<Vec<f32>, CmError> {
        let mut samples: Vec<f32> = Vec::with_capacity(max.min(1 << 20));
        let mut buf = vec![0u8; (max.min(1 << 18)) * 4];
        while samples.len() < max && !self.done {
            let want = ((max - samples.len()) * 4).min(buf.len());
            let n = self
                .out
                .read(&mut buf[..want])
                .map_err(|e| CmError::internal(format!("reading FFmpeg output: {e}")))?;
            if n == 0 {
                self.done = true;
                break;
            }
            self.carry.extend_from_slice(&buf[..n]);
            let whole = self.carry.len() / 4 * 4;
            let (words, _) = self.carry[..whole].as_chunks::<4>();
            samples.extend(words.iter().map(|b| f32::from_le_bytes(*b)));
            self.carry.drain(..whole);
        }
        if self.done && samples.is_empty() {
            let status = self
                .child
                .wait()
                .map_err(|e| CmError::internal(format!("FFmpeg: {e}")))?;
            if !status.success() {
                let mut err = String::new();
                if let Some(mut s) = self.child.stderr.take() {
                    let _ = s.read_to_string(&mut err);
                }
                let err = err
                    .lines()
                    .last()
                    .map_or_else(|| format!("unknown error, {status}"), str::to_owned);
                return Err(CmError::invalid_input(format!(
                    "FFmpeg could not read the audio of {}: {err}",
                    self.file.display()
                )));
            }
        }
        Ok(samples)
    }
}

impl Drop for FfmpegStream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct MixTrack {
    stream: Box<dyn SampleStream>,
    offset: usize,
    /// Samples read from the stream and not yet used, from stream position `from`.
    pending: Vec<f32>,
    from: usize,
    ended: bool,
}

impl MixTrack {
    /// The stream's samples `a..b` (shorter at its end).
    fn take(&mut self, a: usize, b: usize) -> Result<Vec<f32>, CmError> {
        while self.from + self.pending.len() < b && !self.ended {
            let chunk = self
                .stream
                .read(CHUNK.max(b - self.from - self.pending.len()))?;
            if chunk.is_empty() {
                self.ended = true;
            }
            self.pending.extend_from_slice(&chunk);
        }
        let end = (self.from + self.pending.len()).min(b);
        let out = if end > a {
            self.pending[a - self.from..end - self.from].to_vec()
        } else {
            Vec::new()
        };
        let used = (b.min(self.from + self.pending.len())).saturating_sub(self.from);
        self.pending.drain(..used);
        self.from += used;
        Ok(out)
    }
}

/// Several streams on one timeline: each starts at its offset (samples), and where they overlap
/// they are added and clamped to -1..1 (as [`super::mix_at`] does).
pub struct MixStream {
    tracks: Vec<MixTrack>,
    pos: usize,
}

impl MixStream {
    pub fn new(parts: Vec<(Box<dyn SampleStream>, usize)>) -> MixStream {
        MixStream {
            tracks: parts
                .into_iter()
                .map(|(stream, offset)| MixTrack {
                    stream,
                    offset,
                    pending: Vec::new(),
                    from: 0,
                    ended: false,
                })
                .collect(),
            pos: 0,
        }
    }

    /// An [`Opener`] that opens every `(file, offset)` and mixes them.
    pub fn opener(files: Vec<(std::path::PathBuf, usize)>) -> Opener {
        Box::new(move || {
            let mut parts = Vec::new();
            for (f, off) in &files {
                parts.push((
                    Box::new(FfmpegStream::open(f)?) as Box<dyn SampleStream>,
                    *off,
                ));
            }
            Ok(Box::new(MixStream::new(parts)) as Box<dyn SampleStream>)
        })
    }
}

impl SampleStream for MixStream {
    fn read(&mut self, max: usize) -> Result<Vec<f32>, CmError> {
        let (pos, end) = (self.pos, self.pos + max);
        let mut out = vec![0.0f32; max];
        let mut len = 0usize;
        let mut any_open = false;
        for t in &mut self.tracks {
            // Stream positions that fall in pos..end.
            let (a, b) = (pos.saturating_sub(t.offset), end.saturating_sub(t.offset));
            let got = if b > a { t.take(a, b)? } else { Vec::new() };
            let start_in_out = t.offset.saturating_sub(pos).min(max);
            for (i, s) in got.iter().enumerate() {
                if let Some(d) = out.get_mut(start_in_out + i) {
                    *d = (*d + *s).clamp(-1.0, 1.0);
                }
            }
            if !got.is_empty() {
                len = len.max(start_in_out + got.len());
            }
            // A track that has not reached its offset or has not ended still holds the timeline.
            if !t.ended || end <= t.offset {
                any_open = true;
            }
        }
        let n = if any_open { max } else { len };
        out.truncate(n);
        self.pos += n;
        Ok(out)
    }
}

/// Builds the level index of a stream in one pass. `keep_going` is called about every 30 s of
/// audio with the samples read so far; `false` stops with the cancelled error.
pub fn index_of(
    stream: &mut dyn SampleStream,
    keep_going: &mut dyn FnMut(usize) -> bool,
) -> Result<super::LevelIndex, CmError> {
    let mut b = super::LevelBuilder::new();
    let mut next_check = 0usize;
    loop {
        let chunk = stream.read(CHUNK * 4)?;
        if chunk.is_empty() {
            break;
        }
        b.push(&chunk);
        if b.samples() >= next_check {
            next_check = b.samples() + CHUNK * 30;
            if !keep_going(b.samples()) {
                return Err(crate::transcribe::cancelled());
            }
        }
    }
    Ok(b.finish())
}

/// [`index_of`] over a fresh stream from `open`; a stream that fails (not a cancel) is opened
/// again once.
pub fn index_of_open(
    open: &Opener,
    keep_going: &mut dyn FnMut(usize) -> bool,
) -> Result<super::LevelIndex, CmError> {
    match index_of(&mut *open()?, keep_going) {
        Err(e) if !crate::transcribe::is_cancelled(&e) => {
            log::warn!("the audio stream failed ({e}); reading it again");
            index_of(&mut *open()?, keep_going)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(total: usize) -> Opener {
        Box::new(move || {
            Ok(Box::new(GeneratedStream::new(total, |pos, n| {
                (pos..pos + n).map(|i| (i % 1000) as f32 / 2000.0).collect()
            })) as Box<dyn SampleStream>)
        })
    }

    #[test]
    fn windows_move_forward_and_hold_only_the_window() {
        let total = 16_000 * 600;
        let gauge = Gauge::new();
        let mut src = StreamSource::new(ramp(total), total, Some(gauge.clone()));
        let win = 16_000 * 30;
        let mut at = 0;
        while at < total {
            let w = src
                .window(at.saturating_sub(16_000)..(at + win + 16_000).min(total))
                .unwrap();
            assert_eq!(w.slice(at..at + 10)[3], ((at + 3) % 1000) as f32 / 2000.0);
            at += win;
        }
        // One window, the reader's buffer, and a chunk: never anywhere near the 600 s.
        assert!(gauge.peak() < 4 * win, "peak {}", gauge.peak());
        drop(src);
        assert_eq!(
            gauge.now(),
            0,
            "everything freed when the source is dropped"
        );
    }

    /// A stream that dies once (FFmpeg killed) is opened again and the window comes out right.
    #[test]
    fn a_stream_that_fails_once_is_read_again() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let opened = Arc::new(AtomicUsize::new(0));
        let open = || -> Result<Box<dyn SampleStream>, CmError> {
            Ok(Box::new(GeneratedStream::new(100_000, |pos, n| {
                (pos..pos + n).map(|i| (i % 1000) as f32 / 2000.0).collect()
            })))
        };
        // A wrapper that turns the first stream's later reads into errors.
        struct Dies(Box<dyn SampleStream>, usize, bool);
        impl SampleStream for Dies {
            fn read(&mut self, max: usize) -> Result<Vec<f32>, CmError> {
                if self.2 && self.1 >= 50_000 {
                    return Err(CmError::invalid_input("FFmpeg was killed"));
                }
                let v = self.0.read(max.min(10_000))?;
                self.1 += v.len();
                Ok(v)
            }
        }
        let o2 = opened.clone();
        let dies: Opener = Box::new(move || {
            let first = o2.fetch_add(1, Ordering::SeqCst) == 0;
            Ok(Box::new(Dies(open()?, 0, first)) as Box<dyn SampleStream>)
        });
        let mut r = WindowReader::new(dies, None);
        let w = r.window(60_000..70_000).unwrap();
        assert_eq!(w.samples.len(), 10_000);
        assert_eq!(w.samples[0], (60_000 % 1000) as f32 / 2000.0);
        assert_eq!(opened.load(Ordering::SeqCst), 2, "opened a second time");
    }

    #[test]
    fn going_back_starts_the_stream_again() {
        let total = 100_000;
        let mut src = StreamSource::new(ramp(total), total, None);
        let late = src.window(80_000..90_000).unwrap();
        let early = src.window(10..20).unwrap();
        assert_eq!(late.samples[0], (80_000 % 1000) as f32 / 2000.0);
        assert_eq!(early.samples[0], 10.0 / 2000.0);
        assert_eq!(src.window(99_990..120_000).unwrap().samples.len(), 10);
    }

    #[test]
    fn a_mix_equals_mix_at_of_the_whole_tracks() {
        let a: Vec<f32> = (0..50_000)
            .map(|i| ((i % 97) as f32 - 48.0) / 60.0)
            .collect();
        let b: Vec<f32> = (0..30_000)
            .map(|i| ((i % 53) as f32 - 26.0) / 30.0)
            .collect();
        let mut want = Vec::new();
        super::super::mix_at(&mut want, &a, 0);
        super::super::mix_at(&mut want, &b, 40_000);
        let of = |v: Vec<f32>| -> Box<dyn SampleStream> {
            let n = v.len();
            Box::new(GeneratedStream::new(n, move |p, c| v[p..p + c].to_vec()))
        };
        for step in [1_000usize, 7_777, 200_000] {
            let mut m = MixStream::new(vec![(of(a.clone()), 0), (of(b.clone()), 40_000)]);
            let mut got = Vec::new();
            loop {
                let c = m.read(step).unwrap();
                if c.is_empty() {
                    break;
                }
                got.extend(c);
            }
            assert_eq!(got, want, "step {step}");
        }
    }

    #[test]
    fn the_index_of_a_stream_matches_the_index_of_the_samples() {
        let total = 16_000 * 70;
        let samples: Vec<f32> = (0..total)
            .map(|i| ((i * 31) % 997) as f32 / 3000.0)
            .collect();
        let mut s = (ramp(total))().unwrap();
        let idx = index_of(&mut *s, &mut |_| true).unwrap();
        let direct: Vec<f32> = (0..total).map(|i| (i % 1000) as f32 / 2000.0).collect();
        assert_eq!(idx, super::super::LevelIndex::from_samples(&direct));
        let _ = samples;
        let mut s = (ramp(total))().unwrap();
        let e = index_of(&mut *s, &mut |_| false).unwrap_err();
        assert!(crate::transcribe::is_cancelled(&e));
    }
}
