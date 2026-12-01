# QA 0.3.9 pass 3 (carry-overs 1.1 and 1.3) - macOS - Dec 1, 2026 - PARTIAL

Tester: Claude agent. Build: `cargo build --release -p cm-daemon -p cm-cli -p cm-mcp` of commit 96109869 (crate version string says 0.3.8). System: macOS arm64, private library/config/socket, own `cm-daemon`. Report only; no code or docs changed.

Inputs (public speech only): 90 s of `en_primock/primock_day2_consultation02.wav` (EN, 25 caption lines, 192 words, model medium) and 90 s of `vi_mix/vi_mix_2spk_b.wav` (VI, 18 lines, 193 words, model medium). Word times read with `capturemann ai transcript <id> --words --json`. A small Python harness grouped the new lines by the original line span and checked: first piece start = line start, last piece end = line end, order and no overlap, every cut on a transcript word end, no piece shorter than the shortest word in the line, joined text = expected text, rows <= 2 x 42, `lines_touched`, undo, redo.

## Findings

### Q3-1 (low to medium; a design question, matches the documented fallback) - A short line that grows into more pieces than it has transcript words ignores the word times

Steps: (EN) `capturemann ai captions fix <EN> --word Okay --to "<150-char phrase>"` (hits the 2-word line "Okay, and", 5746800-5877600). Or `find-replace --find "?!" --replace "<150 chars>"` on a line "?! it's slightly warm" (a leading punctuation token plus 3 words). (VI) `find-replace --find Phụ ...` on a one-word line.
Expected: cuts on transcript word ends where possible (1.1).
Actual: the line is split into 3 or 4 pieces, so there are fewer words than pieces and the character-share fallback runs: cuts at 5800659, 5854518 (nearest word ends 5800800, 5877600), piece 2 lasts 23082 ticks (0.19 s) against a 32400 tick word. For "?! it's slightly warm" the cuts 1063110, 1116506, 1171616 are not word ends and the last piece (4 chars) lasts 25984 ticks (shortest word 43200). One-word lines (VI "Phụ", "là"; EN "rheumatology?" with 200 chars) split into 2 to 4 pieces of 0.3 to 0.5 s each, shorter than the word.
Suspected area: `crates/cm-ai/src/caption.rs` `split_to_fit_timed` / `word_cuts` (fallback when pieces > words in the line). Documented in the doc comment ("fewer than there are pieces"), so this may be accepted; a partial use of the available word ends could be tried. A one-word line cannot satisfy "no piece shorter than a word" in any case.
Evidence: harness output `cut 5800659 (piece 0) not a transcript word end; nearest 5800800`, `piece 2 dur 23082 < shortest word 32400`.

No other defect found. No high-severity finding.

## Passed (all by CLI against the daemon unless noted)

EN, replacement of 150 characters (find-replace and fix), each followed by undo (one step restores the exact original lines, 25 lines, same times):
- Start of line ("It's", 6 matches, case-insensitive; 6 lines split into 4, 4, 2, 4, 3, 4 pieces): all cuts on word ends, no overlap, first start and last end preserved, text equal to the expected text.
- End of line ("at all."), middle ("painful"), occurrence 2 of "the" (matches 4, replacements 1, lines_touched 1), occurrence 1 of "Okay" (matches 3, replacements 1).
- Punctuation first: lines made with `captions set --file` ("...“I feel fine, ..." and "?! it's slightly warm"; times as `t:<ticks>` strings, a plain number is read as seconds): replacing the leading punctuation, a word in the line, and the whole text all split with cuts on word ends, except the Q3-1 case.
- Same length ("double" to "triple", "lupus" to "gout."): no split, line count unchanged (25 to 25).
- Empty replacement ("kind of", 3 matches): no split, 25 lines, joined text correct.
- Replace all with whole-word and match-case ("I" to a 36-char phrase): 17 matches, 17 replacements, `lines_touched` 9 (7 lines split into 2 to 4 pieces plus 2 unsplit), lines 25 to 37; cuts on word ends.
- `fix --word elbow` (4 matches, lines_touched 3, lines 25 to 33); `fix --at t:3098400` (1 replacement, lines_touched 1).
- Undo, redo, undo restored/reproduced the exact line sets in every case above (redo equals the state after the edit).

VI (diacritics), 150-char phrase with diacritics: start ("Tự", `--occurrence 1 --match-case`), end ("thương ở đó."), middle ("Casablanca"), `fix Casablanca`, replace all "các" to a 33-char phrase (matches 4, lines_touched 3, lines 18 to 22), empty replacement ("nữ,"), same length ("thương" to a 6-letter word, no split), NFD-typed find ("la" + combining grave, matched "là" in 4 places, `lines_touched` 3 for 4 matches over 3 lines split into 2, 4, 6 pieces; result identical to the NFC search). All rows <= 42 characters and <= 2 rows. Cuts on word ends except the one-word-line case (Q3-1). Undo and redo exact.

1.3: in every case `lines_touched` equalled the number of original lines changed (split pieces not counted): 150-char "It's" 6 lines; "I" 9 lines for 17 matches; VI "các" 3 lines for 4 matches; fix 3 lines for 4 matches.

CLI vs MCP (`cm-mcp` over stdio, tools/call): `replace_in_transcript` (VI "Casablanca" to 150 chars; VI "các" whole word; EN "Okay" `occurrence` 2) and `fix_transcript_words` (EN "elbow", parameter `replacement`) gave the same answer counts (matches, replacements, lines_touched) and byte-equal caption lines as the CLI; undo restored the originals. (The MCP parameter for the fix is `replacement`, the CLI flag is `--to`; `to` over MCP answers `invalid_input: to: unknown parameter`, which is correct.)

Reopen: after a split replace-all on the VI recording the daemon was stopped and restarted on the same library: the lines are identical, undo restores the originals and redo reapplies the split exactly.

## Not tested

- Export (SRT/VTT/Markdown) and speaker-turn counts after a split (no speaker run in this pass); read-along in the editor; the 1.2 UI item (maintainer).
- Translated captions (`--language`), where the split does not apply by design.
- Windows and Linux; the 2-row/42-character rule for languages other than EN and VI; recordings with speaker changes inside a split line.
- The harness checks "no piece shorter than the shortest word of the line"; a stricter per-piece check against the words each piece covers was not made.

## Notes

- Every answer carried `changed: true`, a new `revision`, and `can_undo`; a no-match call returns `changed: false`, `revision: null`, and creates no revision (so a following undo undoes an older step; one of my own scripts did this by mistake and undid a `set_captions` of mine, not a product defect).
- Pieces of a long replacement keep the original text order; the tail piece can be very short (2 to 4 characters) over a long time, because the relative-place cut maps the cut to the transcript word at the same relative place.

All private test data (library, config, WAV files, daemon, socket) was removed except this report.
