# Last-word check, Windows lab laptop, partial (Nov 26, 2026)

- Build: lab build of Nov 24 (0.3.7 code, daemon 0.3.7), model `small`, language `en`.
- Input: 39 min of public speech (PriMock57 and AMI), imported as a real recording; run through the real daemon (`ai transcribe`, then `ai transcript --words`).
- Result: the CLI wait ended at its timeout (about 100 min) with the job still running, so the transcript holds only the first 897.6 s (2091 words), not the full 39 min. A first launch had died with the ssh session and was repeated through WMI.
- Check on those 2091 words: 0 words with end <= start, 0 zero-length words, 0 non-monotone starts.
- Verdict: PARTIAL. No last-word defect seen in 15 min; the full 39 min was NOT checked. `small` on this CPU ran far slower than real time here (cause not measured; the laptop may have been busy).
- Not run: a build with A1/A3 code (pieces are cut differently), Ubuntu, `large-v3`.
