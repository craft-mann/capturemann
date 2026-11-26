//! The states of the 0.3.8 audio editor (design page "0.3.8 Audio", boards A1 to A3), without a
//! window: for each state the words it shows, in English, and how they fit the room they have in
//! English, Vietnamese and the pseudo-locale (the same measuring as `layout_width_tests`, with the
//! Geist fonts). The states are playing, naming, pause review and after the review. What the
//! screen looks like is not checked here: nobody has looked at it yet.

use cm_core::MediaTime;
use cm_i18n::{with_language, Lang};

use super::pause_bar::{bar_text, BarText};
use super::player_row::{chord, clock_pair, review_label, shortcut_rows, undo_chord};
use crate::recedit::pause_review::{threshold_label, Pause, Review, THRESHOLDS};
use crate::recedit::transcript_view::{colour_names, follow_texts, naming_texts, Follow};
use crate::shortcuts::Platform;
use crate::text_metrics_tests::{lines, width, Face};

const LANGS: [Lang; 3] = [Lang::En, Lang::Vi, Lang::EnXa];

fn t(ms: i64) -> MediaTime {
    MediaTime::from_millis(ms)
}

fn five() -> Vec<Pause> {
    [
        (78_000, 79_800),
        (100_000, 101_600),
        (130_000, 132_100),
        (200_000, 203_200),
        (300_000, 301_300),
    ]
    .iter()
    .map(|&(a, b)| Pause {
        start: t(a),
        end: t(b),
    })
    .collect()
}

/// The playing state (board A2): the chip, the hint and the clock.
#[test]
fn the_playing_state_says_what_the_design_says() {
    with_language(Lang::En, || {
        // Board A1: with words drawn with a dotted line the hint says what the line means.
        let chip = follow_texts(Follow::On, true, true);
        assert_eq!(chip.chip.as_deref(), Some("Following playback"));
        assert_eq!(
            chip.hint,
            "Scroll to stop following \u{00B7} words with a dotted line may be misheard"
        );
        assert_eq!(
            clock_pair(t(47_600), t(370_800)),
            ("0:47.6".to_owned(), "6:10.8".to_owned())
        );
    });
}

/// The naming state (board A2): the heading, the count and the six colours in order.
#[test]
fn the_naming_state_counts_the_turns_and_names_the_six_colours() {
    with_language(Lang::En, || {
        let n = naming_texts(41);
        assert_eq!(n.link, "Name this speaker");
        assert_eq!(n.renames, "Renames 41 turns");
        assert_eq!(
            colour_names(),
            ["Blue", "Green", "Amber", "Pink", "Violet", "Sky"]
        );
    });
}

/// The pause review (board A3): the title, the detail, Cut all and the thresholds.
#[test]
fn the_pause_review_state_says_what_the_design_says() {
    with_language(Lang::En, || {
        let r = Review::open(&five(), 1.0, t(370_800));
        let BarText::Reviewing(text) = bar_text(&r, t(370_800)) else {
            panic!("reviewing")
        };
        assert_eq!(text.title, "Pause 1 of 5");
        assert_eq!(text.detail, "1.8 s at 1:18");
        assert_eq!(text.cut_all, "Cut all 5");
        assert_eq!(review_label(5), "Review 5 pauses");
        let labels: Vec<String> = THRESHOLDS.iter().map(|v| threshold_label(*v)).collect();
        assert_eq!(labels, ["1 s", "1.5 s", "2 s", "3 s"]);
    });
}

/// After the review (board A3).
#[test]
fn the_after_the_review_state_says_what_the_design_says() {
    with_language(Lang::En, || {
        let mut r = Review::open(&five(), 1.0, t(370_800));
        r.keep();
        r.cut_all();
        let BarText::Done(d) = bar_text(&r, t(363_500)) else {
            panic!("done")
        };
        assert_eq!(d.heading, "After the review");
        assert_eq!(d.counts, "4 pauses cut, 1 kept \u{00B7} 7.3 s shorter");
        assert_eq!(d.lengths, "6:10.8 \u{2192} 6:03.5");
        assert_eq!(undo_chord(Platform::Mac), "\u{2318}Z");
        assert_eq!(undo_chord(Platform::Windows), "Ctrl+Z");
    });
}

/// Every text of the four states in every language: the pieces that cannot wrap (the title and
/// the detail of the review bar, the chip) fit the room they have, and the pieces that wrap
/// (hints, notes, the labels of the list of keys) need at most two lines there.
///
/// The rooms: the review bar is at least 480 px wide inside the editor (a window of 960 pt with
/// the 400 px panel leaves more), and its text column and buttons wrap onto new lines; the chip is
/// one line of 12 px text in a row that wraps; a line of the list of keys is 250 px wide with its
/// keycaps before the label.
#[test]
fn every_text_of_the_states_fits_in_english_vietnamese_and_the_pseudo_locale() {
    for lang in LANGS {
        with_language(lang, || {
            let r = Review::open(&five(), 1.0, t(370_800));
            let BarText::Reviewing(text) = bar_text(&r, t(370_800)) else {
                panic!("reviewing")
            };
            // The title is 14 px semibold, the detail 12 px mono; they sit in a column that does
            // not wrap, beside buttons that wrap to the next line: at most 240 px each.
            assert!(
                width(&text.title, Face::SemiBold, 14.0) <= 240.0,
                "{lang:?}: {}",
                text.title
            );
            assert!(
                width(&text.detail, Face::MonoRegular, 12.0) <= 240.0,
                "{lang:?}: {}",
                text.detail
            );
            // The buttons are as wide as their text; no button may be wider than a row (480 px).
            let button = |label: &str| width(label, Face::Regular, 14.0) + 24.0 + 60.0;
            for label in [
                cm_i18n::tr!("Hear it"),
                cm_i18n::tr!("Keep"),
                cm_i18n::tr!("Cut"),
                text.cut_all.clone(),
                review_label(12),
            ] {
                assert!(button(&label) <= 480.0, "{lang:?}: {label}");
            }
            // The chip and the hint.
            for follow in [Follow::On, Follow::Off] {
                let f = follow_texts(follow, true, true);
                let chip = f.chip.unwrap();
                assert!(
                    width(&chip, Face::Regular, 12.0) + 30.0 <= 240.0,
                    "{lang:?}: {chip}"
                );
                assert!(
                    lines(&f.hint, Face::Regular, 12.0, 320.0).is_some_and(|n| n <= 2),
                    "{lang:?}: {}",
                    f.hint
                );
            }
            // The naming form: the count shares a row with Cancel and Save and may wrap.
            let n = naming_texts(141);
            assert!(
                lines(&n.renames, Face::Regular, 12.0, 160.0).is_some_and(|k| k <= 2),
                "{lang:?}: {}",
                n.renames
            );
            // After the review: the counts line wraps beside the lengths; the note is under it.
            let mut done = Review::open(&five(), 1.0, t(370_800));
            done.cut_all();
            let BarText::Done(d) = bar_text(&done, t(363_500)) else {
                panic!("done")
            };
            assert!(
                lines(&d.counts, Face::Regular, 14.0, 300.0).is_some_and(|k| k <= 2),
                "{lang:?}: {}",
                d.counts
            );
            assert!(
                lines(&d.note, Face::Regular, 12.0, 440.0).is_some_and(|k| k <= 2),
                "{lang:?}: {}",
                d.note
            );
            // The list of keys: 250 px per line, the keycaps (11 px mono, 14 px of padding each)
            // first, then the label, which may take two lines.
            for platform in [Platform::Mac, Platform::Windows] {
                for row in shortcut_rows(platform) {
                    let caps: f32 = row
                        .keys
                        .iter()
                        .map(|k| width(k, Face::MonoRegular, 11.0).max(8.0) + 14.0 + 4.0)
                        .sum();
                    let room = 250.0 - caps - 8.0;
                    assert!(
                        lines(&row.what, Face::Regular, 12.0, room).is_some_and(|k| k <= 2),
                        "{lang:?} {platform:?}: {} in {room:.0} px",
                        row.what
                    );
                }
            }
            // The chords are in the style of the system.
            assert_eq!(
                chord(&["\u{21E7}", "\u{2318}", "Z"], Platform::Mac),
                "\u{21E7}\u{2318}Z"
            );
            assert_eq!(
                chord(&["Ctrl", "Shift", "Z"], Platform::Linux),
                "Ctrl+Shift+Z"
            );
        });
    }
}

/// Every new string has a Vietnamese translation (the app falls back to English otherwise and the
/// state would read half in one language): the Vietnamese of each state's texts differs from the
/// English.
#[test]
fn the_states_have_vietnamese_texts() {
    let r = Review::open(&five(), 1.0, t(370_800));
    let en = with_language(Lang::En, || bar_text(&r, t(370_800)));
    let vi = with_language(Lang::Vi, || bar_text(&r, t(370_800)));
    assert_ne!(en, vi);
    let (BarText::Reviewing(en), BarText::Reviewing(vi)) = (en, vi) else {
        panic!("reviewing")
    };
    assert_ne!(en.title, vi.title);
    assert_ne!(en.cut_all, vi.cut_all);
    assert_eq!(
        with_language(Lang::Vi, || naming_texts(41).renames),
        "\u{0110}\u{1ED5}i t\u{00EA}n 41 l\u{01B0}\u{1EE3}t n\u{00F3}i"
    );
    assert_ne!(
        with_language(Lang::En, || follow_texts(Follow::On, true, true)),
        with_language(Lang::Vi, || follow_texts(Follow::On, true, true))
    );
}

// ---- AU-6 to AU-8: the panel, the menus, the misheard word, find and replace, Suggest title ----

use crate::recedit::transcript_tools::{
    find_count, find_texts, misheard_texts, replaced_note, title_texts,
};

/// Board A1 (AU-6): the two tabs of the panel, the markers header and the empty list.
#[test]
fn the_panel_says_what_board_a1_says() {
    with_language(Lang::En, || {
        use super::audio_tools::{side_tab_label, SIDE_TABS, SIDE_W};
        let tabs: Vec<String> = SIDE_TABS.iter().map(|t| side_tab_label(*t)).collect();
        // "Ask AI" has no feature behind it before 0.4.0 and is not a tab.
        assert_eq!(tabs, ["Speakers", "Minutes"]);
        assert_eq!(SIDE_W, 330.0);
        assert_eq!(cm_i18n::tr_ctx!("audio panel", "MARKERS"), "MARKERS");
        assert_eq!(cm_i18n::tr_ctx!("audio panel", "M to add"), "M to add");
        assert_eq!(naming_texts(0).link, "Name this speaker");
    });
}

/// AU-6: the menus under Save as and the more button, in every language, fit their rows (a row is
/// 34 px high and holds one line).
#[test]
fn the_menus_fit_their_rows_in_english_vietnamese_and_the_pseudo_locale() {
    for lang in LANGS {
        with_language(lang, || {
            // Save as: 232 px panel, 6 px padding, 8 px row padding, glyph 14 + 10, hint ".srt".
            let room = 232.0 - 12.0 - 16.0 - 24.0 - 36.0;
            for label in ["TXT", "SRT", "VTT", &cm_i18n::tr!("Audio file\u{2026}")] {
                assert!(
                    width(label, Face::Regular, 13.0) <= room,
                    "{lang:?}: {label} in {room}"
                );
            }
            // The more menu: 300 px, the switch is 40 px and the label takes one line.
            let room = 300.0 - 12.0 - 16.0 - 24.0 - 10.0 - 40.0;
            for label in [
                cm_i18n::tr!("Re-generate\u{2026}"),
                cm_i18n::tr!("Speaker names in SRT"),
            ] {
                assert!(
                    width(&label, Face::Regular, 13.0) <= room,
                    "{lang:?}: {label} in {room}"
                );
            }
        });
    }
}

/// Board A2 (AU-7): the misheard-word editor says what the board says.
#[test]
fn the_misheard_word_state_says_what_board_a2_says() {
    with_language(Lang::En, || {
        let tx = misheard_texts("2:14", 3);
        assert_eq!(tx.heading, "Might be misheard");
        assert_eq!(tx.play, "Play 2:14");
        assert_eq!(tx.fix_one, "Fix this one");
        assert_eq!(tx.fix_all, "Fix all 3");
        assert_eq!(
            tx.note,
            "Fixes go into the transcript, SRT and VTT. The audio does not change."
        );
    });
}

/// The find and replace state (board A2): "2 of 6" and Replace all.
#[test]
fn the_find_state_says_what_board_a2_says() {
    with_language(Lang::En, || {
        assert_eq!(find_count(Some(1), 6, false), "2 of 6");
        assert_eq!(find_texts().replace_all, "Replace all");
        assert_eq!(find_texts().title, "Find and replace");
        assert_eq!(replaced_note(6), "6 words replaced. Undo takes it back.");
    });
}

/// The misheard editor is 300 px wide with 12 px padding: its buttons fit one row or wrap onto
/// two, the heading and the note wrap in at most three lines; the find bar's count has room; the
/// title popover is 340 px wide.
#[test]
fn the_new_states_fit_in_english_vietnamese_and_the_pseudo_locale() {
    for lang in LANGS {
        with_language(lang, || {
            let tx = misheard_texts("12:34", 12);
            let inner = 300.0 - 24.0;
            for label in [&tx.play, &tx.fix_one, &tx.fix_all] {
                assert!(
                    width(label, Face::Regular, 13.0) + 24.0 + 18.0 <= inner,
                    "{lang:?}: {label}"
                );
            }
            assert!(
                lines(&tx.note, Face::Regular, 11.5, inner).is_some_and(|k| k <= 3),
                "{lang:?}: {}",
                tx.note
            );
            assert!(
                width(&tx.heading, Face::Regular, 12.0) + 21.0 <= inner,
                "{lang:?}: {}",
                tx.heading
            );
            // The find bar: the count (mono 11.5) shares a row with the field and four icons.
            for n in [find_count(Some(11), 120, false), find_count(None, 0, false)] {
                assert!(width(&n, Face::MonoRegular, 11.5) <= 160.0, "{lang:?}: {n}");
            }
            let ft = find_texts();
            for label in [&ft.replace_all, &ft.case, &ft.whole_word] {
                assert!(
                    width(label, Face::Regular, 12.0) + 24.0 <= 160.0,
                    "{lang:?}: {label}"
                );
            }
            let tt = title_texts();
            let inner = 340.0 - 24.0;
            for text in [&tt.no_model_title, &tt.no_transcript] {
                assert!(
                    lines(text, Face::Regular, 12.0, inner - 21.0).is_some_and(|k| k <= 3),
                    "{lang:?}: {text}"
                );
            }
            for text in [&tt.no_model_body, &tt.note] {
                assert!(
                    lines(text, Face::Regular, 12.0, inner).is_some_and(|k| k <= 3),
                    "{lang:?}: {text}"
                );
            }
            for label in [&tt.accept, &tt.cancel, &tt.again, &tt.open_ai] {
                assert!(
                    width(label, Face::Regular, 12.0) + 24.0 <= inner - 60.0,
                    "{lang:?}: {label}"
                );
            }
            // The suggest button next to the title.
            assert!(
                width(&tt.button, Face::Regular, 11.5) + 12.0 + 5.0 + 8.0 <= 180.0,
                "{lang:?}: {}",
                tt.button
            );
        });
    }
}

/// Every new string has a Vietnamese translation.
#[test]
fn the_new_states_have_vietnamese_texts() {
    let texts = |lang| {
        with_language(lang, || {
            (
                misheard_texts("2:14", 3).heading,
                misheard_texts("2:14", 3).fix_all,
                find_texts().replace_all,
                title_texts().button,
                title_texts().no_model_title,
            )
        })
    };
    let (en, vi) = (texts(Lang::En), texts(Lang::Vi));
    assert_ne!(en.0, vi.0);
    assert_ne!(en.1, vi.1);
    assert_ne!(en.2, vi.2);
    assert_ne!(en.3, vi.3);
    assert_ne!(en.4, vi.4);
}
