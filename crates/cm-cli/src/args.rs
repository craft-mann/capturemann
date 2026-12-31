//! Command-line grammar (`clap` derive). Each MCP tool has the same name as its subcommand
//! (`capture_screenshot` is `capture screenshot`, `list_library` is `library list`, ...;
//! AGT-1).

use std::path::PathBuf;

use clap::{ArgGroup, Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "capturemann",
    version,
    about = "CaptureMann command-line client (talks to the CaptureMann daemon)",
    after_help = "Exit codes: 0 success, 1 other failure, 2 bad input or not found, \
3 user declined a confirmation, 4 permission missing, 5 platform or network error, \
6 job failed or busy."
)]
pub struct Cli {
    /// Machine-readable JSON on stdout (errors as JSON on stderr).
    #[arg(long, global = true)]
    pub json: bool,
    /// Daemon socket path (Unix) or pipe name (Windows); default: the platform endpoint.
    #[arg(long, global = true, env = "CAPTUREMANN_SOCKET", value_name = "PATH")]
    pub socket: Option<String>,
    /// Do not start a daemon when none is running; fail instead.
    #[arg(long, global = true)]
    pub no_start: bool,
    /// Idempotency key for mutating commands (a retry with the same key replays the result).
    #[arg(long, global = true, value_name = "ID")]
    pub request_id: Option<String>,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// List displays and windows (`list_targets`).
    Targets {
        /// Only list displays (skips the window enumeration, which is much faster).
        #[arg(long)]
        displays_only: bool,
        #[command(subcommand)]
        cmd: Option<TargetsCmd>,
    },
    /// Screenshots (`capture_screenshot`, `get_capture`).
    Capture {
        #[command(subcommand)]
        cmd: CaptureCmd,
    },
    /// Add annotation ops to a screenshot (`annotate`).
    Annotate(AnnotateArgs),
    /// Undo the last revision of a capture (`undo`).
    Undo(RevisionArgs),
    /// Redo the last undone revision of a capture (`redo`).
    Redo(RevisionArgs),
    /// Render a recording to one combined MP4 with the FFmpeg sidecar (`export_video`). Starts a
    /// background job (`jobs get <id>`); `--wait` blocks until it ends.
    Export(ExportArgs),
    /// Bring media files and pictures that CaptureMann did not record into the library as captures
    /// (`import_media`): `import clip.mov memo.m4a photo.jpg --transcribe --wait`. Files only. Starts a
    /// background job (`jobs get <id>`); `--wait` blocks until it ends. `--remove-originals`
    /// moves each original to the Trash after its copy is verified and asks on screen first.
    Import(ImportArgs),
    /// Put 2 to 12 screenshots into one new picture (`create_board`): `board <id> <id> --layout
    /// pair --before-after`. Layouts: pair, grid, strip, free (`--slot x,y,w,h` per image). The
    /// board is a new screenshot capture; the sources are copied in as they are now and not
    /// changed.
    Board(BoardArgs),
    /// Resize, convert, watermark and rename many screenshots at once (`export_images`, Bulk
    /// export): `export-images <id>... --dest ~/Pictures/site --longest 1600 --format jpeg
    /// --watermark-text DRAFT`. Writes new files, never overwrites, never changes the library.
    /// Starts a background job (`jobs get <id>`); `--wait` blocks until it ends.
    ExportImages(ExportImagesArgs),
    /// Browse the library (`list_library`).
    Library {
        #[command(subcommand)]
        cmd: LibraryCmd,
    },
    /// Read and change settings (`get_settings`, `set_settings`).
    Settings {
        #[command(subcommand)]
        cmd: SettingsCmd,
    },
    /// Screen recording: start, pause, resume, stop, status (`start_recording`, ...).
    Record {
        #[command(subcommand)]
        cmd: RecordCmd,
    },
    /// Click Guide (`start_guide`, `stop_guide`, `get_guide`, `set_guide`, `export_guide`): click
    /// through a task once and get a numbered guide with a screenshot of each click.
    Guide {
        #[command(subcommand)]
        cmd: crate::commands::guide::GuideCmd,
    },
    /// Print the text in a screenshot (`recognize_text`, read-only, on this computer only): plain
    /// text in reading order from the rendered image (annotations and redactions applied, so
    /// blurred text is not read). `--region` limits it; `--copy` puts it on the clipboard.
    Text(TextArgs),
    /// List cameras, microphones and system-audio support (`list_devices`).
    Devices,
    /// Print the diagnostics report to paste into an issue (`get_diagnostics`): versions, system,
    /// permissions, models, a few settings, library counts and the last warnings. Nothing is sent.
    Diagnostics,
    /// Print the pointer path and clicks of a recording (`get_cursor_track`): moves, button
    /// down/up, scroll direction, in physical pixels of the screen track. Times are seconds or
    /// `t:<ticks>` (session time); a long track is read in pages (`--limit`, `next_from`).
    Cursor {
        /// Capture id of a recording.
        id: String,
        /// Start of the range, inclusive (seconds or `t:<ticks>`).
        #[arg(long)]
        from: Option<String>,
        /// End of the range, exclusive (seconds or `t:<ticks>`).
        #[arg(long)]
        to: Option<String>,
        /// Most events to print (default 5000, at most 50000).
        #[arg(long)]
        limit: Option<u64>,
    },
    /// Quick Capture presets: list the user's named setups (`list_presets`). Run one with
    /// `--preset` on `capture screenshot` or `record start`. Presets are changed in the app.
    Presets {
        #[command(subcommand)]
        cmd: PresetsCmd,
    },
    /// Print the limits, required fields, privacy options and export presets of a publishing
    /// platform (`get_platform_rules`). Today: `youtube`.
    PlatformRules {
        /// The platform: `youtube`.
        platform: String,
    },
    /// List the destinations set up in Settings (`list_destinations`).
    Destinations,
    /// Copy a capture or a file to a destination in the background (`upload`). Prints the job id.
    Upload(UploadArgs),
    /// Publish a recording to YouTube (`publish_video`), or list the connected accounts
    /// (`publish accounts`). The app asks you to approve every publish; nothing is sent before
    /// you do. Prints the job id.
    Publish(PublishArgs),
    /// Run the MCP server (the `cm-mcp` binary next to this one): stdio by default, local HTTP
    /// with `--http`. Stdout is the MCP channel, so nothing else is printed there.
    Mcp {
        /// Serve Streamable HTTP on 127.0.0.1 with a bearer token instead of stdio.
        #[arg(long)]
        http: bool,
        /// Port for `--http` (default: a random free port).
        #[arg(long, requires = "http", value_name = "N")]
        port: Option<u16>,
    },
    /// Manage the background daemon.
    Daemon {
        #[command(subcommand)]
        cmd: DaemonCmd,
    },
    /// Edit a recording without touching its files: trim, cut, split, speed, background
    /// (`trim`, `cut_segments`, `restore_segments`, `split`, `set_speed`, `set_background`,
    /// `set_audio_mix`).
    /// Times are seconds (`12.5`) or ticks (`t:1500000`); each command is one undo step.
    Edit {
        #[command(subcommand)]
        cmd: EditCmd,
    },
    /// Local AI: speech models, transcripts, captions and suggestions. Everything runs on this
    /// computer; a model is downloaded only when you run `ai models download`.
    Ai {
        #[command(subcommand)]
        cmd: AiCmd,
    },
    /// Background jobs (`get_job`, `list_jobs`, `cancel_job`, `job.*` events).
    Jobs {
        #[command(subcommand)]
        cmd: JobsCmd,
    },
}

#[derive(Debug, Subcommand)]
pub enum AiCmd {
    /// List the speech models, or manage them: `models download|import|use|rm`
    /// (`list_models`, `download_model`, `import_model`, `select_model`, `remove_model`).
    Models {
        #[command(subcommand)]
        cmd: Option<ModelsCmd>,
    },
    /// List the text models of the engine built into CaptureMann, or manage them:
    /// `text-models download|use|rm` (`list_text_models`, `download_text_model`,
    /// `select_text_model`, `remove_text_model`). `use` also turns the built-in engine on; turning it off
    /// ("Don't use a model") is done on the AI page of the app.
    TextModels {
        #[command(subcommand)]
        cmd: Option<TextModelsCmd>,
    },
    /// List the recognizers of the fast live transcript engine, or manage them:
    /// `live-models download|rm <model>` (`list_live_models`, `download_live_model`,
    /// `remove_live_model`). The models are `vi` and `en-es-it-pt`; with them installed the live
    /// transcript uses the fast engine, and the switch is in the app.
    LiveModels {
        #[command(subcommand)]
        cmd: Option<LiveModelsCmd>,
    },
    /// Ask a question across your recordings (`ask_library`): the answer comes from their
    /// transcripts, on this computer, with the recording and moment of every statement. Prints
    /// "Not found in your recordings" instead of guessing. Needs Ask your recordings turned on
    /// in the app, a text model and the search model (`ai ask-model`); exit 2 with the reason
    /// otherwise (`ask_library_off`, `no_text_model`, `no_embedding_model`, `index_building`).
    Ask(AskArgs),
    /// Show how Ask your recordings is set up (`get_ask_status`): on or off, the search model,
    /// how many recordings are indexed. `ask-model download` and `ask-model rm` manage the
    /// search model (`download_ask_model`, `remove_ask_model`); the switch is in the app.
    AskModel {
        #[command(subcommand)]
        cmd: Option<AskModelCmd>,
    },
    /// Transcribe a recording with an installed model (`transcribe`); without a model it tells you
    /// how to get one (exit 2, `no_model`).
    Transcribe(TranscribeArgs),
    /// Print a recording's transcript and caption lines (`get_transcript`).
    Transcript {
        /// Capture id of a recording.
        id: String,
        /// Print the words with their times, not only the caption lines.
        #[arg(long)]
        words: bool,
        /// The lines read so far of an audio recording that is still running
        /// (`get_live_transcript`); the live transcript must be on in the app.
        #[arg(long, conflicts_with = "words")]
        live: bool,
        /// With --live: only lines that start at this second of the recording or later.
        #[arg(long, requires = "live", value_name = "SECONDS")]
        since: Option<f64>,
    },
    /// Add punctuation, capital letters and paragraph breaks to a transcript with the local text
    /// model, without changing a word (`normalize_transcript`). Writes a separate file; the
    /// transcript itself is not changed. Needs a transcript and a downloaded text model (exit 2,
    /// `no_text_model`). Read the result with `ai normalized <id>`.
    Normalize(NormalizeArgs),
    /// Print the normalised transcript (`get_normalized_transcript`).
    Normalized {
        /// Capture id of a recording.
        id: String,
    },
    /// Edit the caption lines (`set_captions`).
    Captions {
        #[command(subcommand)]
        cmd: CaptionsCmd,
    },
    /// Translate the captions into another language (`translate_captions`): into English with
    /// Whisper's translate task (offline, needs the large-v3 or medium model; large-v3-turbo
    /// cannot translate), into any other language with a text model (not available yet: exit 2,
    /// `no_text_model`). Read the result with `ai captions get <id> --language <LANG>`.
    Translate(TranslateArgs),
    /// Suggestions only, nothing is applied (`suggest_zooms`, `suggest_cuts`).
    Suggest {
        #[command(subcommand)]
        cmd: SuggestCmd,
    },
    /// Show how the text model is set up (`get_text_model`), or test it: `text-model test`
    /// (`test_text_model`). The settings are changed in the app only.
    TextModel {
        #[command(subcommand)]
        cmd: Option<TextModelCmd>,
    },
    /// Find who spoke when (`diarize`), or fix the speakers: `speakers rename|merge|assign|list`
    /// (`set_speakers`). Runs on this computer; without a speaker model it fails with exit 2
    /// (`no_speaker_model`).
    Speakers(SpeakersArgs),
    /// Write a report from a recording's transcript with the local text model
    /// (`generate_report`): `report <id> --template minutes`; or `report templates|get|export|
    /// delete|edit` (`list_report_templates`, `get_report`, `export_report`, `delete_report`,
    /// `edit_report`). Needs a transcript and a local text model (exit 2, `no_text_model`).
    Report(ReportArgs),
}

#[derive(Debug, Args)]
#[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
pub struct ReportArgs {
    #[command(subcommand)]
    pub cmd: Option<ReportCmd>,
    /// Capture id of a recording that has a transcript.
    #[arg(required = true)]
    pub id: Option<String>,
    /// The template: `summary`, `minutes`, `one_on_one`, `interview`, `product_recap` or
    /// `lecture` (see `ai report templates`).
    #[arg(long, value_name = "ID", required = true)]
    pub template: Option<String>,
    /// Write the note text in this language (`vi`, `es`, ...); default the transcript's.
    #[arg(long, value_name = "LANG")]
    pub lang: Option<String>,
    /// Title of the report.
    #[arg(long)]
    pub title: Option<String>,
    /// An attendee (repeat for several); owners and names come from these and the speakers.
    #[arg(long = "attendee", value_name = "NAME")]
    pub attendees: Vec<String>,
    /// The agenda, as text.
    #[arg(long)]
    pub agenda: Option<String>,
    /// Interview notes: the role.
    #[arg(long)]
    pub role: Option<String>,
    /// Interview notes: a competency to collect evidence for (repeat for several).
    #[arg(long = "competency", value_name = "TEXT")]
    pub competencies: Vec<String>,
    /// Regenerate this report (the old one is replaced only when the new one succeeds).
    #[arg(long, value_name = "REPORT")]
    pub report: Option<String>,
    /// Wait for the job to finish (exit 6 if it fails).
    #[arg(long)]
    pub wait: bool,
    /// With `--wait`: give up after this many seconds (the job keeps running).
    #[arg(long, value_name = "SECS", requires = "wait", value_parser = positive_secs)]
    pub timeout: Option<f64>,
}

#[derive(Debug, Subcommand)]
pub enum ReportCmd {
    /// List the templates (`list_report_templates`).
    Templates,
    /// Print a report as Markdown, or `--json`-style with the global flag; without a report id
    /// list the reports of the recording (`get_report`).
    Get {
        /// Capture id of a recording.
        id: String,
        /// The report (see `ai report get <id>` for the list).
        report: Option<String>,
    },
    /// Write a report as a file (`export_report`): the whole report as Markdown or text, or only its tasks as a Markdown checklist or a calendar file.
    Export {
        /// Capture id of a recording.
        id: String,
        report: String,
        /// `md` or `txt` (the whole report), `tasks` (the tasks as a Markdown checklist) `ics` (the tasks as to-dos of a calendar file; Apple Calendar and Google Calendar do not import to-dos) or `ics-events` (the tasks as all-day events, which every calendar app imports).
        #[arg(long, default_value = "md", value_parser = ["md", "txt", "tasks", "ics", "ics-events"])]
        format: String,
        /// An existing absolute folder; default the recording's `exports/`.
        #[arg(long, value_name = "DIR")]
        out_dir: Option<PathBuf>,
        /// Print the citation times (`[mm:ss]`) after each item, in the checklist and in the `.ics` descriptions (default: left out).
        #[arg(long)]
        times: bool,
    },
    /// Delete a report. One undo step.
    Delete {
        /// Capture id of a recording.
        id: String,
        report: String,
    },
    /// Replace a report's Markdown with the text of a file (`-` reads stdin). One undo step.
    Edit {
        /// Capture id of a recording.
        id: String,
        report: String,
        /// The Markdown file.
        #[arg(long, value_name = "FILE")]
        file: PathBuf,
    },
    /// Tick (or with `--uncheck`, untick) a task of a report (`check_report_item`). One undo step.
    Check {
        /// Capture id of a recording.
        id: String,
        report: String,
        /// The section: `action_items`, `agreed_actions`, `follow_ups` or `next_steps`.
        #[arg(long)]
        section: String,
        /// The item's place in the section, counting from 0.
        #[arg(long)]
        item: u32,
        /// Untick instead of tick.
        #[arg(long)]
        uncheck: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum TextModelCmd {
    /// Send one short prompt to the configured text model and report the reply time (exit 2 with
    /// `no_text_model` when none is set up).
    Test,
}

#[derive(Debug, Args)]
#[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
pub struct SpeakersArgs {
    #[command(subcommand)]
    pub cmd: Option<SpeakersCmd>,
    /// Capture id of a recording with a microphone or system-audio track.
    #[arg(required = true)]
    pub id: Option<String>,
    /// Exactly this many speakers (wins over `--min` and `--max`).
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=32))]
    pub num: Option<u32>,
    /// At least this many speakers.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=32))]
    pub min: Option<u32>,
    /// At most this many speakers.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=32))]
    pub max: Option<u32>,
    /// My microphone only hears me: label the microphone with `profile.display_name` (default
    /// `Me`) and tell speakers apart on the system-audio track only.
    #[arg(long)]
    pub headset: bool,
    /// Wait for the job to finish (exit 6 if it fails).
    #[arg(long)]
    pub wait: bool,
    /// With `--wait`: give up after this many seconds (the job keeps running).
    #[arg(long, value_name = "SECS", requires = "wait", value_parser = positive_secs)]
    pub timeout: Option<f64>,
}

#[derive(Debug, Subcommand)]
pub enum SpeakersCmd {
    /// Name a speaker: `speakers rename <id> 2 Linh`. One undo step.
    Rename {
        /// Capture id of a recording.
        id: String,
        /// Speaker number (see `speakers list`).
        speaker: u32,
        /// The new name.
        name: String,
    },
    /// Fold one speaker into another: `speakers merge <id> 3 1`. One undo step.
    Merge {
        /// Capture id of a recording.
        id: String,
        /// The speaker that goes away.
        from: u32,
        /// The speaker that keeps all the words.
        into: u32,
    },
    /// Give a time range to a speaker: `speakers assign <id> 2 10.5 18`. One undo step.
    Assign {
        /// Capture id of a recording.
        id: String,
        /// Speaker number.
        speaker: u32,
        /// Start, in seconds or `t:<ticks>`.
        start: String,
        /// End, in seconds or `t:<ticks>`.
        end: String,
    },
    /// List the speakers of a recording.
    List {
        /// Capture id of a recording.
        id: String,
    },
}

#[derive(Debug, clap::Args)]
pub struct AskArgs {
    /// The question, in any language.
    pub question: String,
    /// Ask only about this recording (repeat for several; default the whole library).
    #[arg(long = "capture", value_name = "ID")]
    pub captures: Vec<String>,
    /// Search only this kind of recording (repeat for both; default both).
    #[arg(long = "kind", value_name = "KIND", value_parser = ["audio", "video"])]
    pub kinds: Vec<String>,
    /// Only recordings made on or after this date (`2026-11-01`).
    #[arg(long, value_name = "DATE")]
    pub since: Option<String>,
    /// Only recordings made before this date.
    #[arg(long, value_name = "DATE")]
    pub until: Option<String>,
    /// At most this many passages go to the model (1 to 8).
    #[arg(long, value_name = "N")]
    pub limit: Option<u32>,
}

#[derive(Debug, Subcommand)]
pub enum AskModelCmd {
    /// Download the search model (about 635 MB) from the internet (asks you to confirm in the
    /// app). Resumes if it was interrupted; the file is checked against its pinned checksum.
    Download {
        /// Wait for the download to finish (exit 6 if it fails).
        #[arg(long)]
        wait: bool,
        /// With `--wait`: give up after this many seconds (the download keeps running).
        #[arg(long, value_name = "SECS", requires = "wait", value_parser = positive_secs)]
        timeout: Option<f64>,
    },
    /// Delete the search model (asks you to confirm in the app).
    Rm,
}

#[derive(Debug, Subcommand)]
pub enum LiveModelsCmd {
    /// Download a fast live model with the shared speech and language detectors from the
    /// internet (asks you to confirm in the app). Resumes if it was interrupted; every file is
    /// checked against its pinned checksum.
    Download {
        /// `vi` or `en-es-it-pt` (see `capturemann ai live-models`).
        model: String,
        /// Wait for the download to finish (exit 6 if it fails).
        #[arg(long)]
        wait: bool,
        /// With `--wait`: give up after this many seconds (the download keeps running).
        #[arg(long, value_name = "SECS", requires = "wait", value_parser = positive_secs)]
        timeout: Option<f64>,
    },
    /// Delete a fast live model (asks you to confirm in the app).
    Rm { model: String },
}

#[derive(Debug, Subcommand)]
pub enum TextModelsCmd {
    /// Download a text model from the internet (asks you to confirm in the app). Resumes if it
    /// was interrupted; the file is checked against its pinned checksum.
    Download {
        /// Model id (see `capturemann ai text-models`).
        model: String,
        /// Wait for the download to finish (exit 6 if it fails).
        #[arg(long)]
        wait: bool,
        /// With `--wait`: give up after this many seconds (the download keeps running).
        #[arg(long, value_name = "SECS", requires = "wait", value_parser = positive_secs)]
        timeout: Option<f64>,
    },
    /// Use this downloaded text model for the built-in engine.
    Use { model: String },
    /// Delete a downloaded text model (asks you to confirm in the app).
    Rm { model: String },
}

#[derive(Debug, Subcommand)]
pub enum ModelsCmd {
    /// Download a model from the internet (asks you to confirm in the app). Resumes if it was
    /// interrupted.
    Download {
        /// Model id, for example `small` (see `capturemann ai models`).
        model: String,
        /// Wait for the download to finish (exit 6 if it fails).
        #[arg(long)]
        wait: bool,
        /// With `--wait`: give up after this many seconds (the download keeps running).
        #[arg(long, value_name = "SECS", requires = "wait", value_parser = positive_secs)]
        timeout: Option<f64>,
    },
    /// Install a model from a file you already have (no network).
    Import {
        model: String,
        /// The model file, for example `ggml-small.bin`.
        path: PathBuf,
    },
    /// Use this installed model by default.
    Use { model: String },
    /// Delete an installed model (asks you to confirm in the app).
    Rm { model: String },
}

#[derive(Debug, Args)]
pub struct NormalizeArgs {
    /// Capture id of a recording that has a transcript.
    pub id: String,
    /// The language of the transcript for the prompt (`vi`, `en`, ...); default the transcript's.
    #[arg(long, value_name = "LANG")]
    pub language: Option<String>,
    /// Wait for the job to finish (exit 6 if it fails).
    #[arg(long)]
    pub wait: bool,
    /// With `--wait`: give up after this many seconds (the job keeps running).
    #[arg(long, value_name = "SECS", requires = "wait", value_parser = positive_secs)]
    pub timeout: Option<f64>,
}

#[derive(Debug, Args)]
pub struct TranscribeArgs {
    /// Capture id of a recording with a microphone or system-audio track.
    pub id: String,
    /// `auto` (detect), a language code such as `en`, `vi` or `es`, or codes separated by commas to
    /// choose among, such as `vi,en`. Default: the `ai.languages` setting, else detect among all.
    #[arg(long, value_name = "LANG")]
    pub language: Option<String>,
    /// Installed model id (default: the active one).
    #[arg(long, value_name = "MODEL")]
    pub model: Option<String>,
    /// Read the original microphone, as it was recorded (the default; setting
    /// `ai.transcribe_raw_mic` off makes the noise-reduced copy the default instead). It makes no
    /// difference to a recording made without noise reduction.
    #[arg(long, conflicts_with = "denoised_audio")]
    pub original_audio: bool,
    /// Read the noise-reduced copy a recording stores instead of the original microphone.
    #[arg(long, conflicts_with = "original_audio")]
    pub denoised_audio: bool,
    /// Wait for the transcription to finish (exit 6 if it fails).
    #[arg(long)]
    pub wait: bool,
    /// With `--wait`: give up after this many seconds (the job keeps running).
    #[arg(long, value_name = "SECS", requires = "wait", value_parser = positive_secs)]
    pub timeout: Option<f64>,
}

#[derive(Debug, Args)]
pub struct TranslateArgs {
    /// Capture id of a recording that has a transcript.
    pub id: String,
    /// The language to translate into, a code such as `en`, `vi`, `es` or `pt-br`.
    #[arg(long, value_name = "LANG")]
    pub to: String,
    /// `auto` (the default: Whisper for English, the text model for other languages), `whisper`
    /// or `text-model`.
    #[arg(long, value_name = "ENGINE", default_value = "auto",
          value_parser = ["auto", "whisper", "text-model", "text_model"])]
    pub engine: String,
    /// Wait for the translation to finish (exit 6 if it fails).
    #[arg(long)]
    pub wait: bool,
    /// With `--wait`: give up after this many seconds (the job keeps running).
    #[arg(long, value_name = "SECS", requires = "wait", value_parser = positive_secs)]
    pub timeout: Option<f64>,
}

#[derive(Debug, Subcommand)]
pub enum CaptionsCmd {
    /// Print the caption lines: the edited ones, else lines built from the transcript
    /// (`get_captions`).
    Get {
        /// Capture id of a recording.
        id: String,
        /// Read a translation (made by `ai translate`) instead of the original captions.
        #[arg(long, value_name = "LANG")]
        language: Option<String>,
    },
    /// Replace the caption lines from a JSON file, `-` for stdin: an array of
    /// `{ "start": 1.5, "end": 3, "text": "..." }` (seconds or `t:<ticks>`; at most 2 rows of 42
    /// characters and 7 s per line). One undo step.
    #[command(group(ArgGroup::new("src").required(true).args(["file", "clear"])))]
    Set {
        /// Capture id of a recording.
        id: String,
        /// JSON file with the lines (`-` reads stdin).
        #[arg(long, value_name = "FILE")]
        file: Option<String>,
        /// Remove the edited lines (the generated ones come back).
        #[arg(long)]
        clear: bool,
        /// Replace the lines of this translation instead of the original captions (written to
        /// its file; not an undo step).
        #[arg(long, value_name = "LANG")]
        language: Option<String>,
    },
    /// Find and replace text across all caption lines (`replace_in_captions`): the same matching
    /// as the editor's find (Unicode, Vietnamese diacritics exact, NFC and NFD equal). Give
    /// `--find` and `--replace`, or a JSON file of pairs. One undo step; the original transcript
    /// is not changed.
    #[command(group(ArgGroup::new("pairs").required(true).args(["find", "file"])))]
    Replace {
        /// Capture id of a recording.
        id: String,
        /// Text to find.
        #[arg(long, value_name = "TEXT", requires = "replace")]
        find: Option<String>,
        /// Replacement text (may be empty to delete the match).
        #[arg(long, value_name = "TEXT", requires = "find")]
        replace: Option<String>,
        /// Match upper and lower case exactly.
        #[arg(long, requires = "find")]
        match_case: bool,
        /// Match whole words only.
        #[arg(long, requires = "find")]
        whole_word: bool,
        /// JSON file with the pairs (`-` reads stdin): an array of
        /// `{ "find": "...", "replace": "...", "match_case": false, "whole_word": false }`.
        #[arg(long, value_name = "FILE", conflicts_with = "find")]
        file: Option<String>,
        /// Work on this translation instead of the original captions.
        #[arg(long, value_name = "LANG")]
        language: Option<String>,
    },
    /// Fix a misheard word in the caption lines (`fix_transcript_words`): with `--at` only the
    /// occurrence that starts at that time, else every whole-word occurrence (case-insensitive).
    /// The audio and the original transcript are not changed. One undo step.
    Fix {
        /// Capture id of a recording.
        id: String,
        /// The word as the transcript has it.
        #[arg(long, value_name = "WORD")]
        word: String,
        /// What it should say.
        #[arg(long, value_name = "TEXT")]
        to: String,
        /// Fix only the occurrence that starts at this time (seconds or `t:<ticks>`).
        #[arg(long, value_name = "TIME")]
        at: Option<String>,
        /// Work on this translation instead of the original captions.
        #[arg(long, value_name = "LANG")]
        language: Option<String>,
    },
    /// Cut words out of the audio (`cut_transcript_words`): the words that start from `--from`
    /// to `--to` (the start of the first and of the last word, seconds or `t:<ticks>`) are cut as
    /// one `cut_segments` step. The transcript is not changed. One undo step.
    Cut {
        /// Capture id of a recording with a transcript.
        id: String,
        /// Start of the first word to cut (seconds or `t:<ticks>`).
        #[arg(long, value_name = "TIME")]
        from: String,
        /// Start of the last word to cut (seconds or `t:<ticks>`).
        #[arg(long, value_name = "TIME")]
        to: String,
    },
    /// Find and replace in the caption lines, all matches or only one
    /// (`replace_in_transcript`): `--occurrence N` is the match to replace, counted from 1 over
    /// all lines (the editor's `k of N`); without it every match is replaced. One undo step.
    FindReplace {
        /// Capture id of a recording.
        id: String,
        /// Text to find.
        #[arg(long, value_name = "TEXT")]
        find: String,
        /// Replacement text (may be empty to delete the match).
        #[arg(long, value_name = "TEXT")]
        replace: String,
        /// Match upper and lower case exactly.
        #[arg(long)]
        match_case: bool,
        /// Match whole words only.
        #[arg(long)]
        whole_word: bool,
        /// Replace only this match (1 is the first).
        #[arg(long, value_name = "N")]
        occurrence: Option<u32>,
        /// Work on this translation instead of the original captions.
        #[arg(long, value_name = "LANG")]
        language: Option<String>,
    },
    /// Show or hide the captions on the video, and choose whether exports burn them in by
    /// default (`set_caption_options`). Give at least one option. One undo step.
    #[command(group(ArgGroup::new("what").required(true).multiple(true).args(["show", "hide", "burn", "no_burn"])))]
    Options {
        /// Capture id of a recording.
        id: String,
        /// Show the captions in the editor's preview.
        #[arg(long, conflicts_with = "hide")]
        show: bool,
        /// Hide the captions in the editor's preview.
        #[arg(long)]
        hide: bool,
        /// Burn the captions into exported videos by default.
        #[arg(long, conflicts_with = "no_burn")]
        burn: bool,
        /// Do not burn the captions into exported videos by default.
        #[arg(long = "no-burn")]
        no_burn: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum SuggestCmd {
    /// Zoom regions from clicks and cursor activity; apply with `edit zoom`.
    Zooms {
        /// Capture id of a recording.
        id: String,
    },
    /// Silences and filler words to cut; apply with `edit cut`.
    Cuts {
        /// Capture id of a recording.
        id: String,
    },
    /// A title from the transcript, made by the built-in text model on this computer
    /// (`suggest_title`); nothing is renamed: apply it with `rename`.
    Title {
        /// Capture id of a recording.
        id: String,
        /// Write the title in this language (a code such as `vi`); default the transcript's.
        #[arg(long, value_name = "LANG")]
        language: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum PresetsCmd {
    /// List the presets: id, name, kind, target and a one-line summary.
    List,
}

#[derive(Debug, Subcommand)]
pub enum TargetsCmd {
    /// Same as `capturemann targets`.
    List,
}

#[derive(Debug, Subcommand)]
pub enum CaptureCmd {
    /// Take a screenshot of a display, a window or a region.
    Screenshot(ScreenshotArgs),
    /// Show a capture's metadata and optionally save its current image.
    Get(GetArgs),
}

#[derive(Debug, Args)]
#[command(group(ArgGroup::new("what").multiple(true).args(["display", "window", "region", "pick"])))]
pub struct ScreenshotArgs {
    /// Display id (see `targets`).
    #[arg(long, value_name = "ID", conflicts_with_all = ["window", "pick"])]
    pub display: Option<u32>,
    /// Window id, or a case-insensitive substring of its title or app name. An exact title wins; several partial matches fail with `ambiguous_target` and list their ids.
    #[arg(long, value_name = "ID|TITLE", conflicts_with_all = ["display", "region", "pick"])]
    pub window: Option<String>,
    /// Region `x,y,w,h` in physical px, relative to the display (default: primary display).
    #[arg(
        long,
        value_name = "X,Y,W,H",
        allow_hyphen_values = true,
        conflicts_with = "pick"
    )]
    pub region: Option<String>,
    /// Let the desktop's own picker choose a window, a region or a screen (Wayland sessions,
    /// where windows have no ids). A person at the screen must choose; Esc cancels (exit 3).
    #[arg(long, conflicts_with = "delay")]
    pub pick: bool,
    /// Wait this many seconds (0 to 30) before capturing.
    #[arg(long, value_name = "SECONDS")]
    pub delay: Option<f64>,
    /// Also copy the image to the clipboard.
    #[arg(long)]
    pub copy: bool,
    /// Annotation ops to apply right away: a JSON file, inline JSON, or `-` for stdin.
    #[arg(long, value_name = "OPS")]
    pub annotate: Option<String>,
    /// Write the resulting PNG to this file.
    #[arg(long, value_name = "FILE")]
    pub out: Option<PathBuf>,
    /// Library title (default: `Screenshot yyyy-MM-dd HH.mm`).
    #[arg(long)]
    pub title: Option<String>,
    /// Run a Quick Capture preset by name or id (see `presets list`): it fills the delay, the
    /// copy and the Long Shot mode that this command leaves out; a flag given here wins. A
    /// preset holds no area: without `--display`, `--window` or `--region` the primary display
    /// is captured (a Window preset needs `--window`).
    #[arg(long, value_name = "NAME|ID", conflicts_with = "pick")]
    pub preset: Option<String>,
    /// Long Shot (CAP-6): scroll the window (or area) and stitch one tall image. CaptureMann
    /// scrolls for you (the user confirms it when an agent runs this).
    #[arg(long, conflicts_with = "pick")]
    pub long: bool,
    /// Long Shot: scroll sideways instead of down.
    #[arg(long, requires = "long")]
    pub horizontal: bool,
    /// Long Shot: stop at this length in px (at most 16384).
    #[arg(long, value_name = "PX", requires = "long")]
    pub max_px: Option<u32>,
    /// Long Shot: you scroll by hand (refused for agents).
    #[arg(long, requires = "long")]
    pub hand: bool,
}

#[derive(Debug, Args)]
pub struct GetArgs {
    /// Capture id.
    pub id: String,
    /// Revision (only the current one is supported).
    #[arg(long)]
    pub revision: Option<u64>,
    /// Write the current image (annotations applied) to this PNG file.
    #[arg(long, value_name = "FILE")]
    pub out: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct AnnotateArgs {
    /// Capture id.
    pub id: String,
    /// Ops as a JSON array (or `{"ops": [...]}`): inline JSON, a file path, or `-` for stdin.
    #[arg(
        long,
        value_name = "JSON|FILE|-",
        required_unless_present_any = ["suggest_redactions", "redact_emails", "kinds", "suggest_blueprint"],
        conflicts_with_all = ["suggest_redactions", "redact_emails", "suggest_blueprint"]
    )]
    pub ops: Option<String>,
    /// Replace the existing ops instead of appending (still one undo step).
    #[arg(long, conflicts_with_all = ["suggest_redactions", "redact_emails", "suggest_blueprint"])]
    pub replace: bool,
    /// Write the rendered PNG to this file.
    #[arg(long, value_name = "FILE", conflicts_with_all = ["suggest_redactions", "redact_emails", "suggest_blueprint"])]
    pub out: Option<PathBuf>,
    /// Also copy the rendered image (annotations and redactions applied) to the clipboard.
    #[arg(long, conflicts_with_all = ["suggest_redactions", "redact_emails", "suggest_blueprint"])]
    pub copy: bool,
    /// Do not ask the daemon to send the rendered image back (`return_image: false`).
    #[arg(long, conflicts_with_all = ["out", "suggest_redactions", "redact_emails", "suggest_blueprint"])]
    pub no_image: bool,
    /// Read-only (`suggest_redactions`): find emails, API keys and other tokens (and phone
    /// numbers and IPv4 addresses) with on-device text recognition and print blur rectangles.
    /// Nothing is applied; pass the ones you accept to `annotate --ops` as `blur` ops.
    #[arg(long)]
    pub suggest_redactions: bool,
    /// Like `--suggest-redactions`, but email addresses only.
    #[arg(long, conflicts_with_all = ["suggest_redactions", "suggest_blueprint"])]
    pub redact_emails: bool,
    /// With `--suggest-redactions`: which kinds to look for, comma separated or repeated
    /// (`--kinds email,token --kinds phone`). Default: every kind except `npi`, which is
    /// off unless named. The daemon rejects unknown names.
    #[arg(long, value_name = "KIND[,KIND...]", value_delimiter = ',')]
    pub kinds: Vec<String>,
    /// Read-only (`suggest_blueprint`): find the text lines with on-device text recognition and
    /// print them as boxes (with the measured fill and bar colour) for a `blueprint` op. Nothing
    /// is applied; pass the boxes you want replaced to `annotate --ops` (base edits first).
    #[arg(long, conflicts_with_all = ["suggest_redactions", "redact_emails", "kinds"])]
    pub suggest_blueprint: bool,
}

#[derive(Debug, Args)]
pub struct RevisionArgs {
    /// Capture id.
    pub id: String,
    /// Write the resulting PNG to this file.
    #[arg(long, value_name = "FILE")]
    pub out: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct ExportArgs {
    /// Capture id of a recording.
    pub id: String,
    /// Preset: `quick` (the default: screen + camera bubble + audio, H.264/AAC at the recording's
    /// size), a platform preset (`youtube-4k`, `youtube-1440p`, `youtube-1080p`,
    /// `vertical-1080`, `square-1080`, `source`; -14 LUFS audio) or `gif` / `webm`.
    #[arg(long, default_value = "quick", value_name = "PRESET")]
    pub preset: String,
    /// `gif` or `webm`: the same as `--preset gif` / `--preset webm`.
    /// With `--audio`, `m4a` (the default) or `wav`; `m4a` and `wav` alone imply `--audio`.
    #[arg(long, value_name = "FORMAT", value_parser = ["mp4", "gif", "webm", "m4a", "wav"])]
    pub format: Option<String>,
    /// Export the audio only (`export_audio`): M4A (AAC, 48 kHz) or, with `--format wav`, 48 kHz
    /// 24-bit WAV, with the recording's cuts and speed applied, in the capture's `exports/`
    /// folder. For an audio recording or a screen recording; no video is encoded. M4A is
    /// normalised to -16 LUFS unless `--loudness` says otherwise.
    #[arg(
        long,
        conflicts_with_all = ["preset", "width", "fps", "max_mb", "size", "estimate", "captions", "burn_captions", "no_captions"]
    )]
    pub audio: bool,
    /// For the audio export (`--audio`, or `--format m4a|wav`): which tracks, `mix` (the default), `mic` or `system`.
    #[arg(long, value_name = "TRACKS", value_parser = ["mix", "mic", "system"])]
    pub tracks: Option<String>,
    /// For the audio export: Clear voice. Removes background noise and room sound from the
    /// microphone before the export (a local speech enhancer; takes longer; speech band only).
    /// The recording and its transcript are not changed. Not with `--tracks system`.
    #[arg(long = "clear-voice")]
    pub clear_voice: bool,
    /// For the audio export: also copy the file into this existing folder (never overwrites).
    #[arg(long, value_name = "DIR")]
    pub out_dir: Option<std::path::PathBuf>,
    /// The frame of an MP4 or WebM: `source` (the recording's own size, the default) or a height
    /// step, `1440p`, `1080p`, `720p` or `480p` (`1440`, `1080`, `720` and `480` work too). The
    /// picture keeps its shape and is never enlarged: a step above the recording is refused, one
    /// equal to it is the recording's size. Not for GIF (use `--width`).
    #[arg(long, value_name = "SIZE")]
    pub size: Option<String>,
    /// Print the size to expect ("About 14 MB, up to 35 MB", with the codec and the pixels) instead of exporting.
    /// Takes `--format`, `--size`, `--width` and `--max-mb`; a GIF has no estimate (the size is
    /// known after the export). Free and read-only (`estimate_export`).
    #[arg(
        long,
        conflicts_with_all = ["audio", "fps", "loudness", "captions", "burn_captions", "no_captions", "wait", "timeout"]
    )]
    pub estimate: bool,
    /// GIF width in px (480, 640, 800 or 1024); for WebM an even width, kept for older scripts
    /// (`--size` is the way to choose the frame of an MP4 or WebM, and `--width` cannot be
    /// combined with it).
    #[arg(long, value_name = "PX")]
    pub width: Option<u32>,
    /// GIF and WebM frame rate (GIF: 10, 15 or 24).
    #[arg(long, value_name = "FPS")]
    pub fps: Option<f64>,
    /// GIF and WebM: fit the file under this many MB (10^6 bytes) by lowering the width, frame
    /// rate or bitrate.
    #[arg(long, value_name = "MB")]
    pub max_mb: Option<f64>,
    /// Normalise the integrated loudness to this level in LUFS (-40 to -5; -14 is the usual
    /// platform target), with a -1 dBTP true-peak limiter. Default: keep the recorded level.
    /// With `--audio`: `off` turns the normalisation off (the default for M4A is -16), and
    /// `podcast` (-16 LUFS) and `broadcast` (-23 LUFS) name the two usual targets.
    #[arg(long, value_name = "LUFS|off|podcast|broadcast", allow_negative_numbers = true, value_parser = loudness_arg)]
    pub loudness: Option<Loudness>,
    /// Write the captions as a file instead of a video: `srt`, `vtt`, `txt` (plain text, one
    /// caption line per row) or `md` (Markdown) in the capture's `exports/` folder (`export_captions`), with the
    /// recording's cuts and speed applied. Run `capturemann ai transcribe` first.
    #[arg(
        long,
        value_name = "FORMAT",
        value_parser = ["srt", "vtt", "txt", "md"],
        conflicts_with_all = ["preset", "format", "width", "fps", "max_mb", "size", "estimate", "loudness", "wait", "timeout"]
    )]
    pub captions: Option<String>,
    /// With `--captions txt`: start every line with `[mm:ss]` (or `[hh:mm:ss]` for long
    /// recordings).
    #[arg(long, requires = "captions")]
    pub timestamps: bool,
    /// With `--captions`: write this translation (made by `ai translate`) instead of the original
    /// captions. The file is `<title> - captions.<LANG>.<format>`.
    #[arg(long, value_name = "LANG", requires = "captions")]
    pub language: Option<String>,
    /// With `--captions srt`: start every cue with `NAME:` once the recording has speakers
    /// (VTT, TXT and Markdown name them on their own).
    #[arg(long = "speaker-names", requires = "captions")]
    pub speaker_names: bool,
    /// Burn the captions into the video (white text on a dark box, inside the platform's safe
    /// area). The default is the recording's `ai captions options --burn` setting. Needs a
    /// transcript: run `capturemann ai transcribe` first.
    #[arg(
        long = "burn-captions",
        conflicts_with_all = ["captions", "no_captions"]
    )]
    pub burn_captions: bool,
    /// Leave the captions out of the video even if the recording is set to burn them in.
    #[arg(long = "no-captions", conflicts_with = "captions")]
    pub no_captions: bool,
    /// Wait for the export to finish and print its file (exit 6 if it fails).
    #[arg(long)]
    pub wait: bool,
    /// With `--wait`: give up after this many seconds (exit 6; the export keeps running).
    /// Without it the command waits for as long as the job is queued, held or running.
    #[arg(long, value_name = "SECS", requires = "wait", value_parser = positive_secs)]
    pub timeout: Option<f64>,
}

/// A `--loudness` value: a target in LUFS, or `off` (audio export only).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Loudness {
    Off,
    Lufs(f64),
}

fn loudness_arg(s: &str) -> Result<Loudness, String> {
    match s {
        "off" => return Ok(Loudness::Off),
        "podcast" => return Ok(Loudness::Lufs(-16.0)),
        "broadcast" => return Ok(Loudness::Lufs(-23.0)),
        _ => {}
    }
    loudness_lufs(s).map(Loudness::Lufs)
}

fn loudness_lufs(s: &str) -> Result<f64, String> {
    let v: f64 = s
        .parse()
        .map_err(|_| "must be a number of LUFS".to_owned())?;
    if v.is_finite() && (-40.0..=-5.0).contains(&v) {
        Ok(v)
    } else {
        Err("must be from -40 to -5 LUFS".to_owned())
    }
}

fn positive_secs(s: &str) -> Result<f64, String> {
    let v: f64 = s
        .parse()
        .map_err(|_| "must be a number of seconds".to_owned())?;
    if v.is_finite() && v > 0.0 {
        Ok(v)
    } else {
        Err("must be greater than 0".to_owned())
    }
}

#[derive(Debug, Args)]
pub struct UploadArgs {
    /// Capture id (or use `--file`).
    #[arg(required_unless_present = "file", conflicts_with = "file")]
    pub capture_id: Option<String>,
    /// Upload this file instead of a capture.
    #[arg(long)]
    pub file: Option<String>,
    /// Destination id (see `destinations`); the default destination when absent.
    #[arg(long = "to")]
    pub to: Option<String>,
    /// Folder inside the destination; replaces its folder pattern.
    #[arg(long)]
    pub folder: Option<String>,
    /// What to send of a capture: `export`, `original` or `both`.
    #[arg(long, value_parser = ["export", "original", "both"])]
    pub what: Option<String>,
}

#[derive(Debug, Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct PublishArgs {
    #[command(subcommand)]
    pub cmd: Option<PublishCmd>,
    #[command(flatten)]
    pub send: PublishSendArgs,
}

#[derive(Debug, Subcommand)]
pub enum PublishCmd {
    /// List the connected publish accounts with today's upload count (`list_publish_accounts`).
    Accounts,
}

#[derive(Debug, Args)]
pub struct PublishSendArgs {
    /// Capture id of the recording to publish.
    pub capture_id: Option<String>,
    /// Platform; only `youtube` is built.
    #[arg(long, default_value = "youtube")]
    pub platform: String,
    /// Account id from `publish accounts`; the default account when absent.
    #[arg(long)]
    pub account: Option<String>,
    /// Video title (required, at most 100 characters).
    #[arg(long)]
    pub title: Option<String>,
    #[arg(long)]
    pub description: Option<String>,
    /// Tags, comma separated.
    #[arg(long, value_delimiter = ',')]
    pub tags: Vec<String>,
    /// `private`, `unlisted` or `public`; the account's default (never public) when absent.
    #[arg(long, value_parser = ["private", "unlisted", "public"])]
    pub privacy: Option<String>,
    /// Is the video made for kids? Required by YouTube; there is no default.
    #[arg(long = "made-for-kids", value_parser = ["yes", "no"])]
    pub made_for_kids: Option<String>,
    /// Absolute path of a JPG or PNG thumbnail (up to 2 MB).
    #[arg(long)]
    pub thumbnail: Option<String>,
    /// Export with this preset first (for example `youtube-1080p`); the newest export otherwise.
    #[arg(long = "export-preset")]
    pub export_preset: Option<String>,
    /// Also upload the captions as an SRT track.
    #[arg(long)]
    pub captions: bool,
    /// YouTube category id (28, Science & Technology, when absent).
    #[arg(long)]
    pub category: Option<String>,
    #[arg(long)]
    pub playlist: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum LibraryCmd {
    /// List captures, newest first.
    List(LibraryListArgs),
    /// Full-text search (same as `list --query`).
    Search {
        text: String,
        #[command(flatten)]
        paging: LibraryPaging,
    },
    /// Rename a capture: sets its title and renames its folder (`rename_capture`).
    Rename {
        /// Capture id.
        id: String,
        /// The new title.
        title: String,
    },
    /// Move a capture to the Trash (`delete_capture`). The user must approve on screen. With
    /// `--also-remote` the dialog lists the remote copies that are deleted first.
    Rm {
        /// Capture id.
        id: String,
        /// Also delete the remote copies the capture records, PERMANENTLY: Google Drive files
        /// and folders, copies in local destination folders, YouTube videos. If one step fails
        /// the capture is kept and the error says what was and was not deleted.
        #[arg(long)]
        also_remote: bool,
    },
    /// Change the folder the library lives in (`move_library`). The user must approve on screen
    /// (the dialog names the old and the new folder and the size); nothing is deleted from the
    /// old folder. The app uses the new folder after it restarts. Prints the job id; `--wait`
    /// blocks until the copy ends.
    Move(MoveArgs),
}

#[derive(Debug, Args)]
pub struct ImportArgs {
    /// The files to import (video: MP4, MOV, M4V, MKV with H.264 or HEVC; audio: M4A, WAV, MP3;
    /// pictures: PNG, JPEG, which become screenshots you can annotate).
    /// Relative paths and `~` are resolved here. Folders are refused.
    #[arg(required = true, num_args = 1.., value_name = "FILE")]
    pub files: Vec<String>,
    /// A title for the file in the same position (repeat the flag in order; the file name is the
    /// default).
    #[arg(long = "title", value_name = "TITLE")]
    pub titles: Vec<String>,
    /// Transcribe each import afterwards (needs an installed speech model; skipped otherwise).
    #[arg(long)]
    pub transcribe: bool,
    /// With `--transcribe`: the language code (default: detect).
    #[arg(long, requires = "transcribe", value_name = "CODE")]
    pub language: Option<String>,
    /// With `--transcribe`: label the speakers afterwards.
    #[arg(long, requires = "transcribe")]
    pub diarize: bool,
    /// With `--transcribe`: write a report from this template afterwards (`ai report templates`).
    #[arg(long, requires = "transcribe", value_name = "TEMPLATE")]
    pub report: Option<String>,
    /// Move each original to the Trash once its copy in the library is verified. The user must
    /// approve on screen (the dialog lists every file); without `--wait` the answer is awaited
    /// before the command returns the job.
    #[arg(long = "remove-originals")]
    pub remove_originals: bool,
    /// Only check the files and print what would happen; import nothing.
    #[arg(long = "dry-run", conflicts_with_all = ["wait", "transcribe"])]
    pub dry_run: bool,
    /// Wait for the import to finish (the files in the library) and print one line per file. A
    /// transcript from `--transcribe` is a job of its own: its id is printed, it is not waited for.
    /// Exit 6 if no file was imported.
    #[arg(long)]
    pub wait: bool,
    /// With `--wait`: give up after this many seconds (exit 6; the job keeps running).
    #[arg(long, value_name = "SECS", requires = "wait", value_parser = positive_secs)]
    pub timeout: Option<f64>,
}

#[derive(Debug, Args)]
pub struct MoveArgs {
    /// The new library folder (relative paths and `~` are resolved here; the folder is created
    /// if it does not exist).
    pub path: String,
    /// Start an empty library there instead of copying (the old files stay where they are).
    #[arg(long, conflicts_with = "use_existing")]
    pub fresh: bool,
    /// The folder already holds a CaptureMann library: switch to it without copying.
    #[arg(long = "use-existing")]
    pub use_existing: bool,
    /// Wait for the copy to finish (exit 6 if it fails or is cancelled).
    #[arg(long)]
    pub wait: bool,
    /// With `--wait`: give up after this many seconds (exit 6; the job keeps running).
    #[arg(long, value_name = "SECS", requires = "wait", value_parser = positive_secs)]
    pub timeout: Option<f64>,
}

#[derive(Debug, Args)]
pub struct LibraryPaging {
    /// Only `screenshot`, `recording` (screen), `audio` or `guide` (Click Guides).
    #[arg(long, value_parser = ["screenshot", "recording", "audio", "guide"])]
    pub kind: Option<String>,
    /// Only captures with or without upload or publish records.
    #[arg(long, value_parser = ["uploaded", "not_uploaded", "published", "not_published"])]
    pub status: Option<String>,
    /// Page size (1 to 200, default 50).
    #[arg(long)]
    pub limit: Option<usize>,
    /// `next_cursor` of the previous page.
    #[arg(long)]
    pub cursor: Option<String>,
}

#[derive(Debug, Args)]
pub struct LibraryListArgs {
    /// Search text (title match).
    #[arg(long)]
    pub query: Option<String>,
    #[command(flatten)]
    pub paging: LibraryPaging,
}

#[derive(Debug, Subcommand)]
pub enum SettingsCmd {
    /// Print settings (all, or the given dotted keys).
    Get { keys: Vec<String> },
    /// Set `KEY VALUE` pairs; a value is JSON when it parses (60, true), else a string.
    Set {
        #[arg(value_name = "KEY VALUE", required = true)]
        pairs: Vec<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum EditCmd {
    /// Keep only START..END (`trim`).
    Trim {
        /// Capture id.
        id: String,
        #[arg(long, allow_hyphen_values = true)]
        start: String,
        #[arg(long, allow_hyphen_values = true)]
        end: String,
    },
    /// Cut ranges like `10-15 40-42` (`cut_segments`); all are one undo step.
    Cut {
        id: String,
        #[arg(value_name = "START-END", required = true)]
        ranges: Vec<String>,
    },
    /// Bring cut ranges back (`restore_segments`).
    Restore {
        id: String,
        #[arg(value_name = "START-END", required = true)]
        ranges: Vec<String>,
    },
    /// Add a segment boundary (`split`).
    Split {
        id: String,
        #[arg(long, allow_hyphen_values = true)]
        at: String,
    },
    /// Play a range like `30-50` at `--x` times normal speed, 0.25 to 8 (`set_speed`).
    Speed {
        id: String,
        #[arg(value_name = "START-END")]
        range: String,
        /// The speed factor.
        #[arg(long = "x", value_name = "FACTOR")]
        factor: f64,
        /// Keep the audio above 2x (it is muted by default).
        #[arg(long)]
        keep_audio: bool,
    },
    /// Frame the screen on a background (`set_background`). Options left out keep their value.
    Background {
        id: String,
        #[arg(long, value_parser = ["none", "color", "gradient", "image"])]
        kind: String,
        /// `#rrggbb`, two colors `#rrggbb,#rrggbb` for a gradient, or an image path.
        #[arg(long)]
        value: Option<String>,
        /// Padding, percent of the frame (0 to 20).
        #[arg(long)]
        padding: Option<f64>,
        /// Screen corner radius in px (0 to 24).
        #[arg(long)]
        radius: Option<u32>,
        /// Draw a shadow under the screen.
        #[arg(long, value_parser = clap::value_parser!(bool))]
        shadow: Option<bool>,
    },
    /// Balance the mic and system audio (`set_audio_mix`). Options left out keep their value.
    Audio {
        id: String,
        /// Mic level in dB, -96 to 12.
        #[arg(long, allow_hyphen_values = true, value_name = "DB")]
        mic_gain: Option<f64>,
        /// System-audio level in dB, -96 to 12.
        #[arg(long, allow_hyphen_values = true, value_name = "DB")]
        system_gain: Option<f64>,
        /// Mute the mic.
        #[arg(long, value_parser = clap::value_parser!(bool))]
        mic_mute: Option<bool>,
        /// Mute the system audio.
        #[arg(long, value_parser = clap::value_parser!(bool))]
        system_mute: Option<bool>,
        /// Use the denoised mic file (true) or the raw one (false).
        #[arg(long, value_parser = clap::value_parser!(bool))]
        denoise: Option<bool>,
    },
    /// Set how the screen and the camera share the frame over a range like `0-15`
    /// (`set_camera_layout`). A later range overwrites the layouts it overlaps.
    #[command(alias = "layout")]
    Camera {
        id: String,
        #[arg(value_name = "START-END")]
        range: String,
        /// `bubble` (screen with the camera bubble), `screen` (no camera), `camera` (camera full
        /// frame) or `side_by_side` (screen 2/3, camera 1/3).
        #[arg(long, value_parser = ["bubble", "screen", "camera", "side_by_side"])]
        layout: String,
        /// Bubble shape (`bubble` only).
        #[arg(long, value_parser = ["circle", "rounded"])]
        shape: Option<String>,
        /// Bubble `x,y,w,h` as fractions of the frame, w from 0.05 to 1 (`bubble` only).
        #[arg(long, value_name = "X,Y,W,H")]
        rect: Option<String>,
        /// Ring width as a fraction of the bubble (0 to 0.5), or `none` (`bubble` only).
        #[arg(long)]
        ring: Option<String>,
        /// Mirror the camera (true) or not (false).
        #[arg(long, value_parser = clap::value_parser!(bool))]
        mirror: Option<bool>,
        /// Move smoothly from the layout before over 300 ms instead of switching at once.
        #[arg(long)]
        smooth: bool,
    },
    /// Add a zoom region (`set_zooms`): starts at `--at`, lasts `--length`, keeps `--focus` in the
    /// middle. A new region shortens the ones it overlaps.
    Zoom {
        id: String,
        /// When the zoom starts, in seconds or `t:<ticks>` (session time).
        #[arg(long, allow_hyphen_values = true, required_unless_present = "clear")]
        at: Option<String>,
        /// How long it lasts, in seconds (at least 0.8).
        #[arg(long, allow_hyphen_values = true, required_unless_present = "clear")]
        length: Option<String>,
        /// The point kept in the middle as `x,y`, fractions of the frame (default 0.5,0.5).
        #[arg(long, value_name = "X,Y")]
        focus: Option<String>,
        /// Zoom factor, 1.2 to 3 (default 1.8).
        #[arg(long)]
        scale: Option<f64>,
        /// Keep the cursor in view while zoomed.
        #[arg(long)]
        follow_cursor: bool,
        /// Replace every existing zoom with this one.
        #[arg(long)]
        replace: bool,
        /// Remove every zoom.
        #[arg(long, conflicts_with_all = ["at", "length", "focus", "scale", "follow_cursor", "replace"])]
        clear: bool,
    },
    /// Style the telemetry cursor (`set_cursor_style`). Options left out keep their value.
    Cursor {
        id: String,
        /// Size, 1 to 3 times.
        #[arg(long)]
        size: Option<f64>,
        #[arg(long, value_parser = ["off", "light", "strong"])]
        smoothing: Option<String>,
        #[arg(long, value_parser = ["none", "ring", "ripple"])]
        click_effect: Option<String>,
        /// Fade the cursor out after 2 s without movement.
        #[arg(long, value_parser = clap::value_parser!(bool))]
        hide_idle: Option<bool>,
    },
    /// Reframe for a vertical or square export (`set_reframe`).
    Reframe {
        id: String,
        /// The output aspect the setting is for.
        #[arg(long, value_parser = ["9:16", "1:1"])]
        aspect: String,
        #[arg(long, value_parser = ["fit", "fixed", "follow"])]
        mode: Option<String>,
        /// The window centre as `x,y`, fractions of the frame.
        #[arg(long, value_name = "X,Y")]
        focus: Option<String>,
        /// A time inside the segment the focus is for (default: the first segment).
        #[arg(long, allow_hyphen_values = true)]
        at: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum DaemonCmd {
    /// Make sure a daemon is running (starts a headless one if needed).
    Start {
        /// Library folder for a daemon started by this command.
        #[arg(long, env = "CAPTUREMANN_LIBRARY", value_name = "DIR")]
        library: Option<PathBuf>,
    },
    /// Report whether a daemon is running (exit 5, `daemon_unavailable`, if not).
    Status,
}

#[derive(Debug, Subcommand)]
pub enum JobsCmd {
    /// Show one job: state, progress, result or error (`get_job`).
    Get {
        /// Job id.
        id: String,
    },
    /// List jobs, newest first (`list_jobs`).
    List {
        /// Only jobs in this state.
        #[arg(long, value_parser = ["queued", "running", "paused", "failed", "done", "cancelled"])]
        state: Option<String>,
        /// Only jobs of this type (`export`, `upload`, ...).
        #[arg(long = "type", value_name = "TYPE")]
        job_type: Option<String>,
        /// Page size (1 to 200, default 50).
        #[arg(long)]
        limit: Option<usize>,
    },
    /// Cancel a job; cancelling a cancelled job does nothing (`cancel_job`).
    Cancel {
        /// Job id.
        id: String,
    },
    /// Retry a failed or cancelled job, or continue one that is waiting for a sign-in
    /// (`retry_job`).
    Retry {
        /// Job id.
        id: String,
    },
    /// Print the active jobs, then stream `job.*` events until interrupted.
    Watch {
        /// Event topics (default `job.*`).
        #[arg(long = "topic", value_name = "TOPIC")]
        topics: Vec<String>,
        /// Stop after this many events (for scripts); the initial snapshot does not count.
        #[arg(long, value_name = "N")]
        max_events: Option<usize>,
    },
}

#[derive(Debug, Subcommand)]
pub enum RecordCmd {
    /// Start a recording (`start_recording`). Asks for confirmation in the CaptureMann window
    /// and waits (up to 5 minutes) for the answer and for the countdown, unless the user turned
    /// the confirmation off for AI agents in Settings.
    Start(Box<RecordStartArgs>),
    /// Pause the running recording (`pause_recording`).
    Pause(RecordRefArgs),
    /// Resume a paused recording (`resume_recording`).
    Resume(RecordRefArgs),
    /// Mute or unmute the microphone of the running recording without stopping it
    /// (`set_mic_muted`). Muted time is digital silence in the mic files and is listed in the
    /// manifest. Works while recording or paused, on a recording that has a microphone track.
    Mic(RecordMicArgs),
    /// Add a marker (a moment to come back to) to the running recording at the current time
    /// (`add_marker`), or to a finished recording with `--capture` and `--at`. Markers are kept
    /// in recorded time: a pause does not move them.
    Marker(RecordMarkerArgs),
    /// Stop and save the recording (`stop_recording`). Also cancels a countdown and a running
    /// 60 fps self-test.
    Stop(RecordRefArgs),
    /// Show the state of the recording: elapsed time, tracks, mic level, disk (`get_recording_status`).
    Status(RecordRefArgs),
    /// Test whether this machine records 60 fps without late frames (`run_fps_selftest`): records
    /// about 10 s of the screen, measures late and dropped frames, deletes the video and keeps only
    /// the result. 60 fps is accepted by `record start --fps 60` only after a pass. Asks for
    /// confirmation in the CaptureMann window when run by an agent.
    Selftest(RecordSelftestArgs),
    /// Stream `recording.*` events until interrupted.
    Watch {
        /// Event topics (default `recording.*`).
        #[arg(long = "topic", value_name = "TOPIC")]
        topics: Vec<String>,
        /// Stop after this many events (for scripts).
        #[arg(long, value_name = "N")]
        max_events: Option<usize>,
    },
}

#[derive(Debug, Args)]
pub struct RecordSelftestArgs {
    /// Display id to test (see `targets`; default: the primary display).
    #[arg(long, value_name = "ID")]
    pub display: Option<u32>,
    /// Output size to test (default: the `recording.size` setting, else source).
    #[arg(long, value_parser = ["source", "2160p", "1440p", "1080p", "720p"])]
    pub size: Option<String>,
    /// Video codec to test (default: the `recording.codec` setting, else auto).
    #[arg(long, value_parser = ["auto", "hevc", "h264"])]
    pub codec: Option<String>,
}

#[derive(Debug, Args)]
#[command(group(clap::ArgGroup::new("state").required(true).args(["mute", "unmute"])))]
pub struct RecordMicArgs {
    /// Mute the microphone.
    #[arg(long)]
    pub mute: bool,
    /// Unmute the microphone.
    #[arg(long)]
    pub unmute: bool,
    /// Recording id (default: the running recording).
    #[arg(long = "id", value_name = "RECORDING_ID")]
    pub recording_id: Option<String>,
}

#[derive(Debug, Args)]
pub struct RecordMarkerArgs {
    /// A short label for the marker.
    #[arg(long)]
    pub label: Option<String>,
    /// Recording id (default: the running recording).
    #[arg(long = "id", value_name = "RECORDING_ID", conflicts_with = "capture")]
    pub recording_id: Option<String>,
    /// A finished recording to mark (needs `--at`).
    #[arg(long, value_name = "CAPTURE_ID", requires = "at")]
    pub capture: Option<String>,
    /// Seconds of recorded time (pauses removed): where to mark a finished recording, or an
    /// earlier moment of the running one (with --label, name the marker already there).
    #[arg(long, value_name = "SECONDS")]
    pub at: Option<f64>,
    /// Take back the marker you set at --at on the running recording.
    #[arg(long, requires = "at", conflicts_with_all = ["capture", "label"])]
    pub remove: bool,
}

#[derive(Debug, Args)]
pub struct RecordRefArgs {
    /// Recording id (default: the running recording).
    #[arg(long = "id", value_name = "RECORDING_ID")]
    pub recording_id: Option<String>,
}

#[derive(Debug, Args)]
pub struct RecordStartArgs {
    /// Record audio only (microphone and/or system audio; no screen, camera or cursor): the
    /// result is an audio recording in the library. Use `--mic <ID>` for a specific microphone,
    /// `--system-audio` for system audio and `--preset` for a use case.
    #[arg(
        long,
        conflicts_with_all = [
            "display", "window", "region", "size", "fps", "codec", "quality", "camera",
            "camera_resolution", "camera_shape", "camera_size", "camera_pos", "no_camera_mirror",
            "no_cursor", "cursor_separate", "exclude_apps", "exclude_windows"
        ]
    )]
    pub audio: bool,
    /// With `--audio`, the use case of the recording: `room` (interview, 1:1, meeting around a
    /// laptop), `online` (call: adds system audio), `lecture`, `product` (demo call: adds system
    /// audio) or `note` (voice note). Any other value is the name or id of a Quick Capture
    /// preset (see `presets list`): it fills the options this command leaves out (a flag given
    /// here wins), an audio preset makes an audio recording, and the confirmation shows the
    /// resulting plan.
    #[arg(long, value_name = "NAME|ID")]
    pub preset: Option<String>,
    /// How many people speak (1 to 8), for an audio recording: stored with it and used by the
    /// automatic speaker step. Leave it out when you do not know.
    #[arg(long, requires = "audio", value_name = "N", value_parser = clap::value_parser!(u32).range(1..=8))]
    pub people: Option<u32>,
    /// Display id to record (see `targets`; default: the primary display).
    #[arg(long, value_name = "ID", conflicts_with = "window")]
    pub display: Option<u32>,
    /// Record one window: its id, or a case-insensitive substring of its title or app name. An exact title wins; several partial matches fail with `ambiguous_target` and list their ids.
    #[arg(long, value_name = "ID|TITLE", conflicts_with_all = ["display", "region"])]
    pub window: Option<String>,
    /// Record a region `x,y,w,h` in physical px, relative to the display.
    #[arg(long, value_name = "X,Y,W,H", allow_hyphen_values = true)]
    pub region: Option<String>,
    /// Output size.
    #[arg(long, value_parser = ["source", "2160p", "1440p", "1080p", "720p"])]
    pub size: Option<String>,
    /// Frame rate.
    #[arg(long, value_parser = ["30", "60"])]
    pub fps: Option<String>,
    /// Video codec (default: HEVC above 1920 px, else H.264).
    #[arg(long, value_parser = ["auto", "hevc", "h264"])]
    pub codec: Option<String>,
    /// Bitrate preset.
    #[arg(long, value_parser = ["high", "balanced", "small"])]
    pub quality: Option<String>,
    /// Record the webcam: `on` (the camera chosen in Settings > Webcam & audio if it is connected, else the system default), `off`, or a camera id (see `devices`).
    #[arg(long, value_name = "on|off|ID", num_args = 0..=1, default_missing_value = "on")]
    pub camera: Option<String>,
    /// Camera resolution.
    #[arg(long, value_parser = ["720p", "1080p"])]
    pub camera_resolution: Option<String>,
    /// Webcam bubble shape.
    #[arg(long, value_parser = ["circle", "rounded"])]
    pub camera_shape: Option<String>,
    /// Webcam bubble size (small 160, medium 240, large 320 px).
    #[arg(long, value_parser = ["s", "m", "l"])]
    pub camera_size: Option<String>,
    /// Webcam bubble position (default `bottom-left`): `bottom-right`, `top-left`, ... or `X,Y` as fractions 0..1.
    #[arg(long, value_name = "POSITION", allow_hyphen_values = true)]
    pub camera_pos: Option<String>,
    /// Store the camera display mirror flag off (the recorded pixels are never flipped).
    #[arg(long)]
    pub no_camera_mirror: bool,
    /// Record the microphone: `default` (the microphone chosen in Settings > Webcam & audio if it is connected, else the system default input), `off`, or a microphone id (see `devices`).
    #[arg(long, value_name = "default|off|ID", num_args = 0..=1, default_missing_value = "default")]
    pub mic: Option<String>,
    /// Do not write the noise-suppressed microphone track.
    #[arg(long)]
    pub no_denoise: bool,
    /// Also record system audio.
    #[arg(long)]
    pub system_audio: bool,
    /// Record only this app's sound as system audio (implies `--system-audio`): an app id from
    /// `devices` (macOS bundle id, Windows program file such as `chrome.exe`, Linux app name).
    /// A browser is one app: every tab is recorded.
    #[arg(long, value_name = "APP")]
    pub system_audio_app: Option<String>,
    /// Do not record cursor telemetry (the pointer stays in the video).
    #[arg(long)]
    pub no_cursor: bool,
    /// Record the cursor separately: it is left out of the video and drawn from the telemetry, so
    /// the editor can restyle it (`edit cursor`). Default: the `recording.cursor_separate` setting.
    #[arg(long, conflicts_with = "no_cursor")]
    pub cursor_separate: bool,
    /// Countdown before recording, 0 to 10 seconds (default: the `recording.countdown_s` setting, 3).
    #[arg(long, value_name = "SECONDS")]
    pub countdown: Option<u32>,
    /// Stop automatically after this many seconds of recorded time.
    #[arg(long, value_name = "SECONDS")]
    pub max_duration: Option<f64>,
    /// Library title (default: `Recording yyyy-MM-dd HH.mm`).
    #[arg(long)]
    pub title: Option<String>,
    /// Keep this app (bundle id) out of the recording, in addition to the defaults; repeatable.
    #[arg(long = "exclude-app", value_name = "BUNDLE_ID")]
    pub exclude_apps: Vec<String>,
    /// Keep this window id out of the recording; repeatable.
    #[arg(long = "exclude-window", value_name = "ID")]
    pub exclude_windows: Vec<u32>,
}

/// `text <id>` (ANN-5).
#[derive(Debug, clap::Args)]
pub struct TextArgs {
    /// Capture id of a screenshot.
    pub id: String,
    /// Only this part of the image: `x,y,w,h` in pixels of the original image.
    #[arg(long, value_name = "X,Y,W,H", allow_hyphen_values = true)]
    pub region: Option<String>,
    /// Also put the text on the clipboard (only when text was found).
    #[arg(long)]
    pub copy: bool,
    /// Print each line with its box and confidence instead of the plain text (`--json` always
    /// has the text; with this flag it has the lines too).
    #[arg(long)]
    pub lines: bool,
}

/// `board <id>... --layout ...` (BRD-1).
#[derive(Debug, Args)]
pub struct BoardArgs {
    /// Capture ids of 2 to 12 screenshots, in order.
    #[arg(required = true, num_args = 2..=12)]
    pub ids: Vec<String>,
    /// pair (exactly 2), grid, strip or free.
    #[arg(long, value_parser = ["pair", "grid", "strip", "free"])]
    pub layout: String,
    /// Pair and strip: stack them in a column instead of a row.
    #[arg(long)]
    pub stacked: bool,
    /// Grid: columns (1 to 6).
    #[arg(long, value_name = "N")]
    pub columns: Option<u32>,
    /// Free: the rectangle of one image, `x,y,w,h` in board pixels; give one per image.
    #[arg(long = "slot", value_name = "X,Y,W,H", allow_hyphen_values = true)]
    pub slots: Vec<String>,
    /// Space between images in px (0 to 200).
    #[arg(long)]
    pub gap: Option<u32>,
    /// Space around the board in px (0 to 400).
    #[arg(long)]
    pub margin: Option<u32>,
    /// transparent, white, light_grey, dark or #RRGGBB.
    #[arg(long)]
    pub background: Option<String>,
    /// Corner radius in px (0 to 100).
    #[arg(long)]
    pub radius: Option<u32>,
    /// A soft shadow under each image.
    #[arg(long)]
    pub shadow: bool,
    /// Pair: BEFORE and AFTER labels.
    #[arg(long = "before-after")]
    pub before_after: bool,
    /// A caption under an image; repeat once per image, in order.
    #[arg(long = "caption", value_name = "TEXT")]
    pub captions: Vec<String>,
    /// A title drawn on the board.
    #[arg(long = "title", value_name = "TEXT")]
    pub board_title: Option<String>,
    /// The new capture's title.
    #[arg(long, value_name = "TITLE")]
    pub name: Option<String>,
}

/// `export-images <id>... --dest <folder>` (BLK-1).
#[derive(Debug, Args)]
pub struct ExportImagesArgs {
    /// Capture ids of the screenshots (at most 500).
    #[arg(required = true)]
    pub ids: Vec<String>,
    /// The folder to write to (created when missing).
    #[arg(long, value_name = "DIR")]
    pub dest: String,
    /// Size: the longest side in px.
    #[arg(long, value_name = "PX", conflicts_with_all = ["width", "height", "percent"])]
    pub longest: Option<u32>,
    /// Size: the width in px.
    #[arg(long, value_name = "PX", conflicts_with_all = ["height", "percent"])]
    pub width: Option<u32>,
    /// Size: the height in px.
    #[arg(long, value_name = "PX", conflicts_with = "percent")]
    pub height: Option<u32>,
    /// Size: a percentage of the original (1 to 400).
    #[arg(long, value_name = "P")]
    pub percent: Option<f64>,
    /// Allow a picture to become larger than the original.
    #[arg(long = "allow-larger")]
    pub allow_larger: bool,
    /// png (default), jpeg or webp (lossless).
    #[arg(long, value_parser = ["png", "jpeg", "webp"])]
    pub format: Option<String>,
    /// JPEG quality, 60 to 100.
    #[arg(long)]
    pub quality: Option<u8>,
    /// A text watermark.
    #[arg(
        long = "watermark-text",
        value_name = "TEXT",
        conflicts_with = "watermark_image"
    )]
    pub watermark_text: Option<String>,
    /// A PNG or JPEG watermark.
    #[arg(long = "watermark-image", value_name = "FILE")]
    pub watermark_image: Option<String>,
    /// top_left, top, top_right, left, center, right, bottom_left, bottom or bottom_right.
    #[arg(long = "watermark-position", value_name = "WHERE")]
    pub watermark_position: Option<String>,
    /// 0.05 to 1.
    #[arg(long = "watermark-opacity", value_name = "O")]
    pub watermark_opacity: Option<f64>,
    /// The mark's width as a fraction of the picture, 0.05 to 1.
    #[arg(long = "watermark-size", value_name = "S")]
    pub watermark_size: Option<f64>,
    /// Replace every text line of each picture with a bar in the exported files (on-device text recognition; the screenshots are not changed).
    #[arg(long)]
    pub blueprint: bool,
    /// File names: {name}, {date}, {w} and {h}, and the running number as the letter n in braces (default {name}). Help text cannot print that token literally.
    #[arg(long = "name-pattern", value_name = "PATTERN")]
    pub name_pattern: Option<String>,
    /// Wait for the job and print what was exported and skipped.
    #[arg(long)]
    pub wait: bool,
    /// With `--wait`: give up after this many seconds (exit 6; the job keeps running).
    #[arg(long, value_name = "SECS", requires = "wait", value_parser = positive_secs)]
    pub timeout: Option<f64>,
}
