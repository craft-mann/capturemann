//! The Markdown and plain text of a report (AI-9). By default the text carries no citation times:
//! an item can cite a dozen moments and a run of `[mm:ss]` after every item made the exports noisy
//! (seen on a long meeting, Oct 28, 2026). The exports and Copy add them when the reader ticks
//! "Include citation times" (`include_times`, `[mm:ss]`, `[h:mm:ss]` past an hour). The stored JSON
//! always keeps the exact seconds, and the report view in the editor shows them as chips that
//! seek. The section made from the markers prints its times either way: the time is what the
//! item says.

use serde_json::Value;

use super::labels::Words;
use super::store::Report;
use super::{find_template, FieldKind, Layout, Person, Section, Source, Template};

/// `mm:ss`, or `h:mm:ss` from an hour on.
pub fn stamp(seconds: f64) -> String {
    let s = seconds.max(0.0).floor() as u64;
    let (h, m, sec) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m:02}:{sec:02}")
    }
}

fn cites(item: &Value) -> String {
    item.get("at")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_f64)
                .map(|t| format!(" [{}]", stamp(t)))
                .collect::<String>()
        })
        .unwrap_or_default()
}

fn text_of(item: &Value, id: &str) -> String {
    item.get(id)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .replace('\n', " ")
}

fn list_of(item: &Value, id: &str) -> Vec<String> {
    item.get(id)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// One field of an item as text (a list joins with `; `).
fn field_text(item: &Value, f: &super::Field, words: &Words) -> String {
    match f.kind {
        FieldKind::Text if f.person == Some(Person::Owner) => words.owner(&text_of(item, &f.id)),
        FieldKind::Text => text_of(item, &f.id),
        FieldKind::List => list_of(item, &f.id).join("; "),
    }
}

fn render_item(
    section: &Section,
    item: &Value,
    tick: Option<bool>,
    include_times: bool,
    words: &Words,
    out: &mut String,
) {
    // Times print when asked for, and always in the marked moments, where they are the content.
    let cites = |item: &Value| {
        if include_times || section.source == Source::Markers {
            cites(item)
        } else {
            String::new()
        }
    };
    // A task item of a section that takes ticks starts with its box.
    let bullet = match tick {
        Some(true) => "- [x] ",
        Some(false) => "- [ ] ",
        None => "- ",
    };
    let Some(first) = section.fields.first() else {
        return;
    };
    let head = field_text(item, first, words);
    let rest: Vec<&super::Field> = section.fields.iter().skip(1).collect();
    // A section with one field and a few items reads as paragraphs (the summary).
    if rest.is_empty() && section.max_items > 0 && section.max_items <= 3 {
        out.push_str(&format!("{head}{}\n\n", cites(item)));
        return;
    }
    match section.layout {
        Layout::Inline => {
            let parts: Vec<String> = rest
                .iter()
                .filter_map(|f| {
                    let v = field_text(item, f, words);
                    (!v.is_empty()).then(|| format!("{}: {v}", words.field_label(&f.label)))
                })
                .collect();
            let tail = if parts.is_empty() {
                String::new()
            } else {
                format!(" \u{2014} {}", parts.join(" \u{b7} "))
            };
            out.push_str(&format!("{bullet}{head}{tail}{}\n", cites(item)));
        }
        Layout::Block => {
            let head = if first.kind == FieldKind::List {
                list_of(item, &first.id).join("; ")
            } else {
                head
            };
            out.push_str(&format!(
                "{bullet}**{}:** {head}{}\n",
                words.field_label(&first.label),
                cites(item)
            ));
            for f in rest {
                match f.kind {
                    FieldKind::Text => {
                        let v = field_text(item, f, words);
                        if !v.is_empty() {
                            out.push_str(&format!(
                                "  - **{}:** {v}\n",
                                words.field_label(&f.label)
                            ));
                        }
                    }
                    FieldKind::List => {
                        let l = list_of(item, &f.id);
                        if !l.is_empty() {
                            out.push_str(&format!("  - **{}:**\n", words.field_label(&f.label)));
                            for x in l {
                                out.push_str(&format!("    - {x}\n"));
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The Markdown of the stored content, without citation times.
pub fn markdown(template: &Template, report: &Report) -> String {
    markdown_with(template, report, false)
}

/// The Markdown of the stored content. Items of the task sections print as `- [ ]` / `- [x]`
/// (from [`Report::checked`]); citation times follow each item when `include_times`. The edited
/// text of a report the user changed is [`Report::markdown`], not this.
pub fn markdown_with(template: &Template, report: &Report, include_times: bool) -> String {
    let words = Words::for_code(&report.language);
    let title = report
        .context
        .title
        .clone()
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| words.template_name(&template.id, &template.name));
    let day = report.created.split('T').next().unwrap_or(&report.created);
    let mut out = format!("# {title}\n\n");
    let model = if report.model.is_empty() {
        String::new()
    } else {
        format!(" \u{b7} {}", report.model)
    };
    out.push_str(&format!(
        "*{} \u{b7} {day}{model}*\n\n",
        words.template_name(&template.id, &template.name)
    ));
    if let Some(n) = &template.notes_only {
        out.push_str(&format!("> {n}\n\n"));
    }
    for section in &template.sections {
        out.push_str(&format!("## {}\n\n", words.section_title(section)));
        let items = report
            .content
            .get(&section.id)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        if items.is_empty() {
            out.push_str(&format!("*{}*\n\n", words.nothing_found()));
            continue;
        }
        let ticks = super::is_checkable(&section.id);
        for (i, item) in items.iter().enumerate() {
            let tick = ticks.then(|| report.is_checked(&section.id, i));
            render_item(section, item, tick, include_times, &words, &mut out);
        }
        if !out.ends_with("\n\n") {
            out.push('\n');
        }
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

/// Only the task sections of a report as a checklist (0.3.9, "action items out"): a title line and
/// then `- [ ]` / `- [x]` items with the owner and due text, in the report's language. A report
/// with no tasks answers a line saying so. Citation times follow each item when `include_times`.
pub fn tasks_markdown_with(template: &Template, report: &Report, include_times: bool) -> String {
    let words = Words::for_code(&report.language);
    let title = report
        .context
        .title
        .clone()
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| words.template_name(&template.id, &template.name));
    let mut out = format!("# {title}\n\n");
    let mut any = false;
    for section in template
        .sections
        .iter()
        .filter(|s| super::is_checkable(&s.id))
    {
        let items = report
            .content
            .get(&section.id)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        if items.is_empty() {
            continue;
        }
        any = true;
        out.push_str(&format!("## {}\n\n", words.section_title(section)));
        for (i, item) in items.iter().enumerate() {
            let tick = Some(report.is_checked(&section.id, i));
            render_item(section, item, tick, include_times, &words, &mut out);
        }
        if !out.ends_with("\n\n") {
            out.push('\n');
        }
    }
    if !any {
        out.push_str(&format!("*{}*\n", words.nothing_found()));
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

/// Escapes a text value of iCalendar (RFC 5545 section 3.3.11).
fn ics_text(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace("\r\n", "\\n")
        .replace('\n', "\\n")
}

/// One content line folded at 75 octets with a space continuation, ending in CRLF (RFC 5545
/// section 3.1). Never cuts inside a UTF-8 character.
fn ics_line(line: &str, out: &mut String) {
    let mut count = 0usize;
    for c in line.chars() {
        let n = c.len_utf8();
        if count + n > 75 {
            out.push_str("\r\n ");
            count = 1;
        }
        out.push(c);
        count += n;
    }
    out.push_str("\r\n");
}

/// A due text that is a calendar date (`YYYY-MM-DD`) as `YYYYMMDD`; other texts ("Friday") are
/// not guessed at and stay in the description.
fn ics_due_date(due: &str) -> Option<String> {
    let b = due.trim().as_bytes();
    let ok = b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
    ok.then(|| due.trim().replace('-', ""))
}

/// The task items of a report as an iCalendar file: one `VTODO` per item with its text as
/// `SUMMARY`, the other fields and the moment in the recording in `DESCRIPTION`, `STATUS`
/// `COMPLETED` or `NEEDS-ACTION` from the ticks, and a `DUE` date only when the due text is
/// `YYYY-MM-DD`. `dtstamp` is the `DTSTAMP` (`YYYYMMDDTHHMMSSZ`); the `UID` of an item is stable
/// (report id, section, index), so importing the file again updates the same to-dos.
pub fn tasks_ics(
    template: &Template,
    report: &Report,
    dtstamp: &str,
    include_times: bool,
) -> String {
    tasks_calendar(template, report, dtstamp, include_times, false)
}

/// The same task items as all-day **events** (`VEVENT`) of a calendar file, for the apps that
/// take no to-dos (Apple Calendar rejects a file with only `VTODO`, Google Calendar ignores
/// them): on the due date when it is `YYYY-MM-DD`, else on the day of `dtstamp`; a finished item
/// starts with a check mark. Same `UID`s as [`tasks_ics`] with `-event` after the index.
pub fn tasks_ics_events(
    template: &Template,
    report: &Report,
    dtstamp: &str,
    include_times: bool,
) -> String {
    tasks_calendar(template, report, dtstamp, include_times, true)
}

fn tasks_calendar(
    template: &Template,
    report: &Report,
    dtstamp: &str,
    include_times: bool,
    events: bool,
) -> String {
    let words = Words::for_code(&report.language);
    let mut out = String::new();
    ics_line("BEGIN:VCALENDAR", &mut out);
    ics_line("VERSION:2.0", &mut out);
    ics_line("PRODID:-//CaptureMann//Report tasks//EN", &mut out);
    for section in template
        .sections
        .iter()
        .filter(|s| super::is_checkable(&s.id))
    {
        let items = report
            .content
            .get(&section.id)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        let Some(first) = section.fields.first() else {
            continue;
        };
        for (i, item) in items.iter().enumerate() {
            let summary = field_text(item, first, &words);
            if summary.is_empty() {
                continue;
            }
            let mut due_date = None;
            let mut lines: Vec<String> = Vec::new();
            for f in section.fields.iter().skip(1) {
                let v = field_text(item, f, &words);
                if v.is_empty() {
                    continue;
                }
                if f.id == "due" {
                    due_date = ics_due_date(&v);
                }
                lines.push(format!("{}: {v}", words.field_label(&f.label)));
            }
            let at = item.get("at").and_then(Value::as_array);
            if let Some(at) = at.filter(|_| include_times) {
                let times: Vec<String> = at
                    .iter()
                    .filter_map(Value::as_f64)
                    .map(|t| format!("[{}]", stamp(t)))
                    .collect();
                if !times.is_empty() {
                    lines.push(times.join(" "));
                }
            }
            let done = report.is_checked(&section.id, i);
            let kind = if events { "VEVENT" } else { "VTODO" };
            ics_line(&format!("BEGIN:{kind}"), &mut out);
            ics_line(
                &format!(
                    "UID:{}-{}-{i}{}@capturemann",
                    report.id,
                    section.id,
                    if events { "-event" } else { "" }
                ),
                &mut out,
            );
            ics_line(&format!("DTSTAMP:{dtstamp}"), &mut out);
            let summary = if events && done {
                format!("\u{2713} {summary}")
            } else {
                summary
            };
            ics_line(&format!("SUMMARY:{}", ics_text(&summary)), &mut out);
            if !lines.is_empty() {
                ics_line(
                    &format!("DESCRIPTION:{}", ics_text(&lines.join("\n"))),
                    &mut out,
                );
            }
            if events {
                let day = due_date.unwrap_or_else(|| dtstamp.chars().take(8).collect());
                ics_line(&format!("DTSTART;VALUE=DATE:{day}"), &mut out);
            } else {
                if let Some(d) = due_date {
                    ics_line(&format!("DUE;VALUE=DATE:{d}"), &mut out);
                }
                ics_line(
                    if done {
                        "STATUS:COMPLETED"
                    } else {
                        "STATUS:NEEDS-ACTION"
                    },
                    &mut out,
                );
            }
            ics_line(&format!("END:{kind}"), &mut out);
        }
    }
    ics_line("END:VCALENDAR", &mut out);
    out
}

/// The Markdown of any report: the edited text, else the rendering of its content (without
/// citation times).
pub fn report_markdown(report: &Report) -> String {
    report_markdown_with(report, false)
}

/// [`report_markdown`], with the citation times of the rendering when `include_times`. The edited
/// text is the user's own words and is returned as it is.
pub fn report_markdown_with(report: &Report, include_times: bool) -> String {
    if let Some(m) = &report.markdown {
        return m.clone();
    }
    match find_template(&report.template) {
        Some(t) => markdown_with(t, report, include_times),
        None => format!("# {}\n", report.template_name),
    }
}

/// Plain text from Markdown: headings in capitals, no emphasis marks or quote marker.
pub fn plain_text(md: &str) -> String {
    let mut out = String::new();
    for line in md.lines() {
        let t = line.trim_end();
        let t = if let Some(h) = t.strip_prefix("## ") {
            h.to_uppercase()
        } else if let Some(h) = t.strip_prefix("# ") {
            h.to_uppercase()
        } else if let Some(q) = t.strip_prefix("> ") {
            q.to_owned()
        } else {
            t.to_owned()
        };
        let t = t.replace("**", "");
        let t = if t.starts_with('*') && t.ends_with('*') && t.len() > 1 {
            t[1..t.len() - 1].to_owned()
        } else {
            t
        };
        out.push_str(&t);
        out.push('\n');
    }
    out
}
