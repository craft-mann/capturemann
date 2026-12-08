//! Fixed-width controls against long translations, without a window.
//!
//! Every case names a control, the width its label has to fit in (worked out from the sizes in the
//! code that draws it, noted per case) and where the labels come from (the label accessors of the
//! app). `text_metrics_tests` measures each label in the bundled Geist fonts in English, in
//! Vietnamese and in the pseudo-locale (about 30 percent longer than English). English and
//! Vietnamese must fit; the pseudo-locale is reported only. A case that wraps says how many lines
//! the control has room for, a control that cuts with an ellipsis is listed with the lines it
//! would need, so a label that no longer fits shows up here before it is cut on screen.
//!
//! The same table writes the report in `design/i18n-STATUS-overflow.md`:
//! `LAYOUT_WIDTH_REPORT=<file> cargo test -p cm-desktop --lib layout_width_tests`. When a
//! translation edit makes a label too wide, the test names the control, the label and both widths.
//! The fix is a shorter wording, wrapping or `ellipsis_text`, or, for a pinned size, a new
//! constant changed together with the test that pins it (see `locales/README.md`, "Layout: long
//! translations").

use cm_i18n::{tr_ctx, with_language, Lang};

use crate::shortcuts::{Platform, ShortcutAction, ShortcutMap};
use crate::text_metrics_tests::{lines, width, Face};
use crate::theme::type_scale;

/// How a control treats a label that is too wide.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Overflow {
    /// It wraps onto at most this many lines (1: it must fit on one line).
    Lines(usize),
    /// One line; a longer label is cut with an ellipsis and the full text is the tooltip
    /// (`truncate` in the control).
    Ellipsis,
}

/// Where the width comes from.
enum Source {
    /// One label measured in the case's font.
    Text(Box<dyn Fn() -> String>),
    /// A row of several things, measured by the closure in px (a button pair, a chip with keys).
    Needed(Box<dyn Fn() -> f32>),
}

struct Item {
    what: String,
    source: Source,
}

struct Case {
    control: &'static str,
    /// Where the number comes from, for the report.
    geometry: &'static str,
    /// The room for the label, px.
    avail: f32,
    size: f32,
    weight: u16,
    mono: bool,
    overflow: Overflow,
    items: Vec<Item>,
}

impl Case {
    fn new(
        control: &'static str,
        geometry: &'static str,
        avail: f32,
        size: f32,
        weight: u16,
        overflow: Overflow,
    ) -> Case {
        Case {
            control,
            geometry,
            avail,
            size,
            weight,
            mono: false,
            overflow,
            items: Vec::new(),
        }
    }

    fn text(mut self, what: impl Into<String>, f: impl Fn() -> String + 'static) -> Case {
        self.items.push(Item {
            what: what.into(),
            source: Source::Text(Box::new(f)),
        });
        self
    }

    fn texts(mut self, list: impl IntoIterator<Item = (String, Box<dyn Fn() -> String>)>) -> Case {
        for (what, f) in list {
            self.items.push(Item {
                what,
                source: Source::Text(f),
            });
        }
        self
    }

    fn needed(mut self, what: impl Into<String>, f: impl Fn() -> f32 + 'static) -> Case {
        self.items.push(Item {
            what: what.into(),
            source: Source::Needed(Box::new(f)),
        });
        self
    }

    fn face(&self) -> Face {
        Face::of(self.mono, self.weight)
    }
}

/// A label accessor, evaluated under each language.
type Labeler = Box<dyn Fn() -> String>;

/// One measurement of one label in one language.
#[derive(Clone, Debug)]
struct Measure {
    text: String,
    /// Width on one line, px.
    px: f32,
    /// Lines needed in the room (None: a single word is wider than the room).
    lines: Option<usize>,
}

fn measure(case: &Case, item: &Item, lang: Lang) -> Measure {
    with_language(lang, || match &item.source {
        Source::Text(f) => {
            let text = f();
            let px = width(&text, case.face(), case.size);
            let l = lines(&text, case.face(), case.size, case.avail);
            Measure { text, px, lines: l }
        }
        Source::Needed(f) => {
            let px = f();
            Measure {
                text: String::new(),
                px,
                lines: (px <= case.avail + 0.01).then_some(1),
            }
        }
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Verdict {
    Fits,
    Wraps(usize),
    /// Cut with an ellipsis (the control shrinks the label; the full text is its tooltip).
    Truncates,
    Overflows,
}

impl Verdict {
    fn of(case: &Case, m: &Measure) -> Verdict {
        let fits = m.px <= case.avail + 0.01;
        match (case.overflow, m.lines) {
            (_, _) if fits => Verdict::Fits,
            (Overflow::Lines(max), Some(n)) if n <= max => Verdict::Wraps(n),
            (Overflow::Ellipsis, _) => Verdict::Truncates,
            _ => Verdict::Overflows,
        }
    }

    fn word(self) -> String {
        match self {
            Verdict::Fits => "fits".into(),
            Verdict::Wraps(n) => format!("wraps ({n} lines)"),
            Verdict::Truncates => "ellipsis".into(),
            Verdict::Overflows => "OVERFLOWS".into(),
        }
    }
}

struct Row {
    control: &'static str,
    geometry: &'static str,
    avail: f32,
    what: String,
    en: Measure,
    vi: Measure,
    xa: Measure,
    ve: Verdict,
    vv: Verdict,
    vx: Verdict,
}

fn rows(cases: &[Case]) -> Vec<Row> {
    let mut out = Vec::new();
    for c in cases {
        for it in &c.items {
            let (en, vi, xa) = (
                measure(c, it, Lang::En),
                measure(c, it, Lang::Vi),
                measure(c, it, Lang::EnXa),
            );
            out.push(Row {
                control: c.control,
                geometry: c.geometry,
                avail: c.avail,
                what: it.what.clone(),
                ve: Verdict::of(c, &en),
                vv: Verdict::of(c, &vi),
                vx: Verdict::of(c, &xa),
                en,
                vi,
                xa,
            });
        }
    }
    out
}

fn shown(m: &Measure) -> String {
    format!("{:.0}", m.px)
}

// ---- the cases -----------------------------------------------------------------------------

/// A boxed accessor with its name, for [`Case::texts`].
fn t(
    what: impl Into<String>,
    f: impl Fn() -> String + 'static,
) -> (String, Box<dyn Fn() -> String>) {
    (what.into(), Box::new(f))
}

fn key_w(label: &str, size: f32, pad: f32, min: f32) -> f32 {
    (width(label, Face::MonoRegular, size) + 2. * pad).max(min)
}

fn mcp_titles() -> Vec<(String, Box<dyn Fn() -> String>)> {
    use crate::agent_status::{self, McpState, McpStatus, OfflineReason};
    let mut v = vec![t("McpStatus::title(ready)", || {
        agent_status::derive(true, true, None, &[]).title()
    })];
    for r in [
        OfflineReason::LibraryUnavailable,
        OfflineReason::NoEndpoint,
        OfflineReason::SocketOwned,
    ] {
        v.push(t(format!("McpStatus::title({r:?})"), move || {
            McpStatus {
                state: McpState::Offline(r),
                last_call: None,
            }
            .title()
        }));
    }
    v
}

fn row_label_keys() -> Vec<String> {
    // Every key `daemon_text::row_label` words, read from its source so a new row is measured too.
    include_str!("daemon_text.rs")
        .split("pub fn row_label")
        .nth(1)
        .and_then(|s| s.split("\n}\n").next())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            l.strip_prefix('"')
                .and_then(|r| r.split_once("\" =>"))
                .map(|(k, _)| k.to_owned())
        })
        .collect()
}

fn running_view(
    eta: crate::recording::upload_progress::Eta,
) -> crate::recording::upload_progress::ProgressView {
    crate::recording::upload_progress::ProgressView { percent: 38, eta }
}

fn toast_specs() -> Vec<(&'static str, crate::toast::ToastSpec)> {
    use crate::recording::model::Ended;
    use crate::recording::upload_progress::Eta;
    use crate::recording::{exports, toasts, uploads};
    vec![
        (
            "ended: stopped",
            toasts::ended_toast(&Ended::Stopped {
                capture_id: Some("rec_1".into()),
                duration_s: Some(42.0),
                reason: "user".into(),
                error: None,
                permission: None,
            })
            .expect("a stopped take has a toast"),
        ),
        (
            "ended: permission revoked",
            toasts::ended_toast(&Ended::Stopped {
                capture_id: Some("rec_1".into()),
                duration_s: None,
                reason: "permission_revoked".into(),
                error: None,
                permission: Some(cm_core::Permission::Screen),
            })
            .expect("a revoked permission has a toast"),
        ),
        ("exports: skipped", exports::export_skipped_toast("rec_1")),
        (
            "exports: failed (ffmpeg)",
            exports::export_failed_toast("rec_1", "x", true),
        ),
        (
            "exports: exported",
            exports::exported_toast(
                "rec_1",
                "My take",
                Some("burned"),
                exports::ExportContents::default(),
            ),
        ),
        ("uploads: reconnect", uploads::reconnect_toast("My Drive")),
        (
            "uploads: running, no ETA yet",
            uploads::running_toast(
                "j",
                Some("My take"),
                "Google Drive",
                running_view(Eta::Unknown),
            ),
        ),
        (
            "uploads: running, seconds, long title",
            uploads::running_toast(
                "j",
                Some("Recording 2026-10-23 08.40 about the whole quarterly planning"),
                "Google Drive",
                running_view(Eta::Seconds(45)),
            ),
        ),
        (
            "uploads: running, minutes",
            uploads::running_toast("j", None, "My Drive", running_view(Eta::Minutes(12))),
        ),
        (
            "uploads: running, less than a minute",
            uploads::running_toast(
                "j",
                Some("My take"),
                "My Drive",
                running_view(Eta::LessThanMinute),
            ),
        ),
        (
            "uploads: running, waiting",
            uploads::running_toast("j", Some("My take"), "My Drive", running_view(Eta::Waiting)),
        ),
        (
            "agent: started with Stop",
            crate::toast::ToastSpec::agent_with_stop("start_recording", "claude-desktop", "rec_1"),
        ),
        (
            "uploads: failed",
            uploads::upload_failed_toast("job_1", Some("My take"), "My Drive", "quota"),
        ),
    ]
}

fn cases() -> Vec<Case> {
    use crate::nav::{DockAction, NavItem};
    use crate::ui::settings::model::SettingsSection;
    let ui = type_scale::UI;
    let cap = type_scale::CAPTION;
    let one = Overflow::Lines(1);

    let mut v = Vec::new();

    // ---- Agents & CLI: the Allow / Ask first segments of a tool row (AGT-2.AC9) ----------------
    // A segment is `segment_with_icon`: 14 px padding each side, a 14 px icon and its 6 px gap. The
    // control sits beside the title in a card at least 380 px wide (18 px padding), and the two
    // segments may use up to 70 % of the 344 px row between them (the title wraps in the rest).
    v.push(
        Case::new(
            "Agents tool row segment",
            "(344 * 0.7) / 2 - 2*14 padding - 14 icon - 6 gap",
            (344. * 0.7) / 2. - 28. - 14. - 6.,
            ui,
            500,
            one,
        )
        .text("Allow", || {
            crate::ui::settings::model::PermissionLabel::Allow.text()
        })
        .text("Ask first", || {
            crate::ui::settings::model::PermissionLabel::AskFirst.text()
        }),
    );

    // ---- HUD: the window is exactly the 506 px bar --------------------------------------------
    // Stop is `hud_button` (44 px) widened to STOP_W 88, no padding, 1 px border: room beside the
    // 16 px icon and its 8 px gap.
    v.push(
        Case::new(
            "HUD Stop label",
            "STOP_W 88 - 2 border - 16 icon - 8 gap",
            crate::recording::hud_layout::STOP_W as f32 - 2. - 16. - 8.,
            ui,
            600,
            one,
        )
        .text("stop_label", crate::recording::hud_layout::stop_label),
    );
    // The hint chip over the bar: 10 px padding, 1 px border, then the keycaps (about 70 px).
    let bar = crate::recording::hud_layout::bar_width(None) as f32;
    v.push(
        Case::new(
            "HUD hover hint (chip over the bar)",
            "bar 506 - 2*10 padding - 2 border - 70 keycaps",
            bar - 22. - 70.,
            cap,
            400,
            one,
        )
        .texts(
            crate::ui::recording::hud::all_hints()
                .into_iter()
                .enumerate()
                .map(|(i, _)| {
                    t(format!("HudHint #{i}"), move || {
                        crate::ui::recording::hud::all_hints()[i].clone()
                    })
                }),
        ),
    );
    v.push(
        Case::new(
            "HUD health chip",
            "bar 506 - 2*10 padding - 2 border - 12 icon - 6 gap",
            bar - 22. - 18.,
            cap,
            400,
            one,
        )
        .text("Dropping frames", || cm_i18n::tr!("Dropping frames")),
    );
    // The Export popover (EXP-5, board E4): 460 px, 20 px padding and 8 px gaps leave 128 px for a
    // format card; its text has 12 px padding each side and wraps (the card grows, three lines
    // are drawn in the board). In a narrow window the three cards wrap onto more rows.
    v.push(
        Case::new(
            "Export popover format card text",
            "(460 - 2*20 padding - 2*8 gaps) / 3 - 2*12 padding - 2 border",
            (460. - 40. - 16.) / 3. - 24. - 2.,
            12.,
            400,
            Overflow::Lines(3),
        )
        .text("Plays almost everywhere", || {
            cm_i18n::tr!("Plays almost everywhere")
        })
        .text("Smaller, for the web", || {
            cm_i18n::tr!("Smaller, for the web")
        })
        .text("Short loop for docs and PRs", || {
            cm_i18n::tr!("Short loop for docs and PRs")
        }),
    );
    // The size block's detail line: 460 - 2*20 - 2*16 padding - 40 icon - 14 gap, 12.5 px, wraps.
    v.push(
        Case::new(
            "Export popover size block lines",
            "460 - 2*20 padding - 2*16 block padding - 2 border - 40 icon - 14 gap",
            460. - 40. - 32. - 2. - 40. - 14.,
            12.5,
            400,
            Overflow::Lines(3),
        )
        .text("detail line", || {
            cm_i18n::tr!(
                "{format} \u{00B7} {codec} \u{00B7} {width} \u{00D7} {height}. A quiet screen usually comes out much smaller. The real size is shown after export.",
                format = "MP4",
                codec = "H.264",
                width = 2880,
                height = 1800
            )
        })
        .text("detail line with the typical size", || {
            crate::daemon_text::typical_detail("WebM", "VP9", 1152, 720, 14_000_000, 69_000_000)
        })
        .text("GIF keep-under line", || {
            cm_i18n::tr!(
                "GIF size can\u{2019}t be estimated. It will stay under {mb} MB: width, then frame rate, step down to fit.",
                mb = 10
            )
        }),
    );
    // The audio HUD (VOC-1, board V2): the Marker button is MARKER_W 124 with 12 px padding, a
    // 1 px border, an 18 px icon, two 6 px gaps and the 10.5 px key hint "M" (about 9 px).
    v.push(
        Case::new(
            "Audio HUD Marker button",
            "MARKER_W 124 - 2 border - 24 padding - 18 icon - 12 gaps - 9 key",
            crate::recording::hud_layout::MARKER_W as f32 - 2. - 24. - 18. - 12. - 9.,
            13.,
            400,
            one,
        )
        .text("marker_label", crate::recording::hud_layout::marker_label),
    );
    // The label prompt in the strip over the audio bar: "Marker at 12:48" beside a 200 px field,
    // in the bar's 567 px minus 20 padding, 2 border, 14 icon, 3 gaps of 8, 200 field and about
    // 40 px of time.
    v.push(
        Case::new(
            "Audio HUD marker prompt",
            "bar - 20 - 2 - 14 icon - 24 gaps - 200 field - 40 time",
            crate::recording::hud_layout::bar_width_for(true, None) as f32
                - 20.
                - 2.
                - 14.
                - 24.
                - 200.
                - 40.,
            cap,
            400,
            one,
        )
        .text("Marker at", || cm_i18n::tr!("Marker at"))
        .text("Add a label (optional)", || {
            cm_i18n::tr!("Add a label (optional)")
        }),
    );
    // The audio start sheet (board V1): 760 wide, five preset cards of (760 - 44 - 4*8) / 5 =
    // 136.8 px with 12 px padding and a 1 px border: 110 px of text.
    let card_text =
        (crate::recording::audio_sheet::AUDIO_SHEET_WIDTH as f32 - 44. - 32.) / 5. - 24. - 2.;
    v.push(
        Case::new(
            "Audio sheet preset title",
            "(760 - 44 - 4*8) / 5 - 24 padding - 2 border",
            card_text,
            13.,
            600,
            Overflow::Lines(2),
        )
        .texts(
            crate::recording::audio_sheet::Preset::ALL
                .into_iter()
                .map(|p| t(format!("Preset::title({p:?})"), move || p.title())),
        ),
    );
    v.push(
        Case::new(
            "Audio sheet preset blurb",
            "(760 - 44 - 4*8) / 5 - 24 padding - 2 border; 3 lines in the board, 4 allowed",
            card_text,
            11.5,
            400,
            Overflow::Lines(4),
        )
        .texts(
            crate::recording::audio_sheet::Preset::ALL
                .into_iter()
                .map(|p| t(format!("Preset::blurb({p:?})"), move || p.blurb())),
        ),
    );
    // The mode switch: two segments of 12 px padding, a 14 px icon, 7 px gaps, the label and the
    // key hint (about 34 px); the header leaves 760 - 44 - 40 icon - 34 close - 3*14 gaps for
    // the title and the switch together (the title block shrinks, the switch keeps its width).
    v.push(
        Case::new(
            "Sheet mode switch segment",
            "(760 - 44 - 40 - 34 - 42 - 190 title) / 2 - 24 padding - 14 icon - 14 gaps - 34 keys",
            (crate::recording::audio_sheet::AUDIO_SHEET_WIDTH as f32
                - 44.
                - 40.
                - 34.
                - 42.
                - 190.
                - 10.)
                / 2.
                - 24.
                - 14.
                - 14.
                - 34.,
            13.,
            500,
            one,
        )
        .text("Screen", || crate::recording::audio_sheet::mode_labels().0)
        .text("Audio", || crate::recording::audio_sheet::mode_labels().1),
    );
    // The agent chip's width is estimated from the number of characters (CHIP_CHAR); the real
    // text must fit what the estimate gives.
    for client in ["Claude", "Claude Desktop", "Claude Code CLI"] {
        v.push(
            Case::new(
                "HUD agent chip (width estimated from characters)",
                "agent_chip_width(client) - CHIP_FIXED 40",
                crate::recording::hud_layout::agent_chip_width(client) as f32 - 40.,
                cap,
                400,
                one,
            )
            .text(format!("Started by {client}"), move || {
                crate::recording::hud_layout::agent_chip_text(client)
            }),
        );
    }

    // ---- Recordings with the Published filter (S22) and the Published card (S23) --------------
    // The narrowest card is 200 px (CARD_FLOOR). The platform pill sits 10 px from the left, with
    // 8 px padding each side, a 12 px icon and a 5 px gap; it gives way to the "..." button on
    // hover, so it only has to fit inside the card (10 px kept free on the right).
    let published = |privacy: &'static str, status: &'static str| {
        crate::published::PublishRecord::from_json(&serde_json::json!({
            "platform": "youtube", "account": "My channel", "remote_id": "v",
            "url": "https://youtu.be/v", "privacy": privacy, "status": status,
            "at": "2026-10-23T15:41:00Z",
        }))
        .unwrap()
    };
    v.push(
        Case::new(
            "Published card platform pill (narrowest card)",
            "200 - 10 left - 10 right - 16 padding - 12 icon - 5 gap",
            200. - 10. - 10. - 16. - 12. - 5.,
            11.,
            400,
            one,
        )
        .texts(["private", "unlisted", "public", ""].into_iter().map(|p| {
            t(format!("platform_pill({p:?})"), move || {
                crate::published::platform_pill(&published(p, "processed"))
            })
        })),
    );
    // The status line under the meta: the card (200 px) less its 2 px side padding, a 12 px icon
    // and a 6 px gap; it truncates on one line.
    v.push(
        Case::new(
            "Published card status line (narrowest card)",
            "200 - 2*2 padding - 12 icon - 6 gap",
            200. - 4. - 12. - 6.,
            11.5,
            400,
            one,
        )
        .texts(
            ["processed", "processing", "privacy_locked"]
                .into_iter()
                .map(|st| {
                    t(format!("state_line({st})"), move || {
                        let at = time::OffsetDateTime::parse(
                            "2026-10-23T16:00:00Z",
                            &time::format_description::well_known::Rfc3339,
                        )
                        .unwrap();
                        crate::published::state_line(&published("private", st), at).text
                    })
                }),
        )
        .text("state_line(plain)", move || {
            let at = time::OffsetDateTime::parse(
                "2026-11-23T16:00:00Z",
                &time::format_description::well_known::Rfc3339,
            )
            .unwrap();
            crate::published::state_line(&published("private", "processing"), at).text
        })
        .text("Upload waiting for sign-in", || {
            cm_i18n::tr!("Upload waiting for sign-in")
        }),
    );
    // The card menu: 232 wide (board S22), 6 px padding, 1 px border, a row has 10 px padding, a 15 px icon
    // and a 10 px gap.
    let menu_item = crate::library::CaptureItem::from_json(&serde_json::json!({
        "id": "rec_1", "title": "T", "kind": "recording", "created": "2026-10-20T09:30:00Z",
        "duration": 1, "size_bytes": 1,
        "publishes": [{ "platform": "youtube", "remote_id": "v", "url": "https://youtu.be/v",
                        "privacy": "unlisted", "status": "processed" }],
        "uploads": [{ "destination": "Drive", "what": "export", "share_link": "https://d/1" }],
    }))
    .unwrap();
    v.push(
        Case::new(
            "Card menu row (with a published recording)",
            "232 - 2*6 padding - 2 border - 2*10 padding - 15 icon - 10 gap",
            232. - 12. - 2. - 20. - 15. - 10.,
            13.5,
            400,
            one,
        )
        .texts(
            crate::library::CardAction::for_item(&menu_item)
                .into_iter()
                .map(|a| {
                    let item = menu_item.clone();
                    t(format!("CardAction::label_for({a:?})"), move || {
                        a.label_for(crate::platform_text::Platform::Windows, Some(&item))
                    })
                }),
        ),
    );
    // The Published tile of the details page: 150 px basis, 16 px padding, 13 px icon, 6 px gap.
    v.push(
        Case::new(
            "Details stat tile label (Published)",
            "150 - 2*16 padding - 2 border - 13 icon - 6 gap",
            150. - 32. - 2. - 13. - 6.,
            cap,
            400,
            one,
        )
        .text("Published", || cm_i18n::tr_ctx!("stat tile", "Published")),
    );

    // ---- sidebar 248 px: 12 px side padding ----------------------------------------------------
    // nav_row: border 2, padding 20, 18 px icon, 10 px gap, then the label; a count takes about
    // 32 px more.
    let nav_room = crate::theme::scale::SIDEBAR_W - 24. - 2. - 20. - 18. - 10.;
    v.push(
        Case::new(
            "Sidebar nav row (with a count)",
            "248 - 24 - 2 - 20 - 18 - 10 - 32 count",
            nav_room - 32.,
            ui,
            500,
            one,
        )
        .texts(
            NavItem::ALL
                .into_iter()
                .filter(|n| *n != NavItem::Guides)
                .map(|n| t(format!("NavItem::label({n:?})"), move || n.label())),
        ),
    );
    // The Click Guide name ("Hướng dẫn thao tác", 164 px) is longer than the room: the row's
    // label shrinks with an ellipsis (`truncate` in `nav_row`) and the full name is the row's
    // tooltip (`nav_entry`). It must still leave room for a few letters and the icon.
    v.push(
        Case::new(
            "Sidebar nav row (Click Guides, shrinks with an ellipsis)",
            "248 - 24 - 2 - 20 - 18 - 10 - 32 count",
            nav_room - 32.,
            ui,
            500,
            Overflow::Ellipsis,
        )
        .text("NavItem::label(Guides)", || NavItem::Guides.label()),
    );
    v.push(
        Case::new(
            "Settings sidebar nav row",
            "248 - 24 - 2 - 20 - 18 - 10",
            nav_room,
            ui,
            500,
            one,
        )
        .texts(
            SettingsSection::ALL
                .into_iter()
                .map(|s| t(format!("SettingsSection::label({s:?})"), move || s.label())),
        ),
    );
    v.push(
        Case::new(
            "Sidebar MCP card title",
            "248 - 24 - 2 border - 28 padding - 14 bot - 7 dot - 2*8 gaps",
            crate::theme::scale::SIDEBAR_W - 24. - 2. - 28. - 14. - 7. - 16.,
            13.,
            500,
            one,
        )
        .texts(mcp_titles()),
    );
    // The two dock buttons (0.3.7, SB-1): the dock is 224 wide less its 2 px border and 20 px
    // padding = 202; a button has a 2 px border, 24 px padding, a 16 px icon, two 9 px gaps and
    // the chord chip (11 px mono, 6 px padding each side). The label is cut with an ellipsis, so a
    // translation must fit as it is.
    for (platform, name) in [(Platform::Mac, "macOS"), (Platform::Windows, "Windows")] {
        for (action, what) in [
            (ShortcutAction::OpenQuickCapture, "Quick Capture\u{2026}"),
            (ShortcutAction::ToggleRecording, "Record\u{2026}"),
        ] {
            let keys = ShortcutMap::defaults(platform)
                .get(action)
                .keycaps(platform);
            // The chip shows the whole chord up to three keys, else the last one.
            let keys = crate::nav::tile_keys(&keys);
            let keys_px = key_w(&keys.concat(), 11., 6., 0.);
            let record = action == ShortcutAction::ToggleRecording;
            v.push(
                Case::new(
                    if record {
                        if platform == Platform::Mac {
                            "Dock Record button (macOS chord)"
                        } else {
                            "Dock Record button (Windows chord)"
                        }
                    } else if platform == Platform::Mac {
                        "Dock Quick Capture button (macOS chord)"
                    } else {
                        "Dock Quick Capture button (Windows chord)"
                    },
                    "202 - 2 border - 24 padding - 16 icon - 2*9 gaps - chip (6 px padding each side, 11 px mono)",
                    202. - 2. - 24. - 16. - 18. - keys_px,
                    ui,
                    400,
                    one,
                )
                .text(format!("{what} on {name}"), move || {
                    if record {
                        DockAction::Record.label()
                    } else {
                        crate::nav::quick_capture_label()
                    }
                }),
            );
        }
    }
    // While recording the Record button reads "Stop" and the timer (12.5 px mono, up to H:MM:SS)
    // beside a 10 px square: 202 - 2 - 24 - 10 - 2*9 gaps - the chip (the same chord) - the timer.
    {
        let keys = ShortcutMap::defaults(Platform::Windows)
            .get(ShortcutAction::ToggleRecording)
            .keycaps(Platform::Windows);
        let keys = crate::nav::tile_keys(&keys);
        let keys_px = key_w(&keys.concat(), 11., 6., 0.);
        let timer_px = key_w("0:00:00", 12.5, 0., 0.);
        v.push(
            Case::new(
                "Dock Stop button (Windows chord, H:MM:SS timer)",
                "202 - 2 - 24 - 10 square - 3*9 gaps - chip - timer",
                202. - 2. - 24. - 10. - 27. - keys_px - timer_px,
                ui,
                600,
                one,
            )
            .text("Stop", crate::nav::stop_label),
        );
    }
    // The mode row's tooltip names are the words of the old tiles; the row has 6 cells of 32 px.
    // Agents & CLI (SB-5): row 224 - 2 border - 20 padding, an 18 px icon and 10 px gaps, then
    // the state: a 6 px dot, a 5 px gap and the word (11.5 px; 50 px holds "Sẵn sàng").
    v.push(
        Case::new(
            "Agents & CLI row label",
            "224 - 2 - 20 - 18 icon - 2*10 gaps - 6 dot - 5 gap - 50 state word",
            224. - 2. - 20. - 18. - 20. - 6. - 5. - 50.,
            ui,
            400,
            one,
        )
        .text("NavItem::Agents", || NavItem::Agents.label()),
    );
    v.push(
        Case::new(
            "Agent state word",
            "the room reserved after the label",
            50.,
            11.5,
            400,
            one,
        )
        .texts([
            t("Ready", || crate::nav::AgentTone::Ready.word()),
            t("Off", || crate::nav::AgentTone::Off.word()),
            t("Busy", || crate::nav::AgentTone::Busy.word()),
        ]),
    );

    // ---- recording editor ----------------------------------------------------------------------
    // Timeline label column: LABEL_W 100, a 14 px icon and an 8 px gap.
    v.push(
        Case::new(
            "Timeline track label",
            "LABEL_W 100 - 14 icon - 8 gap",
            crate::recedit::geom::LABEL_W - 22.,
            13.,
            400,
            one,
        )
        .texts(
            [
                crate::ui::recording_editor::RowKind::Screen,
                crate::ui::recording_editor::RowKind::Camera,
                crate::ui::recording_editor::RowKind::Mic,
                crate::ui::recording_editor::RowKind::System,
            ]
            .into_iter()
            .map(|k| t(format!("RowKind::label({k:?})"), move || k.label())),
        ),
    );
    // The lanes under the tracks (Zoom, Captions) use the same label column at 12 px.
    v.push(
        Case::new(
            "Timeline lane label",
            "LABEL_W 100 - 14 icon - 8 gap",
            crate::recedit::geom::LABEL_W - 22.,
            cap,
            400,
            one,
        )
        .text("lane Zoom", || cm_i18n::tr_ctx!("timeline lane", "Zoom"))
        .text("lane Captions", || {
            cm_i18n::tr_ctx!("timeline lane", "Captions")
        }),
    );
    // The audio editor's lanes (VOC-2) use the same column: Markers, Speakers and the waveform
    // rows with their second line at 11 px.
    v.push(
        Case::new(
            "Audio lane label",
            "LABEL_W 100 - 14 icon - 8 gap",
            crate::recedit::geom::LABEL_W - 22.,
            13.,
            400,
            one,
        )
        .text("lane Markers", || cm_i18n::tr_ctx!("lane", "Markers"))
        .text("lane Speakers", || cm_i18n::tr_ctx!("lane", "Speakers")),
    );
    v.push(
        Case::new(
            "Audio lane sublabel",
            "LABEL_W 100 - 14 icon - 8 gap",
            crate::recedit::geom::LABEL_W - 22.,
            11.,
            400,
            one,
        )
        .text("lane call audio", || cm_i18n::tr_ctx!("lane", "call audio"))
        .text("lane microphone", || cm_i18n::tr_ctx!("lane", "microphone")),
    );
    // Export audio sheet: 580 wide, 22 padding, 8 gaps; a track card is a third of what is left,
    // less 2 border, 24 padding, a 14 px glyph and a 7 px gap.
    v.push(
        Case::new(
            "Export audio track card title",
            "(580 - 44 - 16) / 3 - 2 - 24 - 14 - 7",
            (580. - 44. - 16.) / 3. - 2. - 24. - 14. - 7.,
            13.5,
            600,
            one,
        )
        .text("tracks Mix", || cm_i18n::tr_ctx!("export tracks", "Mix"))
        .text("tracks Mic only", || {
            cm_i18n::tr_ctx!("export tracks", "Mic only")
        })
        .text("tracks System only", || {
            cm_i18n::tr_ctx!("export tracks", "System only")
        }),
    );
    // The transcript's language chips and the turn's overlap chip, in the 560 px wide inspector:
    // the panel is 560 - 54 rail - 10 gap - 2 border - 40 padding = 454.
    v.push(
        Case::new(
            "Transcript turn overlap chip",
            "chip 11.5 px with 2 x 8 padding and a border",
            90. - 18.,
            11.5,
            400,
            one,
        )
        .text("overlap", || cm_i18n::tr_ctx!("transcript turn", "overlap")),
    );
    // Camera layout tiles: the panel is 400 - 54 rail - 10 gap - 2 border - 40 padding = 294; two
    // columns 8 px apart; a tile has 14 px padding, a 20 px glyph, a 10 px gap, 2 px border. The
    // label wraps in two lines (52 px tile, 21 px lines).
    v.push(
        Case::new(
            "Camera layout tile",
            "(294 - 8) / 2 - 2 - 28 - 20 - 10",
            (294. - 8.) / 2. - 2. - 28. - 20. - 10.,
            ui,
            400,
            Overflow::Lines(2),
        )
        .texts(crate::recedit::camera::MODES.into_iter().map(|m| {
            t(format!("mode_label({m:?})"), move || {
                crate::recedit::camera::mode_label(m)
            })
        })),
    );
    // Inspector field row: icon 14 + 12 gap + control (a switch 44 or a stepper about 130).
    v.push(
        Case::new(
            "Recording inspector field label",
            "294 - 14 icon - 2*12 gaps - 130 stepper",
            294. - 14. - 24. - 130.,
            ui,
            400,
            Overflow::Lines(2),
        )
        .text("Padding", || cm_i18n::tr!("Padding"))
        .text("Corner radius", || cm_i18n::tr!("Corner radius"))
        .text("Keep audio", || cm_i18n::tr!("Keep audio")),
    );

    // ---- toast 440 -----------------------------------------------------------------------------
    // 440 - 2*6 inset - 2 border - 17 - 8 padding = 403; the text column is that minus the 30 px
    // tile, the 28 px dismiss button and two 12 px gaps.
    let col = 440. - 12. - 2. - 17. - 8. - 30. - 28. - 24.;
    let specs = toast_specs();
    let mut buttons = Vec::new();
    let mut titles = Vec::new();
    for (i, (name, spec)) in specs.iter().enumerate() {
        for b in 0..spec.buttons.len() {
            buttons.push(t(format!("{name}: button {b}"), move || {
                toast_specs()[i].1.buttons[b].label.clone()
            }));
        }
        titles.push(t(format!("{name}: title"), move || {
            toast_specs()[i].1.title.clone()
        }));
    }
    v.push(
        Case::new(
            "Toast title (window height: 38 characters per line)",
            "440 - 12 - 2 - 25 - 30 - 28 - 24 = 319",
            col,
            ui,
            600,
            Overflow::Lines(2),
        )
        .texts(titles),
    );
    v.push(
        Case::new(
            "Toast action button",
            "text column 319 - 24 padding - 2 border - 14 icon - 6 gap",
            col - 24. - 2. - 14. - 6.,
            cap,
            400,
            one,
        )
        .texts(buttons),
    );

    // ---- confirmation dialog 520 -----------------------------------------------------------------
    // Detail rows: a 84 px key column (words wrap, a word must fit), 13 px.
    let mut keys = Vec::new();
    for k in row_label_keys() {
        let key = k.clone();
        keys.push(t(format!("row_label({k})"), move || {
            crate::daemon_text::row_label(&key)
        }));
    }
    v.push(
        Case::new(
            "Confirmation dialog detail key",
            "w(84), 13 px, wraps",
            84.,
            13.,
            400,
            Overflow::Lines(3),
        )
        .texts(keys),
    );
    // The footer: 520 - 2 border - 48 padding; Cancel (16 padding, 2 border) and the primary
    // button (18 padding, 2 border, an icon with its gap) 8 px apart.
    let primaries: Vec<(&str, Labeler)> = vec![
        (
            "Start recording",
            Box::new(|| cm_i18n::tr!("Start recording")),
        ),
        ("Publish video", Box::new(|| cm_i18n::tr!("Publish video"))),
        (
            "Publish to YouTube",
            Box::new(|| cm_i18n::tr!("Publish to {platform}", platform = "YouTube")),
        ),
        (
            "Delete capture",
            Box::new(|| cm_i18n::tr!("Delete capture")),
        ),
        ("Discard take", Box::new(|| cm_i18n::tr!("Discard take"))),
        (
            "Discard and restart",
            Box::new(|| cm_i18n::tr!("Discard and restart")),
        ),
        // LIB-2: the library folder questions the app asks itself, and the agent's version.
        (
            "Move my captures to the new folder",
            Box::new(|| cm_i18n::tr!("Move my captures to the new folder")),
        ),
        (
            "Start with an empty library there",
            Box::new(|| cm_i18n::tr!("Start with an empty library there")),
        ),
        (
            "Use that library",
            Box::new(|| cm_i18n::tr!("Use that library")),
        ),
        (
            "Use the new folder",
            Box::new(|| cm_i18n::tr!("Use the new folder")),
        ),
        ("Check again", Box::new(|| cm_i18n::tr!("Check again"))),
        (
            "Choose another folder",
            Box::new(|| cm_i18n::tr!("Choose another folder\u{2026}")),
        ),
        (
            "Restart CaptureMann",
            Box::new(|| cm_i18n::tr!("Restart CaptureMann")),
        ),
        (
            "Move to the Trash",
            Box::new(|| {
                cm_i18n::tr!(
                    "Move to {trash}",
                    trash = crate::platform_text::here(crate::platform_text::Term::Trash)
                )
            }),
        ),
        (
            "Move the library",
            Box::new(|| cm_i18n::tr!("Move the library")),
        ),
        (
            "Start a new library",
            Box::new(|| cm_i18n::tr!("Start a new library")),
        ),
    ];
    let mut footer = Case::new(
        "Confirmation dialog buttons (Cancel + primary)",
        "520 - 2 - 48 = 470",
        470.,
        ui,
        600,
        one,
    );
    for (name, f) in primaries {
        footer = footer.needed(format!("Cancel + {name}"), move || {
            let cancel = width(&cm_i18n::tr!("Cancel"), Face::Regular, ui) + 32. + 2.;
            let primary = width(&f(), Face::SemiBold, ui) + 36. + 2. + 16. + 8.;
            cancel + 8. + primary
        });
    }
    v.push(footer);

    // ---- Record sheet 600 ------------------------------------------------------------------------
    // Footer: 600 - 2 border - 44 padding = 554 for the left column (countdown line, caption and
    // keycaps, 12 px) and the buttons, 12 px apart. The left column gives way (it wraps), the
    // buttons do not: Cancel (16 padding, 2 border) and Start (18 padding, 2 border, a 16 px icon,
    // two 8 px gaps and the 20 px Enter chip) 10 px apart.
    v.push(
        Case::new(
            "Record sheet footer buttons (Cancel + Start)",
            "554 - 12 gap - 120 for the left column",
            554. - 12. - 120.,
            ui,
            600,
            one,
        )
        .needed("Cancel + Start recording", move || {
            let cancel = width(&cm_i18n::tr!("Cancel"), Face::Regular, ui) + 34.;
            let start = width(&cm_i18n::tr!("Start recording"), Face::SemiBold, ui)
                + 38.
                + 16.
                + 8.
                + 8.
                + 20.;
            cancel + 10. + start
        }),
    );
    // Live transcript panel (as wide as the audio bar): one-line texts that are cut when too long.
    let panel = crate::recording::hud_layout::bar_width_live(true, false, None, true) as f32;
    v.push(
        Case::new(
            "Live panel footer",
            "bar - 2 border - 12 padding - 16 footer padding",
            panel - 30.,
            cap,
            400,
            one,
        )
        .text("draft note", || {
            cm_i18n::tr!("A draft. The transcript made after you stop replaces it.")
        })
        .text("phrases left out", || {
            cm_i18n::trn!(
                "{n} phrase left out to protect the recording. The transcript after Stop has it.",
                "{n} phrases left out to protect the recording. The transcript after Stop has them.",
                12usize
            )
        }),
    );
    v.push(
        Case::new(
            "Live panel battery buttons",
            "bar - 2 border - 12 padding",
            panel - 14.,
            cap,
            600,
            one,
        )
        .needed("Wait until Stop + Keep reading", move || {
            let wait = width(&cm_i18n::tr!("Wait until Stop"), Face::SemiBold, cap);
            let keep = width(&cm_i18n::tr!("Keep reading"), Face::SemiBold, cap);
            wait + keep + 2. * 34. + 8.
        }),
    );
    // Countdown: the key hint under the disc, a pill with 10 px sides and a 1 px border.
    v.push(
        Case::new(
            "Countdown key hint",
            "window - 2 x 10 padding - 2 border",
            crate::recording::countdown::WINDOW_W as f32 - 22.,
            cap,
            400,
            one,
        )
        .text("countdown hint", || {
            crate::recording::countdown::hint(false)
        }),
    );
    v.push(
        Case::new(
            "Record sheet footer left column",
            "554 - 12 gap - 270 for the buttons, wraps",
            554. - 12. - 270.,
            cap,
            400,
            Overflow::Lines(3),
        )
        .text("countdown line", || {
            cm_i18n::tr!(
                "{secs} s countdown \u{00B7} Space skips, Esc cancels",
                secs = 3
            )
        })
        .text("Start or stop from anywhere", || {
            cm_i18n::tr!("Start or stop from anywhere")
        }),
    );
    // Kind tiles: three, 8 px apart, in 600 - 2 - 44 = 554.
    v.push(
        Case::new(
            "Record sheet kind tile",
            "(554 - 16) / 3 - 2 border",
            (554. - 16.) / 3. - 2.,
            13.5,
            500,
            one,
        )
        .texts(
            crate::recording::start::TargetKind::ALL
                .into_iter()
                .map(|k| t(format!("TargetKind::label({k:?})"), move || k.label())),
        ),
    );

    // ---- Record sheet > Window (R20) -------------------------------------------------------------
    // Search placeholder: 554 - 8 gap - ~56 keycaps - 8 gap - 130 for "Pick on screen" = 352 for the
    // field; 20 padding, 2 border, a 16 px icon and an 8 px gap leave 306. Cut by the field.
    v.push(
        Case::new(
            "Window list search placeholder",
            "554 - 8 - 56 - 8 - 130 - 46",
            306.,
            ui,
            400,
            one,
        )
        .text("Search {n} windows by title or app", || {
            cm_i18n::trn!(
                "Search {n} window by title or app",
                "Search {n} windows by title or app",
                22,
                n = 22
            )
        }),
    );
    // "Pick on screen": 12 padding twice, 2 border, a 14 px icon, a 7 px gap; the button may be 150.
    v.push(
        Case::new(
            "Window list Pick on screen button",
            "150 - 24 - 2 - 14 - 7",
            150. - 47.,
            12.5,
            400,
            one,
        )
        .text("Pick on screen", || cm_i18n::tr!("Pick on screen")),
    );
    // A row: 554 - 12 margin - 2 border - 24 padding - 12 scroll gutter = 504; thumbnail 64, badge
    // 20, radio 18 and three 12 px gaps leave 366 for the title column and the size text. The size
    // text is mono 11.5 and must leave the title at least 160.
    v.push(
        Case::new(
            "Window row size text",
            "366 - 160 for the title",
            206.,
            11.5,
            400,
            one,
        )
        .text("size, external", || {
            cm_i18n::tr!("{size} \u{00B7} External", size = "3840 \u{00D7} 2160")
        }),
    );
    // Group headers: uppercase 11.5 semibold in a 554 - 12 - 28 wide row.
    v.push(
        Case::new(
            "Window list group header",
            "554 - 2 - 28",
            524.,
            11.5,
            600,
            one,
        )
        .text("Last used", || {
            cm_i18n::tr_ctx!("window list", "Last used").to_uppercase()
        })
        .text("Front to back", || {
            cm_i18n::tr_ctx!("window list", "Front to back").to_uppercase()
        }),
    );
    // ---- Library header (S037) -----------------------------------------------------------------
    // The search placeholder: a 300 px field (320 at most) minus 13 + 13 padding, 2 border, a 16 px
    // icon and 8 gap, and the keycap on the right (Ctrl+F in mono 12, 7 + 7 padding, 2 border, about
    // 64) with an 8 px gap. Cut by the field (`truncate`).
    v.push(
        Case::new(
            "Library search placeholder",
            "300 - 26 - 2 - 16 - 8 - 64 - 8",
            300. - 26. - 2. - 16. - 8. - 64. - 8.,
            13.,
            400,
            Overflow::Ellipsis,
        )
        .texts(
            [
                crate::library::Filter::All,
                crate::library::Filter::Recordings,
                crate::library::Filter::Screenshots,
                crate::library::Filter::Audio,
                crate::library::Filter::Guides,
            ]
            .into_iter()
            .map(|f| {
                t(format!("search_placeholder({f:?})"), move || {
                    crate::library::search_placeholder(f)
                })
            }),
        ),
    );
    // A status chip: 12 padding twice, 2 border, a 15 px icon, a 7 px gap, the label (13), a 7 px
    // gap and a three digit count (about 24). The chips wrap, so each must fit alone in the 560 px
    // of the narrowest main area.
    v.push(
        Case::new(
            "Library filter chip",
            "560 (chips wrap)",
            560.,
            13.,
            400,
            one,
        )
        .needed("widest chip with a three digit count", || {
            crate::library::Chip::ALL
                .iter()
                .map(|c| width(&c.label(), Face::Regular, 13.) + 24. + 2. + 15. + 7. + 7. + 24.)
                .fold(0., f32::max)
        }),
    );
    // Include chips wrap, so each must fit alone in 554: 10 + 15 icon + 8 gap + label (13) + 8 gap
    // + 13 icon + 12 padding + 2 border.
    v.push(
        Case::new("Include chip", "554 (chips wrap)", 554., 13., 400, one)
            .needed("longest of the three chips", || {
                ["Webcam bubble", "Microphone", "System audio"]
                    .iter()
                    .map(|l| {
                        let label = match *l {
                            "Webcam bubble" => cm_i18n::tr!("Webcam bubble"),
                            "Microphone" => cm_i18n::tr!("Microphone"),
                            _ => cm_i18n::tr!("System audio"),
                        };
                        width(&label, Face::Regular, 13.) + 10. + 15. + 8. + 8. + 13. + 12. + 2.
                    })
                    .fold(0., f32::max)
            })
            // The three chips and the "Include" label side by side: reported, they wrap when short.
            .needed("all three in one row", || {
                let w = |l: String| width(&l, Face::Regular, 13.) + 68.;
                w(cm_i18n::tr!("Webcam bubble"))
                    + w(cm_i18n::tr!("Microphone"))
                    + w(cm_i18n::tr!("System audio"))
                    + 16.
                    + 50.
            }),
    );

    // ---- annotation editor inspector 300 ---------------------------------------------------------
    // 300 - 2 border - 32 padding = 266; the status pill adds 20 padding, 2 border, 12 icon, 6 gap.
    v.push(
        Case::new(
            "Annotation inspector status pill",
            "266 - 20 - 2 - 12 - 6",
            266. - 40.,
            cap,
            400,
            one,
        )
        .text("All changes saved", || cm_i18n::tr!("All changes saved"))
        .text("Saving", || cm_i18n::tr!("Saving\u{2026}")),
    );
    // Accept all + Dismiss wrap, so each button must fit alone: 266, 18/16 padding, 2 border.
    v.push(
        Case::new(
            "Annotation inspector button",
            "266 - 2 border - 36 padding",
            266. - 38.,
            ui,
            600,
            one,
        )
        .text("Accept all", || cm_i18n::tr!("Accept all"))
        .text("Accept", || cm_i18n::tr_ctx!("button", "Accept"))
        .text("Dismiss", || cm_i18n::tr_ctx!("button", "Dismiss")),
    );

    // ---- annotation editor, 0.3.3 tools (the 300 px inspector, 266 px of room) -------------------
    // Callout style and Spotlight outside: two flex-1 segments with a 6 px gap, 1 px border and
    // text centred: (266 - 6) / 2 - 2 = 128.
    v.push(
        Case::new(
            "Callout style switch",
            "(266 - 6) / 2 - 2 border",
            128.,
            13.,
            400,
            one,
        )
        .text("Bubble", || cm_i18n::tr_ctx!("callout style", "Bubble"))
        .text("Box", || cm_i18n::tr_ctx!("callout style", "Box")),
    );
    v.push(
        Case::new(
            "Spotlight outside switch",
            "(266 - 6) / 2 - 2 border",
            128.,
            13.,
            400,
            one,
        )
        .text("Dim", || cm_i18n::tr_ctx!("spotlight outside", "Dim"))
        .text("Blur", || cm_i18n::tr_ctx!("spotlight outside", "Blur")),
    );
    // + Rectangle / + Ellipse wrap, so each must fit alone: 266 - 2 border - 32 padding - 16 icon
    // - 8 gap.
    v.push(
        Case::new(
            "Spotlight add hole buttons",
            "266 - 2 - 32 - 16 - 8",
            208.,
            ui,
            600,
            one,
        )
        .text("+ Rectangle", || cm_i18n::tr!("+ Rectangle"))
        .text("+ Ellipse", || cm_i18n::tr!("+ Ellipse")),
    );
    // The BEFORE / AFTER tiles of the stamp picker: two flex-1 tiles, 6 px gap, 1 px border, 8 px
    // breathing room each side: (266 - 6) / 2 - 2 - 16 = 112. Shown in capitals.
    v.push(
        Case::new(
            "Stamp word tile",
            "(266 - 6) / 2 - 2 border - 16",
            112.,
            12.,
            600,
            one,
        )
        .text("Before", || {
            crate::editor::tools::StampWord::Before
                .text()
                .to_uppercase()
        })
        .text("After", || {
            crate::editor::tools::StampWord::After.text().to_uppercase()
        }),
    );
    // A group menu row: 220 wide, 6 px padding each side, 8 px row padding each side, 16 px icon,
    // two 8 px gaps and the key chip (about 28): 220 - 12 - 16 - 16 - 16 - 28 = 132.
    v.push(
        Case::new(
            "Tool group menu item",
            "220 - 12 - 16 - 16 icon - 16 gaps - 28 key",
            132.,
            13.,
            400,
            one,
        )
        .text("Select", || crate::editor::Tool::Select.label())
        .text("Select text", || crate::editor::Tool::SelectText.label())
        .text("Arrow", || crate::editor::Tool::Arrow.label())
        .text("Line", || crate::editor::Tool::Line.label())
        .text("Rectangle", || crate::editor::Tool::Rect.label())
        .text("Ellipse", || crate::editor::Tool::Ellipse.label())
        .text("Text", || crate::editor::Tool::Text.label())
        .text("Callout", || crate::editor::Tool::Callout.label())
        .text("Step badge", || crate::editor::Tool::Step.label())
        .text("Stamp", || crate::editor::Tool::Stamp.label())
        .text("Spotlight", || crate::editor::Tool::Spotlight.label())
        .text("Blur", || crate::editor::Tool::Blur.label())
        .text("Pixelate", || crate::editor::Tool::Pixelate.label()),
    );
    // Editor view pill (ANN-5): the Copy text button is 8 px side padding, 1 px border, a 16 px icon
    // and a 6 px gap; the pill wraps, so the button may be as wide as the pill. The reviewed
    // Vietnamese "Đang nhận dạng văn bản…" is 144 px, so the pinned button width is 190 px (it was 150).
    v.push(
        Case::new(
            "Editor Copy text button",
            "190 - 16 padding - 2 border - 16 icon - 6 gap",
            190. - 40.,
            cap,
            400,
            one,
        )
        .text("Copy text", || cm_i18n::tr!("Copy text"))
        .text("Reading text", || cm_i18n::tr!("Reading text\u{2026}")),
    );
    // Settings -> Shortcuts header button (R16): 32 px, 12 px side padding, 1 px border, a 14 px
    // icon and its gap; the header wraps, so the button must fit alone in a 260 px room.
    v.push(
        Case::new(
            "Shortcuts reset button",
            "260 - 24 padding - 2 border - 14 icon - 6 gap",
            260. - 46.,
            cap,
            400,
            one,
        )
        .text("Reset to defaults", || cm_i18n::tr!("Reset to defaults")),
    );
    // Publish footer progress row: Cancel / Cancelling... are 40 px secondary buttons with 16 px
    // padding and a border, in the 150 px the status text leaves free on the narrowest page.
    v.push(
        Case::new(
            "Publish cancel button",
            "150 - 32 padding - 2 border",
            150. - 34.,
            ui,
            600,
            one,
        )
        .text("Cancel", || cm_i18n::tr_ctx!("button", "Cancel"))
        .text("Cancelling", || {
            cm_i18n::tr_ctx!("button", "Cancelling\u{2026}")
        }),
    );
    // The progress line while a cancel is pending shares the row with the button.
    v.push(
        Case::new(
            "Publish cancelling line",
            "240 min width",
            240.,
            ui,
            400,
            one,
        )
        .text("Cancelling", || cm_i18n::tr!("Cancelling\u{2026}")),
    );

    // ---- window picker (R19): 1000 wide, rail 230, main column 1000 - 230 - 36 = 734 ---------------
    // A rail row: 230 - 20 container padding - 20 row padding = 190, less the 22 px tile, a 10 px
    // gap each side of the label and a two-digit count (about 18 px).
    v.push(
        Case::new(
            "Window picker rail row (All windows)",
            "190 - 22 tile - 10 - 10 gaps - 18 count",
            190. - 22. - 20. - 18.,
            13.5,
            400,
            one,
        )
        .text("All windows", crate::ui::window_picker::all_windows),
    );
    // The toolbar line above the cards: the main column less the clock icon (13 + 8 gap) and the
    // Grid / List toggle (2 x 28 + 2 + 6 padding + 2 border + 8 gap).
    v.push(
        Case::new(
            "Window picker sort hint",
            "734 - 21 icon - 74 toggle - 8 gap",
            734. - 21. - 74. - 8.,
            cap,
            400,
            one,
        )
        .text("blank query", || crate::ui::window_picker::sort_hint(true))
        .text("with a query", || {
            crate::ui::window_picker::sort_hint(false)
        }),
    );
    // The dashed note under the cards: 734 - 28 padding - 2 border - 14 icon - 10 gap.
    v.push(
        Case::new(
            "Window picker match note",
            "734 - 28 - 2 - 14 - 10",
            734. - 54.,
            12.5,
            400,
            one,
        )
        .text("match_note", crate::ui::window_picker::match_note),
    );
    // The display filter segments sit on the search row, which keeps 1000 - 36 padding - 34 tile
    // - 24 gaps for the field, the count and the control: the control (3 segments) must not push
    // the field out, so each label stays short.
    v.push(
        Case::new(
            "Window picker display segment",
            "segment 10 padding each side, 13 icon, 6 gap: label room 140",
            140.,
            12.5,
            400,
            one,
        )
        .text(
            "All displays",
            crate::ui::window_picker::filter_all_displays,
        )
        .text("Built-in", crate::ui::window_picker::filter_built_in)
        .text("External", crate::ui::window_picker::filter_external),
    );

    // ---- Quick Capture bar (QC-1): icon buttons carry no text; the texts are the action's two ----
    // lines, the popover's rows and buttons (360 px wide, 8 px padding, 1 px border).
    use crate::quick::place::{bar as qc_bar, POP_W};
    // The action button: 1 px border each side, 12 px left and 8 px right padding, the 16 px icon
    // and the 22 px Enter keycap with an 8 px gap each. "Capture" and "Record" are one line at 14
    // px semibold; the preset name under them is cut with an ellipsis.
    v.push(
        Case::new(
            "Quick Capture action button",
            "140 - 2 border - 20 padding - 16 icon - 22 keycap - 2*8 gaps",
            qc_bar::ACTION_W as f32 - 2. - 20. - 16. - 22. - 16.,
            ui,
            600,
            one,
        )
        .text("Capture", || tr_ctx!("quick capture action", "Capture"))
        .text("Record", || tr_ctx!("quick capture action", "Record")),
    );
    // The picker's links: 360 - 2 border - 16 padding, then 10 px padding each side, the 14 px
    // icon and an 8 px gap.
    v.push(
        Case::new(
            "Quick Capture picker link",
            "360 - 18 - 20 - 14 icon - 8 gap",
            POP_W as f32 - 18. - 20. - 14. - 8.,
            ui - 1.,
            400,
            one,
        )
        .text("Save current as preset", || {
            tr_ctx!("preset picker", "Save current as preset\u{2026}")
        })
        .text("Edit presets", || {
            tr_ctx!("preset picker", "Edit presets\u{2026}")
        }),
    );
    // A value of the Delay or Countdown menu: four share the row with 8 px gaps, 1 px border.
    let values: Vec<(String, Labeler)> = [0u32, 3, 5, 10]
        .into_iter()
        .map(|n| {
            (
                n.to_string(),
                Box::new(move || crate::quick::state::seconds_text(n)) as Labeler,
            )
        })
        .collect();
    v.push(
        Case::new(
            "Quick Capture value menu button",
            "(360 - 18 - 3*8) / 4 - 2 border",
            (POP_W as f32 - 18. - 24.) / 4. - 2.,
            ui,
            400,
            one,
        )
        .texts(values),
    );
    // The name screen's two buttons share the row with an 8 px gap.
    v.push(
        Case::new(
            "Quick Capture name screen buttons",
            "(360 - 18 - 8) / 2",
            (POP_W as f32 - 18. - 8.) / 2.,
            ui,
            600,
            one,
        )
        .text("Cancel", || tr_ctx!("button", "Cancel"))
        .text("Save preset", || tr_ctx!("button", "Save preset")),
    );
    // The corner badge of a value button (9 px mono, 44 px button, 3 px from the corner).
    let mut badge = Case::new(
        "Quick Capture value badge",
        "44 - 2*3 corner - 4 for the icon's column",
        44. - 6. - 4.,
        9.,
        400,
        one,
    )
    .text("3s", || {
        crate::quick::state::seconds_badge(3).unwrap_or_default()
    })
    .text("10s", || {
        crate::quick::state::seconds_badge(10).unwrap_or_default()
    });
    badge.mono = true;
    v.push(badge);

    v
}

#[test]
fn english_and_vietnamese_labels_fit_their_controls() {
    let rows = rows(&cases());
    assert!(rows.len() > 60, "only {} labels measured", rows.len());
    if std::env::var("LAYOUT_WIDTH_ALL").is_ok() {
        for r in &rows {
            println!(
                "{:<48} {:<40} avail {:>5.0} en {:>4} vi {:>4} xa {:>4}  {} / {} / {}",
                r.control,
                r.what,
                r.avail,
                shown(&r.en),
                shown(&r.vi),
                shown(&r.xa),
                r.ve.word(),
                r.vv.word(),
                r.vx.word()
            );
        }
    }
    let bad: Vec<String> = rows
        .iter()
        .filter(|r| r.ve == Verdict::Overflows || r.vv == Verdict::Overflows)
        .map(|r| {
            format!(
                "{} / {}: room {:.0} px, English {:.0} px {:?}, Vietnamese {:.0} px {:?}",
                r.control, r.what, r.avail, r.en.px, r.en.text, r.vi.px, r.vi.text
            )
        })
        .collect();
    assert!(
        bad.is_empty(),
        "a label does not fit its control (shorten the wording, let it wrap, or change the pinned \
         size and its test together; locales/README.md, \"Layout: long translations\"):\n  {}",
        bad.join("\n  ")
    );
}

/// The accessor of a case is a real label, not an empty string (a typo would measure nothing).
#[test]
fn every_measured_label_has_text() {
    for r in rows(&cases()) {
        if r.en.text.is_empty() && r.en.px == 0. {
            panic!("{} / {}: nothing measured", r.control, r.what);
        }
        if !r.en.text.is_empty() {
            assert!(r.en.px > 0., "{} / {}", r.control, r.what);
        }
    }
}

/// The pseudo-locale is about 30 percent longer: the measure sees it.
#[test]
fn the_pseudo_locale_is_wider_than_english() {
    let rows = rows(&cases());
    let texts: Vec<&Row> = rows.iter().filter(|r| !r.en.text.is_empty()).collect();
    let wider = texts.iter().filter(|r| r.xa.px > r.en.px * 1.2).count();
    assert!(wider * 10 >= texts.len() * 8, "{wider} of {}", texts.len());
}

// ---- the sizes the code estimates from character counts --------------------------------------------

/// The toast window is sized from `estimate_height`: one line of title, 48 characters per line of
/// body, two buttons per row. The real text must not need more.
#[test]
fn toast_height_estimates_hold_in_every_language() {
    let col = 440. - 12. - 2. - 17. - 8. - 30. - 28. - 24.;
    for lang in [Lang::En, Lang::Vi, Lang::EnXa] {
        for (name, _) in toast_specs() {
            let spec = with_language(lang, || {
                toast_specs()
                    .into_iter()
                    .find(|(n, _)| *n == name)
                    .expect("spec")
                    .1
            });
            let title_lines = lines(&spec.title, Face::SemiBold, 14., col);
            let body_lines = spec
                .body
                .as_deref()
                .and_then(|b| lines(b, Face::Regular, 13., col));
            // The estimate: the title wraps at 38 characters, the body at 48.
            if lang != Lang::EnXa {
                let est = spec.title.chars().count().div_ceil(38).max(1);
                assert!(
                    title_lines.is_some_and(|n| n <= est),
                    "{lang:?} {name}: the title needs {title_lines:?} lines, the estimate allows {est}"
                );
            }
            if let (Some(b), Some(n)) = (&spec.body, body_lines) {
                let est = b
                    .split('\n')
                    .map(|l| l.chars().count().div_ceil(48).max(1))
                    .sum::<usize>();
                if lang != Lang::EnXa {
                    assert!(
                        n <= est,
                        "{lang:?} {name}: body needs {n} lines, the estimate allows {est}"
                    );
                }
            }
            // The estimate allows two buttons per row.
            if lang != Lang::EnXa && !spec.buttons.is_empty() {
                let w: Vec<f32> = spec
                    .buttons
                    .iter()
                    .map(|b| width(&b.label, Face::Regular, 12.) + 24. + 2. + 20.)
                    .collect();
                let mut rows_needed = 1;
                let mut used = 0.;
                for x in &w {
                    if used > 0. && used + 8. + x > col {
                        rows_needed += 1;
                        used = *x;
                    } else {
                        used += if used > 0. { 8. + x } else { *x };
                    }
                }
                assert!(
                    rows_needed <= spec.buttons.len().div_ceil(2),
                    "{lang:?} {name}: the buttons need {rows_needed} rows"
                );
            }
        }
    }
}

/// The Record sheet and the confirmation dialog are sized from character counts too: the hint of a
/// source row (74 characters per line, `ROW_HINT_CHARS`) and the dialog summary (60 per line).
#[test]
fn sheet_and_dialog_height_estimates_hold_in_every_language() {
    let hints: Vec<(&str, Labeler)> = vec![
        (
            "camera hint (preview on)",
            Box::new(|| {
                cm_i18n::tr!(
                    "Live preview on screen. Drag it anywhere; it stays out of the recording."
                )
            }),
        ),
        (
            "camera hint (preview off)",
            Box::new(|| cm_i18n::tr!("A circle with your face on the recording.")),
        ),
        (
            "mic hint",
            Box::new(|| cm_i18n::tr!("System default input")),
        ),
        (
            "system audio hint",
            Box::new(|| cm_i18n::tr!("Sounds from apps, without your own")),
        ),
    ];
    // 554 - 32 row padding - 34 tile - 2*12 gaps - 44 switch = 420 px, 12.5 px text.
    for lang in [Lang::En, Lang::Vi] {
        for (name, f) in &hints {
            let text = with_language(lang, f);
            let est = text.chars().count().div_ceil(74).max(1);
            let need = lines(&text, Face::Regular, 12.5, 420.);
            assert!(
                need.is_some_and(|n| n <= est),
                "{lang:?} {name}: {text:?} needs {need:?} lines, the sheet reserves {est}"
            );
        }
        // The dialog summary: 520 - 48 padding = 472 px at 14 px, 60 characters per line.
        let summaries = with_language(lang, || {
            vec![
                crate::confirm::delete_dialog("x").summary,
                crate::confirm::discard_dialog(true, "0:10", None).summary,
                crate::confirm::discard_dialog(false, "0:10", None).summary,
                crate::ui::settings::reset::reset_dialog(&[]).summary,
                // AGT-2.AC9, AC11, AC13: the Agents page's own questions and the generic dialog.
                crate::confirm::loosen_start_dialog().summary,
                crate::confirm::reset_tools_dialog(1).summary,
                crate::confirm::reset_tools_dialog(7).summary,
                crate::daemon_text::confirm_summary(
                    "tool_ask_first",
                    &serde_json::json!({
                        "tool": "set_reframe", "title": "Set reframe",
                        "client": "claude-desktop", "lines": [], "omitted": 0,
                    }),
                    "",
                ),
            ]
            .into_iter()
            .chain(
                crate::library_move::all_dialogs_for_tests()
                    .into_iter()
                    .map(|d| d.summary),
            )
            .collect::<Vec<_>>()
        });
        for text in summaries {
            let est = text.chars().count().div_ceil(60).max(1);
            let need = lines(&text, Face::Regular, 14., 472.);
            assert!(
                need.is_some_and(|n| n <= est),
                "{lang:?}: {text:?} needs {need:?} lines, the dialog reserves {est}"
            );
        }
        // The title row: 520 - 48 padding - 44 tile - 14 gap = 414 px at 17 px semibold (the
        // agent chip, when there is one, takes more; `dialog_height` allows for both).
        let titles = with_language(lang, || {
            vec![
                crate::confirm::loosen_start_dialog().title,
                crate::confirm::reset_tools_dialog(4).title,
            ]
        });
        for text in titles {
            let est = text.chars().count().div_ceil(36).max(1);
            let need = lines(&text, Face::SemiBold, 17., 414.);
            assert!(
                need.is_some_and(|n| n <= est),
                "{lang:?}: {text:?} needs {need:?} lines, the dialog reserves {est}"
            );
        }
    }
}

/// `LAYOUT_WIDTH_REPORT=<file>` writes the table of `design/i18n-STATUS-overflow.md`: per control
/// the label with the largest Vietnamese width. Without the variable it only checks that the table
/// can be built.
#[test]
fn the_report_table_can_be_written() {
    let rows = rows(&cases());
    let mut controls: Vec<&'static str> = Vec::new();
    for r in &rows {
        if !controls.contains(&r.control) {
            controls.push(r.control);
        }
    }
    let mut md = String::from(
        "| Control | Room (px) | Worst label | English px | Vietnamese px | Pseudo px | Vi / room | Labels | Verdict (Vietnamese; pseudo) | Room worked out from |\n\
         |---|---:|---|---:|---:|---:|---:|---:|---|---|\n",
    );
    for c in controls {
        let group: Vec<&Row> = rows.iter().filter(|r| r.control == c).collect();
        let worst = group
            .iter()
            .max_by(|a, b| a.vi.px.total_cmp(&b.vi.px))
            .expect("a group has a row");
        let name = if worst.vi.text.is_empty() {
            worst.what.clone()
        } else {
            worst.vi.text.chars().take(36).collect::<String>()
        };
        md.push_str(&format!(
            "| {} | {:.0} | {} | {:.0} | {:.0} | {:.0} | {:.2} | {} | {}; {} | {} |\n",
            c,
            worst.avail,
            name.replace('|', "/"),
            worst.en.px,
            worst.vi.px,
            worst.xa.px,
            worst.vi.px / worst.avail.max(1.),
            group.len(),
            worst.vv.word(),
            worst.vx.word(),
            worst.geometry,
        ));
    }
    assert!(md.lines().count() > 10);
    if let Ok(path) = std::env::var("LAYOUT_WIDTH_REPORT") {
        std::fs::write(path, md).expect("write the report");
    }
}

/// The audio start sheet (VOC-1) is sized from fixed line counts: a preset blurb has 3 lines in a
/// 110 px card and the system audio hint 2 lines (`AudioSheetModel::heights`). The body scrolls,
/// so a longer text costs scrolling, never a hidden button; this keeps the estimate honest.
#[test]
fn audio_sheet_height_estimates_hold_in_every_language() {
    use crate::recording::audio_sheet::{AudioSheetModel, Preset, AUDIO_SHEET_WIDTH};
    let card = (AUDIO_SHEET_WIDTH as f32 - 44. - 32.) / 5. - 24. - 2.;
    // 760 - 44 body padding - 28 row padding - 32 tile - 24 gaps - 44 switch.
    let hint_w = AUDIO_SHEET_WIDTH as f32 - 44. - 28. - 32. - 24. - 44.;
    for lang in [Lang::En, Lang::Vi] {
        for p in Preset::ALL {
            let blurb = with_language(lang, || p.blurb());
            let need = lines(&blurb, Face::Regular, 11.5, card);
            assert!(
                need.is_some_and(|n| n <= 3),
                "{lang:?} {p:?}: {blurb:?} needs {need:?} lines, the sheet reserves 3"
            );
            let title = with_language(lang, || p.title());
            let need = lines(&title, Face::of(false, 600), 13., card);
            assert!(
                need.is_some_and(|n| n <= 2),
                "{lang:?} {p:?}: {title:?} needs {need:?} title lines, the sheet reserves 2"
            );
        }
        for platform in [Platform::Mac, Platform::Windows] {
            let hint = with_language(lang, || AudioSheetModel::system_hint(platform));
            let need = lines(&hint, Face::Regular, 12., hint_w);
            assert!(
                need.is_some_and(|n| n <= 2),
                "{lang:?}: {hint:?} needs {need:?} lines, the sheet reserves 2"
            );
        }
    }
}

/// 0.3.7 SB-2: the chord printed under a mode (Geist Mono 8.5) fits the 32 px cell in every
/// default and with a longer rebinding such as Option+Shift+F12; the tooltip names fit the 200 px
/// tooltip on one line in English and Vietnamese.
#[test]
fn mode_row_chords_and_tooltip_names_fit() {
    for platform in [Platform::Mac, Platform::Windows, Platform::Linux] {
        for e in crate::nav::modes(&ShortcutMap::defaults(platform), platform) {
            let px = key_w(&e.printed(), 8.5, 0., 0.);
            assert!(px <= 32., "{platform:?} {:?}: {px:.1} px", e.mode);
        }
    }
    let px = key_w("\u{2325}\u{21E7}F12", 8.5, 0., 0.);
    assert!(px <= 32., "{px:.1} px");
    for mode in crate::nav::DockMode::ALL {
        for lang in [Lang::En, Lang::Vi] {
            let name = with_language(lang, || mode.tip_name());
            let px = width(&name, Face::of(false, 600), 12.5);
            assert!(px <= 200. - 24. - 2., "{name:?}: {px:.0} px");
        }
    }
}

/// Design S24: the Preview label is never truncated. Each size's label fits where it goes, in
/// English, Vietnamese ("Xem trước") and with 40 percent more text: the XS tag inside a dock tile
/// (the half row of the sidebar, less the 4 px it overhangs), the S label after a launcher title
/// and the M label next to a page title. The dock tile's two label lines also fit in Vietnamese.
#[test]
fn the_preview_label_fits_where_it_goes_in_every_language() {
    use crate::ui::preview_label::{self as pl, Size};
    let tile_w = (crate::theme::scale::SIDEBAR_W - 24. - 2. - 16. - 6.) / 2.;
    for lang in [Lang::En, Lang::Vi] {
        let label = with_language(lang, pl::label_text);
        for (size, room) in [(Size::Xs, tile_w - 8.), (Size::S, 120.), (Size::M, 160.)] {
            let m = pl::metrics(size);
            let text = width(&label, Face::of(false, 600), m.font);
            let whole = text + 2. * m.pad_x + 2. + m.icon.map_or(0., |i| i + 4.);
            assert!(
                whole * 1.4 <= room,
                "{lang:?} {size:?}: {label:?} {whole:.0} px x 1.4 > {room:.0}"
            );
        }
    }
}
