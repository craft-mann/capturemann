# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and the project follows [Semantic Versioning](https://semver.org/) once it reaches 1.0.

## [Unreleased]

## [0.4.1] - 2026-12-29

0.4.1 (plan `specs/plans/release-0.4.1-plan.md`). **99 MCP tools** (95 in 0.4.0).

### Added
- **Ask AI (Preview, ASK-1 to ASK-4):** ask a question about one recording in its editor (an Ask AI tab; for audio, the third tab of the side panel) and get an answer from its transcript, written by the built-in text model; every statement carries a source chip that moves the playhead to the moment, each citation is checked against the transcript, and nothing found gives "Not found in this recording"; the recordings are indexed on this computer with bge-m3 (MIT, downloaded on request); off by default (`ai.ask_library`, Settings -> AI models); `ask_library` (with `capture_ids` for one recording; without it, across the library, for agents), `get_ask_status`, `download_ask_model`, `remove_ask_model`; `capturemann ai ask [--capture ID]`, `ai ask-model`. A question across all recordings in the app (a page, chats, templates) comes in a later release.

### Fixed
- Linux: the D-Bus library `zbus` is updated to 5.19.1 (advisory RUSTSEC-2026-0724).
- The live transcript reads phrases sooner (the speech engine's window fits the phrase; the language is kept once found): ThinkPad mean delay 2.0 to 3.3 s, was about 8 s.
- A recording of one app's sound on macOS follows a process of that app that starts later, and says when the chosen app plays nothing (`app_silent`).
- The CLI no longer says it waits for a confirmation when `start_recording` is set to Allow.

### Known limits
- Ask AI answers can name the wrong person when recordings look alike; the two helper programs need about 6 GB together; across all recordings only the command line and agents can ask.

## [0.4.0] - 2026-12-14

0.4.0 (plan `specs/plans/release-0.4.0-plan.md`): meetings. **95 MCP tools** (94 in 0.3.9).

### Added
- **Live transcript (Preview, VOC-3):** while recording audio, a panel shows the last lines as they are understood, on this computer (`base`, or `small`); a click on a line adds a marker; the normal transcript replaces it after Stop; off by default (`ai.live_text`); `get_live_transcript`, `capturemann ai transcript <id> --live`; phrases left out when the computer is behind are counted (`dropped_pieces`); Wait until Stop on battery.
- **Record one app's sound (AUD-2.AC4 to AC8):** System audio is All sounds or one app (Windows process loopback, macOS ScreenCaptureKit app filter, Linux PipeWire stream); `--system-audio-app`, `start_recording { system_audio: { app } }`, `list_devices` lists the apps.
- **Notice when a call starts (Preview, VOC-5):** Record, Not now, Never ask per app; off by default (Settings -> Capture & recording -> Meetings); no network.
- Linux audio recordings use the floating bar on X11 and Wayland.

### Changed
- Clear voice keeps the plain export beside it (`<title> - audio-clear.<ext>`); chapters that cannot be written are said (`chapters_dropped`, `note`); a headless `cm-daemon` of a replaced version leaves by itself within about 30 s once idle; Windows packaging notes say what runs where; 52 Vietnamese texts reviewed.

### Fixed
- The "microphone has delivered only silence" notice goes away when sound returns (`recording.warning_cleared`).
- One app's sound on Windows follows the app when it quits and starts again.

### Known limits
- The live transcript can be 7 to 12 s late on slow computers (1 to 4 s on an Apple M4 Pro) and leaves phrases out when behind; echo from speakers is not removed (measured, no-go); music beds can still leak invented text; the meeting notice needs macOS 14.

## [0.3.9] - 2026-12-04

0.3.9 (plan `specs/plans/release-0.3.9-plan.md`). 94 MCP tools (93 in 0.3.8).

### Added
- **Edit by transcript (AI-6b):** select words in the audio editor's transcript (Shift+click, Shift+arrows), Cut or Delete removes them and their sound as one undo step, cut words show struck through, Restore brings them back. `cut_transcript_words` (`capturemann ai captions cut`), 94 tools.
- **Clear voice on audio export:** a local speech enhancer (DPDFNet 2, bundled) cleans the microphone in the export copy only; loudness Off, -16 LUFS podcast or -23 LUFS broadcast; `export_audio` `clear_voice` and `loudness`, CLI `--clear-voice` and `--loudness`.
- **Chapters in M4A exports** from the recording's markers, moved through cuts.
- **Action items out:** `export_report` formats `tasks` (Markdown checklist) and `ics` (calendar to-dos) and `ics-events` (all-day events, the file Apple Calendar imports; it does not take to-dos).

### Changed
- Split lines (Fix all, Find and replace) cut on transcript word ends; `lines_touched` counts changed lines; cut speaker names show a tooltip; `export_audio` reports the measured loudness; the `.ics` carries citation times only with `--times`.

### Held back (measured, not shipped)
Quantised "Faster" Turbo, a Silero check for music beds, flash attention, turns aligned to words, spectral clustering, WeSpeaker, echo removal (reports in `verification/`).

## [0.3.8] - 2026-11-28

Long audio made safe and measured, and a new audio editor (plan `specs/plans/release-0.3.8-plan.md`). 93 MCP tools (90 in 0.3.7).

### Added
- **Audio editor follows the design (AU-6 to AU-8, board A1 to A3):** a 330 px panel with Speakers and Minutes tabs (speaker cards, markers list), Save as and more drop-down menus, Speed in the player row, a pause review bar as drawn on the board, words the engine was unsure of marked with a line and fixed one by one or all at once, find and replace (Cmd/Ctrl+F), moving from word to word with the keyboard, and a Suggest title button that asks the local text model only when pressed.
- **Agents and CLI (AU-7, AU-8):** the tools `fix_transcript_words` (`capturemann ai captions fix`), `replace_in_transcript` (`ai captions find-replace`) and `suggest_title` (`ai suggest title`), the agent side of the audio editor's misheard-word popover, find and replace and Suggest title button (93 tools).
- **Windowed audio (A1).** Long recordings are read, scored and speaker-labelled in windows instead of whole, so memory stays flat: a 4 h Medium run peaked at 2.43 GB (5.73 GB before), speaker error was lower (4 h 11.33 to 9.51 %), word error unchanged. A repeated-share check re-reads a piece that loops. Large v3 needs about 3.1 GB for the model alone.
- **Audio quality gate (A2).** A runner, test sets and `cm-regress --tier audio` measure invented words, word error and speed against stored margins (`docs/development/regression.md`).
- **Live transcription while recording** is measured on all three systems (A5): recording stays clean (no gaps, resyncs or dropped frames; drift 3 to 8 ppm) and live words equal the offline words on macOS.

### Changed
- **One level rule against invented text (A3, AI-1.AC17).** A line over audio that holds only room noise is judged on level alone, for every language. Measured invented words per hour: English 178 to 30, Vietnamese 1823 to 648.
- 16 Vietnamese strings added as drafts (391 drafts in all; review list `locales/vi-review-0.3.8.md`, all drafts in `locales/vi-review-0.3.8-all-drafts.md`).

### Fixed
- **Long Shot:** the join search honours Stop and Esc and has a time budget, so the HUD no longer hangs on a 4K Chrome window with Auto scroll (macOS).
- **Screenshot crop:** Enter in the Crop tool applies the drawn crop instead of replacing it with a default one.
- A text field with a long text and the caret at its end no longer slides back and forth.
- `cm-regress`: `installer.silent` baseline; macOS Screen Recording skip.

### Known limits
- Transcripts: music beds can still leak invented Vietnamese text; the room-level rule was not measured with Silero X.
- Windowed audio: the repeat check is validated on English only; one omission of 80 ms (`day3`) is not caught; no run on Windows, Linux or a 16 GB Mac.
- Live mode: the target of a transcript ready within 30 s after Stop is not met on any system: 84 s on an M4 Pro (48 GB), and on the Windows and Linux ThinkPad a 20 min recording with large-v3-turbo was still not ready an hour after Stop. Recording safety passes on all three systems.
- Wayland: the Quick Capture bar opens at the top-left on GNOME.
- The last-word check on a long real recording ran on Windows and Linux (0 defects), not on macOS.

## [0.3.7] - 2026-11-25

Bug fixes and stabilisation, plus the sidebar cleanup (plan `specs/plans/release-0.3.7-plan.md`). No new capability; 90 MCP tools as in 0.3.6.

### Changed
- **Sidebar cleanup (SB-1 to SB-7).** Two calm buttons, Quick Capture… (⌥⇧C) and Record… (⌥⇧R, red only while recording); one row of six modes with the key printed under each icon (Region ⌥⇧1, Window ⌥⇧2, Display ⌥⇧3, Long Shot ⌥⇧4, Click Guide ⌥⇧5, Audio ⌥⇧V; Ctrl+Alt+Shift elsewhere) and a dot on Preview features; the library lists All captures with its count, then Screenshots, Recordings, Audio and Click Guides in a fixed order; the filter bar holds statuses only, Needs attention first and amber (shown only when above 0, with a matching dot on All captures), and Boards as a view; Agents & CLI shows Ready, Off or Busy; the version is quiet text with a dot after an update; under 960 pt the sidebar is an icon rail with tooltips. **New default shortcuts:** Long Shot ⌥⇧4 and Click Guide ⌥⇧5 (a cleared field stays cleared).
- **Quick Capture bar stays until you close it.** After a capture, a recording or a Long Shot started from it, the bar steps aside and comes back at the same place on the same display: 0.2 s after a screenshot, 1.5 s after the last activity of a recording or Long Shot (QC-1.AC26). It first opens at the middle of the top of the display. **Quick Capture…** is the first item of the macOS app menu. On Video and Audio the Record button takes the room the kind leaves over.
- The FFmpeg-missing message names the right fix per system: Homebrew on macOS, the package manager on Linux, nothing to install on Windows (also in Vietnamese).

### Fixed
- Quick Capture: the empty strip under the bar lets clicks through to the window below (macOS, Windows, X11); the bar can be dragged on X11; Tab and Shift+Tab move between the fields of the preset sheet; the bar opens without a 5 px shift on Windows and the picker no longer makes the window jump; closing the bar and opening the recording bar write no error lines; the Boards intro card closes with its sheet.
- A long toast message grows its window instead of being cut off at the end.
- Long Shot on Windows no longer joins frames that do not overlap on repeating bars (rows were left out in Edge).
- The ambiguous-window error lists no titles of other applications' windows beyond what is needed to choose by id.
- The Windows package's licence list is always the Windows crate set (it names its set in a `Crate set:` line; the Windows package build fails instead of falling back to the macOS list).
- `cm-regress`: `desktop.second_launch` no longer kills or hides real instances, `desktop.hotkey_overlay` skips when another program holds the shortcut, `ai.transcribe` follows `--timeout-scale`.

### Known limits
- Transcripts: over audio that holds only room noise a made-up sentence can still pass the guard (D4); the measured rule the plan asked for was not built, so the limit stays.
- Wayland: the bar opens at the top-left; Linux cannot keep the bar out of a capture another program starts.

## [0.3.6] - 2026-11-22

### Added
- **Quick Capture (QC-1, QC-3, QC-4, QC-5), marked Preview.** One slim icon-only bar (⌥⇧C, Ctrl+Alt+Shift+C on Windows and Linux; first item of the tray and menu-bar menu, a Capture… button in the sidebar dock, a row in the Launcher): kind (1 2 3), target (R W D L), the options of the kind (E C A T, M S B T, M S N K), preset (P, Ctrl+1 to Ctrl+4) and Capture or Record. Tooltips give each name, state and key; the bar is opaque, can be dragged by its background, collapses to a compact form (chevron or key O, remembered), stays open until closed, and splits into two rows on a display narrower than 900 points. Its options are remembered per kind and apart from Settings.
- **After-capture bar (QC-3):** after a panel screenshot with Editor and Copy off, a small bar offers Edit, Copy, Save, Text, Long Shot and Record for that area.
- **Presets (QC-4):** an editor in Settings, four starters (Bug report, Docs shot, Demo video, Meeting), per-preset shortcuts, `presets.json`.
- **Agents and CLI (QC-5):** the `list_presets` tool (90 tools), a `preset` argument on `capture_screenshot` and `start_recording`, `capturemann presets list` and `--preset`.

### Changed
- Transcripts: a doubtful line over audio that is not speech-like is written as `[unclear]` and its words are left out (AI-1.AC12, AC12b, AC16); audio under 30 s is judged when speech and room are clearly apart; every word has an end after its start and the last word of a piece takes the end of its piece. Existing transcripts are unchanged; Re-generate uses the fix.

### Fixed
- A text file named `.png` is rejected as an unreadable image; `annotate` refuses a shape far outside the image; `annotate --out` on a large image no longer answers `internal`; the ambiguous-window error lists only the matching windows; Long Shot says why it stopped and how far it moved the page; the Windows export dialog no longer shows `\\?\`; the Windows rail shows that it scrolls; the Boards intro card closes with its sheet; Vietnamese Click Guide tiles and the Preview pill fit.
- Linux: the Quick Capture bar, the after-capture bar, the preset sheet and the Launcher take the keyboard on X11; toasts no longer stay held by a hover that ended with its window.

## [0.3.5] - 2026-11-18

### Added
- **Line styles (ANN-12).** Arrow, Line, Rectangle and Ellipse can be solid, dashed or dotted: a three-button control in the editor's shape panel (remembered per tool, one undo step) and an optional `style` on the four `annotate` ops (`solid`, `dashed`, `dotted`; solid is not written; an unknown value is `invalid_input` naming the op; an older app keeps the field and draws it solid). The arrow head stays solid.
- **Send feedback in Settings > About**, next to Source on GitHub: opens the GitHub feedback issue form with the app version and the title `CaptureMann {version} general feedback`; nothing is sent before the click and no logs, paths or library data are included. `.github/ISSUE_TEMPLATE/feedback.yml` is the form.
- **Boards are marked Preview** (the feature registry, a label, a popover with Send feedback and a first-use intro card; `create_board` and `board` carry the preview marker). MCP stays at 89 tools.

### Changed
- Click Guide Markdown export names carry the local date and time: `guide-YYYY-MM-DD-HHMMSS.md` and `images-YYYY-MM-DD-HHMMSS/`; nothing existing is overwritten; a guide with no steps is refused; the success toast has an Open folder button.
- `export_guide` refuses to write over an existing file; a destination outside the library and the user's export folders needs a Confirm dialog that shows the exact path.
- A window chosen by title text (`capture screenshot --window <text>` in the CLI) fails with `invalid_input` and the reason `ambiguous_target` when several titles match, and lists the matches (window id, app, title); an exact title still wins.
- The New board sheet hint reads "Use the arrows to change the order" and its pill "Preview".

### Fixed
- **Click Guide:** a guide started by an agent or the CLI shows a passive bar (recording dot, step count, "Started by agent {client}", Stop; the toast has Stop too) and, after a window-move pause, a Paused state with Resume; a clicked object's accessibility name is used for the step title when it has one, and Markdown special characters in titles are escaped; the followed window is read again at every click, a moved or resized window pauses the guide and a click on another window is ignored.
- **Long Shot on Windows** no longer ends after 2 frames on YouTube and carchargeos.com (fine wheel steps for non-console targets, a larger static-panel share, no re-push of an unchanged first pair); a large result no longer fails with `daemon_unavailable: line too long` after the picture was stored (an image over 10 MB is left out of the reply, which names the stored capture; the CLI copies the stored file to `--out`).
- **Window capture on Windows:** a DPI-unaware window fills the picture instead of the top-left corner.
- **Transcripts:** runs of digital silence of 1 s or longer are not given to Whisper and the guard's room level ignores silent frames, so text is no longer invented after a muted stretch.
- **Meeting minutes** in a chosen language are no longer mixed with English: the prompt names the output language, a section in the wrong language is regenerated once (`language_unsure` is counted), and the section titles and labels follow the report's language (Vietnamese entries added).
- The New board sheet and the sidebar Preview pills no longer overlap; the disabled Make a board button names Click Guides; the left rail scrolls in a short window so Settings stays reachable; the export confirmation dialog exposes its text and destination to screen readers.

### Removed
- The PhoWhisper catalogue rows (they were never offered), their strings and the converter folder `packaging/phowhisper/`.

## [0.3.4] - 2026-11-17

### Added
- **Previews (design S24).** Long Shot and Click Guide are marked Preview: one table of feature stages (`cm_core::features`; moving a feature to stable is a one-line change), a Preview popover with a Send feedback button that opens a GitHub issue form with the feature name and the app version only. A preview is only a label: it is always available (a Settings switch and a `feature_disabled` error were built and dropped on Nov 16, 2026). MCP tools of a preview have `_meta.stage: "preview"` and "(preview)" in the description; `capturemann --help` marks them `[preview]`.
- **Long Shot (CAP-6, scrolling capture).** Capture a whole page or window as one picture: Auto scroll (macOS needs Accessibility) or Hand scroll, vertical or horizontal, from the overlay's mode bar, the sidebar tile, the launcher, the menu or a shortcut you set (none by default). A small HUD, a live side preview, a size limit and Esc keep what was captured; fixed headers, footers and toolbars are kept once; a run started by an agent or the CLI shows a passive HUD with Stop. `capturemann long-shot` and the Long Shot tools.
- **Click Guide (GDE-1 to GDE-4).** Click through a task and CaptureMann writes the steps (a picture with a ring and a numbered badge, an OCR title, notes). It records clicks only, never keystrokes, and in 0.3.4 it does not mark or blur text, so check a guide before sharing it. Start on a display or on a chosen window; a bar with Stop, Pause, Note step and Undo step; edit, reorder, retake; export Markdown, HTML or PDF, or copy as rich text; a new `guide` capture kind in the Library; five tools for agents.
- **Retype, Move area and Blueprint (ANN-9 to ANN-11)** as base edits under your other annotations: change text inside a screenshot (the box widens for a longer text; Vietnamese marks are not clipped), move or remove an area, replace text with placeholder bars. None of them is a redaction.
- **Zoom Lens (ANN-8)**, a magnifier loupe (op `magnify`).
- **Boards (BRD-1):** make a pair, strip, grid or free layout from 2 to 12 screenshots, with BEFORE and AFTER labels. The sheet preview is drawn by the same code as the export (`render_preview`), so the preview and the exported picture agree.
- **Export selected as pictures (BLK-1):** size, JPEG or WebP, a name pattern, a watermark and Blueprint.
- **Library selection:** hover a card and tick it; a bar offers Make a board, Export selected and Delete. Canvas text selection in the editor. The Text tool's default colour is chosen from the picture under the text (dark or light, with an outline on a busy picture), `annotate` does the same without a colour.
- **Sidebar tiles** for Long Shot and Click Guide; the Agents & CLI icon shows whether MCP is ready (the MCP card is gone).
- Vietnamese for every new string.
- **CMYK and YCCK JPEG pictures import** (IMP-6.AC10 to AC12): they are converted to 8-bit sRGB with the embedded colour profile, or with the standard formula (honouring Adobe's inverted values) when there is none or it cannot be read; the row says "Converted" and, for an unreadable profile, "profile not read". 0.3.3 refused them as `jpeg_cmyk`.
- **Open with for pictures** (IMP-6.AC13): CaptureMann is listed under Open with for PNG and JPEG files on macOS, Windows (per user, installer component) and Linux; it is never made the default.

### Changed
- The Published page is gone: Recordings has the Published and Needs attention filters, published cards and a Published card on the recording details page; old links open Recordings with Published on.
- Default titles ("Screenshot ...", "Recording ...", "Click Guide ...") use your local time instead of UTC.

### Fixed
- Long Shot: a window closed during a run ends it as `window_closed`, names the window and keeps the frames (it was `internal`, "Failed to copy data", with nothing kept); a run that starts on a page already at its end goes to the top first instead of saying nothing scrolled; the wheel is tried at every point of the area, and windows in front of the target (any owner) are avoided; a page whose side lists are pinned after the first pair no longer ends the run mid-page (Linux Firefox on long articles).
- Copy as rich text reached the clipboard only in some builds; filter chips follow the page (Audio no longer lists Boards or Click Guides); deleting a capture whose upload waits for a Google sign-in is no longer blocked.
- Zoom Lens edge colour fringe; a long library path fails fast with a clear message instead of hanging; `fetch-models.ps1` works on Windows PowerShell 5.1; `library list` prints `-` for a size-less guide.
- Windows: the recording HUD (screen and audio) and the webcam bubble can be dragged. Since 0.2.9 the release text said they could, but the Windows window had no drag region, so the press did nothing (REC-5.AC18). macOS and Linux were not affected.

## [0.3.3] - 2026-11-13

### Added
- **Callout.** A speech bubble or box with text and a tail you drag to point at something (tool K). The box grows to fit its text and the stored box is the drawn box, so the editor, the CLI and agents render the same.
- **Spotlight.** While you drag, the dim and the outline show live. Dim everything except one or more areas (tool S): one spotlight per image, up to 8 holes, dim strength, and a Blur mode that is a look and not a redaction. Added last, it sits under the arrows and callouts you already drew.
- **Step badges: a label, a numbering style and reorder.** Each step can carry a label that sits beside the badge; numbering is 1 2 3, A B C or a b c (after Z come AA, AB), with a start number for all steps; drag a row in the Steps list to reorder, and the numbers follow in one undo step.
- **Stamps** (tool U): check, cross, exclamation, question mark, and the words BEFORE and AFTER, drawn as shapes so they look the same on every system.
- **Import pictures.** PNG and JPEG files import as screenshots (the Import sheet, drag and drop, `capturemann import`, the `import_media` tool): the phone's orientation is applied, the file is converted to 8-bit sRGB, the metadata (including the location) is not copied, and a picture over 16,384 px a side or 50 megapixels is refused. Other picture formats are refused with the format named.
- **A grouped tool palette, a view bar and an image strip in the editor.** The tools sit in eight groups (the last used tool shows on each; every key still picks its tool); the view bar holds Undo, Redo, Copy text, Auto-redact, zoom with a Fit / 100% / 200% menu, and a ⋯ menu with Revert to original; the strip under the canvas moves to the next image in the Library order without leaving the editor.

### Changed
- **Text fields look and behave the same everywhere you type.** A focused field gets a blue frame and ring (mouse or keyboard), a 2 px caret that blinks, a strong blue selection that turns grey when the window is inactive, and error, disabled and read-only states. Double-click selects a word, triple-click everything, Shift+arrows extend the selection; search fields have a clear button and Esc clears before it leaves the field; fields are 36 px high.
- **Text on the screenshot** shows a clear box while you type (an outline that reads on light and dark images, a "Type text" hint), a selected box shows its handles and a hint to double-click or press Enter, and a hovered box shows a dashed outline. A text box can be resized from all four corners.
- **Step rows** use one blue focus colour: the label is plain text at rest and a field while you edit it; Enter saves and opens the next step, Esc restores, Alt+Up and Alt+Down move the step, Delete removes it.
- **Rename** shows a Name label and the keys under the field, selects the whole name on opening, disables Rename while the name is empty or unchanged, and shows a refusal under the field instead of a toast.
- **Editing a caption or transcript line:** Esc now cancels and restores the original text (it used to keep the edit); hovering a line says "click to edit".
- Revert to original, Fit and 100% moved (to the ⋯ menu and the zoom menu); no setting or shortcut was removed.

### Fixed
- **Saving captions while a Google Drive upload waits for you to sign in again.** Editing captions, the transcript or markers was refused ("is being uploaded; wait for the job") while the upload was paused for the Google sign-in; a paused upload no longer blocks these edits (a running one still does, and rename and delete still wait).
- An older CaptureMann that opens a 0.3.3 capture keeps the callouts, spotlight and stamps unchanged (it does not draw them and shows "Kept an annotation this version cannot show"); a step's new label and numbering fields are the one thing it drops if it saves an edit.

## [0.3.2] - 2026-11-12

### Added
- **Copy text from a screenshot (OCR).** A "Copy text" button and a Select text tool (key G) in the editor, a "Copy text" item in the library menu and a button on the capture toast read the text of a screenshot and put it on the clipboard. It uses the same on-device recognizer as Auto-redact (Apple Vision, the Windows recognizer, `tesseract` on Linux) and reads the **rendered image**, so a blurred or pixelated region never comes back as text. For agents: the `recognize_text` MCP tool and `capturemann text`. Windows reads only the OCR languages you have installed; Linux reads English unless you install more `tesseract` language data.
- **A Claude plugin.** `claude plugin marketplace add craft-mann/capturemann` then `claude plugin install capturemann@capturemann-plugins` connects the CaptureMann MCP server to Claude Code and adds skills for screenshots with redaction, screen recording, meeting notes and export. CaptureMann must be installed and running; the plugin adds no network traffic.
- **Agent clients appear in Settings → Agents & CLI as soon as they connect**, with their last tool and call count, so you can allow, restrict or block a client before it asks for anything that needs confirmation.

### Fixed
- **The library thumbnail of a redacted screenshot kept showing the old picture** until the app restarted; the grid now drops its cached crop when a capture changes.
- **Change shortcuts:** a combination with Shift and a digit (Option+Shift+5) is accepted; the shortcuts are released while you press a new combination, so one that is already taken shows "Already used by ..." instead of starting that action; the reason a key is refused is shown under the row you are changing, not at the end of the page; Reset to defaults no longer loses a shortcut when two of them swap places.
- **The sidebar counts now follow a new screenshot or recording on every page** (they stayed behind on the Screenshots, Recordings and Audio pages and during a search), and the screenshot is announced before the clipboard copy.

### Changed
- The "Add client" form preselects Allowed (the documented default) instead of Blocked.

## [0.3.1] - 2026-11-11

### Fixed
- **"Find speakers" on a very long recording could quit the app.** A crash (Nov 10, 2026, 4 h 13 min of audio, automatic speaker count, at 76 %) came from the speech engine's runtime tearing down its shared environment between two windows. The environment is now kept for the life of the app and all engine objects are created and removed one at a time. Not reproduced on the test Mac before the change (PARTIAL; `verification/benchmarks/speaker-engine-teardown-abort-2026-11-10.md`).

### Added
- **The editor opens at once for a long recording.** A 4 hour audio file used to keep you at "Loading..." for 21 s while the whole sound was decoded. The window now shows first (title, timeline, transcript, speakers, report, markers) and the sound is prepared behind it: the transport reads "Preparing the sound... 40 %", the lanes show the overview until the real waveform arrives, Play pressed early starts by itself when the sound is ready, and leaving the recording stops the work. The decode also holds one copy of the sound instead of two (peak memory of the decode 5.6 GB to 2.8 GB on a 4 hour file). The diagnostics "Last runs" show `ui_ready` and `audio_ready` for `editor_load`. VOC-2.AC6 to AC10.
- **A temporary guard against sentences nobody said.** Whisper, trained on video, sometimes writes a sign-off or a promotion ("Subscribe to the channel ...", "Thanks for watching ...") over a stretch with no speech. Two options, nothing built in: new transcripts leave out a line when the audio under it is no louder than the room and the line is long or every word is certain (switch "Leave out lines the audio does not hold" on the AI page, `ai.drop_unsupported_lines`, on by default; **Vietnamese transcripts only for now**: on one English call the check dropped a sentence a person had said softly, so other languages keep every line), and your own list "Lines to leave out" on the AI page (`ai.ignore_phrases`, empty by default; whole phrases or a fragment, capitals, accents and punctuation do not matter). Every dropped line is counted and kept with its time range in the transcript (`dropped`), `lines_dropped` and `lines_ignored` appear in the job result. Finished transcripts are not changed; re-generate to apply. Measured on one library (PARTIAL; three drops of a 4 h Vietnamese file listened to were all noise): it catches text over silence and some sign-offs over room noise, not every invented line (`verification/benchmarks/outro-guard-2026-11-10.md`). AI-1.AC12 to AC14.
- **Import MP3.** An `.mp3` file imports as an audio capture (app, CLI and MCP): decoded once to the standard WAV master, the original kept beside it, the title from the ID3 tag or the file name, and the Import sheet shows the full size first. Bare AAC is still refused. The bundled FFmpeg adds only the MP3 demuxer, decoder and parser (still LGPL).
- **Export: choose size and format, see the file size first.** The Export button opens a popover: MP4, WebM or GIF, the recording's size or 1440p, 1080p, 720p or 480p (never above the recording), and an estimated size: a best guess ("About 14 MB", from the recording's own file size, calibrated on real screen recordings) with the upper bound next to it ("up to 69 MB"; a GIF's size is known after export). `capturemann export <id> --format webm --size 720p [--estimate]` and the MCP `export_video` and new `estimate_export` do the same (`typical_bytes` next to `max_bytes`). WebM now has a bit-rate cap so the bound holds.
- **Transcript progress on every capture.** A recording's page, the audio page and the library card show the same progress (percent, stage, Cancel, error with Retry) as an imported file.

- **The first part of a long transcript is readable while the rest is made.** A recording over 10 minutes is transcribed in pieces of about 5 minutes; after each piece the daemon writes `transcript.partial.json` and publishes `transcript.partial`. `get_transcript`, `capturemann ai transcript` and the MCP tool return the first part marked `partial: true` with `covered_secs` and `total_secs`; the recording's page and the audio editor show it read-only under the progress strip and it grows as pieces finish. Captions, exports, translation, speakers and reports wait for the whole transcript (`busy`). The file goes when the transcript is written, on cancel and on a failure for good In the audio editor the words line above the transport follows the first part too ("The words for this part are still being made." beyond it) and a row of the partial list seeks playback (AI-1.AC6 to AC11).

### Fixed
- **The app no longer quits during a transcription** when the speech engine meets a decode window whose text ends within its first 160 ms (a stray token at the start of a 30-second window, then silence; a long recording reaches one sooner or later, and a 73-minute imported MP3 did on Nov 9, 2026). whisper.cpp 1.8.3 aborted the whole process there (an assertion in the word-timing median filter, present in every release since 0.2.x that used DTW word times). The engine is now a vendored copy (`vendor/whisper-rs-sys`, one patch, exact diff in `vendor/README-CaptureMann.md`) that skips DTW word timing for that one window; its words keep the model's default token times, every other window is unchanged. Reproduced and tested with synthetic clips on this Mac (`cargo test -p cm-ai --test real_dtw_short_window -- --ignored`).
- The export's cancel no longer waits on a pipe held by another process (a Windows CI flake); wind-down waits are bounded.

### Changed
- **The export size bound is honest on Linux GPUs that cannot take a bit rate** (VA-API constant-quality mode, such as the Intel UHD 620 with the iHD driver): the "Up to N MB" figure of an MP4 counts the video at 4 times the usual rate (the stored run had a high-motion 1080p file at 3.6 times the old bound), and no "About" figure is shown there because it is not calibrated; `estimate_export` has a new `constant_quality` field. Mac, Windows and WebM numbers are unchanged.
- Transcripts are made from the **original microphone** by default. Since 0.2.7 the default was the noise-reduced copy a recording stores beside the microphone track, which can drop quiet or distant speakers; the original track reads them. The setting `ai.transcribe_raw_mic` (AI page, "Transcribe from": Original microphone or Noise-reduced copy; `capturemann settings set`, MCP `set_settings`) turns the copy back on, and `capturemann ai transcribe --original-audio` / `--denoised-audio` and the MCP `transcribe` field `original_audio` still choose per run. Nothing is migrated: the setting is read when a transcription starts, a library that never stored it uses the original microphone, a stored value (on or off) is kept, and transcripts already made are not changed. The system-audio track is unchanged.

## [0.3.0] - 2026-11-09

0.3.0 is the Linux release: Linux (Ubuntu 24.04+, x86_64 and aarch64) is no longer an early build. Recording, the camera, import, export and the other features of Windows and macOS are on Linux; reasoned gaps are listed in the release notes. No Windows or macOS file ships with 0.3.0.

### Added (Linux)
- Screen recording is on by default: display, region and (on X11) window recording; GNOME records without the share dialog (Mutter screen-cast, the portal as the fallback); VA-API H.264 where the GPU has it, software VP9 otherwise (labelled); pause, resume, microphone, system audio, banner in the Studio window, crash recovery.
- Webcam recording through Video4Linux2 (MJPEG/YUYV), the camera as its own track, camera picker and check in Settings.
- Cursor track on X11 (XInput2 and XFixes), idle-sleep guard while recording, microphone list from PipeWire, chime player (pw-play, paplay, aplay).
- Import and export without a hardware encoder: software VP9 is the labelled fallback (the result, the CLI and the toast say "VP9, not H.264" and why); VA-API rate mode is probed (CQP-only drivers such as Intel iHD work).
- Wayland: window screenshot through the desktop's own picker (the shell's saved file is used); tray fixes; Shortcuts page tells what works on each desktop.
- Packages: a signed APT repository tool (`make-apt-repo.sh`), `check-package.sh`, `release-build.sh`; the `.deb` ships LICENSE and the desktop entry offers Open with for importable media.
- `cm-regress` for Linux: window shots, Auto-redact window text, recording banner, settings applied, installer cases, Wayland skips with reasons.

### Fixed (Linux)
- "Killed by a signal" when starting a recording (a portal dialog waited for a click).
- Tray: the delay check mark follows, "Recent captures" follows the library.
- Diagnostics: no claim of the system credential store when no Secret Service runs; GPU/encoder line.
- Recording UI: sheet height, shortcut keycaps, share-dialog wording, banner controls, false privacy claims about excluded apps, camera name.

### Changed
- Vietnamese: 117 Linux strings are drafts.

## [0.2.9] - 2026-11-08

0.2.9 is a bug-fix release for Windows and macOS. macOS also receives the changes of 0.2.8 (Windows only). Linux stays at 0.2.6; the next Linux release is 0.3.0.

### Fixed
- Renaming a recording while it is transcribed or while speakers are found no longer loses the result.
- Errors that showed a job id, an operating-system error or a file path now read as a plain sentence (Vietnamese included).
- Reveal in the export toast opens the folder of the exported file with the file selected.
- Annotation editor: Vietnamese text typed with Telex or VNI reaches the Text tool and is exported with its accents; new
  text starts at size 24, white, without an outline.
- The Models page no longer says "Mac" on Windows; the model descriptions are neutral and translated.
- The Speakers tab list scrolls and has a flexible height; the voiceprint note moved to Settings, Privacy.
- Play on Windows opens the file through File Explorer with a quoted path (a capture title with `&`, `^` or `%` could make
  Windows run an extra command).

### Improved
- Recording HUD: drag it by its background and collapse it; position and state are remembered. (Correction: on Windows the drag did not work until 0.3.4.)
- Windows 11: no grey frame or white line around the recording HUD.
- Thumbnails and notification stripes follow the rounded corners of their frame.

### Security
- The PhoWhisper converter requirements (`packaging/phowhisper/requirements.txt`, used only by a maintainer script, not
  shipped) were raised to patched torch and transformers; nothing in the shipped files changed.

## [0.2.8] - 2026-11-06

0.2.8 is the Windows release. CaptureMann on Windows 11 (x64) now records, imports, exports, finds sensitive text, labels
speakers and runs the local text model, as on the Mac. The files are not code-signed (SHA-256 files and winget instead).
It was tested on one laptop (ThinkPad T490, Intel UHD 620, Windows 11); the reports are in `verification/` and all are
PARTIAL. No macOS or Linux build is part of this release: the shared changes below reach them in 0.3.0.

### Added
- **Windows recording** of a display, a window or a region, with the cursor, microphone, system audio (without
  CaptureMann's own sound on a recent Windows) and camera; pause and resume; recovery after a crash. The screen is captured
  with Windows.Graphics.Capture and encoded by the Media Foundation hardware H.264 encoder.
- **Import** of video and audio files on Windows, and **export** with a bundled LGPL FFmpeg (H.264 files tagged BT.709).
- **Auto-redact on Windows** with the recognizer built into Windows (`Windows.Media.Ocr`).
- **Speaker labels** with the two bundled speaker models (pyannote segmentation-3.0, MIT; CAM++, Apache-2.0), **local
  transcription** (whisper.cpp, portable AVX2 build) and the **built-in text model** (`llama-server` v0.7.0).
- **Windows installer** (per user, no administrator rights) and zip, with SHA-256 files and a winget manifest.
- **Agent tools:** `get_cursor_track` (`capturemann cursor`) and `get_platform_rules` (`capturemann platform-rules`); the MCP
  server lists 79 tools.
- **Events and warnings:** `settings.changed`, `camera.reconnected`, an `encoder_overloaded` recording warning and a
  `mic_silent` warning after 4 s of digital silence.
- **`cm-regress`,** a release regression suite that drives the shipped package (tiers smoke, standard, full and hardware);
  `docs/development/regression.md`. A report is stored for each release and platform.
- Vietnamese: the interface text was reviewed by the maintainer on Nov 6, 2026 (86 new entries are still drafts).

### Changed
- Messages, help and settings use the system's own words (Windows, Linux or Mac; File Explorer, Recycle Bin, Credential
  Manager, notification area) instead of always saying "Mac".
- `capturemann settings set` reaches the running app at once, and the capture delay is read for each capture.
- A recording area that is too small is `invalid_input` (`recording_area_too_small`; the smallest side is 18 px); a recording
  whose encoder cannot keep up carries an `encoder_overloaded` warning and honest drop counters.
- Windows is a supported release (Windows 11 x64) and no longer called an early build; Linux stays an early build.

### Fixed
- Windows: every recording crashed at stop; the app panicked at start; Quick Sync refused the video format of import copies
  and exports; a slow screen was reported as 54 % late frames; the area window swallowed clicks meant for the recording
  bar; the countdown, bar and area now appear on the monitor being recorded; windows and displays have their real names;
  window screenshots have the size the picker listed; helper programs no longer open a console window; the CLI no longer
  hangs when it starts the daemon; a 4K recording on an external monitor kept its frame rate.
- Transcription was about 10 times too slow on Windows because the speech engine was built without optimisation (50 s of
  speech now take about 21 s with the `small` model), and "Transcribe" crashed on a CPU without AVX-512.
- `ai transcribe` took a folder of speaker models for a speech model when none was installed; it answers `no_model` again.

### Known limitations
- Not tested: Windows 10 on a real device, NVIDIA and AMD graphics, a second monitor with mixed scaling, SmartScreen on a
  real download. A camera replugged into a different USB port may not resume. Playback follows Windows' default output
  device (an external monitor with speakers may take it over). Sound and picture timing is estimated at 28 to 37 ms, not
  confirmed with an outside reference. The invented outro-style sentence in transcripts of quiet stretches is still a known
  fault. See the release notes for the full list.

## [0.2.7] - 2026-11-04

0.2.7 is a macOS release: Import, steadier transcripts, and a cleaner app log. Windows and Linux builds are not part of it (0.2.8 and 0.3.0). The measured transcript numbers are in `verification/benchmarks/` and the study `docs/research/transcription-quality-study-0.2.7.md`.

### Added

- **Import media.** Bring video and audio files that CaptureMann did not record into the library: an Import sheet and a drop target in the library, cards that show progress on the capture's own card, `capturemann import`, and the MCP tool `import_media`. Formats are what the bundled FFmpeg reads: MP4, MOV, M4V and MKV with H.264 or HEVC video and AAC or PCM audio, M4A and WAV. Transcription and speaker steps after an import are their own jobs, so the import is done when the files are in the library.
- **`[unclear]` and `[noise]` markers.** A stretch the transcript cannot vouch for is shown dimmed in the caption list and the audio Transcript tab instead of as invented words. They are stored beside the words, so captions, reports, translation and search never see them.
- **Automatic transcription** is one control on the AI page: Off, After recording, or While recording (audio recordings; the live mode is off by default and has not had its 20-minute hardware check yet).
- **Speaker finding for long audio** runs in windows linked by voice prints (memory is capped and Cancel is noticed between windows).
- **Tidy a transcript (opt-in).** `capturemann ai normalize <ID>` (and the MCP tool) adds punctuation, capitals and line breaks with the built-in text model. A turn is accepted only if its words are exactly the transcript's (tone marks kept); anything else keeps the raw text. The result is a separate file, `transcript.normalized.json`; the transcript is never changed. No screen for it yet.
- Settings keys with off switches: `ai.lift_quiet_input` (on), `ai.repair_word_times` (on), `ai.background_priority` (on), `ai.transcribe_raw_mic` (off: read the microphone as recorded instead of the noise-reduced copy; `capturemann ai transcribe --original-audio` or `--denoised-audio` choose per run) and `ai.careful_rereads` (off: re-read suspect stretches with beam search; not measured enough to turn on).
- The AI page says Large v3 is recommended for Vietnamese meetings (slower, more memory).

### Changed

- The default theme is dark; messages hide after 5 seconds (errors and progress stay).
- Transcription and speaker finding run at a lower priority and leave two CPU cores free, so the app stays responsive while it works.
- The transcription job shows real progress while it checks the transcript, instead of sitting at 99 %.
- Large v3 Turbo remains the default speech model. Large v3 is better on far-field Vietnamese meetings in the one reference we have (12.8 % against 23.3 % word errors on 5 minutes) and about five times slower.

### Fixed

- **Skipped speech.** Speech that came back with no words is read again; on one private meeting stretch Turbo went from 40 of 298 words to most of them (97.3 % to 29.2 % word errors).
- **Repeated phrases and loops.** A sentence repeated three times in a row, or a word repeated at an impossible pace, is read again and replaced; if it still loops it becomes `[unclear]` or `[noise]`.
- **Garbled characters** (letters from other scripts inside words) are read again or dropped.
- Words stacked on one instant no longer build zero-length caption lines, which blocked saving edits (`lines[N].end: must be after start`); their times are spread between the neighbouring words.
- A quiet-input boost applied to audio with loud peaks made Large v3 worse; the boost now applies only to really quiet audio.
- Import: the file panel opens in front of the window, and the Import button no longer opens a second window.
- The audio editor's "Audio" crumb returns to the Audio library; the audio and video playheads can be dragged; the Exports card and the editor tab rail no longer overflow.
- Log lines: a closed toast window no longer keeps being redrawn (thousands of "window not found" errors), quitting waits for running jobs before the system's 200 ms limit, and one harmless upstream font notice is shown as debug.
- Suggested cuts keep quiet speech (adaptive silence threshold, speech check against words, speakers and the noise-reduced copy).

### Known issues

- Whisper can write sentences nobody said over quiet or noisy stretches (outro-style lines such as thanks for watching). It is reproduced on public test audio and it is not removed yet: no rule we tested separates it from faint speech without losing real words. Marking such a stretch `[unclear]` by hand is the workaround.
- Word accuracy on far-field Vietnamese meetings is about 23 % word errors with Turbo and about 13 % with Large v3 on the one corrected reference we have; there is no change from 0.2.6 in word accuracy on that reference.
- Transcribing while recording is off by default; its hardware check has not been run.
- Windows and Linux are the 0.2.6 early builds; the changes above are macOS only.

## [0.2.6] - 2026-11-03

0.2.6 is the first release with Linux and Windows builds (early builds: no recording yet), published together with the macOS DMGs. The macOS app has one fix. Reports: `verification/LINUX-1-x11-thinkpad-2026-11-02-claude.md`, `verification/LINUX-1-wayland-thinkpad-2026-11-02-claude.md`, `verification/L1-windows-thinkpad-2026-11-02-claude.md` (all PARTIAL).

### Added

- **Linux early build** (Ubuntu 24.04 and other distributions with glibc 2.39 or newer, x86_64 and aarch64): a `.deb` and a tarball with screenshots, annotation, the library, local AI, Auto-redact (through `tesseract`), the `capturemann` command line and the `cm-mcp` server. Recording is not available yet.
- **Windows early build** (x64): a zip and a per-user installer with screenshots, annotation, the library, the command line and the MCP server. Not signed. Recording is not available yet.
- `capturemann diagnostics` and the Permissions page describe the Linux session (X11 or Wayland), the desktop portal, PipeWire, the Secret Service and VA-API.
- `CAPTUREMANN_SECRETS=file` keeps secrets in an owner-only file on a computer without a Secret Service.

### Fixed

- macOS: after an export, the message names only what the MP4 contains (it no longer mentions a camera or audio that is not in the file; part of issue 21, the stuck Record panel, bubble and message seen on an Intel Mac are not explained or fixed).
- Windows: a window screenshot was shrunk and shifted by the invisible border; it is now cut to the window's visible frame.
- Windows: the app window opened with its title bar above the top of a 1920x1080 screen at 150 % scaling; the window picker listed the taskbar as a window; the program and the taskbar entry had the generic icon; the tray icon was a white glyph on a light taskbar.
- Linux (X11): the window picker took no keyboard input under GNOME, offered GNOME's full-screen "Desktop Icons" window (captured black), and the saved-capture toast was cut off so that its close button could not be reached.

### Known issues

- Linux, Wayland, GNOME 46: no window screenshots (the desktop's window chooser does not return the picture), no global shortcuts; copying an image to the clipboard goes through XWayland there and may fail on a Wayland-only session.
- Windows: no text recognizer for Auto-redact; the files are not signed.

## [0.2.5] - 2026-10-30

0.2.5 is about what Auto-redact finds: 21 kinds of sensitive text instead of 4, chosen from the editor, the command line or an agent, with a benchmark that measures it. Benchmark results comparing 0.2.3 and 0.2.5 are added to the release notes from the stored reports in `verification/benchmarks/`.

### Benchmark results (Auto-redact, 0.2.3 to 0.2.5)

Measured with Apple Vision on an Apple M4 Pro (macOS 26.6.2), on 300 synthetic screenshots made by the project from a fixed seed: 211 images in the `dev` layouts and 89 in four `held_out` layouts that were read once after everything was fixed. Report: [`redaction-0.2.5-final-2026-10-30.md`](https://github.com/craft-mann/capturemann/blob/v0.2.5/verification/benchmarks/redaction-0.2.5-final-2026-10-30.md).

| | dev: 0.2.3 | dev: 0.2.5 | held-out: 0.2.3 | held-out: 0.2.5 |
|---|---|---|---|---|
| Kinds looked for | 4 | 20 | 4 | 20 |
| Items scored | 1,367 | 2,275 | 436 | 1,410 |
| Found | 92.2 % | 95.3 % | 94.5 % | 98.6 % |
| Precision | 68.8 % | 92.0 % | 69.2 % | 94.4 % |
| False alarms per image | 2.725 | 0.417 | 2.056 | 0.831 |
| Still readable after the blur | 4.2 % | 2.1 % | 3.4 % | 0.5 % |

- The two versions score different sets of items: 0.2.3 cannot find the 16 kinds it did not know, so "found" is not like for like.
- The images are synthetic and the rules were written for their formats, so these are upper bounds, not real-world accuracy, and a blurred screenshot is not proof that nothing sensitive remains.
- False alarms on screenshots with nothing to find are 0.746 (`dev`) and 0.889 (`held_out`) per image, above our 0.2 target. The generic long-token rule (unchanged) is the main cause, for example full git hashes.
- Private-key blocks are the weakest default kind with Apple Vision (65.5 % of key lines covered on `dev`; the held-out layouts have none). Bare ten-digit numbers without separators and letters-only passwords are not found.
- Windows and Linux have no recognizer yet.

### Added

- **Auto-redact finds 21 kinds instead of 4.** Besides emails, tokens, phone numbers and IPv4 addresses it now proposes payment cards (Luhn, issuer prefix, length) with the expiry date or security code beside them (`card_extra`, found by position, no label needed), Social Security numbers (issuable ranges, masked forms skipped), ITINs, EINs, ABA routing numbers, IBANs, NPIs, DEA numbers, Medicare Beneficiary Identifiers, US passport numbers, VINs, IMEIs, IPv6 and MAC addresses, PEM private-key blocks, `NAME=value` and `"name": "value"` secrets, and URLs that carry a password or a secret in the query. Still only proposals: nothing is applied until you accept, and it runs on your Mac with no network. The MCP tool `suggest_redactions` takes the new kind names in `kinds` (the command line has no `--kinds` flag yet). Details: [`docs/user/redaction.md`](docs/user/redaction.md), spec `specs/features/17-redaction.md` (RED-1 to RED-3).
- **Choose which kinds Auto-redact looks for.** The editor's Auto-redact card has **What to look for** (a switch per group, a chip per kind, Defaults, Search again), the command line has `capturemann annotate <id> --suggest-redactions --kinds ssn,card`, and the MCP tool has `kinds`. The editor chooser is tested with fakes and has not been seen by eye.
- **A benchmark for Auto-redact**: `cargo run -p cm-render --example redaction_bench` builds a synthetic set of 300 screenshots with exact ground truth from a seed and scores recall, precision, false alarms and the end-to-end leak rate (blur, render, read again), per kind and per standard. Reports (Apple Vision, Apple M4 Pro, 2026-10-30): the [final run](https://github.com/craft-mann/capturemann/blob/v0.2.5/verification/benchmarks/redaction-0.2.5-final-2026-10-30.md) with the `dev` and `held_out` layouts (read once), the [0.2.3 baseline](https://github.com/craft-mann/capturemann/blob/v0.2.5/verification/benchmarks/redaction-0.2.3-baseline-2026-10-30.md) and an interim run. Synthetic numbers are an upper bound, not real-world accuracy. A manual cross-check on real screenshots (counts only) is `tests/manual/RED-1.md`, not run yet.
- **The README and the user guide list the kinds from the rule data.** The table between the `redaction-kinds` markers is generated, and a test (`crates/cm-render/tests/redaction_docs.rs`) fails when it differs from the code. New: the README section "Find personal data before you share a screenshot", `docs/user/redaction.md` and `docs/development/redaction.md`.

### Changed

- **`npi` is off by default** (30 % of its proposals were real on the synthetic dev split: a ten-digit number passes its check digit one time in ten); name it in `kinds` to turn it on.
- **Phones, IP addresses and tokens.** US (NANP) phone numbers with two or more separators get higher confidence (0.7), an extension is part of the span, and dates, times, addresses, versions and long digit runs are tested not to be read as phone numbers. IPv6 is found beside IPv4 and loopback and unspecified addresses are no longer proposed. The token rule knows more provider key shapes and bearer credentials; the generic mixed letter-and-digit rule stays at confidence 0.6. On the synthetic dev split with Apple Vision, precision went from 68.8 % to 90.9 % and false alarms per image from 2.725 to 0.550, while the set scored grew from 1,367 to 2,288 items (the two figures score different sets).
- Known limits, stated in the README: formats and checksums only (no names, addresses or dates), text the recognizer cannot read stays, bare ten-digit Vietnamese mobile numbers and letters-only passwords are not found, private-key blocks are partly missed with Apple Vision, and there is no Windows or Linux recognizer. Not a compliance tool.

### Known limitations

- Auto-redact finds formats and check digits, not names, addresses, dates of birth or text next to a label (a CVV or expiry with no card number on screen is missed). Bare ten-digit numbers without separators (for example Vietnamese mobile numbers) and passwords made only of plain letters are not proposed.
- Text the recognizer cannot read cannot be found. Auto-redact needs a recognizer, so it works on macOS only (Apple Vision); Windows and Linux have none yet.
- The false-alarm target (below 0.2 per screenshot with nothing to find) is not met: 0.746 and 0.889 on the synthetic dev and held-out layouts. `npi` is off by default.
- The benchmark is synthetic; the check on real screenshots (`tests/manual/RED-1.md`) has not been recorded. The editor's kind chooser was tried by hand but not recorded in a report.
- The Intel fix for issue 16 (0.2.3, 0.2.4) is still not confirmed on a real Intel Mac.

## [0.2.4] - 2026-10-30

0.2.4 is about finding out where time goes and making problems easier to report. Two speed changes, a log file with a Copy diagnostics button, and measured numbers for the speech, speaker and text models.

### Fixed

- **Intel Macs: a track that throws no longer aborts the app** (GitHub issue 16, second report: 0.2.3 still crashed). The 0.2.3 catch covered the encoder set-up only; the crash report shows the abort in another thread that `RecordingSession` starts, with a macOS exception unwinding out of it. Every call into a track (start, pause, resume, stop) now runs inside an Objective-C exception catch: an optional track that throws is dropped with a warning and the recording goes on, a required one fails the start cleanly. The track that threw is named in the log.
- **Encoder rejects the display size: record smaller instead of failing.** When the hardware encoder rejects the full size with every codec and setting, the recorder now tries 2160p, 1440p and 1080p heights of the same shape (at most three) and the capture is configured for the size that works. The manifest keeps the size asked for in `downscaled_from`. The reasons the encoder gave go to the log file (they went only to standard error, which nobody sees when the app starts from Finder).

### Added

- **Diagnostics.** Each process (the app, the daemon, the overlay) writes a log file in `<config>/logs` (3 files of 2 MB, oldest dropped). Bearer tokens, recording names, transcript text and the home folder are left out (paths start with `~`), a panic is written with its backtrace, and a start that follows a crash logs "did not exit cleanly" once. **Settings, About, Diagnostics, Copy diagnostics** puts a text report on the clipboard: versions, system, permissions, models, a few settings, library counts, the last warnings and the last runs with their time and peak memory. The same text comes from the new MCP tool `get_diagnostics` (tool 74, read-only) and `capturemann diagnostics`. Nothing is sent anywhere. Not yet checked by hand (`tests/manual/DIAG-1.md`).
- **A benchmark harness**: phase timers and peak memory in the app's own work, the `cm-ai` `perf` example and `tests/tools/perf_matrix.py` (one process per configuration, waits for a quiet machine). Two reports in `verification/benchmarks/`: speech and speaker finding on an Apple M4 Pro (three models, thread counts, 1 to 88 minutes), and reports and translation with the built-in text model (11 minutes to 2.5 hours). The notes, the ranked list of what was not done and what was rejected are in `docs/project/performance.md`. None of it ships in the app.

### Changed

- **Speaker finding starts with the automatic transcription** instead of after it, and the two run side by side. An 11-minute recording takes 37 s for both instead of 52.6 s, an 88-minute one 483 s instead of 587 s, with the same transcript text. The transcript itself arrives about 20 % later while both run (11 min: 24.6 s to about 30 s; 88 min: 370 s to 458 s). Turn Auto speakers off to get the old timing.
- **Speaker finding uses up to 8 threads on Apple Silicon** (the number of performance cores) instead of 4: 17 to 21 % faster, identical speaker turns (11 minutes: 33.9 s to 28.0 s). Other computers keep `min(4, cores)`.

### Known limitations

- Translation with the built-in text model stopped with `output_too_long` on two repeated-text stand-ins of 1 and 2.5 hours and kept nothing; a real 88-minute recording translated fine. Reports split a piece on that error, translation does not yet. See `docs/project/performance.md`.
- Export, app start and library timings, and a repeat of every row three times, are not measured yet. The numbers come from one Mac.
- The speaker count with an unknown number of people can run the engine twice on very long recordings (88 minutes: 265 s plus 263 s). Memory of speaker finding grows with length (1.2 GB at 1 hour, 3.5 GB at 2.5 hours).

## [0.2.3] - 2026-10-29

0.2.3 is about speaker detection, plus the Intel Mac recording crash and the fixes found while testing 0.2.2.

### Fixed

- **Intel Macs: starting a screen recording no longer aborts the app** (GitHub issue 16, MacBookPro16,1 with an Intel UHD 630). AVFoundation rejected the encoder settings by throwing an Objective-C exception, which unwound into Rust and killed the process, leaving the "Currently Sharing" indicator up. The encoder set-up (and every frame append) now runs inside an exception catch. A rejected plan is tried again without the optional compression properties, then (for HEVC up to 4096 px wide) as H.264; the manifest records the codec the file really holds. When nothing works the recording says the Mac has no usable hardware encoder instead of crashing, and the reason AVFoundation gave is written to the system log. Not yet confirmed on the reporter's Mac.
- **A short Vietnamese recording came out as Indonesian** ("Hai pinta Recalling screen dan bantuan Jemaah..."). Whisper's language detector listens to the first 30 seconds and, on an 8-second clip, rated Indonesian 55 % and Vietnamese 24 %. A new setting, **Languages you speak** (AI page, `ai.languages`, for example `vi, en`), makes the detector choose only among those; the same clip then reads "kiểm tra Recalling screen". Also `language: "vi,en"` on the `transcribe` tool and `capturemann ai transcribe --language vi,en`. Detection now skips the silence before the first sound. Until the setting is filled in nothing changes: Whisper still picks among all its languages. To repair an old transcript, set the languages and Re-generate it.
- Reveal in Finder on a recording or an audio capture failed with "not a screenshot".
- Cancel on a report left "Writing the report 0%" on screen for ever; the card now clears once the job has stopped.

### Changed

- **Speaker detection uses a better voice model.** The English-only CAM++ model is replaced by the 3D-Speaker CAM++ Chinese-English model (Apache-2.0, 28 MB), and the clustering threshold for an unknown number of people is 1.0 instead of 1.2. On 6 public English conversation clips held back while choosing, the diarization error rate fell from 54 % to 17 % (51 % for calling everyone one speaker) and the speaker count was right in 5 of 6 clips, against 0 of 6. English only: Vietnamese is not measured yet. Details and caveats: `verification/benchmarks/speaker-detection-2026-10-29.md`. Speakers found by 0.2.2 stay as they are until you run Find speakers again.
- Finding speakers shows real progress instead of 0 % until it ends. Cancel still takes effect when the run ends (the speaker library ignores a request to stop).

### Added

- **Languages you speak** (AI page, setting `ai.languages`): see the transcript fix above. The `transcribe` tool and `capturemann ai transcribe` take a list such as `vi,en`.
- A benchmark folder, `verification/benchmarks/`, with the speaker-detection benchmark (setup, public data, results, what it does not show) and the tools behind it: word and diarization error rates (`cm-ai` `measure`), the baseline runner (`baseline`), a draft-reference maker for your own recordings, `tests/tools/make_reference_clips.py` for PriMock57 and AMI clips, and `lang_probe`, which prints Whisper's language probabilities. None of it ships in the app.

### Known limitations

- Speaker accuracy is measured on 14 English conversation clips only. Vietnamese and other languages are not measured, so the accuracy criteria of speaker labels stay open. The speaker count is still a suggestion: 3 of 8 tuning clips and 1 of 6 held-out clips got it wrong, usually one speaker too many.
- Finding speakers on a very long recording uses a lot of memory (about 4.4 GB for 88 minutes) and Cancel takes effect only when the run ends: the speaker library ignores a request to stop. Running it in windows would fix both and is not done.
- The Intel recording fix is untested on a real Intel Mac. If every retry is rejected, recording still fails (with an error instead of a crash); the reason is in the system log.
- The language list only helps once it is filled in; with the field empty a short clip can still be heard as a related language.
- The known limitations of 0.2.2 still apply (no transcript word error rate for Vietnamese, the second reading only on loops, longer runs for long recordings).

## [0.2.2] - 2026-10-28

0.2.2 is about transcripts of long recordings, plus the fixes found while testing 0.2.1. Translation and speaker detection are unchanged and get their own release.

### Fixed

- A long recording no longer fails its report with `invalid_model_output`. When one piece's notes did not fit in the model's reply limit, the JSON was cut off and the retry had no room left; the piece is now split in half (or, for the merge, the notes are kept side by side). Seen on a 2.5-hour Vietnamese recording. 0.2.0 and 0.2.1 have the problem.
- A long recording is no longer transcribed as one phrase repeated thousands of times, and its transcript is checked for the other ways Whisper goes wrong. A Large v3 run on an 88-minute Vietnamese recording came back with one sentence 2,480 times from 5:35 to the end: Whisper writes each 30-second window on the text of the one before, and one bad window carried through the rest. A recording over 10 minutes is now transcribed piece by piece (cut at the quietest spot near every 5 minutes), so a loop cannot pass from one piece to the next, the glossary applies to every piece instead of fading out after the first minutes, and the language found in the first piece is used for the others. Every piece is checked for exact loops and for soft loops (the same sentences coming round with small changes, which an exact-repeat check misses: the noise-reduced reading of that recording had about 8 minutes of them). A bad piece is read again from the other audio of the recording (the original microphone or the noise-reduced copy, whichever was not read) and the better reading is kept; one that is still bad is split in half and done again, and what survives has its repeats taken out. Recordings under 10 minutes are one piece and get the same checks. 0.2.0 and 0.2.1 have the problem.
- A transcription, speaker or report run that the daemon already has is now shown in the window. After a restart the daemon picks up queued and interrupted jobs by itself, and nothing told the window, so the Transcript and Speakers tabs showed nothing while a long transcription was running. The app now reads the daemon's job list at start and whenever an editor opens, and shows those runs with their progress.
- A long transcription no longer starts over from 0% when a recording interrupts it. While you record, the daemon holds background jobs; the transcription had no saved progress, so when the hold ended it began again (seen at 7x% on an 88-minute recording). It now saves its progress after every finished piece and goes on from the last one.
- A one-line field (the rename box, search fields) now scrolls to follow the caret: a long text is no longer cut at the right edge, and the arrow keys reach the whole text.
- The audio editor of a long recording plays again right away. Mixing the preview of an 88-minute recording took about 45 seconds and 12 GB of memory (the exporter's loudness measurement and true-peak limiter ran over the whole mix), and Play was silent until it finished; it now takes under a second and about half the memory. Exports are unchanged.
- The sidebar highlights Audio, not Recordings, while an audio recording is open in the editor.
- The sidebar shows the exact version (for example `v0.2.2`), the same as Settings > About, instead of only major.minor.
- After a long recording the Transcript and Speakers tabs now say that the transcript and the speaker labels are being made, with the progress, and that nothing needs pressing. The automatic transcription was invisible to the editor (the new `transcript.started` event tells it), so the tabs looked idle for minutes.

### Added

- **Original microphone** for transcription: the Re-generate panel has an Audio choice, Noise-reduced (the default) or Original microphone. Noise reduction can remove soft sounds that Whisper needs, so a transcript that misses words may read better from the original. Also `original_audio` on the MCP `transcribe` tool and `capturemann ai transcribe --original-audio`. A recording made without noise reduction is not affected.
- A **Re-generate** button in the Transcript tab of the audio editor: pick another installed speech model and the language, and make the transcript again (the same panel as the recording details page, including what happens to your caption edits). A different model can give a better transcript.

### Changed

- Report exports leave out the citation times by default: Markdown, TXT and Copy no longer print `[mm:ss]` after every item. A new box "Include citation times" under the report (and `include_times` / `capturemann ai report export --times`) adds them. The marked moments keep their times; the report view still shows every citation and seeks.

### Known limitations

- The transcript checks look at repetition, not at accuracy: no word error rate was measured, and the improvement is shown on one 88-minute Vietnamese recording read with Large v3. Other languages, models and recordings are untested.
- The second reading only happens when a piece loops. Speech that one reading simply misses (the noise-reduced copy can drop quiet or distant speakers) is not recovered; "Original microphone" in Re-generate is the way to get it.
- Transcribing a long recording takes longer when pieces are read twice (about 17 minutes for the 88-minute test on an M4 Pro with Large v3), and longer still on slower Macs. Interrupted runs resume from the last finished piece.
- The Whisper translate task and speaker detection are not checked or split into pieces yet.
- The Intel build is still not tested on a real Intel Mac (see 0.2.1).
- The known limitations of 0.2.0 still apply.

## [0.2.1] - 2026-10-28

0.2.1 adds Intel Mac support and nothing else: no new feature and no redesign.

### Added

- A separate download for Intel Macs, `CaptureMann-v0.2.1-macos-x86_64.dmg` (macOS 13 or later), next
  to the unchanged Apple Silicon one. Each download holds one chip only, so the Apple Silicon app does
  not grow. Homebrew picks the right one for your chip. **The Intel build has not been tested on a real
  Intel Mac yet**: it was built and checked on an Apple Silicon Mac (including running it under
  Rosetta). Recording sources, the hardware encoder, permissions and the speed of the speech and text
  models on Intel hardware are untested; expect the models to be slow on older Intel Macs.

### Changed

- The built-in text engine runs on the CPU on Intel Macs (Metal is used on Apple Silicon).
- The release workflow builds both downloads and is started by hand; pushing a tag no longer starts it.

### Known limitations

- The Intel build has not been tested on a real Intel Mac (see above). It is built on Apple Silicon,
  so the first reports from Intel hardware may find problems that this release does not know about.
- The built-in text engine and the speech models run on the CPU on Intel Macs; the default model
  choices were made for Apple Silicon and have not been measured on Intel.
- Everything in the 0.2.0 list below still applies.

## [0.2.0] - 2026-10-27

0.2.0 (voice and meetings). The maintainer sets the date when it is cut. Everything below is built and
tested with scripted fakes; the real speech, speaker and text engines were also run through the CLI on
one 11-minute meeting (Oct 27, 2026). The maintainer used the latest build on one Mac and reported that
recording, screenshots and audio work, and accepted the speaker split on one meeting as working, but
no hardware run is stored in `verification/` yet. See Known limitations.

### Added

- Audio-only recording: a third capture mode next to screenshots and screen recordings. The Record
  sheet has a Screen / Audio switch with five presets (In the room, Online meeting, Lecture or
  talk, Product demo, Voice note), the microphone, system audio or both, a compact HUD with a mic
  meter, Pause, Mute, Marker and Discard, ⌥⇧V to start or stop and ⌥⇧M to add a marker. The
  microphone alone never asks for Screen Recording. A consent line ("Let everyone know they're
  being recorded.") shows before recording. Recordings appear under a new Audio item in the library.
- Markers: add a moment while recording (or later with a time) and see it in the editor and in
  reports. `add_marker` and `capturemann record marker`.
- An editor for audio recordings: a "now speaking" card, lanes for markers, speakers and one
  waveform per track, cuts and suggested cuts, and a Transcript tab with speaker turns and languages.
- Export audio: M4A or WAV, the mix or one track, loudness evened out to -16 LUFS for M4A, tags,
  an optional copy to a folder; also "Export audio only" for screen recordings.
  `capturemann export <id> --audio`.
- Translation: captions to English with Whisper (`large-v3`, offline) and to other languages with the
  built-in text model; one translation per language, edited and exported like the original.
  `capturemann ai translate`.
- A text engine built into CaptureMann (`llama-server`, MIT, bundled in the app) and a model list on
  the AI page, downloaded on request and run on this Mac: Gemma 4 E2B is the default and recommended
  on every Mac, Gemma 4 26B-A4B (about 15 GB) is a higher-quality option shown only on Macs with 32 GB
  of memory or more, Qwen3.5 4B is optional (best for translation into other languages) and Qwen3.5 2B
  is the smallest. A model that needs more memory than this Mac has free shows a warning. Press Use to
  turn it on; there is a Test button and a Remove that deletes the file. There is no remote or cloud
  option, and no Ollama or LM Studio (a server of your own is a later item). The glossary now lives on
  the AI page.
- Reports from a transcript with the built-in text model: meeting minutes, interview notes, one-on-one
  notes, lecture notes, product recap and summary, with times on every item that jump to that
  moment, editing, regenerating and export as Markdown or text. `capturemann ai report`.
- Speaker labels (who spoke when), renaming, merging and reassigning speakers, and speaker names
  in exports and reports. The two speaker models (about 36 MB) are included in the app, so there is nothing to download or
  set up and it works offline. Accuracy has not been measured; the maintainer found it working on one
  meeting and more testing with other people is planned. They are found automatically after each
  transcript (Settings > AI > "Find speakers after each transcript", on by default), using "How many
  people?" from the Record sheet (`start_recording` `people`, `capturemann record start --audio --people N`)
  or the preset's guess; a recording that already has speakers is left alone.
- Whisper models `large-v3` (translation to English) and `large-v3-turbo` (fast transcription, not
  for translation). Large v3 Turbo is the recommended speech model on the AI page.
- The Report view: every item has time chips that jump to the moment, owners, action-item checkboxes,
  a column with the cited moment and a player, Copy, and export to Markdown or TXT with choices to tick.
  After a transcript a toast asks "Write a report?". While a report is written the progress bar follows
  the model (see Fixed).
- An audio recording opens its editor straight away and has no details page; the editor's top bar has
  Reveal in Finder where screen recordings have Recording details.
- The Vietnamese strings added for this release were read through by the maintainer.

### Changed

- The sidebar version badge follows the build (it shows v0.2), instead of a fixed v0.1.
- Release size: the app is about 180 MB. The AI models are not in it and download only when you press
  Download (about 4.4 GB for Large v3 Turbo plus Gemma 4 E2B); only the two small speaker models are inside.

### Fixed

- The progress bar of a report (and of a long translation batch) moved only between model calls, so a normal meeting sat at 0 % and then jumped to done. The text model's answer is now streamed and the bar follows the tokens as they arrive; it still never goes back and reaches 100 % only at the end, and cancelling stops the stream.
- A missing FFmpeg component during audio export is reported as `job_failed` with a reason that
  names the component (it was an `internal` error).

### Known limitations (0.2.0)

- Speaker accuracy has not been measured against labelled recordings (spike S7 is a technical Go
  only); it worked on one 11-minute English meeting for the maintainer, and testing with users and the
  team is planned over the coming weeks. Gemma 4 E2B is the default text model; its quality on your own
  recordings is still being checked (spike S8).
- No first-use setup sheet yet (one place to download the speech and text models when you first
  record); it comes in 0.2.1. Until then the AI page is where models are downloaded.
- Live transcript while recording (VOC-3) is not included; it comes in a later 0.2.x.
- Intel Macs are not supported yet (Apple Silicon and macOS 13+ only); Windows and Linux follow later.
- Ollama and LM Studio (a text model from a server of your own) are not offered; they are a later item.
- The bundled LGPL FFmpeg (built with `make ffmpeg` on Oct 27, 2026) has the `wav` muxer and the
  `pcm_s24le` encoder that WAV export needs; the export itself still awaits its hardware check.
- Hardware reports: the audio recording and the audio export checks (VOC-1, VOC-2) were run by the maintainer on one Mac and reported PASS on Oct 27, 2026 (`verification/VOC-1-2026-10-27-maintainer.md`, `VOC-2-2026-10-27-maintainer.md`); measured numbers (call sync, soak memory and drift, loudness) were not stored, and the AI checks (AI-5, AI-7, AI-8, AI-9) have no stored report yet. What is known otherwise is the maintainer's own use on one
  Mac and the CLI runs above. Manual scripts are in `tests/manual/`.
- A library from 0.1.0 is upgraded when 0.2.0 opens it (the index moves from version 2 to 3; bundles are
  not changed). This was tried on a synthetic 0.1.0 library only; make a copy of a large real library
  before you open it with 0.2.0, and do not open it with 0.1.0 afterwards.

## [0.1.0] - 2026-10-26

First public release. macOS 13+ on Apple Silicon only; Intel Macs follow after 0.1.0, then Windows and Linux.

### Added

- Screenshots of a display, a window or a region, with an annotation editor (arrows, shapes, text,
  pen, highlight, blur) and Auto-redact for emails, keys and tokens, phone numbers and IPv4 addresses.
  The window picker (⌥⇧2) shows live thumbnails of the open windows.
- Screen recording up to the display's native resolution at 30 or 60 fps, with a webcam bubble
  (with its own toolbar for size, shape, mirror and camera off), microphone, system audio and cursor
  telemetry; pause, resume, restart, discard, and crash recovery that loses at most two seconds.
  The start sheet, countdown, recording HUD and a menu-bar icon that shows when the app needs
  attention (for example a missing permission or a failed upload).
- Recording editor: trim, cut, split, speed, background and padding, zoom regions (with a label),
  cursor styling and click effects, audio mix, 9:16 and 1:1 reframe. Changes are non-destructive and
  undoable. Export to MP4, platform presets (YouTube 1080p, 1440p, 4K, vertical, square), GIF and
  WebM through a bundled LGPL FFmpeg.
- Local AI: Whisper transcripts and captions (SRT, VTT, TXT, or burned into the video), a caption
  editor (split at the cursor, find and replace, play this line), a glossary for names and terms,
  and suggestions for zoom regions and for cutting silences and filler words. Models download only
  when you press Download. Word times come from the model's DTW alignment and never start before
  the first sound, so captions line up with the speech even when a recording opens with silence.
- Library of `.cmshot` and `.cmrec` bundles with search and Uploaded and Published filters; bundles
  added or changed outside the app are picked up.
- Storage to local folders and Google Drive (your own Google client), and publishing to YouTube
  (private by default, asks for confirmation every time).
- Every feature as an MCP tool (55 tools, plus resources and prompts) and a `capturemann` command
  line, with per-client permission tiers and on-screen confirmation for recording, publishing and
  deleting.
- Per-tool agent permissions (Settings, Agents & CLI): mutating tools can be set to Allow or Ask first, and starting a recording can be allowed without asking; publish and delete always ask.
- English and Vietnamese interface (Settings, General, Language).
- No telemetry; no network traffic unless you connect a destination or download a model.
- Release builds are a signed and notarized DMG with a SHA-256 file on GitHub Releases.

### Known limitations

- macOS 13 or later on Apple Silicon (arm64) only. Intel Macs and Windows are not supported yet;
  Windows is planned after this release.
- Minimized windows are not listed in the window picker.
- The release DMG is signed with a Developer ID certificate and notarized by Apple, so it opens
  without a Gatekeeper warning. A build you make yourself from source is signed with a local
  identity or ad hoc and is not notarized: on first launch right-click the app and choose Open, or
  run `xattr -dr com.apple.quarantine /Applications/CaptureMann.app`. Each ad hoc build has a
  different signature, so macOS asks for the Screen Recording permission again after you install
  a new one.
- Updates are manual: download the new DMG from GitHub Releases. There is no update check.
- Only Google Drive and YouTube are offered. OneDrive and Dropbox are built but shown as "Coming
  soon"; TikTok and Facebook Pages are not included. Contributions are welcome.
- AI titles, descriptions and chapters are not included; there are no API keys and no text model in
  this release.
- Most features are tested with scripted fakes. Hardware paths were checked by the maintainer on one Mac
  (Apple M4 Pro, macOS 26) and are not stored as reports; the 60 fps self-test, long soaks and sync
  measurements are not done. Drive and YouTube were not run against a real account in automated
  tests. See `specs/04-delivery-plan.md`, "Verification debt".
