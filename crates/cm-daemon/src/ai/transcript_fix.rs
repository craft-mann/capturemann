//! Fixing words of a transcript and suggesting a title (AU-7, AU-8, 0.3.8): `fix_transcript_words`,
//! `replace_in_transcript` and `suggest_title`.
//!
//! The two edits work on the caption lines like `replace_in_captions` (the corrected text layer
//! that feeds SRT, VTT, TXT and burned-in captions; `transcript.json` and the audio are never
//! changed) with what that action lacks: one occurrence instead of all, chosen by its number or
//! its time, and the number of matches in the answer. One revision and one undo step, tagged
//! with the actor (`user` or `agent:<name>`), like every caption edit.
//! `suggest_title` reads the transcript, asks the built-in text model for a title and returns it;
//! it changes nothing (`rename_capture` applies it).

use cm_ai::caption::CaptionLine;
use cm_ai::doubtful::{aligned_in_text, line_text};
use cm_ai::textmatch;
use cm_ai::transcribe::Word;
use cm_core::MediaTime;

use super::translation::{commit_translation, load_translation, publish_revised};
use super::*;
use crate::text_model_ops::setup_error;

/// The longest title `suggest_title` returns, characters.
pub const MAX_TITLE_CHARS: usize = 80;
/// How much of the transcript is sent to the model, characters (a long recording is read from
/// its start; a title needs the topic, not every word).
const TITLE_SOURCE_CHARS: usize = 8000;
/// A word at `at` is found when it starts within this many seconds of it.
const AT_TOLERANCE_S: f64 = 2.0;

/// Which matches of a find a pass replaces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Which {
    /// Every match.
    All,
    /// The match with this number, counted from 1 over all lines in reading order.
    Nth(usize),
    /// The match of a word that starts at (or nearest to) this time.
    At(MediaTime),
}

/// What a pass over the lines found and changed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pass {
    /// Matches of the find in all the lines.
    pub matches: usize,
    /// Matches replaced.
    pub replaced: usize,
    pub touched: Vec<bool>,
}

/// Replaces matches of `find` in `lines` as `which` says. Matching is the editor's: NFC,
/// Vietnamese diacritics exact, a match may span the row break. `words` (the transcript's words
/// with their times) are only needed for [`Which::At`]; without them the match in the line that
/// holds the time is the one.
pub fn replace_pass(
    lines: &mut [CaptionLine],
    words: &[Word],
    find: &str,
    with: &str,
    match_case: bool,
    whole_word: bool,
    which: Which,
) -> Pass {
    let counts: Vec<usize> = lines
        .iter()
        .map(|l| textmatch::count_in_line(&l.text, find, match_case, whole_word))
        .collect();
    let matches: usize = counts.iter().sum();
    let mut pass = Pass {
        matches,
        replaced: 0,
        touched: vec![false; lines.len()],
    };
    // The (line, number in the line) of the matches to replace.
    let picked: Vec<(usize, usize)> = match which {
        Which::All => counts
            .iter()
            .enumerate()
            .flat_map(|(i, n)| (0..*n).map(move |k| (i, k)))
            .collect(),
        Which::Nth(n) => {
            let mut left = n.saturating_sub(1);
            let mut found = None;
            for (i, c) in counts.iter().enumerate() {
                if left < *c {
                    found = Some((i, left));
                    break;
                }
                left -= c;
            }
            found.into_iter().collect()
        }
        Which::At(t) => at_time(lines, &counts, words, find, match_case, whole_word, t)
            .into_iter()
            .collect(),
    };
    // Lines are rewritten once each, from the last match to the first so the numbers hold.
    for i in 0..lines.len() {
        let mut ks: Vec<usize> = picked
            .iter()
            .filter(|(l, _)| *l == i)
            .map(|(_, k)| *k)
            .collect();
        if ks.is_empty() {
            continue;
        }
        if ks.len() == counts[i] {
            if let Some((text, n)) =
                textmatch::replace_in_line(&lines[i].text, find, with, match_case, whole_word)
            {
                lines[i].text = text;
                pass.replaced += n;
                pass.touched[i] = true;
            }
            continue;
        }
        ks.sort_unstable_by(|a, b| b.cmp(a));
        for k in ks {
            if let Some(text) = textmatch::replace_nth_in_line(
                &lines[i].text,
                find,
                with,
                match_case,
                whole_word,
                k,
            ) {
                lines[i].text = text;
                pass.replaced += 1;
                pass.touched[i] = true;
            }
        }
    }
    pass
}

/// The (line, number in the line) of the match whose word starts nearest to `t`.
fn at_time(
    lines: &[CaptionLine],
    counts: &[usize],
    words: &[Word],
    find: &str,
    match_case: bool,
    whole_word: bool,
    t: MediaTime,
) -> Option<(usize, usize)> {
    let secs_of = |m: MediaTime| m.ticks() as f64 / cm_core::TICKS_PER_SECOND as f64;
    let mut best: Option<(f64, usize, usize)> = None;
    for (i, l) in lines.iter().enumerate() {
        if counts[i] == 0 {
            continue;
        }
        let text = textmatch::nfc(&textmatch::plain(&l.text));
        let ranges = textmatch::matches_in_opts(&text, find, match_case, whole_word);
        let aligned = aligned_in_text(&line_text(l), l.start, l.end, words);
        for (k, r) in ranges.iter().enumerate() {
            // The word under this match; a line the words cannot be placed in is judged by its
            // own start.
            let start = aligned
                .iter()
                .find(|s| s.range.start <= r.start && r.start < s.range.end.max(s.range.start + 1))
                .map(|s| s.start)
                .unwrap_or(l.start);
            let d = (secs_of(start) - secs_of(t)).abs();
            let inside = t >= l.start && t <= l.end;
            if (d <= AT_TOLERANCE_S || inside) && best.is_none_or(|(bd, _, _)| d < bd) {
                best = Some((d, i, k));
            }
        }
    }
    best.map(|(_, i, k)| (i, k))
}

/// The three arguments both edits share, after checking.
#[derive(Debug, Clone)]
pub struct FixSpec {
    pub find: String,
    pub with: String,
    pub match_case: bool,
    pub whole_word: bool,
    pub which: Which,
    /// The action name of the answer and the history.
    pub tool: &'static str,
}

impl Inner {
    /// `fix_transcript_words` and `replace_in_transcript`: one pass over the caption lines of the
    /// recording (or of a translation) as one revision and one undo step. Nothing is written when
    /// nothing matched.
    pub(super) async fn edit_transcript_words(
        &self,
        actor: &Actor,
        capture_id: String,
        language: Option<String>,
        spec: FixSpec,
    ) -> Result<Value, DaemonError> {
        let _serial = self.capture_locks.lock(&capture_id).await;
        let (library, this, now, by, captions, events) = (
            self.library.clone(),
            self.library_view(),
            self.clock.now(),
            actor.clone(),
            self.ai.captions.clone(),
            self.events.clone(),
        );
        let id = capture_id.clone();
        let out = blocking(move || {
            let mut lib = lock_library(&library);
            let rec = lib.get(&id)?;
            if !rec.kind.is_recording() {
                return Err(CmError::invalid_input(format!(
                    "`{id}` is a screenshot; captions belong to recordings"
                )));
            }
            let dir = lib.bundle_path(&rec);
            this.ensure_idle(&rec, &dir, "caption")?;
            let translation = match &language {
                Some(l) => Some(load_translation(&dir, &id, l)?),
                None => None,
            };
            let transcript: Option<Transcript> = std::fs::read_to_string(dir.join(TRANSCRIPT_FILE))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok());
            let mut lines: Vec<CaptionLine> = match &translation {
                Some(t) => t.captions(),
                None => {
                    let manifest = cm_library::read_manifest(&dir)?;
                    match cm_library::rec_edit::captions_of(&manifest) {
                        Some(v) => serde_json::from_value(v.clone())
                            .map_err(|e| CmError::internal(format!("stored captions: {e}")))?,
                        None => {
                            let t = transcript.as_ref().ok_or_else(|| {
                                super::no_transcript_error(
                                    &dir,
                                    &id,
                                    format!("`{id}` has no captions yet; run `transcribe` first"),
                                )
                            })?;
                            captions.lines(t)?
                        }
                    }
                }
            };
            // The words carry the times of the original language only.
            let words: &[Word] = match (&translation, &transcript) {
                (None, Some(t)) => &t.words,
                _ => &[],
            };
            let mut pass = replace_pass(
                &mut lines,
                words,
                &spec.find,
                &spec.with,
                spec.match_case,
                spec.whole_word,
                spec.which,
            );
            let base = json!({"capture_id": id, "matches": pass.matches});
            let with_language = |mut v: Value| {
                if let (Some(l), Some(o)) = (&language, v.as_object_mut()) {
                    o.insert("language".into(), json!(l));
                }
                v
            };
            if pass.replaced == 0 {
                let mut v = base;
                let o = v.as_object_mut().expect("object");
                o.insert("replacements".into(), json!(0));
                o.insert("lines_touched".into(), json!(0));
                o.insert("revision".into(), Value::Null);
                o.insert("changed".into(), json!(false));
                return Ok(with_language(v));
            }
            // A corrected word can be longer than the one it replaces. A line of the transcript that
            // then passes the row rules is dealt out over two or more lines (same words, same order,
            // its time shared by characters) instead of refusing the fix. A translation's lines
            // pair up with the original's, so there the limits of `set_captions` still apply.
            let mut lines_changed: Option<usize> = None;
            if translation.is_none() {
                let mut out: Vec<CaptionLine> = Vec::with_capacity(lines.len());
                let mut touched: Vec<bool> = Vec::with_capacity(lines.len());
                // `lines_touched` counts the lines the user would call changed, so only the first
                // piece of a split line is marked (the others are the same line, dealt out).
                let mut changed_lines = 0usize;
                for (i, l) in lines.into_iter().enumerate() {
                    if pass.touched[i] && !textmatch::rows_ok(&l.text) {
                        for (k, piece) in cm_ai::caption::split_to_fit_timed(&l, words)
                            .into_iter()
                            .enumerate()
                        {
                            out.push(piece);
                            touched.push(true);
                            changed_lines += usize::from(k == 0);
                        }
                    } else {
                        changed_lines += usize::from(pass.touched[i]);
                        out.push(l);
                        touched.push(pass.touched[i]);
                    }
                }
                lines = out;
                pass.touched = touched;
                lines_changed = Some(changed_lines);
            }
            // The same limits as `set_captions`: a replacement may not make a line too long.
            if let Some((i, _)) = lines
                .iter()
                .enumerate()
                .find(|(i, l)| pass.touched[*i] && !textmatch::rows_ok(&l.text))
            {
                return Err(CmError::invalid_input(format!(
                    "the replacement would make caption line {} longer than {MAX_CAPTION_ROWS} rows of {MAX_CAPTION_ROW_CHARS} characters; nothing was changed",
                    i + 1
                )));
            }
            let edit = match &translation {
                Some(old) => {
                    let new = cm_ai::translate::with_edited_lines(old, &lines, &[]);
                    let out = commit_translation(&mut lib, &dir, old, &new, spec.tool, by, now)?;
                    publish_revised(&events, &id, &out);
                    out
                }
                None => {
                    let json_lines = serde_json::to_value(&lines)
                        .map_err(|e| CmError::internal(format!("captions: {e}")))?;
                    let out = cm_library::rec_edit::apply_captions(&dir, json_lines, by, now)?;
                    lib.index_dir(&dir)?;
                    out
                }
            };
            let mut v = base;
            let o = v.as_object_mut().expect("object");
            o.insert("replacements".into(), json!(pass.replaced));
            o.insert(
                "lines_touched".into(),
                json!(lines_changed.unwrap_or_else(|| pass.touched.iter().filter(|t| **t).count())),
            );
            o.insert("revision".into(), json!(edit.revision.rev));
            o.insert("action".into(), json!(edit.revision.action));
            o.insert("by".into(), json!(edit.revision.by));
            o.insert("changed".into(), json!(true));
            o.insert("can_undo".into(), json!(edit.can_undo));
            o.insert("can_redo".into(), json!(edit.can_redo));
            Ok(with_language(v))
        })
        .await?;
        if out["changed"] == json!(true) && out.get("language").is_none() {
            self.events.publish(
                events::CAPTURE_REVISED,
                json!({ "capture_id": capture_id, "revision": out["revision"],
                        "action": out["action"], "by": out["by"] }),
            );
        }
        Ok(out)
    }

    /// `cut_transcript_words` (AU-9): cuts the words that start from `from` to `to` out of the
    /// recording as one `cut_segments` revision (one undo step). The answer carries the edit list
    /// and the undo flags like `cut_segments`, also when nothing changed (the words were cut
    /// already).
    pub(super) async fn cut_transcript_words(
        &self,
        actor: &Actor,
        capture_id: String,
        from: MediaTime,
        to: MediaTime,
    ) -> Result<Value, DaemonError> {
        let _serial = self.capture_locks.lock(&capture_id).await;
        let (library, this, now, by) = (
            self.library.clone(),
            self.library_view(),
            self.clock.now(),
            actor.clone(),
        );
        let id = capture_id.clone();
        let out = blocking(move || {
            let mut lib = lock_library(&library);
            let rec = lib.get(&id)?;
            if !rec.kind.is_recording() {
                return Err(CmError::invalid_input(format!(
                    "`{id}` is a screenshot; only recordings have words to cut"
                )));
            }
            let dir = lib.bundle_path(&rec);
            this.ensure_idle(&rec, &dir, "edit")?;
            let transcript: Transcript = std::fs::read_to_string(dir.join(TRANSCRIPT_FILE))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .ok_or_else(|| {
                    super::no_transcript_error(
                        &dir,
                        &id,
                        format!("`{id}` has no transcript yet; run `transcribe` first"),
                    )
                })?;
            let manifest = cm_library::read_manifest(&dir)?;
            let end = cm_library::rec_edit::session_end(&manifest);
            let cut = cm_ai::word_cut::word_cut_span(&transcript.words, from, to, end).ok_or_else(
                || {
                    CmError::invalid_input(format!(
                        "no word of `{id}` starts between {:.2} s and {:.2} s",
                        from.as_secs_f64(),
                        to.as_secs_f64()
                    ))
                },
            )?;
            let before = cm_library::rec_edit::load_edits(&manifest);
            let range = json!([cut.span.from.ticks(), cut.span.to.ticks()]);
            let removed_s = (cut.span.to - cut.span.from).as_secs_f64();
            // Cut already (the whole span is inside a cut): nothing to write.
            let already = before
                .cut(&[cut.span])
                .map(|l| l == before)
                .unwrap_or(false);
            if already {
                let (can_undo, can_redo) = cm_library::rec_edit::history_flags(&manifest);
                return Ok(json!({
                    "capture_id": id, "words": cut.words, "removed_s": removed_s,
                    "range": range, "changed": false, "revision": Value::Null,
                    "by": Value::Null, "edits": before.to_json(),
                    "can_undo": can_undo, "can_redo": can_redo,
                }));
            }
            let span = cut.span;
            let out = cm_library::rec_edit::apply_edit(&dir, "cut_segments", by, now, |l, _| {
                l.cut(&[span])
            })?;
            lib.index_dir(&dir)?;
            Ok(json!({
                "capture_id": id, "words": cut.words, "removed_s": removed_s,
                "range": range, "changed": true, "revision": out.revision.rev,
                "action": out.revision.action, "by": out.revision.by,
                "duration": out.duration.ticks(), "duration_s": out.duration.as_secs_f64(),
                "edits": out.edits.to_json(),
                "can_undo": out.can_undo, "can_redo": out.can_redo,
            }))
        })
        .await?;
        if out["changed"] == json!(true) {
            self.events.publish(
                events::CAPTURE_REVISED,
                json!({ "capture_id": capture_id, "revision": out["revision"],
                        "action": out["action"], "by": out["by"] }),
            );
        }
        Ok(out)
    }

    /// `suggest_title`: a title for the recording from its transcript, made by the built-in text
    /// model on this computer. Changes nothing. Provider `none` (or a model that is not
    /// downloaded) answers `invalid_input` with `data.reason = "no_text_model"`; a recording with
    /// no transcript answers `not_found`.
    pub(super) async fn suggest_title(
        &self,
        capture_id: String,
        language: Option<String>,
    ) -> Result<Value, DaemonError> {
        let (library, id, captions) = (
            self.library.clone(),
            capture_id.clone(),
            self.ai.captions.clone(),
        );
        let (lines, own_language, current) = blocking(move || {
            let (dir, manifest) = recording_bundle(&library, &id)?;
            let transcript: Option<Transcript> = std::fs::read_to_string(dir.join(TRANSCRIPT_FILE))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok());
            let lines: Vec<CaptionLine> = match cm_library::rec_edit::captions_of(&manifest) {
                Some(v) => serde_json::from_value(v.clone())
                    .map_err(|e| CmError::internal(format!("stored captions: {e}")))?,
                None => {
                    let t = transcript.as_ref().ok_or_else(|| {
                        super::no_transcript_error(
                            &dir,
                            &id,
                            format!("`{id}` has no transcript to suggest a title from; run `transcribe` first"),
                        )
                    })?;
                    captions.lines(t)?
                }
            };
            let current = lock_library(&library).get(&id)?.title;
            Ok((lines, transcript.map(|t| t.language), current))
        })
        .await?;
        let text = title_source(&lines);
        if text.is_empty() {
            return Err(CmError::invalid_input(format!(
                "`{capture_id}` has no words to suggest a title from"
            ))
            .into());
        }
        let config = self.text_model_config()?;
        if config.provider == cm_ai::text_model::Provider::None {
            return Err(setup_error(TextModelError::no_text_model()));
        }
        self.check_text_model(&config)?;
        let model = self.text_model_client(&config)?;
        let language = language.or(own_language).filter(|l| !l.is_empty());
        let req = title_request(&text, language.as_deref());
        let reply = tokio::task::spawn_blocking(move || model.complete_json(&req))
            .await
            .map_err(|e| CmError::internal(format!("title worker failed: {e}")))?
            .map_err(|e| e.into_cm_error("suggest_title"))?;
        let title = clean_title(reply.value["title"].as_str().unwrap_or_default());
        if title.is_empty() {
            return Err(CmError::job_failed(
                "suggest_title",
                "The text model gave no title; try again",
            )
            .into());
        }
        Ok(json!({
            "capture_id": capture_id,
            "title": title,
            "current_title": current,
            "model": config.model,
            "applied": false,
        }))
    }
}

/// The start of the transcript as plain text for the model.
fn title_source(lines: &[CaptionLine]) -> String {
    let mut out = String::new();
    for l in lines {
        let t = textmatch::plain(&l.text);
        if t.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&t);
        if out.chars().count() >= TITLE_SOURCE_CHARS {
            break;
        }
    }
    out.chars().take(TITLE_SOURCE_CHARS).collect()
}

/// The request: a short title in the language of the text, no quotes, no trailing full stop.
fn title_request(text: &str, language: Option<&str>) -> cm_ai::text_model::JsonRequest {
    let language = language
        .map(|l| format!("Write the title in the language with the code `{l}`. "))
        .unwrap_or_else(|| "Write the title in the language of the text. ".to_owned());
    let prompt = format!(
        "Suggest one short title for a recording from the start of its transcript below. \
         {language}At most {MAX_TITLE_CHARS} characters, plain words, no quotation marks, no \
         full stop at the end. Name the subject, not the speakers. Answer as JSON.\n\n\
         Transcript:\n{text}"
    );
    let mut req = cm_ai::text_model::JsonRequest::new(
        prompt,
        json!({
            "type": "object",
            "properties": {
                "title": { "type": "string", "minLength": 1, "maxLength": MAX_TITLE_CHARS }
            },
            "required": ["title"],
            "additionalProperties": false,
        }),
    );
    req.schema_name = "title".to_owned();
    req.max_tokens = 120;
    req
}

/// One line, no wrapping quotes, no final full stop, at most [`MAX_TITLE_CHARS`] characters.
pub fn clean_title(raw: &str) -> String {
    let one: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = one
        .trim_matches(|c: char| {
            matches!(
                c,
                '"' | '\'' | '\u{201C}' | '\u{201D}' | '\u{2018}' | '\u{2019}'
            )
        })
        .trim_end_matches('.')
        .trim();
    trimmed.chars().take(MAX_TITLE_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cm_ai::transcribe::media_secs;

    fn line(s: f64, e: f64, t: &str) -> CaptionLine {
        CaptionLine {
            start: media_secs(s),
            end: media_secs(e),
            text: t.into(),
        }
    }

    fn word(t: &str, s: f64, e: f64, c: f32) -> Word {
        Word {
            text: t.into(),
            start: media_secs(s),
            end: media_secs(e),
            confidence: c,
        }
    }

    fn lines() -> Vec<CaptionLine> {
        vec![
            line(0.0, 4.0, "This is cloud Bemeto, whatever it is."),
            line(5.0, 9.0, "Bemeto again and bemeto once more."),
        ]
    }

    #[test]
    fn all_matches_of_a_word_are_replaced_and_counted() {
        let mut l = lines();
        let p = replace_pass(&mut l, &[], "bemeto", "Altus", false, true, Which::All);
        assert_eq!((p.matches, p.replaced), (3, 3));
        assert_eq!(p.touched, [true, true]);
        assert_eq!(l[0].text, "This is cloud Altus, whatever it is.");
        assert_eq!(l[1].text, "Altus again and Altus once more.");
    }

    #[test]
    fn one_match_by_its_number_leaves_the_others() {
        let mut l = lines();
        let p = replace_pass(&mut l, &[], "bemeto", "Altus", false, true, Which::Nth(3));
        assert_eq!((p.matches, p.replaced), (3, 1));
        assert_eq!(l[0].text, "This is cloud Bemeto, whatever it is.");
        assert_eq!(l[1].text, "Bemeto again and Altus once more.");
        let mut l = lines();
        let p = replace_pass(&mut l, &[], "bemeto", "x", false, true, Which::Nth(4));
        assert_eq!((p.matches, p.replaced), (3, 0));
        assert_eq!(l, lines());
    }

    #[test]
    fn one_match_by_the_time_of_its_word() {
        let words = vec![
            word("This", 0.0, 0.2, 0.9),
            word("is", 0.2, 0.4, 0.9),
            word("cloud", 0.4, 0.8, 0.9),
            word("Bemeto,", 0.8, 1.4, 0.3),
            word("whatever", 1.4, 1.8, 0.9),
            word("it", 1.8, 1.9, 0.9),
            word("is.", 1.9, 2.2, 0.9),
            word("Bemeto", 5.0, 5.5, 0.4),
            word("again", 5.5, 5.9, 0.9),
            word("and", 5.9, 6.1, 0.9),
            word("bemeto", 6.1, 6.6, 0.3),
            word("once", 6.6, 6.9, 0.9),
            word("more.", 6.9, 7.3, 0.9),
        ];
        let mut l = lines();
        let p = replace_pass(
            &mut l,
            &words,
            "bemeto",
            "Altus",
            false,
            true,
            Which::At(media_secs(6.1)),
        );
        assert_eq!((p.matches, p.replaced), (3, 1));
        assert_eq!(l[0].text, "This is cloud Bemeto, whatever it is.");
        assert_eq!(l[1].text, "Bemeto again and Altus once more.");
        // A time far from every match changes nothing.
        let mut l = lines();
        let p = replace_pass(
            &mut l,
            &words,
            "bemeto",
            "x",
            false,
            true,
            Which::At(media_secs(60.0)),
        );
        assert_eq!(p.replaced, 0);
    }

    #[test]
    fn a_time_without_words_picks_the_match_of_its_line() {
        let mut l = lines();
        let p = replace_pass(
            &mut l,
            &[],
            "bemeto",
            "Altus",
            false,
            true,
            Which::At(media_secs(1.0)),
        );
        assert_eq!(p.replaced, 1);
        assert_eq!(l[0].text, "This is cloud Altus, whatever it is.");
    }

    #[test]
    fn a_title_is_one_short_line_without_quotes() {
        assert_eq!(
            clean_title("  \u{201C}Altus Cloud\npricing and SLA.\u{201D} "),
            "Altus Cloud pricing and SLA"
        );
        assert_eq!(
            clean_title("x".repeat(200).as_str()).chars().count(),
            MAX_TITLE_CHARS
        );
        assert_eq!(clean_title("  "), "");
    }

    #[test]
    fn the_title_request_asks_for_the_language_of_the_text() {
        let r = title_request("hello there", Some("vi"));
        assert!(r.messages[0].content.contains("`vi`"));
        assert!(r.messages[0].content.contains("hello there"));
        let r = title_request("hello", None);
        assert!(r.messages[0].content.contains("language of the text"));
    }
}
