//! Speaker clean-up on words (0.3.9, part 3): one speaker at a time.
//!
//! [`assign_words`](super::assign_words) gives each word the speaker active at its midpoint, which
//! can flicker (a single word of another speaker inside a sentence) and can cut a turn in the
//! middle of a phrase. [`clean_labels`] works on those labels and the word times only:
//!
//! 1. **Snap.** A turn change that falls inside a phrase (the gap between the two words is short and
//!    the first word does not end a sentence) moves to the nearest pause or sentence end within
//!    [`SNAP_WORDS`] words, when one exists; the words between take the side they now belong to.
//! 2. **Absorb.** A run of one speaker shorter than [`MIN_TURN_SECS`] is given to the neighbouring
//!    run that is closer in time (the earlier one on a tie); if both neighbours are the same speaker
//!    this removes the flicker.
//!
//! No model is involved and nothing is read from the audio, so the result follows the words and
//! the speaker segments the way they are. Whether it is better than the plain labels is decided
//! by the audio gate, not here.

use super::WordLabel;
use crate::transcribe::Word;

/// A run of words of one speaker shorter than this is absorbed by a neighbour (seconds).
pub const MIN_TURN_SECS: f64 = 0.8;
/// A gap between two words at least this long is a pause where a turn may change (seconds).
pub const PAUSE_SECS: f64 = 0.3;
/// How many words a turn change may move to reach a pause or a sentence end.
pub const SNAP_WORDS: usize = 3;

fn secs(t: cm_core::MediaTime) -> f64 {
    t.as_secs_f64()
}

/// The words end a sentence.
fn ends_sentence(w: &Word) -> bool {
    w.text
        .trim_end()
        .chars()
        .last()
        .is_some_and(|c| matches!(c, '.' | '?' | '!' | '…'))
}

/// Gap after word `i` (zero past the end or when words overlap).
fn gap_after(words: &[Word], i: usize) -> f64 {
    words
        .get(i + 1)
        .map_or(0.0, |n| (secs(n.start) - secs(words[i].end)).max(0.0))
}

/// How good a place is for a turn to change right after word `i`: a sentence end or a pause.
fn natural_break(words: &[Word], i: usize) -> bool {
    ends_sentence(&words[i]) || gap_after(words, i) >= PAUSE_SECS
}

/// `labels` cleaned as described in the module text. Same length as `words`; words with no
/// speaker (`None`) are left alone and end a run.
pub fn clean_labels(words: &[Word], labels: &[WordLabel]) -> Vec<WordLabel> {
    assert_eq!(words.len(), labels.len(), "one label per word");
    let mut out = labels.to_vec();
    snap(words, &mut out);
    absorb(words, &mut out);
    out
}

fn snap(words: &[Word], labels: &mut [WordLabel]) {
    let n = words.len();
    let mut i = 0;
    while i + 1 < n {
        // A change after word i.
        let (a, b) = (labels[i].speaker, labels[i + 1].speaker);
        if a.is_none() || b.is_none() || a == b || natural_break(words, i) {
            i += 1;
            continue;
        }
        // Nearest natural break within SNAP_WORDS words on either side (the closer one first).
        let mut best: Option<usize> = None;
        for d in 1..=SNAP_WORDS {
            for cand in [i.checked_sub(d), Some(i + d)].into_iter().flatten() {
                if cand + 1 < n && natural_break(words, cand) {
                    best = Some(cand);
                    break;
                }
            }
            if best.is_some() {
                break;
            }
        }
        if let Some(c) = best {
            if c < i {
                // Words c+1..=i were the first speaker's: they join the second.
                for l in &mut labels[c + 1..=i] {
                    l.speaker = b;
                }
            } else {
                // Words i+1..=c were the second speaker's: they join the first.
                for l in &mut labels[i + 1..=c] {
                    l.speaker = a;
                }
            }
            i = c + 1;
        } else {
            i += 1;
        }
    }
}

/// Runs as `(first, last_exclusive)` word indices of equal speaker.
fn runs(labels: &[WordLabel]) -> Vec<(usize, usize)> {
    let mut v = Vec::new();
    let mut s = 0;
    for i in 1..=labels.len() {
        if i == labels.len() || labels[i].speaker != labels[s].speaker {
            v.push((s, i));
            s = i;
        }
    }
    v
}

fn absorb(words: &[Word], labels: &mut [WordLabel]) {
    // Repeat until stable: giving a run away can make its neighbours one longer run.
    for _ in 0..words.len().max(1) {
        let r = runs(labels);
        let mut changed = false;
        for k in 0..r.len() {
            let (s, e) = r[k];
            if labels[s].speaker.is_none() || r.len() < 2 {
                continue;
            }
            let dur = secs(words[e - 1].end) - secs(words[s].start);
            if dur >= MIN_TURN_SECS {
                continue;
            }
            let prev = k
                .checked_sub(1)
                .filter(|&p| labels[r[p].0].speaker.is_some());
            let next = (k + 1 < r.len())
                .then_some(k + 1)
                .filter(|&p| labels[r[p].0].speaker.is_some());
            let to = match (prev, next) {
                (Some(p), Some(q)) => {
                    let before = secs(words[s].start) - secs(words[r[p].1 - 1].end);
                    let after = secs(words[r[q].0].start) - secs(words[e - 1].end);
                    if before <= after {
                        p
                    } else {
                        q
                    }
                }
                (Some(p), None) => p,
                (None, Some(q)) => q,
                (None, None) => continue,
            };
            let speaker = labels[r[to].0].speaker;
            for l in &mut labels[s..e] {
                l.speaker = speaker;
            }
            changed = true;
            break; // runs changed: recompute
        }
        if !changed {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcribe::media_secs;

    fn w(text: &str, a: f64, b: f64) -> Word {
        Word {
            text: text.into(),
            start: media_secs(a),
            end: media_secs(b),
            confidence: 0.9,
        }
    }
    fn lab(s: u32) -> WordLabel {
        WordLabel {
            speaker: Some(s),
            overlap: false,
        }
    }
    fn who(l: &[WordLabel]) -> Vec<u32> {
        l.iter().map(|x| x.speaker.unwrap()).collect()
    }
    /// Words of 0.3 s with 0.05 s gaps unless a gap is given by the caller.
    fn words(n: usize) -> Vec<Word> {
        (0..n)
            .map(|i| w(&format!("w{i}"), i as f64 * 0.35, i as f64 * 0.35 + 0.3))
            .collect()
    }

    #[test]
    fn one_word_of_another_speaker_inside_a_turn_is_absorbed() {
        let ws = words(10);
        let mut l: Vec<WordLabel> = (0..10).map(|_| lab(1)).collect();
        l[4] = lab(2);
        assert_eq!(who(&clean_labels(&ws, &l)), vec![1; 10]);
    }

    #[test]
    fn a_turn_change_inside_a_phrase_moves_to_the_pause() {
        // A pause of 0.6 s after word 5; the labels change after word 3.
        let mut ws = words(10);
        for (i, wd) in ws.iter_mut().enumerate().skip(6) {
            let off = 0.6;
            *wd = w(
                &format!("w{i}"),
                i as f64 * 0.35 + off,
                i as f64 * 0.35 + 0.3 + off,
            );
        }
        let l: Vec<WordLabel> = (0..10).map(|i| lab(if i <= 3 { 1 } else { 2 })).collect();
        // Words 4 and 5 move to speaker 1: the change now sits at the pause.
        assert_eq!(
            who(&clean_labels(&ws, &l)),
            vec![1, 1, 1, 1, 1, 1, 2, 2, 2, 2]
        );
    }

    #[test]
    fn a_change_at_a_sentence_end_or_a_pause_is_left_alone() {
        let mut ws = words(10);
        ws[3].text = "done.".into();
        let l: Vec<WordLabel> = (0..10).map(|i| lab(if i <= 3 { 1 } else { 2 })).collect();
        assert_eq!(who(&clean_labels(&ws, &l)), who(&l));
    }

    #[test]
    fn a_short_turn_goes_to_the_closer_neighbour() {
        // 1 1 1 1 | 3 | 2 2 2 2 2 ...; the single word of speaker 3 sits right after speaker 1.
        let mut ws = words(12);
        ws[5] = w("w5", 5.0 * 0.35 + 0.3, 5.0 * 0.35 + 0.5); // gap before it 0.3 s, after it 0.05 s
        let mut l: Vec<WordLabel> = (0..12).map(|_| lab(2)).collect();
        for x in l.iter_mut().take(5) {
            *x = lab(1);
        }
        l[5] = lab(3);
        let out = who(&clean_labels(&ws, &l));
        assert_ne!(out[5], 3, "the stray word is absorbed");
    }

    #[test]
    fn a_real_short_interjection_between_pauses_is_not_a_flicker_only_when_long_enough() {
        // A 1.2 s turn of speaker 2 is kept.
        let ws: Vec<Word> = (0..9)
            .map(|i| w(&format!("w{i}"), i as f64 * 0.5, i as f64 * 0.5 + 0.4))
            .collect();
        let mut l: Vec<WordLabel> = (0..9).map(|_| lab(1)).collect();
        for x in l.iter_mut().skip(3).take(3) {
            *x = lab(2);
        }
        assert_eq!(who(&clean_labels(&ws, &l)), who(&l));
    }

    #[test]
    fn unlabelled_words_and_empty_input_are_fine() {
        assert!(clean_labels(&[], &[]).is_empty());
        let ws = words(3);
        let l = vec![
            WordLabel {
                speaker: None,
                overlap: false,
            },
            lab(1),
            WordLabel {
                speaker: None,
                overlap: false,
            },
        ];
        let out = clean_labels(&ws, &l);
        assert_eq!(out[0].speaker, None);
        assert_eq!(out[2].speaker, None);
    }
}
