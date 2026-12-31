//! The live transcript panel of the audio HUD (VOC-3, boards L1 and L2), display-free: what the
//! answer of `get_live_transcript` becomes on screen, and where the panel goes.
//!
//! The bar gets a **Live** button while the user's setting makes this recording one with a live
//! transcript (also when it cannot be read: the panel says why). The panel is closed until the
//! button is pressed, and opens by itself once when the computer is on battery, so the offer to
//! wait is there before the first line.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::geometry::Rect;

/// The Live button in the bar: icon, "Live" and the dot.
pub const LIVE_BUTTON_W: f64 = 100.0;
/// The panel: a header, three lines and a footer, and the gap to the bar. Fixed, so the window
/// does not jump as lines arrive.
pub const PANEL_H: f64 = 214.0;
pub const PANEL_GAP: f64 = 6.0;
/// The room the open panel adds to the window.
pub const PANEL_ROOM: f64 = PANEL_H + PANEL_GAP;
pub const SHOWN_LINES: usize = 3;
/// How long "Behind" stays after the last phrase was left out.
const BEHIND_FOR: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub start_s: f64,
    pub text: String,
}

impl Line {
    /// The line's time as the key of its marker.
    pub fn at_ms(&self) -> i64 {
        (self.start_s * 1000.0).floor() as i64
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    Reading {
        lines: Vec<Line>,
        dropped: u32,
        /// The fast engine could not keep up and the standard reader took over (N1).
        fell_back: bool,
    },
    NoModel,
    Waiting,
}

/// `None`: nothing reads this recording because the user did not ask (no button, no panel, AC6).
pub fn parse(v: &Value) -> Option<Answer> {
    if v["enabled"].as_bool() == Some(true) {
        let lines = v["lines"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| {
                Some(Line {
                    start_s: l["start_s"].as_f64()?,
                    text: l["text"].as_str()?.to_owned(),
                })
            })
            .collect();
        let dropped = v["dropped_pieces"].as_u64().unwrap_or(0);
        return Some(Answer::Reading {
            lines,
            dropped: u32::try_from(dropped).unwrap_or(u32::MAX),
            fell_back: v["fell_back"].as_bool() == Some(true),
        });
    }
    match v["reason"].as_str() {
        Some("no_model") => Some(Answer::NoModel),
        Some("waiting") => Some(Answer::Waiting),
        _ => None,
    }
}

/// The pill of the panel's header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Live,
    OnBattery,
    Behind,
    Paused,
    NotReading,
}

/// What fills the panel.
#[derive(Debug, Clone, PartialEq)]
pub enum Body<'a> {
    Listening,
    Battery,
    Lines {
        lines: &'a [Line],
        dropped: u32,
        fell_back: bool,
    },
    NoModel,
    Waiting,
}

#[derive(Debug, Default)]
pub struct LivePanel {
    answer: Option<Answer>,
    pub open: bool,
    on_battery: bool,
    kept_reading: bool,
    offered_wait: bool,
    behind_until: Option<Instant>,
    marked: Vec<i64>,
}

impl LivePanel {
    pub fn has_button(&self) -> bool {
        self.answer.is_some()
    }

    /// Whether the button shows its dot: lines are being read.
    pub fn reading(&self) -> bool {
        matches!(self.answer, Some(Answer::Reading { .. }))
    }

    /// Takes the newest answer. `true` when anything on screen changes.
    pub fn update(&mut self, answer: Option<Answer>, on_battery: bool, now: Instant) -> bool {
        let dropped = |a: &Option<Answer>| match a {
            Some(Answer::Reading { dropped, .. }) => *dropped,
            _ => 0,
        };
        let was_behind = self.behind_until.is_some();
        if dropped(&answer) > dropped(&self.answer) {
            self.behind_until = Some(now + BEHIND_FOR);
        } else if self.behind_until.is_some_and(|t| now >= t) {
            self.behind_until = None;
        }
        let changed = answer != self.answer
            || (answer.is_some() && on_battery != self.on_battery)
            || was_behind != self.behind_until.is_some();
        self.answer = answer;
        self.on_battery = on_battery;
        if self.battery_question() && !self.offered_wait {
            self.offered_wait = true;
            self.open = true;
            return true;
        }
        changed
    }

    /// AC7: on battery, before the first line, until the user has answered.
    fn battery_question(&self) -> bool {
        self.on_battery
            && !self.kept_reading
            && matches!(&self.answer, Some(Answer::Reading { lines, .. }) if lines.is_empty())
    }

    pub fn keep_reading(&mut self) {
        self.kept_reading = true;
    }

    pub fn status(&self, paused: bool) -> Status {
        match self.answer {
            Some(Answer::Reading { .. }) if paused => Status::Paused,
            Some(Answer::Reading { .. }) if self.battery_question() => Status::OnBattery,
            Some(Answer::Reading { .. }) if self.behind_until.is_some() => Status::Behind,
            Some(Answer::Reading { .. }) => Status::Live,
            _ => Status::NotReading,
        }
    }

    pub fn body(&self) -> Body<'_> {
        match &self.answer {
            Some(Answer::NoModel) => Body::NoModel,
            Some(Answer::Waiting) | None => Body::Waiting,
            Some(Answer::Reading { .. }) if self.battery_question() => Body::Battery,
            Some(Answer::Reading { lines, .. }) if lines.is_empty() => Body::Listening,
            Some(Answer::Reading {
                lines,
                dropped,
                fell_back,
            }) => Body::Lines {
                lines: &lines[lines.len().saturating_sub(SHOWN_LINES)..],
                dropped: *dropped,
                fell_back: *fell_back,
            },
        }
    }

    pub fn is_marked(&self, line: &Line) -> bool {
        self.marked.contains(&line.at_ms())
    }

    /// A click on a line, or its Undo (AC5).
    pub fn set_marked(&mut self, at_ms: i64, marked: bool) {
        self.marked.retain(|m| *m != at_ms);
        if marked {
            self.marked.push(at_ms);
        }
    }
}

/// Where the window goes when the panel opens: above the bar when there is room in `bounds`, else
/// below it. `window` is the strip and the bar. Returns the new window and whether it is above.
pub fn open_rect(window: &Rect, bounds: &Rect) -> (Rect, bool) {
    let above = window.y - PANEL_ROOM >= bounds.y;
    let y = if above {
        window.y - PANEL_ROOM
    } else {
        window.y
    };
    (
        Rect::new(window.x, y, window.w, window.h + PANEL_ROOM),
        above,
    )
}

/// The strip and the bar inside an open window: what closing returns to, and what is remembered.
pub fn closed_rect(open: &Rect, above: bool) -> Rect {
    let y = if above { open.y + PANEL_ROOM } else { open.y };
    Rect::new(open.x, y, open.w, open.h - PANEL_ROOM)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lines(n: usize, dropped: u32) -> Option<Answer> {
        let lines: Vec<Value> = (0..n)
            .map(|i| json!({"start_s": i as f64 * 7.5, "end_s": 0, "text": format!("line {i}")}))
            .collect();
        parse(&json!({"enabled": true, "lines": lines, "dropped_pieces": dropped}))
    }

    /// AC6: off means no button; a reason keeps the button so the panel can say it.
    #[test]
    fn voc_3_the_button_is_there_only_when_the_user_asked() {
        assert_eq!(parse(&json!({"enabled": false})), None);
        assert_eq!(
            parse(&json!({"enabled": false, "reason": "no_model"})),
            Some(Answer::NoModel)
        );
        let mut p = LivePanel::default();
        let now = Instant::now();
        assert!(!p.update(None, true, now));
        assert!(!p.has_button() && !p.open);
        assert!(p.update(Some(Answer::NoModel), false, now));
        assert!(p.has_button() && !p.reading() && !p.open);
        assert_eq!(p.body(), Body::NoModel);
        assert_eq!(p.status(false), Status::NotReading);
    }

    /// AC7: on battery the panel opens once and asks before the first line.
    #[test]
    fn voc_3_ac7_on_battery_the_offer_comes_before_the_first_line() {
        let mut p = LivePanel::default();
        let now = Instant::now();
        p.update(lines(0, 0), true, now);
        assert!(p.open);
        assert_eq!(p.body(), Body::Battery);
        assert_eq!(p.status(false), Status::OnBattery);
        p.open = false;
        p.update(lines(0, 0), true, now);
        assert!(!p.open, "only once");
        p.keep_reading();
        assert_eq!(p.body(), Body::Listening);
        assert_eq!(p.status(false), Status::Live);

        // Unplugged after the first line: no question any more.
        let mut p = LivePanel::default();
        p.update(lines(1, 0), true, now);
        assert!(!p.open);
        assert!(matches!(p.body(), Body::Lines { .. }));
    }

    #[test]
    fn voc_3_the_last_lines_are_shown_and_behind_passes() {
        let mut p = LivePanel::default();
        let now = Instant::now();
        p.update(lines(5, 0), false, now);
        let Body::Lines { lines: shown, .. } = p.body() else {
            panic!("no lines")
        };
        assert_eq!(shown.len(), SHOWN_LINES);
        assert_eq!(shown[0].text, "line 2");
        assert_eq!(shown[0].at_ms(), 15_000);

        assert!(p.update(lines(5, 3), false, now));
        assert_eq!(p.status(false), Status::Behind);
        assert_eq!(p.status(true), Status::Paused);
        assert!(!p.update(lines(5, 3), false, now + Duration::from_secs(10)));
        assert!(p.update(lines(5, 3), false, now + BEHIND_FOR));
        assert_eq!(p.status(false), Status::Live);
    }

    /// AC5: a clicked line shows as marked until it is taken back.
    #[test]
    fn n1_the_panel_says_when_the_standard_reader_took_over() {
        let a = parse(
            &json!({"enabled": true, "engine": "whisper", "fell_back": true,
            "lines": [{"start_s": 1.0, "text": "hello"}]}),
        );
        let mut p = LivePanel::default();
        p.update(a, false, Instant::now());
        assert!(matches!(
            p.body(),
            Body::Lines {
                fell_back: true,
                ..
            }
        ));
        let b = parse(&json!({"enabled": true, "engine": "tiny",
            "lines": [{"start_s": 1.0, "text": "hello", "final": false}]}));
        p.update(b, false, Instant::now());
        assert!(
            matches!(p.body(), Body::Lines { fell_back: false, lines, .. } if lines.len() == 1)
        );
    }

    #[test]
    fn voc_3_ac5_marked_lines() {
        let mut p = LivePanel::default();
        let line = Line {
            start_s: 12.5,
            text: "x".into(),
        };
        p.set_marked(line.at_ms(), true);
        assert!(p.is_marked(&line));
        p.set_marked(line.at_ms(), false);
        assert!(!p.is_marked(&line));
    }

    #[test]
    fn voc_3_the_panel_goes_above_the_bar_and_below_near_the_top() {
        let bounds = Rect::new(0.0, 0.0, 1440.0, 900.0);
        let low = Rect::new(400.0, 780.0, 700.0, 94.0);
        let (open, above) = open_rect(&low, &bounds);
        assert!(above);
        assert_eq!((open.y, open.h), (560.0, 314.0));
        assert_eq!(closed_rect(&open, above), low);

        let high = Rect::new(400.0, 10.0, 700.0, 94.0);
        let (open, above) = open_rect(&high, &bounds);
        assert!(!above);
        assert_eq!(open.y, 10.0);
        assert_eq!(closed_rect(&open, above), high);
    }
}
