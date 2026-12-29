//! The pure part of the audio quality gate (0.3.8, A2): turning the runner's per-clip rows into
//! numbers per group, building a baseline from several runs (the margins come from the spread of
//! those runs), and comparing a fresh run with the stored baseline. No process is started here;
//! `cases/audio.rs` runs the runner and calls this. How to read the numbers:
//! `docs/development/audio-gate.md`.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Group name to metric name to value.
pub type Groups = BTreeMap<String, BTreeMap<String, f64>>;

/// How one gated metric is read.
pub struct MetricSpec {
    pub name: &'static str,
    /// A larger value is the better one (speed, exact counts); otherwise a smaller one is.
    pub higher_is_better: bool,
    /// The margin is a fraction of the baseline value (speed, memory); otherwise an absolute amount
    /// in the metric's own unit.
    pub relative: bool,
}

/// Every gated metric. Anything else in a group (`ref_words`, `nonspeech_secs`, ...) is context.
pub const METRICS: &[MetricSpec] = &[
    // Word error rate, exact (tone marks count), errors over reference words. Absolute: 0.01 = 1 point.
    MetricSpec {
        name: "wer",
        higher_is_better: false,
        relative: false,
    },
    // Words written over audio with no speech, per hour of such audio. Absolute words per hour.
    MetricSpec {
        name: "invented_per_hour",
        higher_is_better: false,
        relative: false,
    },
    // Diarization error rate at the app's settings (speaker count unknown), and with the true count.
    MetricSpec {
        name: "der",
        higher_is_better: false,
        relative: false,
    },
    MetricSpec {
        name: "der_true_count",
        higher_is_better: false,
        relative: false,
    },
    // Mean absolute difference between found and true speaker count, and the share found exactly.
    MetricSpec {
        name: "speaker_count_err",
        higher_is_better: false,
        relative: false,
    },
    MetricSpec {
        name: "speaker_count_exact",
        higher_is_better: true,
        relative: false,
    },
    // Audio seconds per processing second, speech and speaker engines. Relative.
    MetricSpec {
        name: "rtf",
        higher_is_better: true,
        relative: true,
    },
    MetricSpec {
        name: "rtf_diar",
        higher_is_better: true,
        relative: true,
    },
    // Peak resident memory of the process that measured the set (MB). Relative.
    MetricSpec {
        name: "peak_rss_mb_asr",
        higher_is_better: false,
        relative: true,
    },
    MetricSpec {
        name: "peak_rss_mb_diar",
        higher_is_better: false,
        relative: true,
    },
];

/// The factor on the run-to-run spread (largest minus smallest of the runs) that gives a margin.
pub const SPREAD_FACTOR: f64 = 3.0;

fn spec(name: &str) -> Option<&'static MetricSpec> {
    METRICS.iter().find(|m| m.name == name)
}

fn f(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}

#[derive(Default)]
struct Sums {
    ref_words: f64,
    errors: f64,
    nonspeech_secs: f64,
    invented: f64,
    asr_audio: f64,
    asr_secs: f64,
    asr_clips: f64,
    scored: f64,
    diar_errors: f64,
    scored_true: f64,
    diar_errors_true: f64,
    count_abs: f64,
    count_exact: f64,
    diar_clips: f64,
    diar_audio: f64,
    diar_secs: f64,
    rss_asr: Option<f64>,
    rss_diar: Option<f64>,
}

/// The groups a row of language `lang` and set `set` counts in: the set within its language, and
/// the language as a whole.
fn keys(lang: &str, set: &str) -> [String; 2] {
    [format!("{lang}/{set}"), lang.to_owned()]
}

/// Rows from the runner (`type` is `asr`, `diar` or `summary`) to metrics per group.
pub fn aggregate(rows: &[Value]) -> Groups {
    let mut sums: BTreeMap<String, Sums> = BTreeMap::new();
    // Which languages each set has, to give a set's memory to each language's group.
    let mut set_langs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for r in rows {
        let (Some(lang), Some(set)) = (
            r.get("language").and_then(Value::as_str),
            r.get("set").and_then(Value::as_str),
        ) else {
            continue;
        };
        let langs = set_langs.entry(set.to_owned()).or_default();
        if !langs.iter().any(|l| l == lang) {
            langs.push(lang.to_owned());
        }
        for k in keys(lang, set) {
            let s = sums.entry(k).or_default();
            match r.get("type").and_then(Value::as_str) {
                Some("asr") => {
                    s.asr_clips += 1.0;
                    s.asr_audio += f(r, "audio_secs").unwrap_or(0.0);
                    s.asr_secs += f(r, "secs").unwrap_or(0.0);
                    s.ref_words += f(r, "ref_words").unwrap_or(0.0);
                    s.errors += f(r, "errors").unwrap_or(0.0);
                    s.nonspeech_secs += f(r, "nonspeech_secs").unwrap_or(0.0);
                    s.invented += f(r, "invented_words").unwrap_or(0.0);
                }
                Some("diar") => {
                    s.diar_clips += 1.0;
                    s.diar_audio += f(r, "audio_secs").unwrap_or(0.0);
                    s.diar_secs += f(r, "secs").unwrap_or(0.0);
                    s.scored += f(r, "scored").unwrap_or(0.0);
                    s.diar_errors += f(r, "missed").unwrap_or(0.0)
                        + f(r, "false_alarm").unwrap_or(0.0)
                        + f(r, "confusion").unwrap_or(0.0);
                    s.scored_true += f(r, "scored_true_count").unwrap_or(0.0);
                    s.diar_errors_true += f(r, "errors_true_count").unwrap_or(0.0);
                    let (found, truth) = (
                        f(r, "found_speakers").unwrap_or(0.0),
                        f(r, "ref_speakers").unwrap_or(0.0),
                    );
                    s.count_abs += (found - truth).abs();
                    s.count_exact += f64::from(found == truth);
                }
                _ => {}
            }
        }
    }
    for r in rows {
        if r.get("type").and_then(Value::as_str) != Some("summary") {
            continue;
        }
        let (Some(set), Some(system), Some(rss)) = (
            r.get("set").and_then(Value::as_str),
            r.get("system").and_then(Value::as_str),
            f(r, "peak_rss_mb"),
        ) else {
            continue;
        };
        for lang in set_langs.get(set).into_iter().flatten() {
            for k in keys(lang, set) {
                let s = sums.entry(k).or_default();
                let slot = if system == "diar" {
                    &mut s.rss_diar
                } else {
                    &mut s.rss_asr
                };
                *slot = Some(slot.map_or(rss, |old| old.max(rss)));
            }
        }
    }
    let mut out = Groups::new();
    for (k, s) in sums {
        let mut m = BTreeMap::new();
        let mut put = |name: &str, v: Option<f64>| {
            if let Some(v) = v.filter(|v| v.is_finite()) {
                m.insert(name.to_owned(), v);
            }
        };
        put("wer", (s.ref_words > 0.0).then_some(s.errors / s.ref_words));
        put("ref_words", (s.ref_words > 0.0).then_some(s.ref_words));
        put(
            "invented_per_hour",
            (s.nonspeech_secs > 0.0).then_some(s.invented / s.nonspeech_secs * 3600.0),
        );
        put(
            "nonspeech_secs",
            (s.nonspeech_secs > 0.0).then_some(s.nonspeech_secs),
        );
        put(
            "rtf",
            (s.asr_secs > 0.0).then_some(s.asr_audio / s.asr_secs),
        );
        put("asr_audio_secs", (s.asr_clips > 0.0).then_some(s.asr_audio));
        put("der", (s.scored > 0.0).then_some(s.diar_errors / s.scored));
        put(
            "der_true_count",
            (s.scored_true > 0.0).then_some(s.diar_errors_true / s.scored_true),
        );
        put("scored_secs", (s.scored > 0.0).then_some(s.scored));
        put(
            "speaker_count_err",
            (s.diar_clips > 0.0).then_some(s.count_abs / s.diar_clips),
        );
        put(
            "speaker_count_exact",
            (s.diar_clips > 0.0).then_some(s.count_exact / s.diar_clips),
        );
        put(
            "rtf_diar",
            (s.diar_secs > 0.0).then_some(s.diar_audio / s.diar_secs),
        );
        put("peak_rss_mb_asr", s.rss_asr);
        put("peak_rss_mb_diar", s.rss_diar);
        if !m.is_empty() {
            out.insert(k, m);
        }
    }
    out
}

/// The smallest margin worth gating on (a floor under the run-to-run spread). Whisper decodes the
/// same audio the same way on the same build and machine, so the three baseline runs can agree to
/// the last word and a spread of zero says nothing about what a code change moves; the floor is a
/// quantity large enough to be a real change, not noise of the measuring: a handful of words, one
/// speaker-count step on a clip, a speed difference that a busy machine shows anyway.
fn floor(metric: &str, group: &BTreeMap<String, f64>) -> f64 {
    match metric {
        // 0.5 point, or five words of the group's reference when that is more.
        "wer" => (5.0 / group.get("ref_words").copied().unwrap_or(1.0)).max(0.005),
        // Two invented words, expressed per hour of the group's non-speech audio.
        "invented_per_hour" => {
            2.0 * 3600.0 / group.get("nonspeech_secs").copied().unwrap_or(3600.0)
        }
        "der" | "der_true_count" => 0.01,
        "speaker_count_err" => 0.25,
        "speaker_count_exact" => 0.25,
        "rtf" | "rtf_diar" => 0.15,
        "peak_rss_mb_asr" | "peak_rss_mb_diar" => 0.10,
        _ => 0.0,
    }
}

fn median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = s.len();
    if n % 2 == 1 {
        s[n / 2]
    } else {
        (s[n / 2 - 1] + s[n / 2]) / 2.0
    }
}

/// A baseline from the `groups` of several runs: the median of each number, the spread, and the
/// margin `max(SPREAD_FACTOR x spread, floor)`; for the relative metrics the spread is a fraction
/// of the median. `meta` (machine, model, commit, ...) is stored as given.
pub fn build_baseline(runs: &[Groups], meta: Value) -> Result<Value, String> {
    if runs.len() < 2 {
        return Err("a baseline needs at least two runs to have a spread".to_owned());
    }
    let mut groups = Map::new();
    let mut spread = Map::new();
    let mut margins = Map::new();
    let mut values = Map::new();
    for (g, metrics) in &runs[0] {
        let (mut gm, mut gs, mut gmar, mut gv) = (Map::new(), Map::new(), Map::new(), Map::new());
        for name in metrics.keys() {
            let vals: Vec<f64> = runs
                .iter()
                .filter_map(|r| r.get(g)?.get(name).copied())
                .collect();
            if vals.len() != runs.len() {
                return Err(format!("`{g}` `{name}` is missing in some of the runs"));
            }
            let med = median(&vals);
            gm.insert(name.clone(), json!(med));
            gv.insert(name.clone(), json!(vals));
            if let Some(sp) = spec(name) {
                let raw = vals.iter().cloned().fold(f64::MIN, f64::max)
                    - vals.iter().cloned().fold(f64::MAX, f64::min);
                let s = if sp.relative && med != 0.0 {
                    raw / med.abs()
                } else {
                    raw
                };
                gs.insert(name.clone(), json!(s));
                gmar.insert(
                    name.clone(),
                    json!((SPREAD_FACTOR * s).max(floor(name, metrics))),
                );
            }
        }
        groups.insert(g.clone(), Value::Object(gm));
        spread.insert(g.clone(), Value::Object(gs));
        margins.insert(g.clone(), Value::Object(gmar));
        values.insert(g.clone(), Value::Object(gv));
    }
    Ok(json!({
        "schema": 1,
        "kind": "audio-gate-baseline",
        "meta": meta,
        "runs": runs.len(),
        "rule": format!(
            "margin = max({SPREAD_FACTOR} x (largest - smallest of the runs), floor); wer, der, invented_per_hour, \
             speaker_count_*: absolute (0.01 = 1 point; words per hour); rtf, rtf_diar, peak_rss_mb_*: fraction of the baseline"
        ),
        "groups": groups,
        "spread": spread,
        "margins": margins,
        "run_values": values,
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Worse than the baseline by more than the margin: the gate fails.
    Regression,
    /// Better than the baseline by more than the margin.
    Improvement,
    /// Within the margin.
    Within,
    /// The baseline has the number and the fresh run does not: the gate fails.
    Missing,
    /// The baseline has the number but no margin for it: the gate fails.
    NoMargin,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub group: String,
    pub metric: String,
    pub baseline: f64,
    pub fresh: Option<f64>,
    pub margin: Option<f64>,
    pub kind: Kind,
}

impl Finding {
    pub fn fails(&self) -> bool {
        matches!(self.kind, Kind::Regression | Kind::Missing | Kind::NoMargin)
    }

    /// One line for a report.
    pub fn line(&self) -> String {
        let unit = spec(&self.metric).map_or("", |m| if m.relative { " (relative)" } else { "" });
        match (self.kind, self.fresh, self.margin) {
            (Kind::Missing, ..) => format!(
                "{} {}: baseline {:.4}, not measured in this run",
                self.group, self.metric, self.baseline
            ),
            (Kind::NoMargin, Some(fr), _) => format!(
                "{} {}: baseline {:.4}, fresh {:.4}, the baseline has no margin for it",
                self.group, self.metric, self.baseline, fr
            ),
            (k, Some(fr), Some(m)) => format!(
                "{} {}: baseline {:.4}, fresh {:.4}, margin {:.4}{unit}{}",
                self.group,
                self.metric,
                self.baseline,
                fr,
                m,
                match k {
                    Kind::Regression => " -> WORSE",
                    Kind::Improvement => " -> better",
                    _ => "",
                }
            ),
            _ => format!("{} {}", self.group, self.metric),
        }
    }
}

/// Compares fresh groups with a stored baseline, per group and per gated metric. A number the
/// baseline has and the fresh run lacks is a failure (the gate must be run on the whole set).
/// Numbers only in the fresh run are not compared.
pub fn compare(baseline: &Value, fresh: &Groups) -> Result<Vec<Finding>, String> {
    let groups = baseline
        .get("groups")
        .and_then(Value::as_object)
        .ok_or("the baseline has no `groups`")?;
    let mut out = Vec::new();
    for (g, metrics) in groups {
        let Some(metrics) = metrics.as_object() else {
            continue;
        };
        for (name, base) in metrics {
            let (Some(sp), Some(base)) = (spec(name), base.as_f64()) else {
                continue;
            };
            let margin = baseline
                .get("margins")
                .and_then(|m| m.get(g))
                .and_then(|m| m.get(name))
                .and_then(Value::as_f64);
            let fresh_v = fresh.get(g).and_then(|m| m.get(name)).copied();
            let mut finding = Finding {
                group: g.clone(),
                metric: name.clone(),
                baseline: base,
                fresh: fresh_v,
                margin,
                kind: Kind::Within,
            };
            match (fresh_v, margin) {
                (None, _) => finding.kind = Kind::Missing,
                (Some(_), None) => finding.kind = Kind::NoMargin,
                (Some(fr), Some(m)) => {
                    let allowed = if sp.relative { base.abs() * m } else { m };
                    // Positive: the fresh number is worse than the baseline.
                    let worse_by = if sp.higher_is_better {
                        base - fr
                    } else {
                        fr - base
                    };
                    finding.kind = if worse_by > allowed + 1e-12 {
                        Kind::Regression
                    } else if -worse_by > allowed + 1e-12 {
                        Kind::Improvement
                    } else {
                        Kind::Within
                    };
                }
            }
            out.push(finding);
        }
    }
    Ok(out)
}

/// Plain-text summary of findings: counts, then every failing line and every improvement.
pub fn summary(findings: &[Finding]) -> String {
    let n = |k: Kind| findings.iter().filter(|f| f.kind == k).count();
    let mut s = format!(
        "{} numbers compared: {} worse, {} missing or without margin, {} better, {} within the margin",
        findings.len(),
        n(Kind::Regression),
        n(Kind::Missing) + n(Kind::NoMargin),
        n(Kind::Improvement),
        n(Kind::Within),
    );
    for f in findings.iter().filter(|f| f.fails()) {
        s.push_str("\n  FAIL ");
        s.push_str(&f.line());
    }
    for f in findings.iter().filter(|f| f.kind == Kind::Improvement) {
        s.push_str("\n  better ");
        s.push_str(&f.line());
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asr(set: &str, lang: &str, ref_words: f64, errors: f64, audio: f64, secs: f64) -> Value {
        json!({"type": "asr", "set": set, "language": lang, "ref_words": ref_words, "errors": errors,
               "audio_secs": audio, "secs": secs})
    }

    fn probe(set: &str, lang: &str, audio: f64, words: f64) -> Value {
        json!({"type": "asr", "set": set, "language": lang, "audio_secs": audio, "secs": audio / 10.0,
               "nonspeech_secs": audio, "invented_words": words})
    }

    fn diar(set: &str, found: f64, truth: f64, scored: f64, errs: f64) -> Value {
        json!({"type": "diar", "set": set, "language": "vi", "audio_secs": 100.0, "secs": 5.0,
               "found_speakers": found, "ref_speakers": truth, "scored": scored, "missed": errs,
               "false_alarm": 0.0, "confusion": 0.0, "scored_true_count": scored, "errors_true_count": errs / 2.0})
    }

    fn g(entries: &[(&str, &str, f64)]) -> Groups {
        let mut m = Groups::new();
        for (grp, metric, v) in entries {
            m.entry((*grp).to_owned())
                .or_default()
                .insert((*metric).to_owned(), *v);
        }
        m
    }

    #[test]
    fn wer_is_pooled_over_clips_not_averaged() {
        let rows = vec![
            asr("en_a", "en", 1000.0, 100.0, 600.0, 30.0),
            asr("en_a", "en", 200.0, 0.0, 120.0, 6.0),
        ];
        let a = aggregate(&rows);
        let wer = a["en/en_a"]["wer"];
        assert!((wer - 100.0 / 1200.0).abs() < 1e-12, "{wer}");
        assert_eq!(a["en"]["wer"], wer);
        assert!((a["en/en_a"]["rtf"] - 20.0).abs() < 1e-9);
    }

    #[test]
    fn invented_words_are_counted_per_hour_of_non_speech() {
        let rows = vec![
            probe("probe_room", "en", 1800.0, 3.0),
            probe("probe_room", "en", 1800.0, 1.0),
        ];
        let a = aggregate(&rows);
        // 4 words over one hour of non-speech.
        assert!((a["en/probe_room"]["invented_per_hour"] - 4.0).abs() < 1e-9);
        assert!(!a["en/probe_room"].contains_key("wer"));
    }

    #[test]
    fn languages_stay_apart_and_diarization_is_pooled() {
        let rows = vec![
            asr("en_a", "en", 100.0, 10.0, 60.0, 3.0),
            asr("vi_a", "vi", 100.0, 30.0, 60.0, 3.0),
            diar("vi_mix", 2.0, 3.0, 100.0, 20.0),
            diar("vi_mix", 2.0, 2.0, 300.0, 20.0),
            json!({"type": "summary", "set": "vi_mix", "system": "diar", "peak_rss_mb": 700.0}),
            json!({"type": "summary", "set": "vi_a", "system": "asr", "peak_rss_mb": 2000.0}),
        ];
        let a = aggregate(&rows);
        assert!((a["en"]["wer"] - 0.1).abs() < 1e-12 && (a["vi"]["wer"] - 0.3).abs() < 1e-12);
        assert!((a["vi/vi_mix"]["der"] - 0.1).abs() < 1e-12);
        assert!((a["vi/vi_mix"]["speaker_count_err"] - 0.5).abs() < 1e-12);
        assert!((a["vi/vi_mix"]["speaker_count_exact"] - 0.5).abs() < 1e-12);
        assert_eq!(a["vi/vi_mix"]["peak_rss_mb_diar"], 700.0);
        assert_eq!(a["vi"]["peak_rss_mb_asr"], 2000.0);
        assert!(!a["en"].contains_key("der"));
    }

    #[test]
    fn a_baseline_takes_the_median_and_a_margin_from_the_spread() {
        let runs = vec![
            g(&[
                ("vi", "wer", 0.20),
                ("vi", "ref_words", 2000.0),
                ("vi", "rtf", 20.0),
            ]),
            g(&[
                ("vi", "wer", 0.21),
                ("vi", "ref_words", 2000.0),
                ("vi", "rtf", 22.0),
            ]),
            g(&[
                ("vi", "wer", 0.20),
                ("vi", "ref_words", 2000.0),
                ("vi", "rtf", 18.0),
            ]),
        ];
        let b = build_baseline(&runs, json!({"model": "x"})).unwrap();
        assert_eq!(b["groups"]["vi"]["wer"], json!(0.20));
        // spread 0.01 x 3 = 0.03, above the 0.005 floor.
        assert!((b["margins"]["vi"]["wer"].as_f64().unwrap() - 0.03).abs() < 1e-9);
        // speed: spread 4 of median 20 = 0.2 relative, x 3 = 0.6.
        assert!((b["margins"]["vi"]["rtf"].as_f64().unwrap() - 0.6).abs() < 1e-9);
        // Context numbers are kept but get no margin.
        assert!(b["margins"]["vi"].get("ref_words").is_none());
    }

    #[test]
    fn identical_runs_get_the_floor_not_zero() {
        let one = g(&[
            ("en", "wer", 0.1),
            ("en", "ref_words", 4000.0),
            ("en", "invented_per_hour", 0.0),
            ("en", "nonspeech_secs", 1800.0),
        ]);
        let b = build_baseline(&[one.clone(), one.clone(), one], json!({})).unwrap();
        // five words of 4000 is 0.00125, so the 0.5 point floor applies.
        assert!((b["margins"]["en"]["wer"].as_f64().unwrap() - 0.005).abs() < 1e-12);
        // two words over half an hour of non-speech: 4 per hour.
        assert!((b["margins"]["en"]["invented_per_hour"].as_f64().unwrap() - 4.0).abs() < 1e-9);
    }

    #[test]
    fn wer_floor_follows_the_size_of_a_small_group() {
        let one = g(&[("vi/x", "wer", 0.1), ("vi/x", "ref_words", 500.0)]);
        let b = build_baseline(&[one.clone(), one], json!({})).unwrap();
        assert!((b["margins"]["vi/x"]["wer"].as_f64().unwrap() - 0.01).abs() < 1e-12);
    }

    #[test]
    fn one_run_is_not_a_baseline() {
        assert!(build_baseline(&[Groups::new()], json!({})).is_err());
    }

    fn baseline() -> Value {
        json!({
            "groups": {"vi": {"wer": 0.20, "rtf": 20.0, "speaker_count_exact": 0.5, "ref_words": 2000.0}},
            "margins": {"vi": {"wer": 0.01, "rtf": 0.2, "speaker_count_exact": 0.25}},
        })
    }

    fn kinds(fresh: &Groups) -> BTreeMap<String, Kind> {
        compare(&baseline(), fresh)
            .unwrap()
            .into_iter()
            .map(|f| (f.metric, f.kind))
            .collect()
    }

    #[test]
    fn worse_by_more_than_the_margin_fails_per_metric() {
        let k = kinds(&g(&[
            ("vi", "wer", 0.215),
            ("vi", "rtf", 19.0),
            ("vi", "speaker_count_exact", 0.5),
        ]));
        assert_eq!(k["wer"], Kind::Regression);
        // 5 percent slower is inside a 20 percent margin.
        assert_eq!(k["rtf"], Kind::Within);
        assert_eq!(k["speaker_count_exact"], Kind::Within);
        // The context number is not compared.
        assert!(!k.contains_key("ref_words"));
    }

    #[test]
    fn the_margin_edge_passes_and_just_past_it_fails() {
        assert_eq!(
            kinds(&g(&[
                ("vi", "wer", 0.21),
                ("vi", "rtf", 20.0),
                ("vi", "speaker_count_exact", 0.5)
            ]))["wer"],
            Kind::Within
        );
        assert_eq!(
            kinds(&g(&[
                ("vi", "wer", 0.2101),
                ("vi", "rtf", 20.0),
                ("vi", "speaker_count_exact", 0.5)
            ]))["wer"],
            Kind::Regression
        );
    }

    #[test]
    fn higher_is_better_metrics_fail_when_they_fall() {
        let k = kinds(&g(&[
            ("vi", "wer", 0.2),
            ("vi", "rtf", 15.0),
            ("vi", "speaker_count_exact", 0.2),
        ]));
        // rtf fell 25 percent, over the 20 percent margin; the exact share fell 0.3, over 0.25.
        assert_eq!(k["rtf"], Kind::Regression);
        assert_eq!(k["speaker_count_exact"], Kind::Regression);
        let k = kinds(&g(&[
            ("vi", "wer", 0.15),
            ("vi", "rtf", 30.0),
            ("vi", "speaker_count_exact", 1.0),
        ]));
        assert_eq!(
            (k["wer"], k["rtf"], k["speaker_count_exact"]),
            (Kind::Improvement, Kind::Improvement, Kind::Improvement)
        );
    }

    #[test]
    fn a_help_to_one_language_cannot_hide_a_loss_in_another() {
        let base = json!({
            "groups": {"en": {"wer": 0.10}, "vi": {"wer": 0.20}},
            "margins": {"en": {"wer": 0.01}, "vi": {"wer": 0.01}},
        });
        let fresh = g(&[("en", "wer", 0.05), ("vi", "wer", 0.25)]);
        let f = compare(&base, &fresh).unwrap();
        assert!(f
            .iter()
            .any(|x| x.group == "en" && x.kind == Kind::Improvement));
        assert!(f.iter().any(|x| x.group == "vi" && x.fails()));
        assert!(summary(&f).contains("FAIL vi wer"));
    }

    #[test]
    fn missing_numbers_and_missing_margins_fail() {
        let f = compare(&baseline(), &g(&[("vi", "wer", 0.2)])).unwrap();
        assert!(f
            .iter()
            .any(|x| x.metric == "rtf" && x.kind == Kind::Missing && x.fails()));
        let base = json!({"groups": {"vi": {"wer": 0.2}}, "margins": {}});
        let f = compare(&base, &g(&[("vi", "wer", 0.2)])).unwrap();
        assert_eq!(f[0].kind, Kind::NoMargin);
        assert!(compare(&json!({}), &Groups::new()).is_err());
    }

    #[test]
    fn invented_words_are_gated_in_absolute_words_per_hour() {
        let base = json!({"groups": {"vi/probe_room": {"invented_per_hour": 0.0}}, "margins": {"vi/probe_room": {"invented_per_hour": 15.0}}});
        let fine = compare(&base, &g(&[("vi/probe_room", "invented_per_hour", 15.0)])).unwrap();
        assert_eq!(fine[0].kind, Kind::Within);
        let worse = compare(&base, &g(&[("vi/probe_room", "invented_per_hour", 22.5)])).unwrap();
        assert_eq!(worse[0].kind, Kind::Regression);
    }
}
