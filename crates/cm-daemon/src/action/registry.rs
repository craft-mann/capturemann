use super::*;

/// Permission tier (specs/02-agent-interface.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// Runs immediately.
    Free,
    /// Waits for an on-screen confirmation (agents only).
    Confirm,
    /// Not exposed at all; see [`NEVER_TIER`].
    Never,
}

/// One row of the tier table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionSpec {
    pub name: &'static str,
    pub tier: Tier,
    /// Changes state (so: read-only clients are refused, `request_id` is accepted).
    pub mutating: bool,
}

const fn spec(name: &'static str, tier: Tier, mutating: bool) -> ActionSpec {
    ActionSpec {
        name,
        tier,
        mutating,
    }
}

/// Every exposed action, as data. A test keeps this in step with [`Action`].
pub const ACTIONS: &[ActionSpec] = &[
    spec("list_targets", Tier::Free, false),
    spec("capture_screenshot", Tier::Free, true),
    spec("annotate", Tier::Free, true),
    spec("get_capture", Tier::Free, false),
    // Auto-redact (ANN-2.AC4): reads the original with the on-device text recognizer and proposes
    // blur rectangles. Read-only: accepting a proposal is an ordinary `annotate` with blur ops.
    spec("suggest_redactions", Tier::Free, false),
    // Copy text from a screenshot (ANN-5): reads the RENDERED image with the on-device text
    // recognizer. Read-only: nothing is stored; `copy_to_clipboard` only sets the clipboard.
    spec("recognize_text", Tier::Free, false),
    // Blueprint (ANN-11): the text lines as boxes for a `blueprint` op. Read-only.
    spec("suggest_blueprint", Tier::Free, false),
    // Click Guide (GDE-4): starting listens to clicks, so it asks; the rest only works on guides.
    spec("start_guide", Tier::Confirm, true),
    spec("stop_guide", Tier::Free, true),
    spec("get_guide", Tier::Free, false),
    spec("set_guide", Tier::Free, true),
    spec("export_guide", Tier::Free, true),
    spec("get_settings", Tier::Free, false),
    spec("set_settings", Tier::Free, true),
    spec("undo", Tier::Free, true),
    spec("redo", Tier::Free, true),
    spec("list_library", Tier::Free, false),
    // Library management: renaming changes the title and folder name of a capture (not an undo
    // step); `rescan_library` rebuilds the index from the folders (internal, see below).
    spec("rename_capture", Tier::Free, true),
    spec("rescan_library", Tier::Free, true),
    // Recording edits (EDT-1 to EDT-3): Free, one revision and one undo step each; they change
    // `manifest.edits` only and never touch the master tracks.
    spec("trim", Tier::Free, true),
    spec("cut_segments", Tier::Free, true),
    spec("restore_segments", Tier::Free, true),
    spec("split", Tier::Free, true),
    spec("set_speed", Tier::Free, true),
    spec("set_background", Tier::Free, true),
    spec("set_audio_mix", Tier::Free, true),
    spec("set_camera_layout", Tier::Free, true),
    spec("set_zooms", Tier::Free, true),
    spec("set_cursor_style", Tier::Free, true),
    spec("set_reframe", Tier::Free, true),
    spec("freeze_display", Tier::Free, true),
    spec("release_frame", Tier::Free, false),
    spec("window_thumbnail", Tier::Free, true),
    spec("long_shot_state", Tier::Free, true),
    // Jobs (EXP-4, STO-3): Free per the spec's tool table, `cancel_job` included. Cancelling
    // changes state (so read-only clients are refused) but never reaches remote services.
    spec("get_job", Tier::Free, false),
    spec("list_jobs", Tier::Free, false),
    spec("cancel_job", Tier::Free, true),
    // `retry_job` puts a failed or cancelled job back in the queue and resumes one that paused
    // with `auth_expired`. Free: it only re-runs work the user already asked for.
    spec("retry_job", Tier::Free, true),
    // Export (EXP-1, EXP-4): Free per the spec's tool table. The job runs in the background and is
    // watched with `get_job` / `job.*` events. Only the interim preset `quick` exists for now.
    spec("export_video", Tier::Free, true),
    // VOC-2: the audio of a capture as M4A or WAV; the same `export` job type, `kind: "audio"`.
    spec("export_audio", Tier::Free, true),
    // Recording (REC-1..REC-5). Starting asks the user; the rest of the controls are Free because
    // the recording itself was already confirmed (REC-4). `discard_recording` and
    // `restart_recording` delete a take: Confirm for agents, direct for the user in the HUD.
    spec("start_recording", Tier::Confirm, true),
    spec("pause_recording", Tier::Free, true),
    spec("resume_recording", Tier::Free, true),
    // Mic mute (AUD-6): the track keeps running, the file gets digital silence for the muted
    // span. Free and mutating like pause and resume: the recording itself was confirmed.
    spec("set_mic_muted", Tier::Free, true),
    // VOC-1: a marker is a label at a time (`manifest.markers`); Free like pause. On a finished
    // recording it is one revision and one undo step.
    spec("add_marker", Tier::Free, true),
    spec("stop_recording", Tier::Free, true),
    spec("get_recording_status", Tier::Free, false),
    spec("list_devices", Tier::Free, false),
    spec("discard_recording", Tier::Confirm, true),
    spec("restart_recording", Tier::Confirm, true),
    spec("skip_countdown", Tier::Free, true),
    // The 60 fps self-test (REC-3) records the screen for ~10 s and keeps nothing but the verdict.
    // It captures real pixels, so it is Confirm for agents like `start_recording` (NFR-11); the
    // user in process runs it directly. It shows the same indicator facts as a recording.
    spec("run_fps_selftest", Tier::Confirm, true),
    spec("publish_video", Tier::Confirm, true),
    spec("delete_capture", Tier::Confirm, true),
    // LIB-2: changing the library folder. Confirm for agents and not loosenable: no setting
    // changes a tier. The copy runs as the `library_move` job; the switch needs a restart.
    spec("move_library", Tier::Confirm, true),
    // IMP-3/IMP-4: bring media files into the library as captures. Free in the table; a call with
    // `remove_originals: true` is Confirm (`Action::gating_spec`, a parameter-dependent tier).
    spec("import_media", Tier::Free, true),
    // BRD-1: a new screenshot capture from 2 to 12 screenshots (changes no other capture).
    spec("create_board", Tier::Free, true),
    // BLK-1: new picture files in a chosen folder, as one `export` job (kind `images`).
    spec("export_images", Tier::Free, true),
    // Local AI (M5, specs/features/07-ai.md). Everything is Free except what uses the network or
    // deletes a model file: `download_model` (the only network traffic of the AI features, only
    // when asked) and `remove_model`. Suggestions only read; accepting one is `set_zooms` or
    // `cut_segments`.
    spec("list_models", Tier::Free, false),
    spec("download_model", Tier::Confirm, true),
    spec("import_model", Tier::Free, true),
    spec("select_model", Tier::Free, true),
    spec("remove_model", Tier::Confirm, true),
    // AI-7, the built-in text engine: the same rules for its models. `download_text_model` is
    // network traffic and `remove_text_model` deletes a file, so both are Confirm; listing and
    // choosing the model that runs are Free.
    spec("list_text_models", Tier::Free, false),
    spec("download_text_model", Tier::Confirm, true),
    spec("select_text_model", Tier::Free, true),
    spec("remove_text_model", Tier::Confirm, true),
    spec("transcribe", Tier::Free, true),
    spec("get_transcript", Tier::Free, false),
    spec("get_live_transcript", Tier::Free, false),
    spec("stop_live_transcript", Tier::Free, true),
    spec("get_captions", Tier::Free, false),
    spec("set_captions", Tier::Free, true),
    // AI-6a: find and replace over the caption lines, one undo step. The transcript is untouched.
    spec("replace_in_captions", Tier::Free, true),
    // AU-7: fix a misheard word (one place or all) and find and replace with one match or all;
    // the same kind of edit as `set_captions`: Free, one undo step.
    spec("fix_transcript_words", Tier::Free, true),
    spec("cut_transcript_words", Tier::Free, true),
    spec("replace_in_transcript", Tier::Free, true),
    // AU-8: a title suggested by the built-in text model from the transcript. It only reads;
    // `rename_capture` applies it.
    spec("suggest_title", Tier::Free, false),
    // ASK-2, ASK-1: questions across the library (read-only, local) and the index state.
    spec("ask_library", Tier::Free, false),
    spec("get_ask_status", Tier::Free, false),
    // The search model is network traffic (download) and a deleted file (remove): Confirm, like
    // the text models.
    spec("download_ask_model", Tier::Confirm, true),
    spec("remove_ask_model", Tier::Confirm, true),
    // N1: the files of the fast live engine: network traffic and a deleted file, Confirm.
    spec("list_live_models", Tier::Free, false),
    spec("download_live_model", Tier::Confirm, true),
    spec("remove_live_model", Tier::Confirm, true),
    spec("export_captions", Tier::Free, true),
    // AI-5: a `translate` job writing `translations/<lang>.json`. Free with Whisper or the
    // built-in text model.
    spec("translate_captions", Tier::Free, true),
    spec("suggest_zooms", Tier::Free, false),
    spec("suggest_cuts", Tier::Free, false),
    // AI-8 speaker labels: `diarize` is a background job on this computer (no network);
    // `set_speakers` renames, merges or reassigns as one undoable revision.
    spec("diarize", Tier::Free, true),
    spec("set_speakers", Tier::Free, true),
    // AI-10: tidy punctuation and case with the built-in text model into a sidecar file, as a
    // `normalize` job. Free like `generate_report`: it only runs the local model and writes a
    // derived file (`transcript.json` is never changed). The user can set it to Ask first.
    spec("normalize_transcript", Tier::Free, true),
    spec("get_normalized_transcript", Tier::Free, false),
    // AI-9 reports. `generate_report` is a `report` job on the built-in text model (provider
    // `none` is refused as `no_text_model`); create, edit and
    // delete are one undoable revision each.
    spec("list_report_templates", Tier::Free, false),
    spec("generate_report", Tier::Free, true),
    spec("get_report", Tier::Free, false),
    spec("export_report", Tier::Free, true),
    spec("delete_report", Tier::Free, true),
    spec("edit_report", Tier::Free, true),
    spec("check_report_item", Tier::Free, true),
    // The caption switches (show in the preview, burn into exports): one revision, one undo step.
    spec("set_caption_options", Tier::Free, true),
    // Storage (M6, STO-1 to STO-5): copies go only to destinations the user set up in the app;
    // nothing is deleted or published, so both are Free.
    spec("list_destinations", Tier::Free, false),
    spec("upload", Tier::Free, true),
    // Publishing (M6, PUB-1, PUB-2): the accounts are set up in the app; an agent can read them
    // (label, defaults, quota; never a key or token). `publish_video` above is the Confirm one.
    spec("list_publish_accounts", Tier::Free, false),
    // AI-7: the text model provider. Both read the app-only `ai.text.*` settings; the key is never
    // returned. `test_text_model` sends one fixed short prompt to the configured provider only.
    spec("get_text_model", Tier::Free, false),
    spec("test_text_model", Tier::Free, false),
    // DIAG-1: the text a user pastes into an issue. Read-only; it never contains tokens, titles,
    // transcripts or file names of recordings.
    spec("get_diagnostics", Tier::Free, false),
    // REC-7, EXP-2: read-only. The cursor track is the pointer path and clicks of a recording
    // (never a key); the rules are the public limits of a publishing platform.
    spec("get_cursor_track", Tier::Free, false),
    spec("get_platform_rules", Tier::Free, false),
    // QC-4, QC-5: the presets. `list_presets` is read-only and an MCP tool and CLI command; the
    // other three are the app's own preset screens (internal, refused for agents).
    spec("list_presets", Tier::Free, false),
    spec("save_preset", Tier::Free, true),
    spec("delete_preset", Tier::Free, true),
    spec("reorder_presets", Tier::Free, true),
    // EXP-5: the size an export would have (a formula, no file is read or written).
    spec("estimate_export", Tier::Free, false),
];

/// Actions that are plumbing for first-party GUI clients and are deliberately **not** exposed
/// as a CLI command or an MCP tool (AGT-1.AC4 asks for parity "or explicitly internal"; this
/// list is the explicit part, and the CLI and MCP parity tests subtract it on purpose).
///
/// * `freeze_display` and `release_frame` serve the overlay's picker (CAP-1): an agent that
///   wants a screenshot calls `capture_screenshot`, which already covers every target.
///
/// * `window_thumbnail` serves the window picker (R19, R20): a downscaled PNG of one window. An
///   agent that wants to see a window calls `capture_screenshot`. It hands out screen pixels, so
///   it counts as mutating for read-only clients, like `freeze_display`.
///
/// * `long_shot_state` serves the Long Shot HUD and side preview (CAP-6): it pauses or resumes
///   the running Long Shot and returns its counts and a small PNG of the image so far. It hands
///   out screen pixels, so it counts as mutating, like `freeze_display`. An agent gets the
///   counts from the `capture.long_shot.progress` events.
///
/// * `discard_recording`, `restart_recording` and `skip_countdown` are the HUD's Discard, Restart
///   and "Space skips the countdown" (REC-5, REC-1.AC5). The spec gives Restart and Discard no MCP
///   tool or CLI command on purpose: an agent stops (`stop_recording`) and starts again
///   (`start_recording`, Confirm). Called in process as `Actor::User` they run directly (the HUD
///   asks "Discard this take?" itself); over the socket the caller is an agent, so the two that
///   delete a take are Confirm tier and show a dialog.
///
/// * `rescan_library` is the app's "Rescan library" (LIB-1.AC3): the desktop runs it in process on
///   the daemon's own library handle instead of opening a second one. Agents have `list_library`.
///
/// * `save_preset`, `delete_preset` and `reorder_presets` are the app's preset screens (QC-4):
///   an agent reads the presets with `list_presets` and runs one with `preset`, and is refused
///   (`app_only_action`) when it tries to change them.
///
/// They remain callable over the socket by any client and obey the same policy as every other
/// action (`freeze_display` hands out screen pixels, so it counts as mutating: read-only
/// clients are refused).
pub const INTERNAL_ACTIONS: &[&str] = &[
    "freeze_display",
    "release_frame",
    "window_thumbnail",
    "long_shot_state",
    "discard_recording",
    "restart_recording",
    "skip_countdown",
    "rescan_library",
    "save_preset",
    "delete_preset",
    "reorder_presets",
    "stop_live_transcript",
];

/// Whether `name` is in [`INTERNAL_ACTIONS`].
pub fn is_internal(name: &str) -> bool {
    INTERNAL_ACTIONS.contains(&name)
}

/// Never-tier operations (AGT-2.AC5): reading or exporting tokens and keys, changing privacy
/// of existing remote posts, disabling the recording indicator, removing default excluded
/// apps. These names are reserved: there is no action for them and calling one is
/// `method not found`. (The specs name no tool for them; the names here are the reserved
/// spellings used by the AC5 test.)
pub const NEVER_TIER: &[&str] = &[
    "get_oauth_token",
    "export_api_keys",
    "set_remote_privacy",
    "disable_recording_indicator",
    "remove_excluded_apps",
];

/// The parameter rule that raises a tool's tier, for discovery (`actions.list`): `import_media`
/// asks first when `remove_originals` is true.
pub fn confirm_when(name: &str) -> Option<serde_json::Value> {
    match name {
        "import_media" => Some(serde_json::json!({ "remove_originals": true })),
        _ => None,
    }
}

/// Looks up an exposed action. `None` for unknown and Never-tier names.
pub fn spec_for(name: &str) -> Option<&'static ActionSpec> {
    ACTIONS.iter().find(|s| s.name == name)
}

/// Tier of any name: `Some(Never)` for reserved Never-tier operations, `None` if unknown.
pub fn tier_of(name: &str) -> Option<Tier> {
    spec_for(name)
        .map(|s| s.tier)
        .or_else(|| NEVER_TIER.contains(&name).then_some(Tier::Never))
}
