//! Settings -> Capture & recording and Webcam & audio (REC-2, REC-3, REC-4, CAM-1, AUD-3), as kit
//! settings rows. Every control writes the key the engine reads (see `recording::start` for the
//! list), so the sheet, the hotkey and agents record alike. The excluded-apps list (REC-6) is
//! edited from Privacy: its rows are in `privacy.rs`, the add and remove actions are here.

use cm_i18n::{tr, tr_ctx};
use gpui::{div, prelude::*, px, AnyElement, Context, Div};
use serde_json::{json, Value};

use super::rows::{card_group, choice_row, plain_row, seconds_row, tile, toggle_row};
use super::widgets::{
    caption, group_header, group_with_card, segment_with_icon, segmented, small_button_with_icon,
};
use super::SettingsView;
use crate::recording::geometry::{BubbleShape, BubbleSize};
use crate::recording::start::{
    self as keys, codec_label, default_exclusions, quality_label, size_label, validate_bundle_id,
    RecordingSettings, CODECS, QUALITIES, SIZES,
};
use crate::theme::Theme;
use crate::ui::app;
use crate::ui::components::{icon, label_fill, switch};
use crate::ui::paint::rgba_of;
use crate::ui::preview_label::{self, PreviewFeature};

/// The options of a choice row with their labels in the current language (the value is the
/// stored setting and never changes). `label` is `size_label`, `codec_label` or `quality_label`
/// of the recording start module, so the Settings page and the Record sheet share one message
/// per word.
fn options_of(
    list: &[(&'static str, &'static str)],
    label: fn(&str) -> String,
) -> Vec<(&'static str, String)> {
    list.iter()
        .map(|(value, _english)| (*value, label(value)))
        .collect()
}

fn bubble_shape_label(s: BubbleShape) -> String {
    match s {
        BubbleShape::Circle => tr_ctx!("bubble shape", "Circle"),
        BubbleShape::Rounded => tr_ctx!("bubble shape", "Rounded"),
    }
}

/// A capture delay on the toolbar: "No delay" or "5 s".
fn delay_label(secs: u32) -> String {
    if secs == 0 {
        tr!("No delay")
    } else {
        format!("{secs} s")
    }
}

impl SettingsView {
    pub(super) fn recording_settings(&self, cx: &Context<Self>) -> RecordingSettings {
        RecordingSettings::from_settings(&self.app.read(cx).backend.settings.snapshot())
    }

    fn write(&self, key: &'static str, value: Value, cx: &mut gpui::App) {
        app::set_setting(&self.app, key, value, cx);
    }

    /// The notice when a meeting starts (VOC-5): the switch and the apps never asked about.
    fn meetings_group(&self, t: &Theme, cx: &mut Context<Self>) -> Div {
        let settings = self.app.read(cx).backend.settings.snapshot();
        let (supported, why) = cm_audio::meeting_notice_support();
        let on = supported && crate::meeting::enabled(&settings);
        let never = crate::meeting::never_ask(&settings);
        let title = tr!("Ask to record when a meeting starts");
        let hint = if supported {
            tr!("When a meeting app or a browser starts using the microphone, a notice asks whether to record. Nothing is recorded without your click.")
        } else if crate::permissions::Os::current() == crate::permissions::Os::Mac {
            tr!("Needs macOS 14 or later.")
        } else {
            why.unwrap_or_default()
        };
        let app = self.app.clone();
        let mut control = switch(t, "meeting-notice", title.clone(), on, supported);
        if supported {
            control = control.on_click(move |_, _, cx| {
                app::set_setting(&app, crate::meeting::KEY_NOTICE, json!(!on), cx)
            });
        }
        let mut card =
            card_group(t, "meeting-settings", &tr!("Meeting settings")).child(plain_row(
                t,
                tile::MEETING,
                &title,
                &hint,
                Some(control.into_any_element()),
                never.is_empty(),
            ));
        for (i, name) in never.iter().enumerate() {
            let (app, name2, list) = (self.app.clone(), name.clone(), never.clone());
            let remove = small_button_with_icon(
                t,
                gpui::SharedString::from(format!("meeting-never-{i}")),
                &tr_ctx!("button", "Remove"),
                None,
            )
            .on_click(move |_, _, cx| {
                let rest: Vec<&String> = list.iter().filter(|n| **n != name2).collect();
                app::set_setting(&app, crate::meeting::KEY_NEVER_ASK, json!(rest), cx)
            });
            card = card.child(plain_row(
                t,
                tile::MEETING,
                name,
                &tr!("Never asked about."),
                Some(remove.into_any_element()),
                i + 1 == never.len(),
            ));
        }
        let heading = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(group_header(
                t,
                &tr_ctx!("settings group", "Meetings"),
                None,
            ))
            .child(preview_label::label(
                t,
                preview_label::Size::S,
                PreviewFeature::MeetingNotice,
                None,
                Some(self.app.clone()),
            ));
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(heading)
            .child(card)
    }

    /// Capture & recording: what `start_recording` uses when a request does not say.
    pub(super) fn capture(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let s = self.recording_settings(cx);
        let auto_export = crate::recording::exports::auto_export_on(
            &self.app.read(cx).backend.settings.snapshot(),
        );
        let fps_note = (s.fps == 60).then(|| {
            div().px(px(4.)).child(caption(
                t,
                tr!("60 fps is accepted. The on-device 60 fps self-test isn\u{2019}t built yet, so this computer hasn\u{2019}t been checked for it; if frames drop, the HUD shows a warning."),
            ))
        });
        let fps_segs = [30u32, 60].into_iter().map(|n| {
            let app = self.app.clone();
            segment_with_icon(t, format!("fps-{n}"), &format!("{n} fps"), s.fps == n, None)
                .on_click(move |_, _, cx| app::set_setting(&app, keys::KEY_FPS, json!(n), cx))
        });
        // CAP-5: the capture delay, shared with the tray submenu and remembered. It lived in the
        // library header, which the capture dock replaced (OD-20).
        let delay_now = self.app.read(cx).capture_delay_s;
        let delay_choices = crate::delay::CHOICES.into_iter().map(|secs| {
            let app = self.app.clone();
            segment_with_icon(
                t,
                ("cap-delay", secs),
                &delay_label(secs),
                delay_now == secs,
                None,
            )
            .on_click(move |_, _, cx| app::set_capture_delay(&app, secs, cx))
        });
        let a = &self.app;
        let linux = crate::permissions::Os::current() == crate::permissions::Os::Linux;
        let sizes = options_of(&SIZES, size_label);
        let codecs = options_of(&CODECS, codec_label);
        let qualities = options_of(&QUALITIES, quality_label);
        let delay_row = plain_row(
                        t,
                        tile::SCREENSHOT_DELAY,
                        &tr!("Before a screenshot"),
                        &tr!("Waits this long before a screenshot starts, from the dock, a shortcut, the launcher or the tray. Esc cancels the wait."),
                        Some(
                            segmented(t, "cap-delay-choices", &tr!("Before a screenshot"))
                                .children(delay_choices)
                                .into_any_element(),
                        ),
                        true,
                    );
        // Without a recorder (early Linux builds) only the screenshot delay applies.
        if !crate::backend::recording_supported() {
            return div()
                .flex()
                .flex_col()
                .gap(px(24.))
                .child(self.presets_group(t, cx))
                .child(group_with_card(
                    t,
                    &tr_ctx!("settings group", "Screenshots"),
                    None,
                    card_group(t, "screenshot-settings", &tr!("Screenshot settings"))
                        .child(delay_row),
                ))
                .into_any_element();
        }
        // Design gap: the board's banner ("Native on your display is W x H. At these settings a
        // 10-minute recording is about N GB.") needs a display lookup and a size model; not built.
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(self.presets_group(t, cx))
            .child(
                group_with_card(
                    t,
                    &tr_ctx!("settings group", "Video"),
                    None,
                    card_group(t, "recording-video-settings", &tr!("Video settings"))
                        .child(choice_row(
                            t,
                            a,
                            "rec-size",
                            tile::RESOLUTION,
                            &tr!("Resolution"),
                            &tr!("Native records at the display\u{2019}s own pixels, with no cap. A smaller size scales down."),
                            keys::KEY_SIZE,
                            &sizes,
                            &s.size,
                            false,
                        ))
                        .child(plain_row(
                            t,
                            tile::FPS,
                            &tr!("Frame rate"),
                            &tr!("30 fps suits most screens; 60 fps is smoother for motion."),
                            Some(
                                segmented(t, "rec-fps", &tr!("Frame rate"))
                                    .children(fps_segs)
                                    .into_any_element(),
                            ),
                            false,
                        ))
                        // Linux records with the one encoder that works on the computer (hardware H.264
                        // through VA-API, else software VP9), so the codec is not a choice there.
                        .children((!linux).then(|| {
                            choice_row(
                                t,
                                a,
                                "rec-codec",
                                tile::CODEC,
                                &tr!("Codec"),
                                &tr!("Auto picks HEVC when this computer\u{2019}s encoder supports it, else H.264."),
                                keys::KEY_CODEC,
                                &codecs,
                                &s.codec,
                                false,
                            )
                        }))
                        .child(choice_row(
                            t,
                            a,
                            "rec-quality",
                            tile::QUALITY,
                            &tr!("Quality"),
                            &tr!("Higher quality makes bigger files."),
                            keys::KEY_QUALITY,
                            &qualities,
                            &s.quality,
                            true,
                        )),
                )
                .children(fps_note)
                .children(linux.then(|| {
                    div().px(px(4.)).child(caption(
                        t,
                        tr!("The video is encoded with hardware H.264 (VA-API) when this computer has it, otherwise in software as VP9. The recording\u{2019}s details say which."),
                    ))
                })),
            )
            .child(group_with_card(
                t,
                &tr_ctx!("settings group", "Recording"),
                None,
                card_group(t, "recording-behavior-settings", &tr!("Recording behavior"))
                    .child(toggle_row(
                        t,
                        a,
                        "rec-cursor",
                        tile::CURSOR,
                        &tr!("Record the cursor"),
                        &if linux {
                            tr!("Cursor position is saved with the recording on X11, so the editor can draw and zoom on it. On Wayland the pointer is part of the video and cannot be edited.")
                        } else {
                            tr!("Cursor position and clicks are saved with the recording, so the editor can draw and zoom on them.")
                        },
                        keys::KEY_CURSOR,
                        s.cursor,
                        false,
                    ))
                    .child(toggle_row(
                        t,
                        a,
                        "rec-auto-export",
                        tile::AUTO_EXPORT,
                        &tr!("Create a single MP4 after recording"),
                        &auto_export_hint(crate::permissions::Os::current() != crate::permissions::Os::Mac),
                        crate::recording::exports::KEY_AUTO_EXPORT,
                        auto_export,
                        true,
                    )),
            ))
            .child(group_with_card(
                t,
                &tr_ctx!("settings group", "Countdown"),
                None,
                card_group(t, "recording-countdown-settings", &tr!("Countdown settings"))
                    .child(seconds_row(
                        t,
                        a,
                        "rec-countdown",
                        tile::COUNTDOWN,
                        &tr!("Countdown before recording"),
                        &tr!("Space skips it, Esc cancels it."),
                        keys::KEY_COUNTDOWN,
                        s.countdown_s,
                        false,
                    ))
                    .child(seconds_row(
                        t,
                        a,
                        "rec-resume-countdown",
                        tile::COUNTDOWN,
                        &tr!("Countdown before resuming"),
                        &tr!("After a pause."),
                        keys::KEY_RESUME_COUNTDOWN,
                        s.resume_countdown_s,
                        false,
                    ))
                    .child(delay_row),
            ))
            .child(self.meetings_group(t, cx))
            .child(caption(
                t,
                tr!("These are the defaults for every recording, including ones an agent starts. A request can override them for one recording."),
            ))
            .into_any_element()
    }

    /// Webcam & audio (boards R13 and R13b): the Camera check and Audio check cards side by side
    /// (stacked in a narrow window), then the Webcam bubble and Microphone settings.
    pub(super) fn webcam(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let snap = self.app.read(cx).backend.settings.snapshot();
        let defaults = crate::recording::start::SheetDefaults::from_settings(&snap);
        let s = RecordingSettings::from_settings(&snap);
        let b = defaults.bubble;
        let remember_position = snap
            .get(keys::KEY_BUBBLE_REMEMBER)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let app = self.app.clone();
        let shapes = [BubbleShape::Circle, BubbleShape::Rounded]
            .into_iter()
            .map(|sh| {
                let app = app.clone();
                let glyph = match sh {
                    BubbleShape::Circle => "circle",
                    BubbleShape::Rounded => "rectangle-horizontal",
                };
                segment_with_icon(
                    t,
                    format!("bubble-shape-{}", sh.key()),
                    &bubble_shape_label(sh),
                    b.shape == sh,
                    Some(glyph),
                )
                .on_click(move |_, _, cx| {
                    app::set_setting(&app, keys::KEY_BUBBLE_SHAPE, json!(sh.key()), cx)
                })
            });
        let sizes = BubbleSize::ALL.into_iter().map(|sz| {
            let app = app.clone();
            segment_with_icon(
                t,
                format!("bubble-size-{}", sz.key()),
                &format!("{} {}", sz.key().to_uppercase(), sz.px() as u32),
                b.size == sz,
                None,
            )
            .on_click(move |_, _, cx| {
                app::set_setting(&app, keys::KEY_BUBBLE_SIZE, json!(sz.key()), cx)
            })
        });
        // The Camera and Microphone dropdowns live in the check cards; they choose
        // `camera.device` and `audio.mic_device`, the devices used when nothing names one. The
        // Record sheet's chips override them for one recording.
        let linux = crate::permissions::Os::current() == crate::permissions::Os::Linux;
        let camera_card = self
            .camera_check_card(t, cx)
            .flex_grow(1.45)
            .flex_basis(px(420.))
            .min_w(px(0.));
        let audio_card = self
            .audio_check_card(t, cx)
            .flex_grow(1.)
            .flex_basis(px(300.))
            .min_w(px(0.));
        let bubble_card = card_group(t, "webcam-bubble-settings", &tr!("Webcam bubble settings"))
            .child(plain_row(
                t,
                tile::BUBBLE_SHAPE,
                &tr_ctx!("bubble", "Shape"),
                &tr!("The ring is always the record color."),
                Some(
                    segmented(t, "bubble-shape", &tr!("Bubble shape"))
                        .children(shapes)
                        .into_any_element(),
                ),
                false,
            ))
            .child(plain_row(
                t,
                tile::BUBBLE_SIZE,
                &tr_ctx!("bubble", "Size"),
                &tr!("Also on the bubble\u{2019}s hover toolbar."),
                Some(
                    segmented(t, "bubble-size", &tr!("Bubble size"))
                        .children(sizes)
                        .into_any_element(),
                ),
                false,
            ))
            .child(toggle_row(
                t,
                &app,
                "bubble-mirror",
                tile::MIRROR,
                &tr!("Mirror the preview"),
                &tr!("The recorded camera track is never flipped."),
                keys::KEY_BUBBLE_MIRROR,
                b.mirror,
                linux,
            ))
            // Linux shows no live bubble while recording, so there is no place to remember.
            .children((!linux).then(|| {
                toggle_row(
                    t,
                    &app,
                    "bubble-remember-position",
                    tile::REMEMBER,
                    &tr!("Remember where I put the bubble"),
                    &tr!("Off: every recording starts bottom-left."),
                    keys::KEY_BUBBLE_REMEMBER,
                    remember_position,
                    true,
                )
            }));
        // "Position" is not a row: it had no control. Its text is a hint under the card.
        let position_hint = div()
            .flex()
            .items_start()
            .gap(px(10.))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(12.))
            .border_1()
            .border_dashed()
            .border_color(rgba_of(t.line))
            .text_size(px(12.5))
            .line_height(px(19.))
            .text_color(rgba_of(t.mist))
            .child(div().pt(px(2.)).child(icon("move", 14., t.mist)))
            .child(label_fill(if linux {
                tr!("The bubble is not shown on screen while recording on Linux. Its shape and size are used when the recording is exported, and the editor can move it.")
            } else {
                tr!("Drag the bubble anywhere before or during a recording. It snaps to corners and edge midpoints.")
            }));
        let mic_card = card_group(t, "audio-settings", &tr!("Audio settings")).child(toggle_row(
            t,
            &app,
            "audio-noise",
            tile::NOISE,
            &tr!("Noise suppression"),
            &tr!("Reduces steady background noise. The original sound is kept too."),
            keys::KEY_NOISE,
            s.noise_suppression,
            true,
        ));
        // The same grow and basis as the check cards above, so each column sits under its card.
        let column = |content: Div, grow: f32, basis: f32| {
            content
                .flex()
                .flex_col()
                .gap(px(10.))
                .flex_grow(grow)
                .flex_basis(px(basis))
                .min_w(px(0.))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_stretch()
                    .gap(px(16.))
                    .child(camera_card)
                    .child(audio_card),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap(px(16.))
                    .child(column(
                        div()
                            .child(group_header(t, &tr!("Webcam bubble"), None))
                            .child(bubble_card)
                            .child(position_hint),
                        1.45,
                        420.,
                    ))
                    .child(column(
                        div()
                            .child(group_header(
                                t,
                                &tr_ctx!("settings group", "Microphone"),
                                None,
                            ))
                            .child(mic_card),
                        1.,
                        300.,
                    )),
            )
            .into_any_element()
    }

    /// Adds the typed bundle id to `privacy.excluded_apps` (REC-6).
    pub(super) fn add_exclusion(&mut self, cx: &mut Context<Self>) {
        let raw = self.exclude_input.read(cx).text().to_owned();
        match validate_bundle_id(&raw) {
            Ok(id) => {
                let mut list = self.recording_settings(cx).excluded_apps;
                if !list.contains(&id) && !default_exclusions().iter().any(|(_, d)| *d == id) {
                    list.push(id);
                    self.write(keys::KEY_EXCLUDED, json!(list), cx);
                }
                self.exclude_error = None;
                self.exclude_input.update(cx, |f, cx| f.clear(cx));
            }
            Err(why) => self.exclude_error = Some(why),
        }
        cx.notify();
    }

    pub(super) fn remove_exclusion(&mut self, id: &str, cx: &mut Context<Self>) {
        let mut list = self.recording_settings(cx).excluded_apps;
        list.retain(|x| x != id);
        self.write(keys::KEY_EXCLUDED, json!(list), cx);
    }
}

/// The explanation under "Create a single MP4 after recording"; `bundled` picks the FFmpeg note (no
/// Homebrew on Windows and Linux, where the app includes FFmpeg).
fn auto_export_hint(bundled: bool) -> String {
    if bundled {
        tr!("Renders one video with the screen, the camera bubble and your audio into the recording\u{2019}s exports folder. The original tracks are never changed. Needs FFmpeg (included with CaptureMann).")
    } else {
        tr!("Renders one video with the screen, the camera bubble and your audio into the recording\u{2019}s exports folder. The original tracks are never changed. Needs FFmpeg (brew install ffmpeg).")
    }
}
