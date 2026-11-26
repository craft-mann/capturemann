# VOC-2 manual script: the audio editor and Export audio (boards V4 and V7)

Covers what only a person can check: how the audio editor looks and feels (the card, the lanes,
the overview strip, the Transcript tab in wide mode), playing and seeking by ear, the keys, the
Export audio sheet and the files it writes. The pure logic is covered by `cargo test -p
cm-desktop --lib voice` and `audio_export` (turns, markers, waveform columns, lanes, keys, sheet
choices and size estimate), the headless editor over a real daemon by `--lib audio_tests`, the
layout by `--lib layout_width_tests`, and the export itself by the golden tests of
`cm-media` (`cargo test -p cm-media --test audio_export`, `cm-daemon --test export_audio`).
Behaviour: `specs/features/15-voice.md` (VOC-2). Boards: `design/redesign/screens/png/VoiceEditor.png`
and `VoiceExport.png`. Status: built, tested with fakes, **never seen by eye** before this script
is run.

Nothing here records the screen or the camera. A microphone is not needed either: use the
synthetic fixture for a recording with a mic and a system track, a pause and a cursor path
(`cargo run -p cm-daemon --example make_fixture -- --library <dir> --secs 60`), or any audio
recording of yours. Point a second instance at it (`CAPTUREMANN_LIBRARY=<dir>`
`CAPTUREMANN_CONFIG_DIR=<dir2>`; never your own library). For the transcript steps transcribe it
from the AI page with a downloaded model; for the speaker steps wait for the automatic Find speakers after the transcript (Settings > AI,
on by default; the two speaker models are inside the app, nothing to download), or press Find
speakers in the Speakers tab, or run `capturemann ai speakers <id>`; a recording made with "How many
people?" answered on the Record sheet uses that number. Open a recording of
`kind: "audio"` (a recording made with the Audio mode of the Record sheet, ⌥⇧V). Report in
`verification/` (template in its README). Delete anything you exported.

1. **The page.** Open the recording. Expected: header with "Audio" over the title, a chip with
   the length, **Reveal in Finder** (it replaced Recording details: an audio recording has no details
   page), Upload and **Export audio...** (the primary, light button), no Publish. Press Reveal in
   Finder: Finder shows the `.cmrec` folder. Opening a recording from the Audio view of the library
   goes straight to this editor, never to a details page.
   Under it the "now speaking" card, the timeline card, and the inspector on the **Transcript**
   tab about 560 to 600 px wide. The inspector rail has six tabs in this order: Speed,
   Transcript, Speakers, Report, Suggestions, Output.
2. **Now speaking.** Press Space. Expected: the card shows the speaker (avatar in the speaker's
   colour, name, the time the line began), the current line at 20 px with the word being said
   marked, the time readout `m:ss.f / m:ss.f`, and the key hints (Space, J K L, M, ⌫). Pause in
   a silence: the card keeps the last line. A recording without a transcript says so.
3. **Lanes.** Expected: a ruler, the **Markers** lane (white flags with a bookmark and the
   label), the **Speakers** lane (coloured blocks; the colours are `#8FB0FF #7FD6C2 #F2B880
   #C9A7F5` and then repeat, never red, green or amber; empty without speakers), one waveform per
   track (Mic, System) with the played part brighter than the rest, and the playhead. Scroll
   with the wheel to pan, Cmd/Ctrl and the wheel to zoom (or the toolbar buttons): the ruler,
   flags, blocks and waves follow.
4. **Seeking.** Click on a lane: the playhead moves. Drag on the ruler or a lane: a range is
   selected (blue box). Click a marker flag: the playhead goes to the marker.
5. **Keys.** Space plays and pauses. **J** jumps back 5 s, **K** pauses, **L** plays and, while
   playing, jumps ahead 5 s (it is not the video editor's loop). **M** adds a marker at the
   playhead: a flag appears within a second; ⌘Z removes it. Record with a pause first if you can
   and check a marker set after the pause lands on the same sound (pauses are removed from the
   recorded clock the marker uses).
6. **Cuts.** Select a range and press Delete: it is hatched grey on the lanes and the playing
   skips it (the Length in the Output tab shrinks). R restores. I and O set the in and out points
   (the ends are dimmed).
7. **Suggested cuts.** Suggestions tab: only **Suggest cuts** (no zooms). Press it. Expected: the
   proposals are hatched amber on the lanes with "Suggested cut: {what} at {time}" under them;
   Accept all makes them cuts in one undo step. Since 0.2.7 the list also appears by itself when
   the editor opens (see `AI-UI.md` 16a and 16b); pressing the button looks again.
8. **Overview.** The strip under the lanes shows the whole recording, a box for what the timeline
   shows, a tick for each marker and the playhead. Click it: the view centres there.
9. **Transcript tab.** Expected: the title, "{language} · {n} speakers · click a time to jump
   there", the language switcher (the original with "original", then each translation with
   "translated") and **Translate...**. Turns show the avatar, the name (a speaker nobody renamed
   is "Speaker N" in its colour), a mono time chip, and "overlap" in an amber chip where people
   talked at once; markers appear as dividers with their time between turns. The line under the
   playhead is highlighted and the list follows it while playing, and leaves you alone for two
   seconds after you scroll. Click a time chip or a line: the playhead goes there.
10. **Translate.** Press Translate..., choose a language. Expected: the chooser closes, a chip
    "{language} ..." appears while it runs, and "Translation ready: {language}" arrives as a
    toast with the new language in the switcher. With the turbo model installed and no text model
    the call fails with the daemon's own message in a toast (nothing is hidden). Switch to the
    translation: the lines change, the turns follow the speakers' times.
11. **Footer.** TXT, SRT and VTT save a file in the recording's `exports/` and a toast says
    where (with Show in Finder). With a translation shown the file is in that language. **Speaker
    names** off: the SRT has no names. With no speakers the switch is dimmed.
12. **Export audio.** Press **Export audio...** (or Output > Export audio...). Expected: a sheet
    580 px wide over a dimmed editor: format cards (M4A chosen), tracks (Mix chosen; a track the
    recording does not have is dimmed), "Even out the loudness" on for M4A and off for WAV until
    you flip it, the tags line with the title and date, "Also save a copy to", and the footer with
    "{time} after cuts · about {size}". Choosing Mic only changes the estimate. Esc or the scrim
    or Cancel closes it.
13. **The export.** Choose a copy folder (the system picker) and press **Export M4A**. Expected:
    the sheet closes, a progress toast "Exporting audio..." and then "Audio exported" with the file
    name, size and `-16 LUFS`, **Show in Finder** (the file in `exports/`) and **Upload**. The
    copy is in your folder (never overwriting). Play the file: the length is the length after the
    cuts (±20 ms), Mic only has no system audio, a WAV is 48 kHz 24-bit. Upload with no destination
    configured shows the daemon's message in a toast.
14. **Export audio only on a screen recording.** Open a screen recording that has a microphone:
    Output tab > **Export audio only**, and the details page's Exports card > **Export audio
    only**. Expected: the same sheet over the editor, the same cuts, no video encoded.
15. **Screen recordings.** Their rail has eleven tabs: the Speakers and Report tabs are there
    with a short "coming here" note, nothing else changed.
16. **Narrow and light.** Resize the window to its minimum: the inspector shrinks before the
    left column does and nothing is cut off. Switch the theme to light and back: the lanes,
    chips and the sheet stay readable. `CAPTUREMANN_PSEUDO_LOCALE=1`: no label is clipped.
17. **Vietnamese.** Switch the language: the tab tooltips, the lanes' names, the sheet and the toasts
    are in Vietnamese and fit.

## Opening a long recording (VOC-2.AC6 to AC10, 0.3.1)

Needs an audio recording or import of an hour or more (for example the 4 h file of the
benchmark). Activity Monitor open on the app (Memory column).

1. Click the recording. Expected: the editor shows at once (under a second): title, timeline,
   Transcript tab (partial or final), Speakers, Report, markers. The lanes show a rough shape
   (the overview of the library card) or a thin line.
2. Expected: the line under the transport reads "Preparing the sound... N %" and N grows. No
   spinner without a number.
3. Press Space at once. Expected: the playhead does not run; when the sound is ready it starts
   by itself with the sound. Press Space during the wait on another try: it stays stopped.
4. When ready: the note goes, the lanes show the real waveform, Space plays with sound. Add a
   cut (select, Delete): it applies while the sound was still preparing too (repeat 1 and cut at
   once: the cut shows hatched, no wait).
5. Settings > About > Diagnostics, "Last runs": `editor_load` shows `ui_ready` (well under 1 s)
   and `audio_ready` (the decode time) and the peak memory.
6. Click the recording again, and while it says "Preparing the sound" go back to the library or
   open another recording. Expected: in Activity Monitor no `ffmpeg` process stays and the
   app's memory falls back (it does not keep gigabytes of the abandoned file).
7. Same with a screen recording that has a microphone: it opens, plays without sound for a
   moment if you press Play at once (it waits), then with sound.

Pass: every expected result above, the keys work with the focus on the editor, nothing is
recorded or sent anywhere except the Upload you ask for.

## Speakers tab layout (0.2.9 bug 5)

Uses a library of your own with a 3-speaker, a 6-speaker and a 10-speaker recording (the fixture
`make_fixture` has none; rename speakers in a test recording or merge/split with Find again). The
screenshots are stored with sample names only (Speaker 1, Speaker 2, Alex, Sam), never the names of
real people.

1. Open the recording, Speakers tab, window 1180 x 760: the list shows every row of a 3- and
   6-speaker recording, a 10-speaker list scrolls inside its card with a thin bar; "How many
   people?", "My microphone only hears me" and Find again are visible or one scroll away.
2. Shrink the window to its minimum (720 x 480): at least three rows show at once (the panel body
   scrolls to reach the controls), no row is cut mid-row at rest, wheel and Up/Down scroll the
   list. Repeat with `CAPTUREMANN_PSEUDO_LOCALE=1` and in Vietnamese.
3. Settings > Privacy has five tiles; the fifth reads "Voices are compared in memory only. No
   voiceprint is saved, and people are never recognised across recordings." The Speakers tab
   carries no such sentence.

Store the screenshots (window at 720 x 480 and at the default size, 3 and 10 speakers) in
`verification/` with the report.

## 0.3.8: the transcript-first editor (AU-1 to AU-5)

Not seen by eye when it was built; this is the first look. Use a recording with a transcript, two
speakers, a microphone and a system track, and a few pauses of 1.5 s or more. Sample names only in
screenshots. Store the report in `verification/` (template in its README).

1. Open the recording: the transcript fills the page, the panel on the right opens on Speakers,
   one player row sits above the tracks (play, `0:00.0 / 6:10.8`, tools, zoom, the keyboard
   button), there is no caption card, and nothing is empty below the timeline. The toolbar icons
   show no key letters; hovering one shows its key in the tooltip.
2. Press Space: the turn being played has the speaker's colour on its left edge, the words said
   are bright, the word being said is marked, the rest is dimmer, "Following playback" shows and
   the list scrolls by itself. Scroll the list by hand: the chip becomes "Follow playback" and the
   list stays put; Space (pause, play) or the chip follows again. Click a word: it plays from
   that word.
3. Every turn shows its start time; a click on it jumps there. A new turn starts only when the
   speaker changes or after a pause longer than 2 s.
4. A turn named "Speaker 2" has "Name this speaker": type a name, pick a colour, the form says
   "Renames N turns" (N is the number of that speaker's turns), Save: every turn, the Speakers
   panel (with `3:56 · 64%` style times) and the Speakers lane show the new name and colour; the
   Mic lane reads the name of the person on the microphone alone (no "'s mic"). The same name
   is in the recording's manifest (`speakers`), where an agent reading the speakers finds it.
5. Pauses are shaded on the waveform. "Review N pauses" opens the bar: Pause 1 of N with its
   length and time, the timeline zooms to the pause. Space plays it with a second either side,
   Tab keeps and moves on, Enter cuts, "Cut all N" cuts the rest, a threshold of 1, 1.5, 2 or 3 s
   changes N. After the last pause the bar says how many were cut and kept, how much shorter the
   recording is and `6:10.8 → 6:03.5`; the player clock and the times of the turns now follow the
   cuts. Undo (⌘Z / Ctrl+Z) takes all of it back. Listen to a cut: no click at the join.
6. Times: no time has a leading zero (`0:52`, `6:10`, `1:02:03` past an hour); only the player
   clock has a tenth; no range label ends past the total. Red appears only while recording: the
   focus ring of Play and the selection on the lanes are neutral.
7. The keyboard button and "?" open the list of keys in this system's chord style (⌘Z on a Mac,
   Ctrl+Z elsewhere); nothing is listed twice; Esc closes it. Space, J K L, M, I, O and Backspace
   do what they did before. Tab reaches every button, the time chips, "Name this speaker" and the
   colours; each has a name a screen reader reads.
8. Repeat 1 to 5 with `CAPTUREMANN_PSEUDO_LOCALE=1` and in Vietnamese: nothing is cut off, the
   bar wraps to a second line instead of overflowing.
