//! The audio editor's logic, free of any display (VOC-2, redesign V4): speaker colours, the turns
//! of the transcript, the line under the playhead, the "now speaking" card, markers on the
//! session clock, the waveform columns, the speaker lane, the overview strip and the keys of an
//! audio recording. The GPUI drawing is in `ui::recording_editor::audio_view`.
//!
//! Times are session time (pauses included) unless a function says "recorded", which is the
//! clock of the HUD timer and of `manifest.markers` (pauses removed).

use std::ops::Range;

use cm_ai::caption::CaptionLine;
use cm_ai::recording::file_to_session;
use cm_ai::speakers::{Segment, Speaker, WordLabel};
use cm_ai::transcribe::Word;
use cm_core::{MediaTime, PauseGap};
use cm_library::manifest::RecManifest;
use cm_media::decode::LanePeaks;

use super::geom::Geom;
use super::keys::{map_key, Cmd};
use crate::theme::Color;

// ---- speakers ---------------------------------------------------------------------------

/// The number of speaker colours (AU-3).
pub const SPEAKER_SLOTS: usize = crate::theme::speaker::COLOURS.len();

/// The colour of palette slot `slot` (it repeats after the sixth).
pub fn speaker_colour(slot: usize) -> Color {
    crate::theme::speaker::COLOURS[slot % SPEAKER_SLOTS]
}

/// Where speaker `id` is in the list (its colour follows the position); an unknown id counts by
/// its number so the colour is still stable.
pub fn speaker_index(speakers: &[Speaker], id: u32) -> usize {
    speakers
        .iter()
        .position(|s| s.id == id)
        .unwrap_or(id.saturating_sub(1) as usize)
}

/// The letter in the avatar: the number of "Speaker 4", else the first letter, upper case.
pub fn initial(name: &str) -> String {
    let name = name.trim();
    if let Some(n) = name.strip_prefix("Speaker ") {
        if let Some(c) = n.trim().chars().next().filter(char::is_ascii_digit) {
            return c.to_string();
        }
    }
    name.chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default()
}

/// `m:ss`, or `h:mm:ss` from one hour (the time chips).
pub fn clock(t: MediaTime) -> String {
    let s = t.as_secs_f64().max(0.0) as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// The two ends of a range as `m:ss` (AU-5): neither is past the total, so a range never reads
/// "0:00 - 6:11" of a recording that is 6:10 long.
pub fn clock_range(from: MediaTime, to: MediaTime, total: MediaTime) -> (String, String) {
    let to = to.min(total);
    (clock(from.min(to)), clock(to))
}

/// `m:ss.f` with the tenth (the transport readout, the only place a tenth is shown).
pub fn clock_tenths(t: MediaTime) -> String {
    let ticks = t.ticks().max(0) as u64;
    let per = cm_core::TICKS_PER_SECOND as u64;
    let whole = ticks / per;
    let tenth = ticks % per * 10 / per;
    let (h, m, s) = (whole / 3600, whole / 60 % 60, whole % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}.{tenth}")
    } else {
        format!("{m}:{s:02}.{tenth}")
    }
}

// ---- markers ----------------------------------------------------------------------------

/// A marker on the session clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkerView {
    pub at: MediaTime,
    pub label: String,
}

/// The markers of a manifest, moved onto the session clock (the manifest keeps recorded time).
pub fn markers_of(m: &RecManifest) -> Vec<MarkerView> {
    let mut out: Vec<MarkerView> = m
        .markers
        .iter()
        .map(|k| MarkerView {
            at: file_to_session(&m.gaps, k.at, false),
            label: k.label.clone().unwrap_or_default(),
        })
        .collect();
    out.sort_by_key(|k| k.at);
    out
}

/// The recorded time (pauses removed) of a session time, the clock `add_marker` takes. Inside a
/// pause it is the moment the pause began.
pub fn recorded_at(gaps: &[PauseGap], session: MediaTime) -> MediaTime {
    let mut sorted: Vec<&PauseGap> = gaps.iter().collect();
    sorted.sort_by_key(|g| g.from);
    let mut removed = 0i64;
    for g in sorted {
        if g.to <= session {
            removed += (g.to - g.from).ticks();
        } else if g.from < session {
            removed += (session - g.from).ticks();
            break;
        } else {
            break;
        }
    }
    MediaTime::from_ticks((session.ticks() - removed).max(0))
}

// ---- turns of the transcript ------------------------------------------------------------

/// One stretch of the transcript by one speaker (or one line when nobody was identified).
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    pub speaker: Option<u32>,
    pub start: MediaTime,
    pub end: MediaTime,
    /// Indices into the caption lines.
    pub lines: Vec<usize>,
    /// Someone else spoke at once during some of its words.
    pub overlap: bool,
}

/// The speaker of a caption line: the one whose words are most of it (the first on a tie), and
/// whether any of its words had others speaking at once. `words` and `labels` go together and are
/// sorted by time.
pub fn line_speaker(
    line: &CaptionLine,
    words: &[Word],
    labels: &[WordLabel],
) -> (Option<u32>, bool) {
    let first = words.partition_point(|w| mid(w) < line.start);
    let mut counts: Vec<(u32, usize)> = Vec::new();
    let mut overlap = false;
    for (w, l) in words[first..]
        .iter()
        .zip(&labels[first.min(labels.len())..])
    {
        if mid(w) >= line.end {
            break;
        }
        if let Some(id) = l.speaker {
            overlap |= l.overlap;
            match counts.iter_mut().find(|(s, _)| *s == id) {
                Some((_, n)) => *n += 1,
                None => counts.push((id, 1)),
            }
        }
    }
    let best = counts
        .iter()
        .fold(None::<(u32, usize)>, |b, &(s, n)| match b {
            Some((_, bn)) if bn >= n => b,
            _ => Some((s, n)),
        });
    (best.map(|(s, _)| s), overlap)
}

pub(crate) fn mid(w: &Word) -> MediaTime {
    MediaTime::from_ticks((w.start.ticks() + w.end.ticks()) / 2)
}

/// Groups the caption lines into turns: neighbouring lines of the same identified speaker are one
/// turn; lines nobody was identified for stand alone.
pub fn build_turns(lines: &[CaptionLine], words: &[Word], labels: &[WordLabel]) -> Vec<Turn> {
    group_turns(lines, |l| line_speaker(l, words, labels))
}

/// [`build_turns`] for lines that have no words of their own (a translation): the speaker of a
/// line is the one the speaker segments cover most of it with.
pub fn build_turns_by_segments(lines: &[CaptionLine], segments: &[Segment]) -> Vec<Turn> {
    group_turns(lines, |l| line_speaker_by_segments(l, segments))
}

/// The speaker of a line from the speaker segments: the one covering most of the line, and
/// whether a second speaker covers a quarter of it or more (they spoke at once).
pub fn line_speaker_by_segments(line: &CaptionLine, segments: &[Segment]) -> (Option<u32>, bool) {
    let mut cover: Vec<(u32, i64)> = Vec::new();
    for s in segments {
        let (a, b) = (s.start.max(line.start), s.end.min(line.end));
        if b > a {
            let d = (b - a).ticks();
            match cover.iter_mut().find(|(id, _)| *id == s.speaker) {
                Some((_, t)) => *t += d,
                None => cover.push((s.speaker, d)),
            }
        }
    }
    cover.sort_by_key(|(id, t)| (std::cmp::Reverse(*t), *id));
    let span = (line.end - line.start).ticks().max(1);
    let overlap = cover.get(1).is_some_and(|(_, t)| *t * 4 >= span);
    (cover.first().map(|(id, _)| *id), overlap)
}

/// AU-2: a turn goes on across lines until the speaker changes or the speaker stops for longer
/// than this. Turns are built from whole caption lines, so a sentence is never cut in two.
pub const TURN_PAUSE: MediaTime = MediaTime::from_ticks(2 * cm_core::TICKS_PER_SECOND);

fn group_turns(
    lines: &[CaptionLine],
    speaker_of: impl Fn(&CaptionLine) -> (Option<u32>, bool),
) -> Vec<Turn> {
    let mut turns: Vec<Turn> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let (speaker, overlap) = speaker_of(line);
        match turns.last_mut() {
            // The same speaker (or nobody identified yet) and no long pause: the same turn.
            Some(t) if t.speaker == speaker && line.start - t.end <= TURN_PAUSE => {
                t.end = line.end.max(t.end);
                t.lines.push(i);
                t.overlap |= overlap;
            }
            _ => turns.push(Turn {
                speaker,
                start: line.start,
                end: line.end,
                lines: vec![i],
                overlap,
            }),
        }
    }
    turns
}

/// The turn the playhead is in: the last one that began, while the playhead is not past its end.
pub fn turn_at(turns: &[Turn], playhead: MediaTime) -> Option<usize> {
    let i = turns
        .partition_point(|t| t.start <= playhead)
        .checked_sub(1)?;
    (playhead <= turns[i].end).then_some(i)
}

/// What the transcript list shows, top to bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// An index into the turns.
    Turn(usize),
    /// An index into the markers.
    Marker(usize),
    /// An index into the visible sounds (`[unclear]`, `[noise]`, M2i).
    Sound(usize),
}

/// The turns with the markers between them: a marker goes before the first turn that starts at
/// or after it, and the ones after the last turn go at the end.
pub fn rows(turns: &[Turn], markers: &[MarkerView]) -> Vec<Row> {
    let mut out = Vec::with_capacity(turns.len() + markers.len());
    let mut next = 0;
    for (i, t) in turns.iter().enumerate() {
        while next < markers.len() && markers[next].at <= t.start {
            out.push(Row::Marker(next));
            next += 1;
        }
        out.push(Row::Turn(i));
    }
    out.extend((next..markers.len()).map(Row::Marker));
    out
}

/// [`rows`] with the sounds put in by time: a sound goes before the first turn or marker that
/// starts after it, and the later ones at the end. `sounds` are sorted by start.
pub fn rows_with_sounds(
    turns: &[Turn],
    markers: &[MarkerView],
    sounds: &[crate::ai::sounds::SoundRow],
) -> Vec<Row> {
    let base = rows(turns, markers);
    let time_of = |r: &Row| match r {
        Row::Turn(i) => turns[*i].start,
        Row::Marker(i) => markers[*i].at,
        Row::Sound(_) => MediaTime::ZERO,
    };
    let mut out = Vec::with_capacity(base.len() + sounds.len());
    let mut next = 0;
    for r in base {
        while next < sounds.len() && sounds[next].start < time_of(&r) {
            out.push(Row::Sound(next));
            next += 1;
        }
        out.push(r);
    }
    out.extend((next..sounds.len()).map(Row::Sound));
    out
}

/// The index in `rows` of the turn that holds caption line `line`.
pub fn row_of_line(rows: &[Row], turns: &[Turn], line: usize) -> Option<usize> {
    rows.iter().position(|r| match r {
        Row::Turn(t) => turns[*t].lines.contains(&line),
        Row::Marker(_) | Row::Sound(_) => false,
    })
}

/// The line the playhead is inside.
pub fn line_at(lines: &[CaptionLine], playhead: MediaTime) -> Option<usize> {
    let i = lines
        .partition_point(|l| l.start <= playhead)
        .checked_sub(1)?;
    (playhead < lines[i].end).then_some(i)
}

/// The line the "now speaking" card shows: the one under the playhead, else the last one that
/// began (the card keeps the last words through a pause).
pub fn last_line_at(lines: &[CaptionLine], playhead: MediaTime) -> Option<usize> {
    lines
        .partition_point(|l| l.start <= playhead)
        .checked_sub(1)
}

/// The byte range of the word under the playhead inside the text of its line (the board marks
/// "pricing" while it is said). The text may have been edited, so the word is looked for by its
/// letters: the n-th time the same word is said in the line is the n-th match in the text.
pub fn highlight_in(
    text: &str,
    line: &CaptionLine,
    words: &[Word],
    playhead: MediaTime,
) -> Option<Range<usize>> {
    let norm = |s: &str| s.trim_matches(|c: char| !c.is_alphanumeric()).to_owned();
    let first = words.partition_point(|w| mid(w) < line.start);
    let in_line: Vec<&Word> = words[first..]
        .iter()
        .take_while(|w| mid(w) < line.end)
        .collect();
    let k = in_line
        .iter()
        .position(|w| w.start <= playhead && playhead < w.end)?;
    let target = norm(&in_line[k].text);
    if target.is_empty() {
        return None;
    }
    let nth = in_line[..k]
        .iter()
        .filter(|w| norm(&w.text) == target)
        .count();
    text.match_indices(&target)
        .nth(nth)
        .map(|(i, m)| i..i + m.len())
}

/// What the card above the timeline shows.
#[derive(Debug, Clone, PartialEq)]
pub struct NowSpeaking {
    /// The speaker's id; `None` when nobody was identified (or there was no diarization).
    pub speaker: Option<u32>,
    /// The caption line, with the word under the playhead marked.
    pub text: String,
    pub highlight: Option<Range<usize>>,
    /// Where the line began, for the time next to the name.
    pub since: MediaTime,
}

/// The card's content at `playhead`; `None` before the first line.
pub fn now_speaking(
    lines: &[CaptionLine],
    words: &[Word],
    labels: &[WordLabel],
    playhead: MediaTime,
) -> Option<NowSpeaking> {
    let i = last_line_at(lines, playhead)?;
    let line = &lines[i];
    let (speaker, _) = line_speaker(line, words, labels);
    Some(NowSpeaking {
        speaker,
        text: line.text.replace('\n', " "),
        highlight: highlight_in(&line.text.replace('\n', " "), line, words, playhead),
        since: line.start,
    })
}

// ---- the speakers lane ------------------------------------------------------------------

/// A coloured block of the speakers lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaneBlock {
    pub start: MediaTime,
    pub end: MediaTime,
    pub speaker: u32,
}

/// Neighbouring segments of one speaker closer than `join` become one block, and the blocks are
/// in time order.
pub fn lane_blocks(segments: &[Segment], join: MediaTime) -> Vec<LaneBlock> {
    let mut sorted: Vec<&Segment> = segments.iter().collect();
    sorted.sort_by_key(|s| (s.start, s.end));
    let mut out: Vec<LaneBlock> = Vec::new();
    for s in sorted {
        match out.last_mut() {
            Some(b) if b.speaker == s.speaker && s.start <= b.end + join => {
                b.end = b.end.max(s.end);
            }
            _ => out.push(LaneBlock {
                start: s.start,
                end: s.end,
                speaker: s.speaker,
            }),
        }
    }
    out
}

// ---- waveforms --------------------------------------------------------------------------

/// A waveform on the session clock: one peak per `1 / per_sec` seconds, silence where the
/// recording was paused.
#[derive(Debug, Clone, PartialEq)]
pub struct Wave {
    pub per_sec: u32,
    pub peaks: Vec<f32>,
}

impl Wave {
    /// Moves the file's peaks onto the session clock (the pause gaps add their length).
    pub fn from_lane(lane: &LanePeaks, gaps: &[PauseGap], end: MediaTime) -> Wave {
        let per = f64::from(lane.per_sec.max(1));
        let len = (end.as_secs_f64() * per).ceil() as usize + 1;
        let mut peaks = vec![0.0_f32; len];
        for (i, p) in lane.peaks.iter().enumerate() {
            let file = lane.start + MediaTime::from_ticks((i as f64 / per * 120_000.0) as i64);
            let at = file_to_session(gaps, file, false).as_secs_f64();
            let slot = (at * per) as usize;
            if let Some(s) = peaks.get_mut(slot) {
                *s = s.max(*p);
            }
        }
        Wave {
            per_sec: lane.per_sec.max(1),
            peaks,
        }
    }

    /// A rough lane from the 96 cached bars of the library card (VOC-2.AC8), one bucket per
    /// second, shown while the real peaks are computed. The bars are square-root scaled and
    /// relative to the loudest, so they are squared back to the scale the lane draws. An empty
    /// `bars` gives an empty lane (a thin line).
    pub fn from_overview(bars: &[u8], end: MediaTime) -> Wave {
        let len = end.as_secs_f64().ceil() as usize + 1;
        let peaks = if bars.is_empty() {
            Vec::new()
        } else {
            (0..len)
                .map(|i| {
                    let b = bars[(i * bars.len() / len).min(bars.len() - 1)];
                    (f32::from(b) / 255.0).powi(2)
                })
                .collect()
        };
        Wave { per_sec: 1, peaks }
    }

    /// `cols` heights (0.0 to 1.0) for the time from `from` to `to`: the loudest peak under each
    /// column.
    pub fn columns(&self, from: MediaTime, to: MediaTime, cols: usize) -> Vec<f32> {
        let per = f64::from(self.per_sec);
        let (a, b) = (from.as_secs_f64() * per, to.as_secs_f64() * per);
        let span = (b - a).max(f64::EPSILON);
        (0..cols)
            .map(|c| {
                let lo = a + span * c as f64 / cols as f64;
                let hi = a + span * (c + 1) as f64 / cols as f64;
                let (lo_i, hi_i) = (lo.floor().max(0.0) as usize, hi.ceil().max(0.0) as usize);
                self.peaks
                    .get(lo_i..hi_i.max(lo_i + 1).min(self.peaks.len()))
                    .map_or(0.0, |s| s.iter().fold(0.0_f32, |m, p| m.max(*p)))
            })
            .collect()
    }
}

/// AU-3: the speaker the microphone track belongs to, for the Mic lane's label (the name alone,
/// never the device and never "'s mic"). With one speaker it is that speaker. With several it is
/// the one whose speech is loudest on the microphone compared with the call (system) track, over
/// everything that speaker said, by at least [`MIC_MARGIN`] of full scale on average; `None` when
/// the tracks cannot tell (no system track to compare with, or nobody is clearly on the
/// microphone), and the lane keeps its plain label.
pub fn mic_owner(
    speakers: &[Speaker],
    segments: &[Segment],
    mic: &Wave,
    system: Option<&Wave>,
) -> Option<u32> {
    if let [only] = speakers {
        return Some(only.id);
    }
    let system = system?;
    let mean = |v: Vec<f32>| v.iter().sum::<f32>() / v.len().max(1) as f32;
    // (speaker, the microphone's lead summed over the time, the time)
    let mut score: Vec<(u32, f64, f64)> = Vec::new();
    for seg in segments {
        if seg.end <= seg.start {
            continue;
        }
        let m = mean(mic.columns(seg.start, seg.end, 8));
        let y = mean(system.columns(seg.start, seg.end, 8));
        let weight = (seg.end - seg.start).as_secs_f64();
        let add = f64::from(m - y) * weight;
        match score.iter_mut().find(|(id, _, _)| *id == seg.speaker) {
            Some((_, v, w)) => {
                *v += add;
                *w += weight;
            }
            None => score.push((seg.speaker, add, weight)),
        }
    }
    let mut lead: Vec<(u32, f64)> = score
        .into_iter()
        .map(|(id, v, w)| (id, v / w.max(f64::EPSILON)))
        .collect();
    lead.sort_by(|a, b| b.1.total_cmp(&a.1));
    // The microphone's owner leads, and leads the next speaker by a margin: when every speaker
    // is about as loud on the microphone (a room, a shared microphone) nobody is named.
    let (best, next) = (lead.first()?, lead.get(1).map_or(f64::MIN, |l| l.1));
    (best.1 > MIC_MARGIN && best.1 - next > MIC_MARGIN).then_some(best.0)
}

/// How much louder (0 to 1 of full scale, on average) a speaker has to be on the microphone than
/// on the call track, and than the next speaker is, to be named on the Mic lane.
pub const MIC_MARGIN: f64 = 0.05;

/// A bar's height in px for a peak: a quiet floor so silence is still a line, the rest scaled
/// with a mild curve so speech does not all look the same.
pub fn bar_height(peak: f32, max_h: f32) -> f32 {
    let p = peak.clamp(0.0, 1.0).sqrt();
    (2.0 + p * (max_h - 2.0)).min(max_h)
}

// ---- the overview strip -----------------------------------------------------------------

/// The part of the whole recording the timeline shows, as fractions (0.0 to 1.0) of its length.
pub fn viewport_fractions(g: &Geom) -> (f32, f32) {
    let end = g.end.ticks().max(1) as f64;
    let from = g.scroll.ticks() as f64 / end;
    let to = from + 1.0 / g.zoom.max(1.0);
    (from.clamp(0.0, 1.0) as f32, to.clamp(0.0, 1.0) as f32)
}

/// The timeline's scroll that puts `t` in the middle of what is shown (a click on the overview),
/// kept inside the recording.
pub fn centered_scroll(g: &Geom, t: MediaTime) -> MediaTime {
    let visible = (g.end.ticks() as f64 / g.zoom.max(1.0)) as i64;
    let max = (g.end.ticks() - visible).max(0);
    MediaTime::from_ticks((t.ticks() - visible / 2).clamp(0, max))
}

/// A click at `frac` (0..1) of the overview strip: the time under it and the timeline scroll that
/// centres the view there.
pub fn overview_click(g: &Geom, frac: f32) -> (MediaTime, MediaTime) {
    let at = MediaTime::from_ticks((g.end.ticks() as f64 * f64::from(frac.clamp(0.0, 1.0))) as i64);
    (at, centered_scroll(g, at))
}

/// Vertical layout of the audio lanes under the ruler, px from the top of the lanes' area.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneTops {
    pub markers: f32,
    pub speakers: f32,
    /// The top of each waveform row.
    pub waves: Vec<f32>,
    /// Height of the whole area.
    pub height: f32,
}

/// Height of the ruler at the top of the lanes' area.
pub const RULER_H: f32 = super::geom::RULER_H;
/// Height of the markers lane (the flags).
pub const MARKERS_H: f32 = 28.0;
/// Height of the speakers lane.
pub const SPEAKERS_H: f32 = 20.0;
/// Height of one waveform row.
pub const WAVE_H: f32 = 72.0;
/// Space between lanes.
pub const LANE_GAP: f32 = 8.0;

/// Where each lane goes for a recording with `waves` waveform rows.
pub fn lane_tops(waves: usize) -> LaneTops {
    let markers = RULER_H + 4.0;
    let speakers = markers + MARKERS_H + LANE_GAP / 2.0;
    let first = speakers + SPEAKERS_H + LANE_GAP;
    let tops: Vec<f32> = (0..waves)
        .map(|i| first + i as f32 * (WAVE_H + LANE_GAP))
        .collect();
    let height = tops.last().map_or(first, |t| t + WAVE_H) + 4.0;
    LaneTops {
        markers,
        speakers,
        waves: tops,
        height,
    }
}

/// Where a marker's tick goes on the overview (0.0 to 1.0).
pub fn fraction_of(t: MediaTime, end: MediaTime) -> f32 {
    (t.ticks() as f64 / end.ticks().max(1) as f64).clamp(0.0, 1.0) as f32
}

// ---- keys -------------------------------------------------------------------------------

/// Width of a marker flag (the white label chip with its bookmark glyph), px. Used by the
/// drawing and by the click test, so they agree.
pub fn flag_width(label: &str) -> f32 {
    let chars = label.chars().count().min(24) as f32;
    if label.is_empty() {
        26.0
    } else {
        34.0 + chars * 6.8
    }
}

/// The marker whose flag is under `x` (flags hang right of their time), the last one drawn on
/// top. `x_of` maps a time to the lane's x.
pub fn marker_at(markers: &[MarkerView], x_of: impl Fn(MediaTime) -> f32, x: f32) -> Option<usize> {
    markers.iter().enumerate().rev().find_map(|(i, m)| {
        let left = x_of(m.at);
        (x >= left - 2.0 && x <= left + flag_width(&m.label)).then_some(i)
    })
}

/// What the audio editor knows about a recording beyond the edit list: markers, speakers and
/// translations. Read again when the library changes (a marker, a diarization, a translation).
#[derive(Debug, Clone, Default)]
pub struct VoiceData {
    /// The recording is `kind: "audio"`.
    pub audio: bool,
    pub markers: Vec<MarkerView>,
    pub speakers: Vec<Speaker>,
    pub segments: Vec<Segment>,
    /// The translations by language code, with their lines.
    pub translations: Vec<(String, Vec<CaptionLine>)>,
    /// The reports of the recording (AI-9), oldest first. Filled by [`VoiceData::read`].
    pub reports: Vec<cm_ai::report::store::Report>,
    /// The use-case preset the recording was made with (`room`, `online`, ...), when it has one.
    pub preset: Option<String>,
    /// "How many people?" as answered when recording (`settings.people`, 1 to 8), when known.
    pub people: Option<u32>,
    pub has_mic: bool,
    pub has_system: bool,
    /// Colours the user chose when naming a speaker (speaker id, palette slot); a speaker not in
    /// the list has the colour of its position (AU-3). An app-only view setting.
    pub colour_slots: Vec<(u32, usize)>,
    /// When the recording was made (the date in the file tags).
    pub created: Option<time::OffsetDateTime>,
    /// Counts the reads, so a cache keyed on it knows the data changed.
    pub rev: u64,
}

impl VoiceData {
    /// From a manifest and the translations found in the bundle.
    pub fn from_parts(m: &RecManifest, translations: Vec<(String, Vec<CaptionLine>)>) -> VoiceData {
        let present = |name: &str| {
            m.tracks.get(name).is_some_and(|t| {
                t.get("missing").and_then(serde_json::Value::as_bool) != Some(true)
            })
        };
        let state = cm_ai::speakers::SpeakerState::from_manifest(m).unwrap_or_default();
        VoiceData {
            audio: m.capture_kind() == cm_library::manifest::CaptureKind::Audio,
            markers: markers_of(m),
            speakers: state.speakers,
            segments: state.segments,
            translations,
            reports: Vec::new(),
            preset: m
                .extra
                .get("preset")
                .or_else(|| m.settings.get("preset"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned),
            people: m
                .settings
                .get("people")
                .and_then(serde_json::Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| (1..=8).contains(n)),
            has_mic: present("mic"),
            has_system: present("system"),
            colour_slots: Vec::new(),
            created: Some(m.created),
            rev: 0,
        }
    }

    /// Reads the translations of the bundle in `dir` (a file that cannot be read is skipped).
    pub fn read(dir: &std::path::Path, m: &RecManifest) -> VoiceData {
        let translations = cm_ai::translate::list_translations(dir)
            .into_iter()
            .filter_map(|code| {
                let t = cm_ai::translate::read_translation(dir, &code).ok()??;
                Some((code, t.captions()))
            })
            .collect();
        let mut data = VoiceData::from_parts(m, translations);
        // A report that cannot be read is skipped (the next read tries again).
        let index = cm_ai::report::store::index_of(m);
        data.reports = index
            .iter()
            .filter_map(|e| cm_ai::report::store::read(dir, &index, &e.id).ok())
            .collect();
        data
    }

    /// The lines of a translation.
    pub fn lines_for(&self, language: &str) -> Option<&[CaptionLine]> {
        self.translations
            .iter()
            .find(|(c, _)| c == language)
            .map(|(_, l)| l.as_slice())
    }

    /// The audio tracks the recording has.
    pub fn available(&self) -> super::audio_export::Available {
        super::audio_export::Available {
            mic: self.has_mic,
            system: self.has_system,
        }
    }

    /// The name of a speaker.
    pub fn name_of(&self, id: u32) -> String {
        cm_ai::speakers::name_of(&self.speakers, id)
    }

    /// The palette slot of a speaker: the one chosen when naming, else its position in the list.
    pub fn slot_of(&self, id: u32) -> usize {
        self.colour_slots
            .iter()
            .find(|(s, _)| *s == id)
            .map_or_else(|| speaker_index(&self.speakers, id), |(_, slot)| *slot)
            % SPEAKER_SLOTS
    }

    /// The colour of a speaker (AU-3): the same on the avatar, the name, the transcript edge and
    /// the Speakers lane.
    pub fn colour_of(&self, id: u32) -> Color {
        speaker_colour(self.slot_of(id))
    }

    /// Sets the palette slot of a speaker (kept in view only).
    pub fn set_slot(&mut self, id: u32, slot: usize) {
        let slot = slot % SPEAKER_SLOTS;
        match self.colour_slots.iter_mut().find(|(s, _)| *s == id) {
            Some(e) => e.1 = slot,
            None => self.colour_slots.push((id, slot)),
        }
    }
}

/// How many turns a rename of speaker `id` changes: the turns of that speaker in the transcript
/// (AU-3, "Renames 41 turns").
pub fn turns_of_speaker(turns: &[Turn], id: u32) -> usize {
    turns.iter().filter(|t| t.speaker == Some(id)).count()
}

/// The app-only setting that holds the colours chosen per recording: an object of capture id to
/// an object of speaker id to palette slot.
pub const SETTING_SPEAKER_COLOURS: &str = "ai.speaker_colours";

/// The chosen colours of one recording from the settings.
pub fn colours_from_setting(
    settings: &serde_json::Map<String, serde_json::Value>,
    capture_id: &str,
) -> Vec<(u32, usize)> {
    let Some(map) = settings
        .get(SETTING_SPEAKER_COLOURS)
        .and_then(|v| v.get(capture_id))
        .and_then(serde_json::Value::as_object)
    else {
        return Vec::new();
    };
    let mut out: Vec<(u32, usize)> = map
        .iter()
        .filter_map(|(k, v)| {
            let slot = usize::try_from(v.as_u64()?).ok()?;
            Some((k.parse::<u32>().ok()?, slot % SPEAKER_SLOTS))
        })
        .collect();
    out.sort_unstable();
    out
}

/// The setting with the colours of one recording replaced (the other recordings are kept).
pub fn colours_into_setting(
    settings: &serde_json::Map<String, serde_json::Value>,
    capture_id: &str,
    slots: &[(u32, usize)],
) -> serde_json::Value {
    let mut all = settings
        .get(SETTING_SPEAKER_COLOURS)
        .and_then(serde_json::Value::as_object)
        .cloned()
        .unwrap_or_default();
    let one: serde_json::Map<String, serde_json::Value> = slots
        .iter()
        .map(|(id, slot)| (id.to_string(), serde_json::json!(slot)))
        .collect();
    all.insert(capture_id.to_owned(), serde_json::Value::Object(one));
    serde_json::Value::Object(all)
}

/// The name of a language in that language (the switcher's chips), the code in capitals when it
/// is not one of the common ones.
pub fn language_name(code: &str) -> String {
    let base = cm_ai::translate::base_language(code);
    match base {
        "en" => "English",
        "vi" => "Ti\u{1EBF}ng Vi\u{1EC7}t",
        "es" => "Espa\u{F1}ol",
        "fr" => "Fran\u{E7}ais",
        "de" => "Deutsch",
        "pt" => "Portugu\u{EA}s",
        "it" => "Italiano",
        "ja" => "\u{65E5}\u{672C}\u{8A9E}",
        "ko" => "\u{D55C}\u{AD6D}\u{C5B4}",
        "zh" => "\u{4E2D}\u{6587}",
        "ru" => "\u{420}\u{443}\u{441}\u{441}\u{43A}\u{438}\u{439}",
        "id" => "Bahasa Indonesia",
        _ => return code.to_uppercase(),
    }
    .to_owned()
}

/// The languages the Translate chooser offers (code), most common first.
pub const TRANSLATE_TARGETS: [&str; 9] = ["en", "vi", "es", "fr", "de", "pt", "ja", "ko", "zh"];

/// The targets still worth offering: not the transcript's own language, not one already made.
pub fn translate_choices(original: &str, data: &VoiceData) -> Vec<&'static str> {
    let own = cm_ai::translate::base_language(original);
    TRANSLATE_TARGETS
        .into_iter()
        .filter(|c| *c != own && data.lines_for(c).is_none())
        .collect()
}

/// How far J and L jump, seconds.
pub const SHUTTLE_SECS: i64 = 5;

/// What a key does in the audio editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioKey {
    Cmd(Cmd),
    /// Set a marker at the playhead (M).
    Marker,
}

/// The audio editor's keys: Space plays and pauses, J jumps back, K pauses, L plays (and jumps
/// forward while playing), M sets a marker; the editing keys are the video editor's, minus Zoom.
pub fn audio_key(key: &str, shift: bool, cmd: bool, alt: bool, playing: bool) -> Option<AudioKey> {
    if !cmd && !alt && !shift {
        match key {
            "m" => return Some(AudioKey::Marker),
            "j" => {
                return Some(AudioKey::Cmd(Cmd::StepSecs {
                    secs: -SHUTTLE_SECS,
                }))
            }
            "k" => return playing.then_some(AudioKey::Cmd(Cmd::PlayPause)),
            "l" => {
                return Some(AudioKey::Cmd(if playing {
                    Cmd::StepSecs { secs: SHUTTLE_SECS }
                } else {
                    Cmd::PlayPause
                }))
            }
            _ => {}
        }
    }
    match map_key(key, shift, cmd, alt)? {
        Cmd::AddZoom => None,
        c => Some(AudioKey::Cmd(c)),
    }
}

#[cfg(test)]
mod tests {
    /// VOC-2.AC8: the overview from the library card fills a lane with one bucket per second; no
    /// bars give an empty lane (a thin line).
    #[test]
    fn an_overview_lane_spreads_the_card_bars_over_the_length() {
        use cm_core::MediaTime;
        let w = super::Wave::from_overview(&[255, 0], MediaTime::from_secs(10));
        assert_eq!(w.per_sec, 1);
        assert!(w.peaks.len() >= 10);
        assert!((w.peaks[0] - 1.0).abs() < 1e-6 && w.peaks[9] == 0.0);
        assert!(super::Wave::from_overview(&[], MediaTime::from_secs(10))
            .peaks
            .is_empty());
    }
    use super::*;

    fn t(ms: i64) -> MediaTime {
        MediaTime::from_millis(ms)
    }

    fn line(a: i64, b: i64, text: &str) -> CaptionLine {
        CaptionLine {
            start: t(a),
            end: t(b),
            text: text.to_owned(),
        }
    }

    fn word(a: i64, b: i64, text: &str) -> Word {
        Word {
            text: text.to_owned(),
            start: t(a),
            end: t(b),
            confidence: 1.0,
        }
    }

    fn label(s: Option<u32>, overlap: bool) -> WordLabel {
        WordLabel {
            speaker: s,
            overlap,
        }
    }

    /// AU-3: six calm colours in order (blue, green, amber, pink, violet, sky), repeating after the
    /// sixth, none of them the recording red.
    #[test]
    fn six_speaker_colours_in_order_repeat_and_are_never_the_recording_red() {
        let hex: Vec<u32> = (0..6)
            .map(|i| {
                let c = speaker_colour(i);
                u32::from(c.r()) << 16 | u32::from(c.g()) << 8 | u32::from(c.b())
            })
            .collect();
        assert_eq!(
            hex,
            [0x8FB0FF, 0x7FD3B4, 0xF5B84A, 0xF49AC1, 0xC4A7FF, 0x7DD3FC]
        );
        assert_eq!(speaker_colour(6), speaker_colour(0));
        assert_eq!(speaker_colour(7), speaker_colour(1));
        assert!(!hex.contains(&0xFF4F3A));
    }

    /// AU-3: a colour chosen when naming wins over the position, for that speaker only, and it
    /// survives a round trip through the setting.
    #[test]
    fn a_chosen_colour_wins_and_is_kept_per_recording() {
        let mut d = VoiceData {
            speakers: vec![
                Speaker {
                    id: 1,
                    name: "A".into(),
                },
                Speaker {
                    id: 2,
                    name: "B".into(),
                },
            ],
            ..VoiceData::default()
        };
        assert_eq!((d.slot_of(1), d.slot_of(2)), (0, 1));
        d.set_slot(2, 4);
        assert_eq!((d.slot_of(1), d.slot_of(2)), (0, 4));
        assert_eq!(d.colour_of(2), speaker_colour(4));
        d.set_slot(2, 7);
        assert_eq!(d.slot_of(2), 1);
        d.set_slot(2, 4);
        let mut settings = serde_json::Map::new();
        settings.insert(
            SETTING_SPEAKER_COLOURS.into(),
            colours_into_setting(&settings, "rec_a", &d.colour_slots),
        );
        // Another recording's choices are not touched.
        let other = colours_into_setting(&settings, "rec_b", &[(1, 3)]);
        settings.insert(SETTING_SPEAKER_COLOURS.into(), other);
        assert_eq!(colours_from_setting(&settings, "rec_a"), vec![(2, 4)]);
        assert_eq!(colours_from_setting(&settings, "rec_b"), vec![(1, 3)]);
        assert!(colours_from_setting(&settings, "rec_c").is_empty());
    }

    /// AU-3: "Renames 41 turns" counts the turns of that speaker.
    #[test]
    fn a_rename_counts_the_turns_of_the_speaker() {
        let turn = |s: Option<u32>| Turn {
            speaker: s,
            start: t(0),
            end: t(1),
            lines: vec![0],
            overlap: false,
        };
        let turns = vec![turn(Some(1)), turn(Some(2)), turn(Some(1)), turn(None)];
        assert_eq!(turns_of_speaker(&turns, 1), 2);
        assert_eq!(turns_of_speaker(&turns, 2), 1);
        assert_eq!(turns_of_speaker(&turns, 9), 0);
    }

    /// AU-5: a range never ends past the total, and no time has a leading zero.
    #[test]
    fn a_range_never_ends_past_the_total() {
        let total = t(6 * 60_000 + 10_800);
        assert_eq!(
            clock_range(t(0), t(6 * 60_000 + 11_400), total),
            ("0:00".to_owned(), "6:10".to_owned())
        );
        assert_eq!(clock_range(t(52_000), t(52_000), total).0, "0:52");
        assert_eq!(clock(t(3_600_000)), "1:00:00");
        assert_eq!(clock_tenths(total), "6:10.8");
    }

    /// AU-2: a turn goes on for the same speaker until a pause longer than 2 s; another speaker
    /// always starts a new turn.
    #[test]
    fn a_turn_ends_when_the_speaker_changes_or_after_a_pause_over_two_seconds() {
        let lines = vec![
            line(0, 4_000, "One."),
            line(4_500, 8_000, "Two, half a second later."),
            line(10_000, 12_000, "Three, exactly two seconds later."),
            line(14_500, 16_000, "Four, two and a half seconds later."),
            line(16_100, 17_000, "Five, someone else."),
        ];
        let words: Vec<Word> = lines
            .iter()
            .map(|l| word(l.start.as_millis_floor(), l.end.as_millis_floor(), "x"))
            .collect();
        let labels = vec![
            label(Some(1), false),
            label(Some(1), false),
            label(Some(1), false),
            label(Some(1), false),
            label(Some(2), false),
        ];
        let turns = build_turns(&lines, &words, &labels);
        let shape: Vec<(Option<u32>, Vec<usize>)> =
            turns.iter().map(|t| (t.speaker, t.lines.clone())).collect();
        assert_eq!(
            shape,
            vec![
                (Some(1), vec![0, 1, 2]),
                (Some(1), vec![3]),
                (Some(2), vec![4])
            ]
        );
        assert_eq!((turns[0].start, turns[0].end), (t(0), t(12_000)));
        // No speakers at all: paragraphs by pause alone.
        let none = build_turns(&lines, &[], &[]);
        assert_eq!(none.len(), 2);
    }

    /// AU-3: the Mic lane is named after the speaker who is on the microphone: the one whose
    /// words are loud there and quiet on the call track.
    #[test]
    fn the_mic_lane_belongs_to_the_speaker_loud_on_the_mic() {
        let per = 1;
        // 0-3 s: the mic is loud, the call quiet (speaker 1); 3-6 s: the other way round.
        let mic = Wave {
            per_sec: per,
            peaks: vec![0.8, 0.8, 0.8, 0.05, 0.05, 0.05],
        };
        let sys = Wave {
            per_sec: per,
            peaks: vec![0.05, 0.05, 0.05, 0.7, 0.7, 0.7],
        };
        let speakers = vec![
            Speaker {
                id: 1,
                name: "Du Fei Lian".into(),
            },
            Speaker {
                id: 2,
                name: "Speaker 2".into(),
            },
        ];
        let seg = |a: i64, b: i64, s: u32| Segment {
            start: t(a),
            end: t(b),
            speaker: s,
            energy: 0.5,
        };
        let segments = vec![seg(0, 3_000, 1), seg(3_000, 6_000, 2)];
        assert_eq!(mic_owner(&speakers, &segments, &mic, Some(&sys)), Some(1));
        // Swap the tracks: the other speaker is on the mic.
        assert_eq!(mic_owner(&speakers, &segments, &sys, Some(&mic)), Some(2));
        // No call track to compare with and several speakers: the tracks cannot say.
        assert_eq!(mic_owner(&speakers, &segments, &mic, None), None);
        // One speaker owns the mic.
        assert_eq!(mic_owner(&speakers[..1], &segments, &mic, None), Some(1));
        // The same level on both: nobody is clearly on the mic.
        assert_eq!(mic_owner(&speakers, &segments, &mic, Some(&mic)), None);
    }

    #[test]
    fn the_turn_under_the_playhead() {
        let lines = vec![line(0, 4_000, "a"), line(9_000, 12_000, "b")];
        let turns = build_turns(&lines, &[], &[]);
        assert_eq!(turns.len(), 2);
        assert_eq!(turn_at(&turns, t(1_000)), Some(0));
        assert_eq!(turn_at(&turns, t(5_000)), None);
        assert_eq!(turn_at(&turns, t(12_000)), Some(1));
        assert_eq!(turn_at(&[], t(0)), None);
    }

    #[test]
    fn avatars_and_clocks() {
        assert_eq!(initial("Minh"), "M");
        assert_eq!(initial("Trung (me)"), "T");
        assert_eq!(initial("Speaker 4"), "4");
        assert_eq!(initial("  linh"), "L");
        assert_eq!(initial(""), "");
        assert_eq!(clock(t(18 * 60_000 + 22_000)), "18:22");
        assert_eq!(clock(t(3_725_000)), "1:02:05");
        assert_eq!(clock_tenths(t(18 * 60_000 + 24_600)), "18:24.6");
        assert_eq!(clock_tenths(t(0)), "0:00.0");
    }

    #[test]
    fn speaker_index_follows_the_list_position() {
        let list = vec![
            Speaker {
                id: 5,
                name: "A".into(),
            },
            Speaker {
                id: 2,
                name: "B".into(),
            },
        ];
        assert_eq!(speaker_index(&list, 2), 1);
        assert_eq!(speaker_index(&list, 5), 0);
        assert_eq!(speaker_index(&list, 3), 2);
    }

    /// VOC-1.AC4 / V4: a marker is stored on the recorded clock; it is drawn on the session clock
    /// and the two clocks agree through a pause.
    #[test]
    fn marker_clocks_agree_through_a_pause() {
        let gaps = vec![PauseGap {
            from: t(60_000),
            to: t(90_000),
        }];
        // 60 s into the file is after the pause, so 90 s on the session clock.
        assert_eq!(file_to_session(&gaps, t(61_000), false), t(91_000));
        assert_eq!(recorded_at(&gaps, t(91_000)), t(61_000));
        assert_eq!(recorded_at(&gaps, t(30_000)), t(30_000));
        // Inside the pause: where the pause began.
        assert_eq!(recorded_at(&gaps, t(75_000)), t(60_000));
        assert_eq!(recorded_at(&[], t(5_000)), t(5_000));
    }

    #[test]
    fn markers_of_a_manifest_move_to_the_session_clock() {
        let text = serde_json::json!({
            "schema": 1, "id": "rec_1", "title": "Sync", "kind": "audio",
            "created": "2026-10-26T09:00:00Z", "tracks": {},
            "markers": [{"at": 120_000 * 61, "label": "Pricing"}, {"at": 120_000 * 10}],
            "gaps": [{"from": 120_000 * 30, "to": 120_000 * 60}]
        })
        .to_string();
        let m = RecManifest::from_json(&text).unwrap_or_else(|e| panic!("{e:?}"));
        let v = markers_of(&m);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].at, t(10_000));
        assert_eq!(v[0].label, "");
        assert_eq!(v[1].label, "Pricing");
        // 61 s of recorded time is 91 s on the session clock after the 30 s pause.
        assert_eq!(v[1].at, t(91_000));
    }

    fn sample() -> (Vec<CaptionLine>, Vec<Word>, Vec<WordLabel>) {
        let lines = vec![
            line(0, 2_000, "Hello there."),
            line(2_000, 4_000, "How are you?"),
            line(4_000, 6_000, "Fine, thanks."),
            line(6_000, 8_000, "Oh really."),
        ];
        let words = vec![
            word(0, 1_000, "Hello"),
            word(1_000, 2_000, "there."),
            word(2_000, 3_000, "How"),
            word(3_000, 3_500, "are"),
            word(3_500, 4_000, "you?"),
            word(4_000, 5_000, "Fine,"),
            word(5_000, 6_000, "thanks."),
            word(6_000, 7_000, "Oh"),
            word(7_000, 8_000, "really."),
        ];
        let labels = vec![
            label(Some(1), false),
            label(Some(1), false),
            label(Some(1), false),
            label(Some(1), false),
            label(Some(1), false),
            label(Some(2), false),
            label(Some(2), true),
            label(None, false),
            label(None, false),
        ];
        (lines, words, labels)
    }

    /// V4: neighbouring lines of one speaker are one turn, the overlap flag is kept, and lines
    /// nobody was identified for stand alone.
    #[test]
    fn lines_group_into_turns_by_speaker() {
        let (lines, words, labels) = sample();
        let turns = build_turns(&lines, &words, &labels);
        assert_eq!(turns.len(), 3);
        assert_eq!(turns[0].speaker, Some(1));
        assert_eq!(turns[0].lines, vec![0, 1]);
        assert_eq!((turns[0].start, turns[0].end), (t(0), t(4_000)));
        assert!(!turns[0].overlap);
        assert_eq!(turns[1].speaker, Some(2));
        assert!(turns[1].overlap);
        assert_eq!(turns[2].speaker, None);
    }

    /// AU-2: with nobody identified the lines still read as paragraphs: a new turn starts only
    /// after a pause longer than 2 s (these lines follow each other without one).
    #[test]
    fn without_diarization_lines_run_together_until_a_long_pause() {
        let (lines, words, _) = sample();
        let labels: Vec<WordLabel> = words.iter().map(|_| label(None, false)).collect();
        let turns = build_turns(&lines, &words, &labels);
        assert_eq!(turns.len(), 1);
        assert!(turns[0].speaker.is_none() && turns[0].lines.len() == 4);
    }

    #[test]
    fn a_line_takes_the_speaker_of_most_of_its_words() {
        let l = line(0, 4_000, "x");
        let words = vec![
            word(0, 1_000, "a"),
            word(1_000, 2_000, "b"),
            word(2_000, 3_000, "c"),
        ];
        let labels = vec![
            label(Some(2), false),
            label(Some(1), false),
            label(Some(1), false),
        ];
        assert_eq!(line_speaker(&l, &words, &labels), (Some(1), false));
        // A tie goes to the first speaker heard.
        let labels = vec![
            label(Some(2), false),
            label(Some(1), false),
            label(None, false),
        ];
        assert_eq!(line_speaker(&l, &words, &labels), (Some(2), false));
        assert_eq!(line_speaker(&l, &[], &[]), (None, false));
    }

    /// M2i: a sound entry goes between the turns by time (after a marker that starts earlier,
    /// before a turn that starts later), and the ones after the last turn go at the end.
    #[test]
    fn sounds_go_between_the_turns_by_time() {
        let (lines, words, labels) = sample();
        let turns = build_turns(&lines, &words, &labels);
        let first = turns[0].start;
        let last = turns.last().unwrap().start;
        let at = |ticks: i64| crate::ai::sounds::SoundRow {
            kind: cm_ai::transcribe::SoundKind::Noise,
            start: MediaTime::from_ticks(ticks),
            end: MediaTime::from_ticks(ticks + 1),
            speaker: None,
        };
        let sounds = vec![at(first.ticks() - 1), at(last.ticks() + 1)];
        let r = rows_with_sounds(&turns, &[], &sounds);
        assert_eq!(r.first(), Some(&Row::Sound(0)));
        assert_eq!(r.last(), Some(&Row::Sound(1)));
        assert_eq!(r.len(), turns.len() + 2);
        // No sounds: the same rows as before.
        assert_eq!(rows_with_sounds(&turns, &[], &[]), rows(&turns, &[]));
        // A sound is never a line of a turn.
        assert_eq!(row_of_line(&r, &turns, 0), Some(1));
    }

    /// V4: markers sit between the turns, in time order, and the last ones go at the end.
    #[test]
    fn markers_go_between_the_turns() {
        let (lines, words, labels) = sample();
        let turns = build_turns(&lines, &words, &labels);
        let markers = vec![
            MarkerView {
                at: t(0),
                label: "Start".into(),
            },
            MarkerView {
                at: t(4_000),
                label: "Pricing".into(),
            },
            MarkerView {
                at: t(5_000),
                label: "Inside".into(),
            },
            MarkerView {
                at: t(60_000),
                label: "End".into(),
            },
        ];
        let r = rows(&turns, &markers);
        assert_eq!(
            r,
            vec![
                Row::Marker(0),
                Row::Turn(0),
                Row::Marker(1),
                Row::Turn(1),
                Row::Marker(2),
                Row::Turn(2),
                Row::Marker(3),
            ]
        );
        assert_eq!(row_of_line(&r, &turns, 1), Some(1));
        assert_eq!(row_of_line(&r, &turns, 2), Some(3));
        assert_eq!(rows(&turns, &[]).len(), 3);
        assert_eq!(rows(&[], &markers).len(), 4);
    }

    #[test]
    fn the_line_under_the_playhead_and_the_last_line_heard() {
        let (lines, ..) = sample();
        assert_eq!(line_at(&lines, t(0)), Some(0));
        assert_eq!(line_at(&lines, t(3_999)), Some(1));
        assert_eq!(line_at(&lines, t(8_000)), None);
        let gappy = vec![line(1_000, 2_000, "a"), line(5_000, 6_000, "b")];
        assert_eq!(line_at(&gappy, t(500)), None);
        assert_eq!(line_at(&gappy, t(3_000)), None);
        assert_eq!(last_line_at(&gappy, t(3_000)), Some(0));
        assert_eq!(last_line_at(&gappy, t(500)), None);
    }

    /// V4: the card marks the word being said, and finds the right one of two equal words.
    #[test]
    fn the_word_under_the_playhead_is_marked_in_the_text() {
        let l = line(0, 4_000, "So the pricing page, the pricing.");
        let words = vec![
            word(0, 500, " So"),
            word(500, 1_000, " the"),
            word(1_000, 2_000, " pricing"),
            word(2_000, 2_500, " page,"),
            word(2_500, 3_000, " the"),
            word(3_000, 4_000, " pricing."),
        ];
        let text = &l.text;
        let r = highlight_in(text, &l, &words, t(1_500)).unwrap();
        assert_eq!(&text[r.clone()], "pricing");
        assert_eq!(r.start, 7);
        let r2 = highlight_in(text, &l, &words, t(3_500)).unwrap();
        assert_eq!(r2.start, 25);
        assert_eq!(&text[r2], "pricing");
        assert!(highlight_in(text, &l, &words, t(9_000)).is_none());
        // An edited text without the word marks nothing.
        assert!(highlight_in("something else", &l, &words, t(1_500)).is_none());
    }

    #[test]
    fn now_speaking_has_the_speaker_the_line_and_the_start() {
        let (lines, words, labels) = sample();
        let n = now_speaking(&lines, &words, &labels, t(5_200)).unwrap();
        assert_eq!(n.speaker, Some(2));
        assert_eq!(n.text, "Fine, thanks.");
        assert_eq!(n.since, t(4_000));
        assert_eq!(n.highlight, Some(6..12));
        assert!(now_speaking(&[], &[], &[], t(0)).is_none());
    }

    /// V4: the speakers lane joins close segments of one speaker and keeps order.
    #[test]
    fn lane_blocks_join_close_segments_of_one_speaker() {
        let seg = |a, b, s| Segment::new(t(a), t(b), s);
        let blocks = lane_blocks(
            &[
                seg(5_000, 6_000, 2),
                seg(0, 1_000, 1),
                seg(1_200, 2_000, 1),
                seg(2_000, 3_000, 2),
                seg(9_000, 10_000, 1),
            ],
            t(500),
        );
        assert_eq!(
            blocks,
            vec![
                LaneBlock {
                    start: t(0),
                    end: t(2_000),
                    speaker: 1
                },
                LaneBlock {
                    start: t(2_000),
                    end: t(3_000),
                    speaker: 2
                },
                LaneBlock {
                    start: t(5_000),
                    end: t(6_000),
                    speaker: 2
                },
                LaneBlock {
                    start: t(9_000),
                    end: t(10_000),
                    speaker: 1
                },
            ]
        );
        assert!(lane_blocks(&[], t(500)).is_empty());
    }

    /// VOC-2.AC1: a waveform lands on the session clock: silence in a pause, the file's start
    /// respected, and a column is the loudest peak under it.
    #[test]
    fn waves_follow_the_session_clock() {
        let lane = LanePeaks {
            start: t(0),
            per_sec: 2,
            // 0..1 s file time: loud then quiet; 1..2 s: peak 0.9 in the second half.
            peaks: vec![0.8, 0.1, 0.2, 0.9],
        };
        // A 4 s pause after the first second of the file.
        let gaps = vec![PauseGap {
            from: t(1_000),
            to: t(5_000),
        }];
        let w = Wave::from_lane(&lane, &gaps, t(6_000));
        assert_eq!(w.per_sec, 2);
        assert_eq!(w.peaks[0], 0.8);
        assert_eq!(w.peaks[1], 0.1);
        assert_eq!(w.peaks[2], 0.0);
        assert_eq!(w.peaks[9], 0.0);
        assert_eq!(w.peaks[10], 0.2);
        assert_eq!(w.peaks[11], 0.9);
        let cols = w.columns(t(0), t(6_000), 3);
        assert_eq!(cols, vec![0.8, 0.0, 0.9]);
        // Zoomed far in, a column is one peak and out of range is silence.
        assert_eq!(w.columns(t(0), t(500), 1), vec![0.8]);
        assert_eq!(w.columns(t(100_000), t(101_000), 2), vec![0.0, 0.0]);
    }

    #[test]
    fn bars_have_a_floor_and_a_ceiling() {
        assert_eq!(bar_height(0.0, 40.0), 2.0);
        assert_eq!(bar_height(1.0, 40.0), 40.0);
        assert!(bar_height(0.25, 40.0) > bar_height(0.0625, 40.0));
        assert_eq!(bar_height(9.0, 40.0), 40.0);
    }

    #[test]
    fn the_overview_box_follows_the_timeline() {
        let mut g = Geom::new(800.0, t(100_000));
        assert_eq!(viewport_fractions(&g), (0.0, 1.0));
        g.zoom = 4.0;
        g.scroll = t(50_000);
        let (a, b) = viewport_fractions(&g);
        assert!((a - 0.5).abs() < 1e-6 && (b - 0.75).abs() < 1e-6);
        assert_eq!(fraction_of(t(25_000), t(100_000)), 0.25);
        assert_eq!(fraction_of(t(500_000), t(100_000)), 1.0);
    }

    #[test]
    fn translations_have_no_words_so_segments_decide_the_speaker() {
        let seg = |a, b, s| Segment::new(t(a), t(b), s);
        let lines = vec![
            line(0, 2_000, "a"),
            line(2_000, 4_000, "b"),
            line(4_000, 6_000, "c"),
            line(6_000, 8_000, "d"),
        ];
        let segments = vec![
            seg(0, 3_000, 1),
            seg(1_500, 2_500, 2), // half of "a": at once
            seg(3_000, 6_000, 2),
        ];
        let turns = build_turns_by_segments(&lines, &segments);
        assert_eq!(turns.len(), 3);
        assert_eq!(turns[0].speaker, Some(1));
        assert!(turns[0].overlap);
        assert_eq!(turns[0].lines, vec![0]);
        assert_eq!(turns[1].speaker, Some(2));
        assert_eq!(turns[1].lines, vec![1, 2]);
        assert_eq!(turns[2].speaker, None);
        assert_eq!(line_speaker_by_segments(&lines[3], &[]), (None, false));
    }

    #[test]
    fn flags_are_hit_where_they_are_drawn() {
        let markers = vec![
            MarkerView {
                at: t(1_000),
                label: "Beta".into(),
            },
            MarkerView {
                at: t(5_000),
                label: String::new(),
            },
        ];
        let x_of = |m: MediaTime| m.as_secs_f64() as f32 * 10.0;
        assert_eq!(marker_at(&markers, x_of, 12.0), Some(0));
        assert_eq!(
            marker_at(&markers, x_of, 10.0 + flag_width("Beta") + 5.0),
            None
        );
        assert_eq!(marker_at(&markers, x_of, 51.0), Some(1));
        assert_eq!(marker_at(&markers, x_of, 90.0), None);
        assert!(flag_width("a longer label") > flag_width("a"));
        assert_eq!(flag_width(""), 26.0);
    }

    #[test]
    fn voice_data_comes_from_the_manifest() {
        let text = serde_json::json!({
            "schema": 1, "id": "rec_1", "title": "Sync", "kind": "audio",
            "created": "2026-10-26T09:00:00Z",
            "tracks": {"mic": {"file": "mic.wav"}, "system": {"file": "system.wav", "missing": true}},
            "markers": [{"at": 120_000, "label": "A"}],
            "speakers": [{"id": 1, "name": "Trung (me)"}, {"id": 2, "name": "Linh"}],
            "speaker_segments": [{"start": 0, "end": 120_000, "speaker": 2}]
        })
        .to_string();
        let m = RecManifest::from_json(&text).unwrap_or_else(|e| panic!("{e:?}"));
        let d = VoiceData::from_parts(&m, vec![("vi".to_owned(), vec![line(0, 1_000, "Xin")])]);
        assert!(d.audio && d.has_mic && !d.has_system);
        assert_eq!(d.markers.len(), 1);
        assert_eq!(d.speakers.len(), 2);
        assert_eq!(d.segments.len(), 1);
        assert_eq!(d.name_of(2), "Linh");
        assert_eq!(d.name_of(9), "Speaker 9");
        assert!(d.lines_for("vi").is_some() && d.lines_for("en").is_none());
        assert!(d
            .available()
            .allows(super::super::audio_export::Tracks::Mic));
        assert!(!d
            .available()
            .allows(super::super::audio_export::Tracks::System));
        // A recording without speakers or markers has none.
        let bare = serde_json::json!({"schema": 1, "id": "r", "title": "t",
            "created": "2026-10-26T09:00:00Z"})
        .to_string();
        let m2 = RecManifest::from_json(&bare).unwrap_or_else(|e| panic!("{e:?}"));
        let b = VoiceData::from_parts(&m2, Vec::new());
        assert!(!b.audio && b.speakers.is_empty() && b.markers.is_empty());
    }

    #[test]
    fn language_names_and_translate_choices() {
        assert_eq!(language_name("vi"), "Ti\u{1EBF}ng Vi\u{1EC7}t");
        assert_eq!(language_name("pt-br"), "Portugu\u{EA}s");
        assert_eq!(language_name("xx"), "XX");
        let mut d = VoiceData::default();
        d.translations.push(("vi".into(), Vec::new()));
        let c = translate_choices("en", &d);
        assert!(!c.contains(&"en") && !c.contains(&"vi") && c.contains(&"es"));
        // The transcript's own language (with a region) is not offered either.
        assert!(!translate_choices("fr-CA", &VoiceData::default()).contains(&"fr"));
    }

    #[test]
    fn lanes_stack_under_the_ruler_without_overlap() {
        let l = lane_tops(2);
        assert!(l.markers >= RULER_H);
        assert!(l.speakers >= l.markers + MARKERS_H);
        assert!(l.waves[0] >= l.speakers + SPEAKERS_H);
        assert!(l.waves[1] >= l.waves[0] + WAVE_H);
        assert!(l.height >= l.waves[1] + WAVE_H);
        assert_eq!(lane_tops(1).waves.len(), 1);
        // No waveform rows: the area still holds the markers and the speakers.
        let none = lane_tops(0);
        assert!(none.waves.is_empty() && none.height > none.speakers);
    }

    #[test]
    fn the_overview_click_centres_the_view_inside_the_recording() {
        let mut g = Geom::new(800.0, t(100_000));
        g.zoom = 4.0;
        // The view is 25 s wide.
        assert_eq!(centered_scroll(&g, t(50_000)), t(37_500));
        assert_eq!(centered_scroll(&g, t(2_000)), t(0));
        assert_eq!(centered_scroll(&g, t(99_000)), t(75_000));
        g.zoom = 1.0;
        assert_eq!(centered_scroll(&g, t(50_000)), t(0));
    }

    /// The overview click gives the time to seek to and the centring scroll.
    #[test]
    fn overview_click_seeks_and_centres() {
        let mut g = Geom::new(800.0, t(100_000));
        g.zoom = 4.0;
        let (at, scroll) = overview_click(&g, 0.5);
        assert_eq!(at, t(50_000));
        assert_eq!(scroll, t(37_500));
        assert_eq!(overview_click(&g, 0.0), (t(0), t(0)));
        assert_eq!(overview_click(&g, 1.5).0, t(100_000));
    }

    /// VOC-2: Space, J, K, L and M.
    #[test]
    fn audio_keys() {
        let k = |key, playing| audio_key(key, false, false, false, playing);
        assert_eq!(k("space", false), Some(AudioKey::Cmd(Cmd::PlayPause)));
        assert_eq!(k("m", false), Some(AudioKey::Marker));
        assert_eq!(
            k("j", true),
            Some(AudioKey::Cmd(Cmd::StepSecs { secs: -5 }))
        );
        // K pauses, and does nothing when already paused.
        assert_eq!(k("k", true), Some(AudioKey::Cmd(Cmd::PlayPause)));
        assert_eq!(k("k", false), None);
        // L plays, and jumps ahead while playing (not the video editor's loop).
        assert_eq!(k("l", false), Some(AudioKey::Cmd(Cmd::PlayPause)));
        assert_eq!(k("l", true), Some(AudioKey::Cmd(Cmd::StepSecs { secs: 5 })));
        // The editing keys stay; Zoom has no meaning for audio.
        assert_eq!(k("s", false), Some(AudioKey::Cmd(Cmd::Split)));
        assert_eq!(k("z", false), None);
        assert_eq!(
            audio_key("z", false, true, false, false),
            Some(AudioKey::Cmd(Cmd::Undo))
        );
        // Cmd+M is not a marker.
        assert_eq!(audio_key("m", false, true, false, false), None);
    }
}
