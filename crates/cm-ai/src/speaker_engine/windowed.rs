//! Speaker finding on long audio in windows (M2b): the memory of one engine run grows with the
//! length of the audio and the library ignores a stop until the run ends, so a recording longer
//! than [`Tuning::long_secs`] is cut into windows of about [`Tuning::window_secs`] at quiet spots,
//! each window is run on its own (with the automatic count), and the speakers of the windows are
//! linked by their voice prints: one print per speaker and window (the mean of the prints of that
//! speaker's longest turns), then agglomerative linking by cosine distance. Two speakers of one
//! window are never linked to each other. With a known count the linking goes on until that many
//! remain; otherwise it stops at [`Tuning::link_distance`].
//!
//! **Overlap (A1, 0.3.8).** A window is run with [`Tuning::overlap_secs`] of audio on each side of
//! the part it owns, so the engine has context at the seams. Only the owned part of a window's turns
//! is kept, and the speakers of two neighbouring windows that talk at the same time in the overlap
//! are the same person (an anchor, found from the turns alone, before any voice print is compared);
//! that keeps a speaker from being split in two at a seam. The clustering threshold is not touched.
//!
//! A stop is noticed between windows and inside a window's run at the engine's own pace (a window
//! takes seconds, not the minutes of a whole recording). If the engine cannot compute voice prints
//! ([`TurnEngine::embed_all`] answers `None`), the caller runs the whole audio as before.

use cm_core::CmError;

use super::{fold_small_speakers, tidy_turns, ClusterParams, SpeakerModels, Turn, TurnEngine};
use crate::speakers::DiarizeHints;
use crate::transcribe::cancelled;

/// How long audio is run whole, how long a window is, and how close two prints must be to be one
/// speaker.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuning {
    /// Audio up to this long (seconds) is run in one piece, as before.
    pub long_secs: f64,
    /// The length of a window (seconds); the cut moves up to [`CUT_SEARCH_SECS`] to a quiet spot.
    pub window_secs: f64,
    /// Cosine distance (1 - similarity) under which two speakers of different windows are one.
    pub link_distance: f32,
    /// When an automatic run finds more speakers than the maximum: run the whole audio again with
    /// exactly the maximum (the 0.2.6 way), instead of giving the extra speakers to the nearest
    /// kept ones. Only for the measurement of the two.
    pub second_run_for_max: bool,
    /// The clustering distance when the count is not given (measurements; the shipped value is
    /// [`super::AUTO_THRESHOLD`]).
    pub auto_threshold: f32,
    /// Seconds of audio run on each side of a window's own part (A1: the overlap that stitches the
    /// windows; 0 is the 0.3.7 behaviour).
    pub overlap_secs: f64,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            long_secs: 1200.0,
            window_secs: 600.0,
            link_distance: 0.5,
            second_run_for_max: false,
            auto_threshold: super::AUTO_THRESHOLD,
            overlap_secs: 30.0,
        }
    }
}

/// How far a window boundary may move to find a quiet spot (seconds).
const CUT_SEARCH_SECS: f64 = 10.0;
/// Most turns of a speaker whose prints are averaged, and the longest stretch of one turn used.
const PRINT_TURNS: usize = 6;
const PRINT_MAX_SECS: f64 = 8.0;
const RATE: usize = 16_000;

/// Window boundaries in samples: 0, the cuts, the end.
pub fn window_cuts(samples: &[f32], window_secs: f64) -> Vec<usize> {
    let win = (window_secs * RATE as f64) as usize;
    let search = (CUT_SEARCH_SECS * RATE as f64) as usize;
    let frame = RATE / 10;
    let mut cuts = vec![0];
    let mut at = 0usize;
    while samples.len() - at > win + win / 2 {
        let target = at + win;
        let (lo, hi) = (target - search, (target + search).min(samples.len()));
        let mut best = (f32::MAX, target);
        let mut i = lo;
        while i + frame <= hi {
            let e = samples[i..i + frame].iter().map(|s| s * s).sum::<f32>();
            if e < best.0 {
                best = (e, i + frame / 2);
            }
            i += frame;
        }
        cuts.push(best.1);
        at = best.1;
    }
    cuts.push(samples.len());
    cuts
}

/// [`window_cuts`] from the level index: the same rule, the quietest spot found in the index.
pub fn window_cuts_idx(idx: &crate::audio::LevelIndex, window_secs: f64) -> Vec<usize> {
    let total = idx.total();
    let win = (window_secs * RATE as f64) as usize;
    let search = (CUT_SEARCH_SECS * RATE as f64) as usize;
    let mut cuts = vec![0];
    let mut at = 0usize;
    while total - at > win + win / 2 {
        let target = at + win;
        let cut = idx.quietest(target - search, (target + search).min(total));
        cuts.push(cut);
        at = cut;
    }
    cuts.push(total);
    cuts
}

struct Item {
    window: usize,
    local: i32,
    print: Vec<f32>,
    secs: f64,
}

fn unit(mut v: Vec<f32>) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
    v
}

fn cosine_distance(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if na == 0.0 || nb == 0.0 {
        return 1.0;
    }
    1.0 - dot / (na * nb)
}

/// Runs `samples` in windows. `Ok(None)` when the engine cannot compute prints.
pub fn run_windowed(
    engine: &dyn TurnEngine,
    models: &SpeakerModels,
    samples: &[f32],
    hints: &DiarizeHints,
    tuning: Tuning,
    auto_threshold: f32,
    progress: &mut dyn FnMut(f32) -> bool,
) -> Result<Option<Vec<Turn>>, CmError> {
    let cuts = window_cuts(samples, tuning.window_secs);
    run_windowed_with(
        engine,
        models,
        &cuts,
        &mut |r: std::ops::Range<usize>| Ok(samples[r].to_vec()),
        hints,
        tuning,
        auto_threshold,
        progress,
    )
}

/// One speaker of one window.
struct Local {
    /// Absolute seconds, the engine's turns kept whole (overlap included), for the anchors.
    raw: Vec<Turn>,
}

/// How long two speakers must talk together inside an overlap to be anchored (seconds), and the
/// share of the shorter one's talk there that this must be.
const ANCHOR_MIN_SECS: f64 = 3.0;
const ANCHOR_MIN_SHARE: f64 = 0.5;

/// Seconds that `a` and `b` talk at the same time inside `lo..hi`.
fn co_talk(a: &[&Turn], b: &[&Turn], lo: f64, hi: f64) -> f64 {
    let mut sum = 0.0;
    for x in a {
        for y in b {
            let (s, e) = (x.start.max(y.start).max(lo), x.end.min(y.end).min(hi));
            if e > s {
                sum += e - s;
            }
        }
    }
    sum
}

/// The turns of speaker `id`.
fn of(turns: &[Turn], id: i32) -> Vec<&Turn> {
    turns.iter().filter(|t| t.speaker == id).collect()
}

/// Seconds `a` talks inside `lo..hi`.
fn talk_in(a: &[&Turn], lo: f64, hi: f64) -> f64 {
    a.iter()
        .map(|t| (t.end.min(hi) - t.start.max(lo)).max(0.0))
        .sum()
}

/// The window mechanics over any way of loading audio: `cuts` are the owned boundaries (0 first,
/// the total last), `load(range)` returns the samples of an absolute range. At most one window of
/// audio is held; each window is one gate step ([`crate::audio::heavy`]).
#[allow(clippy::too_many_arguments)]
pub fn run_windowed_with(
    engine: &dyn TurnEngine,
    models: &SpeakerModels,
    cuts: &[usize],
    load: &mut dyn FnMut(std::ops::Range<usize>) -> Result<Vec<f32>, CmError>,
    hints: &DiarizeHints,
    tuning: Tuning,
    auto_threshold: f32,
    progress: &mut dyn FnMut(f32) -> bool,
) -> Result<Option<Vec<Turn>>, CmError> {
    let windows = cuts.len() - 1;
    let total = *cuts.last().unwrap_or(&0);
    let overlap = (tuning.overlap_secs.max(0.0) * RATE as f64) as usize;
    let auto = ClusterParams {
        num_clusters: None,
        threshold: auto_threshold,
    };
    let rate = RATE as f64;
    // Per window: the turns kept (clipped to the part the window owns), in absolute seconds, and
    // the local speaker ids that got an item.
    let mut kept: Vec<Vec<Turn>> = Vec::with_capacity(windows);
    let mut locals: Vec<Local> = Vec::with_capacity(windows);
    let mut items: Vec<Item> = Vec::new();
    for w in 0..windows {
        let (own_a, own_b) = (cuts[w], cuts[w + 1]);
        let (win_a, win_b) = (own_a.saturating_sub(overlap), (own_b + overlap).min(total));
        let (lo, hi) = (w as f32 / windows as f32, (w + 1) as f32 / windows as f32);
        // One window at a time, and one heavy step at a time across the jobs.
        let _step = {
            let at = lo;
            crate::audio::heavy::step(&mut || progress(at))?
        };
        if !progress(lo) {
            return Err(cancelled());
        }
        let audio = load(win_a..win_b)?;
        let turns = fold_small_speakers(engine.run(models, &audio, auto, &mut |f| {
            progress(lo + (hi - lo) * 0.9 * f)
        })?);
        let off = win_a as f64 / rate;
        let abs: Vec<Turn> = turns
            .iter()
            .map(|t| Turn {
                start: t.start + off,
                end: t.end + off,
                speaker: t.speaker,
            })
            .collect();
        let (own_lo, own_hi) = (own_a as f64 / rate, own_b as f64 / rate);
        let clipped: Vec<Turn> = abs
            .iter()
            .filter_map(|t| {
                let (s, e) = (t.start.max(own_lo), t.end.min(own_hi));
                (e > s).then_some(Turn {
                    start: s,
                    end: e,
                    speaker: t.speaker,
                })
            })
            .collect();
        // One print per speaker of this window (from the owned part).
        let mut ids: Vec<i32> = clipped.iter().map(|t| t.speaker).collect();
        ids.sort_unstable();
        ids.dedup();
        for id in ids {
            let mut own: Vec<&Turn> = clipped.iter().filter(|t| t.speaker == id).collect();
            let secs: f64 = own.iter().map(|t| t.end - t.start).sum();
            own.sort_by(|a, b| (b.end - b.start).total_cmp(&(a.end - a.start)));
            let clips: Vec<&[f32]> = own
                .iter()
                .take(PRINT_TURNS)
                .map(|t| {
                    let a = ((t.start - off) * rate) as usize;
                    let b =
                        ((t.start - off + (t.end - t.start).min(PRINT_MAX_SECS)) * rate) as usize;
                    &audio[a.min(audio.len())..b.min(audio.len())]
                })
                .filter(|c| c.len() >= RATE / 2)
                .collect();
            if clips.is_empty() {
                continue;
            }
            let Some(prints) = engine.embed_all(models, &clips)? else {
                return Ok(None);
            };
            let mut mean = vec![0.0f32; prints.first().map_or(0, Vec::len)];
            for p in &prints {
                for (m, x) in mean.iter_mut().zip(unit(p.clone())) {
                    *m += x;
                }
            }
            items.push(Item {
                window: w,
                local: id,
                print: unit(mean),
                secs,
            });
        }
        kept.push(clipped);
        locals.push(Local { raw: abs });
        if !progress(hi) {
            return Err(cancelled());
        }
    }
    if items.is_empty() {
        return Ok(Some(Vec::new()));
    }
    // Anchors: two speakers of neighbouring windows who talk together in the overlap are one.
    let mut anchors: Vec<(usize, usize)> = Vec::new();
    if overlap > 0 {
        let item_of = |w: usize, local: i32| {
            items
                .iter()
                .position(|it| it.window == w && it.local == local)
        };
        for w in 0..windows.saturating_sub(1) {
            let b = cuts[w + 1] as f64 / rate;
            let (lo, hi) = (b - overlap as f64 / rate, b + overlap as f64 / rate);
            let ids = |turns: &[Turn]| {
                let mut v: Vec<i32> = turns.iter().map(|t| t.speaker).collect();
                v.sort_unstable();
                v.dedup();
                v
            };
            let (left, right) = (ids(&locals[w].raw), ids(&locals[w + 1].raw));
            let table: Vec<Vec<f64>> = left
                .iter()
                .map(|a| {
                    right
                        .iter()
                        .map(|c| {
                            co_talk(&of(&locals[w].raw, *a), &of(&locals[w + 1].raw, *c), lo, hi)
                        })
                        .collect()
                })
                .collect();
            for (i, a) in left.iter().enumerate() {
                let Some((j, best)) = table[i]
                    .iter()
                    .copied()
                    .enumerate()
                    .max_by(|x, y| x.1.total_cmp(&y.1))
                else {
                    continue;
                };
                // Mutual best.
                let back_best =
                    (0..left.len()).max_by(|x, y| table[*x][j].total_cmp(&table[*y][j]));
                if back_best != Some(i) {
                    continue;
                }
                let c = right[j];
                let shorter = talk_in(&of(&locals[w].raw, *a), lo, hi).min(talk_in(
                    &of(&locals[w + 1].raw, c),
                    lo,
                    hi,
                ));
                if best >= ANCHOR_MIN_SHARE * shorter
                    && best >= ANCHOR_MIN_SECS.min(shorter)
                    && best > 0.5
                {
                    if let (Some(x), Some(y)) = (item_of(w, *a), item_of(w + 1, c)) {
                        anchors.push((x, y));
                    }
                }
            }
        }
    }
    let global = link(&items, hints, tuning.link_distance, &anchors);
    let mut out = Vec::new();
    for (w, turns) in kept.into_iter().enumerate() {
        for t in turns {
            let Some(i) = items
                .iter()
                .position(|it| it.window == w && it.local == t.speaker)
            else {
                continue;
            };
            out.push(Turn {
                start: t.start,
                end: t.end,
                speaker: global[i],
            });
        }
    }
    Ok(Some(tidy_turns(out)))
}

/// Agglomerative linking of the items: the global speaker number of each.
fn link(
    items: &[Item],
    hints: &DiarizeHints,
    threshold: f32,
    anchors: &[(usize, usize)],
) -> Vec<i32> {
    // Clusters of item indexes with a duration-weighted mean print. Anchored items start together.
    let mut group: Vec<usize> = (0..items.len()).collect();
    fn root(g: &mut [usize], mut i: usize) -> usize {
        while g[i] != i {
            g[i] = g[g[i]];
            i = g[i];
        }
        i
    }
    for &(a, b) in anchors {
        // Never join two items of one window.
        let (ra, rb) = (root(&mut group, a), root(&mut group, b));
        if ra != rb {
            let wa: Vec<usize> = (0..items.len())
                .filter(|&i| root(&mut group, i) == ra)
                .collect();
            let clash = (0..items.len())
                .filter(|&i| root(&mut group, i) == rb)
                .any(|j| wa.iter().any(|&i| items[i].window == items[j].window));
            if !clash {
                group[rb] = ra;
            }
        }
    }
    let mut by_root: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for i in 0..items.len() {
        let r = root(&mut group, i);
        by_root.entry(r).or_default().push(i);
    }
    let mut clusters: Vec<(Vec<usize>, Vec<f32>)> = by_root
        .into_values()
        .map(|members| {
            let weight: f64 = members
                .iter()
                .map(|&k| items[k].secs)
                .sum::<f64>()
                .max(1e-9);
            let mut mean = vec![0.0f32; items[members[0]].print.len()];
            for &k in &members {
                for (m, x) in mean.iter_mut().zip(&items[k].print) {
                    *m += (f64::from(*x) * items[k].secs / weight) as f32;
                }
            }
            (members, unit(mean))
        })
        .collect();
    let target = hints.num_speakers.map(|n| n as usize);
    let max = hints.max_speakers.unwrap_or(super::AUTO_MAX_SPEAKERS) as usize;
    let min = hints.min_speakers.unwrap_or(1) as usize;
    loop {
        let must = match target {
            Some(n) => clusters.len() > n,
            None => clusters.len() > max,
        };
        let floor = target.unwrap_or(min).max(1);
        if clusters.len() <= floor && !must {
            break;
        }
        // The closest pair that shares no window; if every pair shares one and a merge is still
        // required, the closest pair of all.
        let conflict = |a: &Vec<usize>, b: &Vec<usize>| {
            a.iter()
                .any(|&i| b.iter().any(|&j| items[i].window == items[j].window))
        };
        let mut best: Option<(f32, usize, usize)> = None;
        let mut best_any: Option<(f32, usize, usize)> = None;
        for i in 0..clusters.len() {
            for j in i + 1..clusters.len() {
                let d = cosine_distance(&clusters[i].1, &clusters[j].1);
                if best_any.is_none_or(|b| d < b.0) {
                    best_any = Some((d, i, j));
                }
                if !conflict(&clusters[i].0, &clusters[j].0) && best.is_none_or(|b| d < b.0) {
                    best = Some((d, i, j));
                }
            }
        }
        let pick = match (best, must) {
            (Some(b), true) => Some(b),
            (Some(b), false) if b.0 < threshold && target.is_none() => Some(b),
            (None, true) => best_any,
            _ => None,
        };
        let Some((_, i, j)) = pick else { break };
        let (b_items, b_print) = clusters.remove(j);
        let (a_items, a_print) = &mut clusters[i];
        let wa: f64 = a_items.iter().map(|&k| items[k].secs).sum();
        let wb: f64 = b_items.iter().map(|&k| items[k].secs).sum();
        let merged: Vec<f32> = a_print
            .iter()
            .zip(&b_print)
            .map(|(x, y)| ((f64::from(*x) * wa + f64::from(*y) * wb) / (wa + wb).max(1e-9)) as f32)
            .collect();
        a_items.extend(b_items);
        *a_print = unit(merged);
    }
    // Number the clusters by the speech they hold, largest first.
    clusters.sort_by(|a, b| {
        let t = |c: &Vec<usize>| c.iter().map(|&k| items[k].secs).sum::<f64>();
        t(&b.0).total_cmp(&t(&a.0))
    });
    let mut out = vec![0; items.len()];
    for (g, (members, _)) in clusters.iter().enumerate() {
        for &m in members {
            out[m] = i32::try_from(g).unwrap_or(0);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicI32, Ordering};

    use super::*;
    use crate::speaker_engine::run_with_hints_tuned;

    const RATE: usize = 16_000;

    /// Audio whose sample value says who speaks (0.1 per speaker, 0.0 is a pause): 20 s blocks,
    /// speaker 1, 2, 3 in turn with 1 s pauses.
    fn audio(blocks: usize) -> Vec<f32> {
        let mut v = Vec::new();
        for b in 0..blocks {
            v.extend(std::iter::repeat_n(0.1 * ((b % 3) + 1) as f32, 19 * RATE));
            v.extend(std::iter::repeat_n(0.0, RATE));
        }
        v
    }

    /// An engine that hears the speakers from the sample values but numbers them differently in
    /// every run (as clustering of separate windows does), and whose prints are one-hot.
    struct Permuting {
        runs: AtomicI32,
        prints: bool,
    }

    impl TurnEngine for Permuting {
        fn run(
            &self,
            _: &SpeakerModels,
            samples: &[f32],
            _: ClusterParams,
            progress: &mut dyn FnMut(f32) -> bool,
        ) -> Result<Vec<Turn>, CmError> {
            if !progress(0.5) {
                return Err(cancelled());
            }
            let shift = self.runs.fetch_add(1, Ordering::SeqCst);
            let mut out = Vec::new();
            let mut start = None::<(usize, i32)>;
            for (i, s) in samples
                .iter()
                .enumerate()
                .chain(std::iter::once((samples.len(), &0.0)))
            {
                let who = (*s * 10.0).round() as i32;
                match (start, who) {
                    (Some((a, w)), x) if x != w => {
                        out.push(Turn {
                            start: a as f64 / RATE as f64,
                            end: i as f64 / RATE as f64,
                            speaker: (w + shift) % 3,
                        });
                        start = (x > 0).then_some((i, x));
                    }
                    (None, x) if x > 0 => start = Some((i, x)),
                    _ => {}
                }
            }
            Ok(out)
        }

        fn embed_all(
            &self,
            _: &SpeakerModels,
            clips: &[&[f32]],
        ) -> Result<Option<Vec<Vec<f32>>>, CmError> {
            if !self.prints {
                return Ok(None);
            }
            Ok(Some(
                clips
                    .iter()
                    .map(|c| {
                        let who = (c[c.len() / 2] * 10.0).round() as usize;
                        let mut p = vec![0.0; 4];
                        p[who.min(3)] = 1.0;
                        p
                    })
                    .collect(),
            ))
        }
    }

    fn models() -> SpeakerModels {
        SpeakerModels {
            segmentation: "s".into(),
            embedding: "e".into(),
        }
    }

    fn small() -> Tuning {
        Tuning {
            long_secs: 100.0,
            window_secs: 100.0,
            link_distance: 0.5,
            ..Tuning::default()
        }
    }

    /// The same speaker keeps one number across windows although every window numbered them
    /// differently, and the turns cover the file.
    #[test]
    fn speakers_are_linked_across_windows() {
        let x = audio(18); // 360 s, windows of about 100 s
        let e = Permuting {
            runs: AtomicI32::new(0),
            prints: true,
        };
        let turns = run_with_hints_tuned(
            &e,
            &models(),
            &x,
            &DiarizeHints::default(),
            small(),
            &mut |_| true,
        )
        .unwrap();
        assert!(e.runs.load(Ordering::SeqCst) >= 3, "windows were run");
        let mut ids: Vec<i32> = turns.iter().map(|t| t.speaker).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 3, "{turns:?}");
        // Block b is spoken by speaker (b % 3): all blocks of one speaker share a number.
        let who_of = |b: usize| {
            let at = (b as f64 * 20.0) + 5.0;
            turns
                .iter()
                .find(|t| t.start <= at && t.end >= at)
                .unwrap()
                .speaker
        };
        for b in 0..15 {
            assert_eq!(who_of(b), who_of(b + 3), "block {b}");
        }
        assert_ne!(who_of(0), who_of(1));
    }

    /// A known count is the number of speakers left whatever the distance.
    #[test]
    fn a_known_count_is_kept() {
        let x = audio(18);
        let e = Permuting {
            runs: AtomicI32::new(0),
            prints: true,
        };
        let hints = DiarizeHints {
            num_speakers: Some(2),
            ..DiarizeHints::default()
        };
        let turns =
            run_with_hints_tuned(&e, &models(), &x, &hints, small(), &mut |_| true).unwrap();
        let mut ids: Vec<i32> = turns.iter().map(|t| t.speaker).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 2, "{ids:?}");
    }

    /// Stop between windows: the run ends at once with the cancelled answer.
    #[test]
    fn cancel_stops_between_windows() {
        let x = audio(18);
        let e = Permuting {
            runs: AtomicI32::new(0),
            prints: true,
        };
        let mut calls = 0;
        let r = run_with_hints_tuned(
            &e,
            &models(),
            &x,
            &DiarizeHints::default(),
            small(),
            &mut |_| {
                calls += 1;
                calls < 4
            },
        );
        assert!(crate::transcribe::is_cancelled(&r.unwrap_err()));
        assert!(
            e.runs.load(Ordering::SeqCst) <= 2,
            "it did not go on through every window"
        );
    }

    /// An engine without prints, and short audio, are run whole as before.
    #[test]
    fn without_prints_or_with_short_audio_the_whole_audio_is_one_run() {
        let x = audio(18);
        let e = Permuting {
            runs: AtomicI32::new(0),
            prints: false,
        };
        run_with_hints_tuned(
            &e,
            &models(),
            &x,
            &DiarizeHints::default(),
            small(),
            &mut |_| true,
        )
        .unwrap();
        // The window run asked once, found no prints, then the whole file was run once more.
        assert!(e.runs.load(Ordering::SeqCst) >= 1);
        let e = Permuting {
            runs: AtomicI32::new(0),
            prints: true,
        };
        run_with_hints_tuned(
            &e,
            &models(),
            &audio(3),
            &DiarizeHints::default(),
            small(),
            &mut |_| true,
        )
        .unwrap();
        assert_eq!(e.runs.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn cuts_fall_in_quiet_spots_and_cover_the_audio() {
        let x = audio(18);
        let cuts = window_cuts(&x, 100.0);
        assert_eq!(*cuts.first().unwrap(), 0);
        assert_eq!(*cuts.last().unwrap(), x.len());
        for c in &cuts[1..cuts.len() - 1] {
            assert!(
                x[*c].abs() < 1e-6,
                "cut inside a speaker's talk at {}",
                *c as f64 / RATE as f64
            );
        }
    }

    // ---- A1: by window from a stream that is never held whole ----------------------------------

    use crate::audio::stream::{index_of, GeneratedStream, Opener, SampleStream, StreamSource};
    use crate::audio::{AudioSource, Gauge};
    use crate::speaker_engine::run_with_hints_source;
    use std::sync::atomic::AtomicUsize;

    /// The same audio as [`audio`] (20 s blocks, 19 s of speaker `b % 3 + 1`, 1 s pause), made from
    /// the position alone.
    fn stream_of(blocks: usize) -> Opener {
        Box::new(move || {
            Ok(Box::new(GeneratedStream::new(blocks * 20 * RATE, |pos, n| {
                (pos..pos + n)
                    .map(|i| {
                        let b = i / (20 * RATE);
                        if i % (20 * RATE) < 19 * RATE {
                            0.1 * ((b % 3) + 1) as f32
                        } else {
                            0.0
                        }
                    })
                    .collect()
            })) as Box<dyn SampleStream>)
        })
    }

    /// Remembers the longest audio a run was given; prints are one-hot, or all the same (`blind`),
    /// so that only the anchors of the overlap can tell who is who.
    struct Tracking {
        inner: Permuting,
        longest: AtomicUsize,
        blind: bool,
    }

    impl TurnEngine for Tracking {
        fn run(
            &self,
            m: &SpeakerModels,
            samples: &[f32],
            p: ClusterParams,
            progress: &mut dyn FnMut(f32) -> bool,
        ) -> Result<Vec<Turn>, CmError> {
            self.longest.fetch_max(samples.len(), Ordering::SeqCst);
            self.inner.run(m, samples, p, progress)
        }

        fn embed_all(
            &self,
            m: &SpeakerModels,
            clips: &[&[f32]],
        ) -> Result<Option<Vec<Vec<f32>>>, CmError> {
            if self.blind {
                return Ok(Some(
                    clips.iter().map(|_| vec![1.0, 0.0, 0.0, 0.0]).collect(),
                ));
            }
            self.inner.embed_all(m, clips)
        }
    }

    fn run_stream(blocks: usize, blind: bool, overlap: f64) -> (Vec<Turn>, usize, usize) {
        let e = Tracking {
            inner: Permuting {
                runs: AtomicI32::new(0),
                prints: true,
            },
            longest: AtomicUsize::new(0),
            blind,
        };
        let gauge = Gauge::new();
        let open = stream_of(blocks);
        let index = {
            let mut s = open().unwrap();
            index_of(&mut *s, &mut |_| true).unwrap()
        };
        let mut source = StreamSource::new(open, index.total(), Some(gauge.clone()));
        let tuning = Tuning {
            overlap_secs: overlap,
            ..small()
        };
        let turns = run_with_hints_source(
            &e,
            &models(),
            &mut source,
            &index,
            &DiarizeHints::default(),
            tuning,
            &mut |_| true,
        )
        .unwrap();
        drop(source);
        assert_eq!(gauge.now(), 0, "all audio freed");
        (turns, e.longest.load(Ordering::SeqCst), gauge.peak())
    }

    fn who_of(turns: &[Turn], b: usize) -> i32 {
        let at = (b as f64 * 20.0) + 5.0;
        turns
            .iter()
            .find(|t| t.start <= at && t.end >= at)
            .unwrap_or_else(|| panic!("nobody speaks at block {b}"))
            .speaker
    }

    /// 3 hours by window: the engine never sees more than a window, the audio held at once is a
    /// window, and a speaker keeps one number in every window, seams included.
    #[test]
    fn a_long_stream_is_run_by_window_and_speakers_stay_one_across_the_seams() {
        let blocks = 540; // 3 h
        let (turns, longest, peak) = run_stream(blocks, false, 10.0);
        let rate = RATE;
        // Windows are at most 150 s of their own part (100 s plus up to half), 10 s on each side.
        assert!(longest <= 170 * rate + rate, "longest {} s", longest / rate);
        assert!(peak <= 4 * 170 * rate, "peak {} s", peak / rate);
        let mut ids: Vec<i32> = turns.iter().map(|t| t.speaker).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 3, "{ids:?}");
        for b in 0..blocks - 3 {
            assert_eq!(who_of(&turns, b), who_of(&turns, b + 3), "block {b}");
        }
        assert_ne!(who_of(&turns, 0), who_of(&turns, 1));
        // The turns tile the speech without a gap or an overlap at the seams.
        let spoken: f64 = turns.iter().map(|t| t.end - t.start).sum();
        assert!((spoken - blocks as f64 * 19.0).abs() < 1.0, "{spoken}");
    }

    /// With prints that say nothing (all alike), only the overlap tells who is who at a seam: the
    /// speakers of neighbouring windows who talk together there are one. Without an overlap the
    /// numbers cannot be told apart.
    #[test]
    fn the_overlap_links_speakers_when_the_prints_cannot() {
        let blocks = 90;
        let (turns, _, _) = run_stream(blocks, true, 10.0);
        let mut ids: Vec<i32> = turns.iter().map(|t| t.speaker).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 3, "{ids:?}");
        for b in 0..blocks - 3 {
            assert_eq!(who_of(&turns, b), who_of(&turns, b + 3), "block {b}");
        }
        // The control: no overlap, no anchors, and the same blind prints mix the speakers up.
        let (blind_no_overlap, _, _) = run_stream(blocks, true, 0.0);
        let mixed = (0..blocks - 3)
            .any(|b| who_of(&blind_no_overlap, b) != who_of(&blind_no_overlap, b + 3));
        assert!(
            mixed,
            "without the overlap the blind prints should not link"
        );
    }

    /// A stop is noticed between windows of a stream and the audio is freed.
    #[test]
    fn a_stream_run_can_be_cancelled_and_frees_its_audio() {
        let e = Tracking {
            inner: Permuting {
                runs: AtomicI32::new(0),
                prints: true,
            },
            longest: AtomicUsize::new(0),
            blind: false,
        };
        let gauge = Gauge::new();
        let open = stream_of(540);
        let index = {
            let mut s = open().unwrap();
            index_of(&mut *s, &mut |_| true).unwrap()
        };
        let mut source = StreamSource::new(open, index.total(), Some(gauge.clone()));
        let mut calls = 0;
        let r = run_with_hints_source(
            &e,
            &models(),
            &mut source,
            &index,
            &DiarizeHints::default(),
            small(),
            &mut |_| {
                calls += 1;
                calls < 6
            },
        );
        assert!(crate::transcribe::is_cancelled(&r.unwrap_err()));
        assert!(e.inner.runs.load(Ordering::SeqCst) <= 3);
        drop(source);
        assert_eq!(gauge.now(), 0);
    }

    /// An engine that cannot compute prints is given the whole audio, as before.
    #[test]
    fn an_engine_without_prints_runs_the_whole_stream() {
        let e = Tracking {
            inner: Permuting {
                runs: AtomicI32::new(0),
                prints: false,
            },
            longest: AtomicUsize::new(0),
            blind: false,
        };
        let open = stream_of(30);
        let index = {
            let mut s = open().unwrap();
            index_of(&mut *s, &mut |_| true).unwrap()
        };
        let mut source = StreamSource::new(open, index.total(), None);
        let _ = source.len();
        run_with_hints_source(
            &e,
            &models(),
            &mut source,
            &index,
            &DiarizeHints::default(),
            small(),
            &mut |_| true,
        )
        .unwrap();
        assert_eq!(e.longest.load(Ordering::SeqCst), 30 * 20 * RATE);
    }
}
