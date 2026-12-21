//! Cuts a transcript into chunks for the index (ASK-1): about 80 to 120 words, at most 200,
//! split at pauses and speaker turns, never across two recordings. Pure: no model, no disk.

use cm_core::MediaTime;

use crate::transcribe::Transcript;

/// Aim for at least this many words before a pause or turn may end a chunk.
pub const MIN_WORDS: usize = 80;
/// A chunk is closed at the next natural break once it has this many words.
pub const TARGET_WORDS: usize = 120;
/// Hard limit: a chunk never holds more.
pub const MAX_WORDS: usize = 200;
/// A gap between two words at least this long (seconds) is a natural break.
pub const PAUSE_SECS: f64 = 1.2;

/// One piece of a transcript with where it sits in the recording.
#[derive(Debug, Clone, PartialEq)]
pub struct TextChunk {
    /// Position of the chunk in the recording, from 0.
    pub index: usize,
    pub start: MediaTime,
    pub end: MediaTime,
    pub text: String,
    /// Distinct speaker names in order of first appearance (empty when none are known).
    pub speakers: Vec<String>,
    pub word_count: usize,
}

/// Names the speaker of a word start time, when speaker labels exist.
pub type SpeakerAt<'a> = &'a dyn Fn(MediaTime) -> Option<String>;

fn secs(a: MediaTime, b: MediaTime) -> f64 {
    (b.ticks() - a.ticks()) as f64 / cm_core::TICKS_PER_SECOND as f64
}

/// Chunks `transcript`. `speaker_at` may be `None` (no speaker labels).
pub fn chunk_transcript(t: &Transcript, speaker_at: Option<SpeakerAt<'_>>) -> Vec<TextChunk> {
    let mut out = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    let mut cur_speaker: Option<String> = None;
    let flush = |cur: &mut Vec<usize>, out: &mut Vec<TextChunk>| {
        if cur.is_empty() {
            return;
        }
        let words: Vec<&crate::transcribe::Word> = cur.iter().map(|&i| &t.words[i]).collect();
        let mut speakers: Vec<String> = Vec::new();
        if let Some(f) = speaker_at {
            for w in &words {
                if let Some(s) = f(w.start) {
                    if !speakers.contains(&s) {
                        speakers.push(s);
                    }
                }
            }
        }
        out.push(TextChunk {
            index: out.len(),
            start: words[0].start,
            end: words[words.len() - 1].end,
            text: words
                .iter()
                .map(|w| w.text.trim())
                .collect::<Vec<_>>()
                .join(" "),
            speakers,
            word_count: words.len(),
        });
        cur.clear();
    };
    for (i, w) in t.words.iter().enumerate() {
        if w.text.trim().is_empty() {
            continue;
        }
        if let Some(&prev) = cur.last() {
            let gap = secs(t.words[prev].end, w.start);
            let speaker = speaker_at.and_then(|f| f(w.start));
            let turn = speaker.is_some() && cur_speaker.is_some() && speaker != cur_speaker;
            let n = cur.len();
            let brk = n >= MAX_WORDS
                || (n >= MIN_WORDS && (gap >= PAUSE_SECS || turn))
                || (n >= TARGET_WORDS && ends_sentence(&t.words[prev].text));
            if brk {
                flush(&mut cur, &mut out);
            }
        }
        if cur.is_empty() {
            cur_speaker = speaker_at.and_then(|f| f(w.start));
        }
        cur.push(i);
    }
    flush(&mut cur, &mut out);
    // A short tail joins the chunk before it when that stays within the limit.
    if out.len() >= 2 {
        let last = out.len() - 1;
        if out[last].word_count < MIN_WORDS / 2
            && out[last - 1].word_count + out[last].word_count <= MAX_WORDS
        {
            let tail = out.pop().expect("len >= 2");
            let p = out.last_mut().expect("len >= 1");
            p.text.push(' ');
            p.text.push_str(&tail.text);
            p.end = tail.end;
            p.word_count += tail.word_count;
            for s in tail.speakers {
                if !p.speakers.contains(&s) {
                    p.speakers.push(s);
                }
            }
        }
    }
    out
}

fn ends_sentence(w: &str) -> bool {
    matches!(w.trim().chars().last(), Some('.' | '?' | '!' | '…' | '。'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcribe::{Word, TRANSCRIPT_VERSION};

    fn tr(words: Vec<(f64, &str)>) -> Transcript {
        Transcript {
            version: TRANSCRIPT_VERSION,
            language: "en".into(),
            model: "t".into(),
            words: words
                .into_iter()
                .map(|(s, w)| Word {
                    text: w.into(),
                    start: crate::transcribe::media_secs(s),
                    end: crate::transcribe::media_secs(s + 0.3),
                    confidence: 1.0,
                })
                .collect(),
            note: None,
            sounds: vec![],
            segments: vec![],
            dropped: vec![],
        }
    }

    fn run(n: usize, gap_at: Option<usize>) -> Transcript {
        let mut t = 0.0;
        let mut v = Vec::new();
        for i in 0..n {
            if Some(i) == gap_at {
                t += 3.0;
            }
            v.push((t, "word"));
            t += 0.4;
        }
        tr(v)
    }

    #[test]
    fn empty_transcript_has_no_chunks() {
        assert!(chunk_transcript(&tr(vec![]), None).is_empty());
    }

    #[test]
    fn no_chunk_exceeds_the_limit_and_all_words_are_kept() {
        let c = chunk_transcript(&run(950, None), None);
        assert!(c.iter().all(|c| c.word_count <= MAX_WORDS));
        assert_eq!(c.iter().map(|c| c.word_count).sum::<usize>(), 950);
        assert!(c.windows(2).all(|w| w[0].end <= w[1].start));
        assert!(c.iter().enumerate().all(|(i, c)| c.index == i));
    }

    #[test]
    fn a_pause_after_the_minimum_ends_a_chunk() {
        let c = chunk_transcript(&run(200, Some(90)), None);
        assert_eq!(c[0].word_count, 90);
    }

    #[test]
    fn a_pause_before_the_minimum_does_not() {
        let c = chunk_transcript(&run(100, Some(30)), None);
        assert_eq!(c.len(), 1);
    }

    #[test]
    fn a_turn_ends_a_chunk_and_names_speakers() {
        let t = run(200, None);
        let cut = t.words[100].start;
        let f = move |at: MediaTime| Some(if at < cut { "Ana" } else { "Bao" }.to_string());
        let c = chunk_transcript(&t, Some(&f));
        assert_eq!(c[0].speakers, vec!["Ana".to_string()]);
        assert_eq!(c[0].word_count, 100);
        assert_eq!(c[1].speakers, vec!["Bao".to_string()]);
    }

    #[test]
    fn a_short_tail_joins_the_previous_chunk() {
        let c = chunk_transcript(&run(215, None), None);
        assert_eq!(c.len(), 2);
        assert_eq!(c.iter().map(|c| c.word_count).sum::<usize>(), 215);
    }
}
