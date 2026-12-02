# AU-9: Edit by transcript for audio (manual, 0.3.9)

Needs: an audio recording with a transcript (the synthetic fixture has none: use a short voice recording of your own, 1 to 2 minutes, or an imported file). Close other CaptureMann apps; use the dev bundle.

1. Open the recording, Transcript tab. Click a word: it plays from there (unchanged).
2. Shift+click a word a few words later: the words between are highlighted and a bar reads "N words selected, S s" with **Cut**, **Clear selection**.
3. Press **Cut** (or Delete with the list focused): the words show struck through and dim, the timeline shows a cut, the turn times and the total length shrink by about S s; press Play over the join: no click, the next word follows the previous one.
4. Undo (Cmd/Ctrl+Z): the cut is gone in one step. Redo brings it back.
5. Select struck-through words: the bar shows **Restore**; press it: the words play again.
6. Keyboard: Tab to the list, arrows move word to word, Shift+arrows select, Delete cuts, Esc clears.
7. Select across two turns (speaker change) and cut: one cut, one undo step.
8. Export audio (M4A): the file is shorter by the cut; listen to the join.
9. Agent check: `capturemann ai captions cut <id> --from <s> --to <s>` gives the same cut as step 3 (see the word times with `capturemann ai transcript get`).

Pass: all steps as described, no word of the kept part is clipped at a join. Store the report in `verification/` (counts and times only).
