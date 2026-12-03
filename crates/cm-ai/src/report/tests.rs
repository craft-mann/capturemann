use std::sync::Mutex;

use serde_json::{json, Value};

use super::generate::{generate, Input};
use super::*;
use crate::text_model::{JsonReply, JsonRequest, TextModel, TextModelError};

/// A model that answers from a closure and records every request.
struct Scripted {
    seen: Mutex<Vec<JsonRequest>>,
    answer: Box<dyn Fn(&JsonRequest) -> Value + Send + Sync>,
    /// The streamed token counts reported before each answer (none: does not stream).
    ticks: Vec<usize>,
    /// The language-check questions, kept apart from `seen` (the notes and their rewrites).
    checks: Mutex<Vec<JsonRequest>>,
    /// Answers a language-check question (default: every part is in the language).
    check_answer: FallibleAnswer,
}

/// The part ids a language-check question lists (`### id` lines).
fn check_ids(req: &JsonRequest) -> Vec<String> {
    req.messages[0]
        .content
        .lines()
        .filter_map(|l| l.strip_prefix("### "))
        .map(str::to_owned)
        .collect()
}

fn all_in_language(req: &JsonRequest) -> Result<Value, TextModelError> {
    let parts: Vec<Value> = check_ids(req)
        .into_iter()
        .map(|id| json!({"id": id, "in_language": true}))
        .collect();
    Ok(json!({ "parts": parts }))
}

impl Scripted {
    fn new(f: impl Fn(&JsonRequest) -> Value + Send + Sync + 'static) -> Scripted {
        Scripted {
            seen: Mutex::new(vec![]),
            answer: Box::new(f),
            ticks: vec![],
            checks: Mutex::new(vec![]),
            check_answer: Box::new(all_in_language),
        }
    }

    fn with_check(
        mut self,
        f: impl Fn(&JsonRequest) -> Result<Value, TextModelError> + Send + Sync + 'static,
    ) -> Scripted {
        self.check_answer = Box::new(f);
        self
    }

    fn check_count(&self) -> usize {
        self.checks.lock().unwrap().len()
    }

    fn streaming(mut self, ticks: &[usize]) -> Scripted {
        self.ticks = ticks.to_vec();
        self
    }
}

impl TextModel for Scripted {
    fn complete_json_streaming(
        &self,
        req: &JsonRequest,
        on_progress: &mut dyn FnMut(usize) -> bool,
    ) -> Result<JsonReply, TextModelError> {
        for t in &self.ticks {
            if !on_progress(*t) {
                return Err(TextModelError {
                    kind: crate::text_model::ErrorKind::Cancelled,
                    message: "cancelled".into(),
                });
            }
        }
        self.complete_json(req)
    }

    fn complete_json(&self, req: &JsonRequest) -> Result<JsonReply, TextModelError> {
        if req.schema_name == "report_language_check" {
            self.checks.lock().unwrap().push(req.clone());
            return Ok(JsonReply {
                value: (self.check_answer)(req)?,
                attempts: 1,
            });
        }
        self.seen.lock().unwrap().push(req.clone());
        Ok(JsonReply {
            value: (self.answer)(req),
            attempts: 1,
        })
    }
}

fn line(a: f64, b: f64, who: Option<&str>, text: &str) -> Line {
    Line {
        start: a,
        end: b,
        speaker: who.map(str::to_owned),
        text: text.into(),
    }
}

fn meeting() -> Vec<Line> {
    (0..12)
        .map(|i| {
            let t = f64::from(i) * 10.0;
            line(
                t,
                t + 8.0,
                Some(if i % 2 == 0 { "Linh" } else { "Minh" }),
                "we should send the pricing sheet to the customer by Friday please",
            )
        })
        .collect()
}

fn input<'a>(
    t: &'a Template,
    lines: &'a [Line],
    ctx: &'a ReportContext,
    speakers: &'a [String],
) -> Input<'a> {
    Input {
        template: t,
        lines,
        markers: &[],
        context: ctx,
        speakers,
        language: None,
        source_language: "en",
        context_tokens: 8192,
    }
}

fn no_progress() -> impl FnMut(f32) -> bool {
    |_| true
}

#[test]
fn six_templates_with_closed_schemas() {
    let all = templates();
    assert_eq!(all.len(), 6);
    fn closed(v: &Value) {
        if let Some(o) = v.as_object() {
            if o.get("type") == Some(&json!("object")) {
                assert_eq!(o.get("additionalProperties"), Some(&json!(false)), "{v}");
            }
            o.values().for_each(closed);
        } else if let Some(a) = v.as_array() {
            a.iter().for_each(closed);
        }
    }
    for t in all {
        closed(&t.schema);
        assert!(t.version >= 1);
        assert!(find_template(&t.name).is_some(), "{}", t.name);
    }
    assert_eq!(find_template("meeting-minutes").unwrap().id, "minutes");
    assert!(find_template("nope").is_none());
}

/// AI-9.AC4: no score, rating, ranking or recommendation anywhere in the Interview schema.
#[test]
fn interview_schema_has_no_judging_field() {
    let t = find_template("interview").unwrap();
    assert!(Template::forbidden_judging_fields(&t.schema).is_empty());
    assert!(t.notes_only.as_deref().unwrap().starts_with("Notes only"));
    // The check itself catches the usual names.
    let bad = json!({"properties": {"overall_score": {}, "hire_recommendation": {}, "ranks": {}}});
    assert_eq!(Template::forbidden_judging_fields(&bad).len(), 3);
    let bad = json!({"required": ["rating"]});
    assert_eq!(Template::forbidden_judging_fields(&bad), vec!["rating"]);
}

#[test]
fn context_is_checked_against_the_template() {
    let t = find_template("minutes").unwrap();
    let c = ReportContext {
        title: Some("  Weekly ".into()),
        attendees: vec!["Linh".into(), " ".into()],
        ..Default::default()
    }
    .checked(t)
    .unwrap();
    assert_eq!(c.title.as_deref(), Some("Weekly"));
    assert_eq!(c.attendees, vec!["Linh"]);
    let e = ReportContext {
        role: Some("Engineer".into()),
        ..Default::default()
    }
    .checked(t)
    .unwrap_err();
    assert!(e.to_string().contains("context.role"), "{e}");
}

#[test]
fn too_little_speech() {
    let e = check_enough_speech(&[line(0.0, 1.0, None, "hello there")]).unwrap_err();
    assert_eq!(e.to_string(), TOO_LITTLE_SPEECH);
    assert!(check_enough_speech(&meeting()).is_ok());
}

fn minutes_reply(items_action: Value) -> Value {
    json!({
        "summary": [{"text": "They plan the pricing sheet.", "at": [0.0]}],
        "attendees": [{"name": "Linh", "at": [0.0]}],
        "topics": [{"topic": "Pricing", "key_points": ["send the sheet"], "at": [10.0]}],
        "decisions": [{"text": "Send by Friday", "at": [10.0, 20.5]}],
        "action_items": items_action,
        "open_questions": []
    })
}

#[test]
fn schema_success_with_markers_and_speakers() {
    let t = find_template("minutes").unwrap();
    let lines = meeting();
    let speakers = vec!["Linh".to_owned(), "Minh".to_owned()];
    let ctx = ReportContext::default();
    let model = Scripted::new(|_| {
        minutes_reply(json!([
            {"task": "Send pricing", "owner": "Linh", "due": "Friday", "at": [10.0]},
            {"task": "Call legal", "owner": "Zaphod", "due": "", "at": [20.0]},
        ]))
    });
    let markers = [MarkerIn {
        at: 55.0,
        label: Some("pricing".into()),
    }];
    let mut inp = input(t, &lines, &ctx, &speakers);
    inp.markers = &markers;
    let g = generate(&model, &inp, &mut no_progress()).unwrap();
    assert_eq!(g.model_calls, 1);
    assert_eq!(g.dropped_uncited, 0);
    assert_eq!(g.reassigned_names, 1);
    let owners: Vec<&str> = g.content["action_items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["owner"].as_str().unwrap())
        .collect();
    assert_eq!(owners, ["Linh", "Unassigned"]);
    assert_eq!(g.content["marked_moments"][0]["label"], "pricing");
    // The prompt carries the speaker names, the marker and the cited-time format.
    let seen = model.seen.lock().unwrap();
    let user = &seen[0].messages[0].content;
    assert!(user.contains("Speakers: Linh, Minh"), "{user}");
    assert!(user.contains("[55.0] pricing"), "{user}");
    assert!(user.contains("[10.0] Minh: we should"), "{user}");
}

/// AI-9.AC3: an invented action item with a time outside the transcript is dropped and counted.
#[test]
fn uncited_item_is_dropped_and_counted() {
    let t = find_template("minutes").unwrap();
    let lines = meeting();
    let ctx = ReportContext::default();
    let model = Scripted::new(|_| {
        minutes_reply(json!([
            {"task": "Real", "owner": "Linh", "due": "", "at": [10.0]},
            {"task": "Invented", "owner": "Linh", "due": "", "at": [9999.0]},
            {"task": "Half", "owner": "Linh", "due": "", "at": [9999.0, 30.0]},
        ]))
    });
    let g = generate(&model, &input(t, &lines, &ctx, &[]), &mut no_progress()).unwrap();
    assert_eq!(g.dropped_uncited, 1);
    let items = g.content["action_items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[1]["at"], json!([30.0]));
}

#[test]
fn a_reply_that_breaks_the_schema_is_an_error() {
    let t = find_template("summary").unwrap();
    let lines = meeting();
    let ctx = ReportContext::default();
    let model = Scripted::new(|_| json!({"summary": [], "key_points": [], "score": 5}));
    let e = generate(&model, &input(t, &lines, &ctx, &[]), &mut no_progress()).unwrap_err();
    assert!(matches!(e, generate::Error::Model(m) if m.reason() == "invalid_model_output"));
}

/// AI-9.AC7: the output language reaches the prompt and the report keeps the quotes' times.
#[test]
fn output_language_is_in_the_prompt() {
    let t = find_template("summary").unwrap();
    let lines = meeting();
    let ctx = ReportContext::default();
    let model =
        Scripted::new(|_| json!({"summary": [{"text": "Tom tat", "at": [0.0]}], "key_points": []}));
    let mut inp = input(t, &lines, &ctx, &[]);
    inp.language = Some("vi");
    generate(&model, &inp, &mut no_progress()).unwrap();
    let sys = model.seen.lock().unwrap()[0].system.clone().unwrap();
    assert!(
        sys.contains("Write all the note text in Vietnamese"),
        "{sys}"
    );
}

/// AI-9.AC5: a 3-hour transcript at 8,192 tokens goes through chunks and merge passes, and the
/// result cites the start and the end.
#[test]
fn three_hour_transcript_is_chunked_and_covers_the_timeline() {
    let t = find_template("minutes").unwrap();
    // 3 h, a 10 s line every 10 s, 25 words each.
    let lines: Vec<Line> = (0..1080)
        .map(|i| {
            let s = f64::from(i) * 10.0;
            line(
                s,
                s + 9.0,
                None,
                "this is a rather long sentence about the quarterly plan and the budget for the next \
                 team to review together",
            )
        })
        .collect();
    let ctx = ReportContext::default();
    let model = Scripted::new(|req| {
        let user = &req.messages[0].content;
        if user.contains("Notes of part") {
            // Merge: union of the decisions of every part.
            let mut decisions = vec![];
            for block in user.split("Notes of part ").skip(1) {
                let json_text = block.split_once(":\n").unwrap().1.trim();
                let v: Value = serde_json::from_str(json_text.lines().next().unwrap()).unwrap();
                decisions.extend(v["decisions"].as_array().unwrap().clone());
            }
            return json!({"summary": [], "attendees": [], "topics": [], "decisions": decisions,
                          "action_items": [], "open_questions": []});
        }
        let times: Vec<f64> = user
            .lines()
            .filter_map(|l| l.strip_prefix('['))
            .filter_map(|l| l.split_once(']'))
            .filter(|(_, rest)| rest.starts_with(' ') && rest.contains("quarterly"))
            .filter_map(|(n, _)| n.parse().ok())
            .collect();
        json!({"summary": [], "attendees": [], "topics": [],
               "decisions": [{"text": "first", "at": [times[0]]}, {"text": "last", "at": [times[times.len()-1]]}],
               "action_items": [], "open_questions": []})
    });
    let g = generate(&model, &input(t, &lines, &ctx, &[]), &mut no_progress()).unwrap();
    assert!(g.chunks > 10, "{}", g.chunks);
    assert!(g.model_calls > g.chunks, "merge passes ran");
    let seen = model.seen.lock().unwrap();
    // Nothing sent is longer than the context allows (3 characters per token).
    assert!(
        seen.iter().all(|r| r.chars() < 8192 * 3),
        "a prompt was too long"
    );
    let ats: Vec<f64> = g.content["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["at"][0].as_f64().unwrap())
        .collect();
    assert!(ats.iter().any(|t| *t < 1080.0), "the first tenth is cited");
    assert!(ats.iter().any(|t| *t > 9720.0), "the last tenth is cited");
    assert_eq!(g.dropped_uncited, 0);
}

type FallibleAnswer = Box<dyn Fn(&JsonRequest) -> Result<Value, TextModelError> + Send + Sync>;

/// A model that may refuse with an error, like a reply that ran into the token limit.
struct Fallible {
    calls: Mutex<Vec<JsonRequest>>,
    answer: FallibleAnswer,
}

impl TextModel for Fallible {
    fn complete_json(&self, req: &JsonRequest) -> Result<JsonReply, TextModelError> {
        if req.schema_name == "report_language_check" {
            return all_in_language(req).map(|value| JsonReply { value, attempts: 1 });
        }
        self.calls.lock().unwrap().push(req.clone());
        (self.answer)(req).map(|value| JsonReply { value, attempts: 1 })
    }
}

fn too_long_error() -> TextModelError {
    TextModelError {
        kind: crate::text_model::ErrorKind::OutputTooLong,
        message: "cut off at the reply limit".into(),
    }
}

/// The times of the transcript lines in a notes prompt (`[12] text`).
fn line_times(user: &str, needle: &str) -> Vec<f64> {
    user.lines()
        .filter_map(|l| l.strip_prefix('['))
        .filter_map(|l| l.split_once(']'))
        .filter(|(_, rest)| rest.contains(needle))
        .filter_map(|(n, _)| n.parse().ok())
        .collect()
}

fn decisions_reply(at: &[f64]) -> Value {
    let d: Vec<Value> = at
        .iter()
        .map(|t| json!({"text": "decided", "at": [t]}))
        .collect();
    json!({"summary": [], "attendees": [], "topics": [], "decisions": d,
           "action_items": [], "open_questions": []})
}

/// A reply that stops at the token limit cannot be fixed by asking again: the piece is cut in two,
/// each half gets its own notes, and nothing of either half is lost (seen on Oct 28, 2026: a
/// 2.5-hour Vietnamese recording failed with `invalid_model_output`).
#[test]
fn notes_that_do_not_fit_in_one_reply_are_written_for_each_half() {
    let t = find_template("minutes").unwrap();
    let lines = meeting(); // 12 lines at 0, 10, ... 110 s
    let ctx = ReportContext::default();
    let model = Fallible {
        calls: Mutex::new(vec![]),
        answer: Box::new(|req| {
            let times = line_times(&req.messages[0].content, "pricing sheet");
            if times.len() > 6 {
                return Err(too_long_error());
            }
            Ok(decisions_reply(&times))
        }),
    };
    let g = generate(&model, &input(t, &lines, &ctx, &[]), &mut no_progress()).unwrap();
    let calls = model.calls.lock().unwrap();
    assert_eq!(calls.len(), 3, "the whole piece, then each half");
    assert_eq!(g.model_calls, 2, "only answered calls are counted");
    let mut ats: Vec<f64> = g.content["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["at"][0].as_f64().unwrap())
        .collect();
    ats.sort_by(f64::total_cmp);
    let all: Vec<f64> = (0..12).map(|i| f64::from(i) * 10.0).collect();
    assert_eq!(ats, all, "every line of both halves is cited once");
}

/// When the merged notes would not fit in one reply either, the notes are kept side by side.
#[test]
fn merged_notes_that_do_not_fit_in_one_reply_are_kept_side_by_side() {
    let t = find_template("minutes").unwrap();
    let lines: Vec<Line> = (0..200)
        .map(|i| {
            let s = f64::from(i) * 10.0;
            line(
                s,
                s + 9.0,
                None,
                "this is a rather long sentence about the quarterly plan and the budget for the next \
                 team to review together",
            )
        })
        .collect();
    let ctx = ReportContext::default();
    let model = Fallible {
        calls: Mutex::new(vec![]),
        answer: Box::new(|req| {
            let user = &req.messages[0].content;
            if user.contains("Notes of part") {
                return Err(too_long_error());
            }
            let times = line_times(user, "quarterly");
            Ok(decisions_reply(&times[..1]))
        }),
    };
    let g = generate(&model, &input(t, &lines, &ctx, &[]), &mut no_progress()).unwrap();
    assert!(g.chunks > 2, "{}", g.chunks);
    assert_eq!(
        g.content["decisions"].as_array().unwrap().len(),
        g.chunks,
        "one decision per part, none lost"
    );
}

/// The 1-hour `minutes` report of the 2026-11-03 M2c run failed at its merge pass with an HTTP 400
/// ("request exceeds the available context size"): the size estimate of two big notes was too
/// small. That is handled like a reply that is too long: the notes stay side by side.
#[test]
fn a_merge_request_that_exceeds_the_context_keeps_the_notes_side_by_side() {
    let t = find_template("minutes").unwrap();
    let lines: Vec<Line> = (0..200)
        .map(|i| {
            let s = f64::from(i) * 10.0;
            line(
                s,
                s + 9.0,
                None,
                "this is a rather long sentence about the quarterly plan and the budget for the next \
                 team to review together",
            )
        })
        .collect();
    let ctx = ReportContext::default();
    let model = Fallible {
        calls: Mutex::new(vec![]),
        answer: Box::new(|req| {
            let user = &req.messages[0].content;
            if user.contains("Notes of part") {
                return Err(TextModelError {
                    kind: crate::text_model::ErrorKind::Server,
                    message: "127.0.0.1 answered HTTP 400: request (24250 tokens) exceeds the available context size (16384 tokens), try increasing it".into(),
                });
            }
            let times = line_times(user, "quarterly");
            Ok(decisions_reply(&times[..1]))
        }),
    };
    let g = generate(&model, &input(t, &lines, &ctx, &[]), &mut no_progress()).unwrap();
    assert_eq!(g.content["decisions"].as_array().unwrap().len(), g.chunks);
}

/// Other failures are still failures: only the reply limit splits a piece.
#[test]
fn other_model_errors_are_not_turned_into_splits() {
    let t = find_template("minutes").unwrap();
    let lines = meeting();
    let ctx = ReportContext::default();
    let model = Fallible {
        calls: Mutex::new(vec![]),
        answer: Box::new(|_| {
            Err(TextModelError {
                kind: crate::text_model::ErrorKind::InvalidOutput,
                message: "bad".into(),
            })
        }),
    };
    let e = generate(&model, &input(t, &lines, &ctx, &[]), &mut no_progress()).unwrap_err();
    assert!(matches!(e, generate::Error::Model(m) if m.reason() == "invalid_model_output"));
    assert_eq!(model.calls.lock().unwrap().len(), 1);
}

#[test]
fn cancel_stops_the_run() {
    let t = find_template("summary").unwrap();
    let lines = meeting();
    let ctx = ReportContext::default();
    let model = Scripted::new(|_| json!({"summary": [], "key_points": []}));
    let e = generate(&model, &input(t, &lines, &ctx, &[]), &mut |_| false).unwrap_err();
    assert_eq!(e, generate::Error::Cancelled);
    assert!(model.seen.lock().unwrap().is_empty());
}

/// One call (the usual meeting) moves the bar while the answer is written: values rise, stay
/// strictly between 0 and 1 until the end, 700 tokens is about half, and only the end is 1.0.
#[test]
fn one_call_reports_progress_from_the_streamed_tokens() {
    let t = find_template("summary").unwrap();
    let lines = meeting();
    let ctx = ReportContext::default();
    let model = Scripted::new(|_| json!({"summary": [], "key_points": []}))
        .streaming(&[1, 100, 350, 700, 1400, 4000]);
    let mut seen = vec![];
    generate(&model, &input(t, &lines, &ctx, &[]), &mut |p| {
        seen.push(p);
        true
    })
    .unwrap();
    assert_eq!(seen.pop(), Some(1.0));
    assert!(seen.len() >= 7, "{seen:?}");
    assert!(seen.windows(2).all(|w| w[0] <= w[1]), "{seen:?}");
    assert!(
        seen.iter().skip(1).all(|p| *p > 0.0 && *p < 1.0),
        "{seen:?}"
    );
    // 700 tokens is about half of a single-call run (map share 0.95 of the bar).
    assert!((seen[4] - 0.95 / 2.0).abs() < 0.01, "{seen:?}");
}

/// A long recording: map chunks and merge rounds each use their slice, the bar never goes back
/// and stays below 1.0 until the end.
#[test]
fn chunks_and_merges_keep_the_bar_monotonic() {
    let t = find_template("minutes").unwrap();
    let lines: Vec<Line> = (0..600)
        .map(|i| {
            let s = f64::from(i) * 10.0;
            line(
                s,
                s + 9.0,
                None,
                "this is a rather long sentence about the quarterly plan and the budget for the next \
                 team to review together",
            )
        })
        .collect();
    let ctx = ReportContext::default();
    let model = Scripted::new(|_| {
        json!({"summary": [], "attendees": [], "topics": [], "decisions": [],
               "action_items": [], "open_questions": []})
    })
    .streaming(&[10, 700, 3000]);
    let mut seen = vec![];
    let g = generate(&model, &input(t, &lines, &ctx, &[]), &mut |p| {
        seen.push(p);
        true
    })
    .unwrap();
    assert!(g.chunks > 2 && g.model_calls > g.chunks);
    assert_eq!(seen.pop(), Some(1.0));
    assert!(seen.windows(2).all(|w| w[0] <= w[1]), "{seen:?}");
    assert!(seen.iter().all(|p| *p < 1.0), "{seen:?}");
}

#[test]
fn a_cancel_during_the_stream_ends_the_run() {
    let t = find_template("summary").unwrap();
    let lines = meeting();
    let ctx = ReportContext::default();
    let model =
        Scripted::new(|_| json!({"summary": [], "key_points": []})).streaming(&[1, 100, 350, 700]);
    let mut calls = 0;
    let e = generate(&model, &input(t, &lines, &ctx, &[]), &mut |_| {
        calls += 1;
        calls < 4
    })
    .unwrap_err();
    assert_eq!(e, generate::Error::Cancelled);
    assert_eq!(calls, 4, "stopped at the refusing callback");
}

fn sample_report(t: &Template) -> store::Report {
    let g = generate::Generated {
        content: json!({
            "summary": [{"text": "Pricing plan.", "at": [5.0]}],
            "attendees": [{"name": "Linh", "role": "", "at": []}],
            "topics": [{"topic": "Pricing", "key_points": ["sheet", "deadline"], "at": [10.0]}],
            "decisions": [],
            "action_items": [{"task": "Send sheet", "owner": "Linh", "due": "Friday", "at": [65.0, 3725.0]}],
            "open_questions": [],
            "marked_moments": [{"label": "Marker", "at": [55.0]}],
        }),
        dropped_uncited: 0,
        reassigned_names: 0,
        dropped_names: 0,
        language_unsure: 0,
        chunks: 1,
        model_calls: 1,
        language_calls: 0,
    };
    store::new_report(
        "rpt_00000001".into(),
        1,
        t,
        "qwen3",
        "local",
        "2026-10-26T10:00:00Z",
        "en",
        ReportContext {
            title: Some("Weekly".into()),
            ..Default::default()
        },
        &g,
    )
}

#[test]
fn golden_markdown() {
    let t = find_template("minutes").unwrap();
    let md = render::markdown(t, &sample_report(t));
    let expected = "\
# Weekly

*Meeting minutes · 2026-10-26 · qwen3*

## Summary

Pricing plan.

## Attendees

- Linh

## Topics

- **Topic:** Pricing
  - **Key points:**
    - sheet
    - deadline

## Decisions

*Nothing found*

## Action items

- [ ] Send sheet — Owner: Linh · Due: Friday

## Open questions

*Nothing found*

## Marked moments

- Marker [00:55]
";
    assert_eq!(md, expected);
    // The citations are only left out of the text: the stored content keeps them for the editor.
    let r = sample_report(t);
    assert_eq!(r.content["action_items"][0]["at"], json!([65.0, 3725.0]));
    let txt = render::plain_text(&md);
    assert!(txt.starts_with("WEEKLY\n"));
    assert!(!txt.contains("**") && !txt.contains("## "));
}

/// "Include citation times": the same report with the times after the items (and `h:mm:ss` past an
/// hour); an edited report's own text is never touched.
#[test]
fn citation_times_are_printed_only_when_asked_for() {
    let t = find_template("minutes").unwrap();
    let r = sample_report(t);
    let with = render::markdown_with(t, &r, true);
    assert!(with.contains("Pricing plan. [00:05]"), "{with}");
    assert!(with.contains("- **Topic:** Pricing [00:10]"), "{with}");
    assert!(with.contains("Due: Friday [01:05] [1:02:05]"), "{with}");
    assert!(with.contains("- Marker [00:55]"), "{with}");
    let without = render::markdown_with(t, &r, false);
    assert_eq!(without, render::markdown(t, &r));
    assert_eq!(without, r.markdown_text());
    assert_eq!(with, r.markdown_text_with(true));
    assert!(
        without.contains("- Marker [00:55]"),
        "the marked moments keep their times"
    );
    assert!(!without.contains("[00:05]") && !without.contains("[1:02:05]"));
    let mut edited = sample_report(t);
    edited.markdown = Some("# My own words".into());
    assert_eq!(edited.markdown_text_with(true), "# My own words");
    assert_eq!(edited.markdown_text_with(false), "# My own words");
}

#[test]
fn ticked_tasks_render_as_checkboxes_in_markdown_and_text() {
    let t = find_template("minutes").unwrap();
    let mut r = sample_report(t);
    assert!(r.set_checked("action_items", 0, true));
    let md = render::markdown(t, &r);
    assert!(md.contains("- [x] Send sheet"), "{md}");
    // Only the task sections take boxes.
    assert!(
        md.contains("- Linh\n") && md.contains("- Marker [00:55]"),
        "{md}"
    );
    assert!(md.contains("- **Topic:** Pricing"), "{md}");
    let txt = render::plain_text(&md);
    assert!(txt.contains("[x] Send sheet"), "{txt}");
    r.set_checked("action_items", 0, false);
    let md = render::markdown(t, &r);
    assert!(md.contains("- [ ] Send sheet"), "{md}");
    assert!(render::plain_text(&md).contains("[ ] Send sheet"));
}

#[test]
fn interview_markdown_carries_the_notes_only_line() {
    let t = find_template("interview").unwrap();
    let mut r = sample_report(t);
    r.content = json!({});
    let md = render::markdown(t, &r);
    assert!(md.contains("> Notes only \u{2014} CaptureMann doesn't score candidates."));
}

#[test]
fn store_versions_make_undo_possible() {
    let t = find_template("minutes").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut r = sample_report(t);
    store::write(dir.path(), &r).unwrap();
    let e1 = store::entry_of(&r);
    r.v = 2;
    r.edited = true;
    r.markdown = Some("# My own text\n".into());
    store::write(dir.path(), &r).unwrap();
    let e2 = store::entry_of(&r);
    let live =
        |d: &std::path::Path| std::fs::read_to_string(store::live_md(d, "rpt_00000001")).unwrap();
    assert_eq!(live(dir.path()), "# My own text\n");
    // Undo: the index goes back to v1; sync restores the live files.
    store::sync_live(dir.path(), std::slice::from_ref(&e1));
    assert!(live(dir.path()).starts_with("# Weekly"));
    assert!(
        !store::read(dir.path(), std::slice::from_ref(&e1), "rpt_00000001")
            .unwrap()
            .edited
    );
    // Redo, then a delete (empty index) removes the live files but not the versions.
    store::sync_live(dir.path(), &[e2]);
    assert_eq!(live(dir.path()), "# My own text\n");
    store::sync_live(dir.path(), &[]);
    assert!(!store::live_json(dir.path(), "rpt_00000001").exists());
    assert!(store::version_path(dir.path(), "rpt_00000001", 1).exists());
    assert!(store::valid_id("rpt_0a1b2c3d") && !store::valid_id("../x"));
}

mod lang_tests;

#[test]
fn tasks_export_as_a_checklist_and_as_calendar_to_dos() {
    let tpl = find_template("meeting_minutes").expect("template");
    let mut r = sample_report(tpl);
    r.content["action_items"] = json!([
        {"task": "Send sheet, with prices; today", "owner": "Linh", "due": "2026-12-05", "at": [65.0, 3725.0]},
        {"task": "Call back", "owner": "", "due": "Friday", "at": []},
    ]);
    assert!(r.set_checked("action_items", 1, true));
    let md = render::tasks_markdown_with(tpl, &r, false);
    assert!(md.contains("- [ ] "), "{md}");
    assert!(md.contains("- [x] "), "{md}");
    assert!(md.contains("Send sheet"));
    assert!(!md.contains("Pricing"), "only the task sections: {md}");
    // With times the citations follow the item.
    assert!(render::tasks_markdown_with(tpl, &r, true).contains("[01:05]"));

    let ics = render::tasks_ics(tpl, &r, "20261201T100000Z", true);
    assert!(ics.starts_with("BEGIN:VCALENDAR\r\n") && ics.ends_with("END:VCALENDAR\r\n"));
    assert_eq!(ics.matches("BEGIN:VTODO").count(), 2);
    assert!(
        ics.contains("SUMMARY:Send sheet\\, with prices\\; today\r\n"),
        "{ics}"
    );
    assert!(ics.contains("DUE;VALUE=DATE:20261205\r\n"));
    assert_eq!(
        ics.matches("DUE;VALUE").count(),
        1,
        "'Friday' is not guessed into a date"
    );
    assert!(ics.contains("STATUS:NEEDS-ACTION") && ics.contains("STATUS:COMPLETED"));
    assert!(ics.contains(&format!("UID:{}-action_items-0@capturemann", r.id)));
    // Lines are at most 75 octets before the CRLF and continuation lines start with a space.
    for line in ics.split("\r\n") {
        assert!(line.len() <= 75, "{line}");
    }
    // The same input gives the same file (importing again updates the to-dos).
    assert_eq!(ics, render::tasks_ics(tpl, &r, "20261201T100000Z", true));
    // The cited moments are in the descriptions only when asked for, as in the checklist.
    assert!(ics.contains("[01:05]"), "{ics}");
    assert!(!render::tasks_ics(tpl, &r, "20261201T100000Z", false).contains("[01:05]"));
}

#[test]
fn a_long_task_text_is_folded_without_cutting_a_character() {
    let tpl = find_template("meeting_minutes").expect("template");
    let mut r = sample_report(tpl);
    r.content["action_items"] = json!([{"task": "Gửi bảng giá cho khách hàng và xác nhận lịch họp tuần sau với toàn bộ nhóm dự án", "owner": "Linh", "due": "", "at": []}]);
    let ics = render::tasks_ics(tpl, &r, "20261201T100000Z", true);
    for line in ics.split("\r\n") {
        assert!(line.len() <= 75, "{line}");
    }
    let unfolded = ics.replace("\r\n ", "");
    assert!(unfolded.contains("khách hàng và xác nhận lịch họp tuần sau với toàn bộ nhóm dự án"));
}

#[test]
fn a_report_with_no_tasks_exports_a_line_saying_so() {
    let tpl = find_template("meeting_minutes").expect("template");
    let mut r = sample_report(tpl);
    r.content["action_items"] = json!([]);
    let md = render::tasks_markdown_with(tpl, &r, false);
    assert!(!md.contains("- [ ]"));
    let ics = render::tasks_ics(tpl, &r, "20261201T100000Z", true);
    assert!(!ics.contains("BEGIN:VTODO"));
}

#[test]
fn tasks_export_as_all_day_events_for_calendar_apps() {
    let tpl = find_template("meeting_minutes").expect("template");
    let mut r = sample_report(tpl);
    r.content["action_items"] = json!([
        {"task": "Send sheet", "owner": "Linh", "due": "2026-12-05", "at": [65.0]},
        {"task": "Call back", "owner": "", "due": "Friday", "at": []},
        {"task": "Done already", "owner": "", "due": "", "at": []},
    ]);
    assert!(r.set_checked("action_items", 2, true));
    let ev = render::tasks_ics_events(tpl, &r, "20261203T090000Z", false);
    assert!(ev.starts_with("BEGIN:VCALENDAR\r\n") && ev.ends_with("END:VCALENDAR\r\n"));
    assert_eq!(ev.matches("BEGIN:VEVENT").count(), 3, "{ev}");
    assert!(
        !ev.contains("VTODO") && !ev.contains("STATUS:") && !ev.contains("DUE"),
        "{ev}"
    );
    // The due date is the day; a text date or none falls back to the export day.
    assert!(ev.contains("DTSTART;VALUE=DATE:20261205\r\n"), "{ev}");
    assert_eq!(
        ev.matches("DTSTART;VALUE=DATE:20261203\r\n").count(),
        2,
        "{ev}"
    );
    assert!(ev.contains("SUMMARY:\u{2713} Done already\r\n"), "{ev}");
    assert!(
        ev.contains("UID:rpt_00000001-action_items-0-event@capturemann\r\n"),
        "{ev}"
    );
    assert!(!ev.contains("[01:05]"), "{ev}");
    assert!(render::tasks_ics_events(tpl, &r, "20261203T090000Z", true).contains("[01:05]"));
}
