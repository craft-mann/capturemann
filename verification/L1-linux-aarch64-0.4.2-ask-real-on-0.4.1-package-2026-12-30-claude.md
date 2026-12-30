# L1 linux 0.4.1 regression report (full)

- **Date:** 2026-12-30T14:41:41Z to 2026-12-30T14:42:27Z
- **Who:** cm-regress (automated)
- **Machine:** Linux 6.8.0-155-generic aarch64; GPU: n/a
- **Build:** commit unknown, package folder `/home/dev/capturemann-0.4.1-linux-aarch64/lib/capturemann`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --package-dir /home/dev/capturemann-0.4.1-linux-aarch64/lib/capturemann --tier full --only ai.ask_real --ask-models /home/dev/askmodels --whisper-model /home/dev/ggml-small.bin --speech /home/dev/en_samantha.wav --ask-question When will the release ship? --out /home/dev/regress-askreal`, tier `full`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases
- **SHA-256 of the files under test:**
  - `capturemann` `5947bf335e3d146ec9e206a62a7fb20bbffbfd436cbefb44c5dd8f0578ac79eb`
  - `cm-mcp` `5d391f5d46bc23fb4f83e1ee8a7d0aeea87291f708b053cd090ebde3ebb7967e`
  - `cm-daemon` `959f15c0b0d122c7d97a4b28020d1c1ef566d7cf566bf56c5122f4d5a6a5f445`
  - `cm-desktop` `c60c2097a0b02a3e600a1a939059e6e44e7610422cd867d343693f7d6d65bcb5`
  - `cm-overlay` `23ae0a17f93d49006abd5f533bb08d3de3e4ad0c0b05fa19438a98fa938d908d`
  - `ffmpeg` `7793ef908dd5a1cef3223b4a7382a73516185456de729e93a0e266b9276119fa`
  - `ffprobe` `f258d0fdb4d3dc01e90ee73b42f177b52a7f4596cf5eb862e755afd3545af1f2`
  - `llama-server` `b4325cb1e5222269b03370b3967217a100bb32cbbbc273f2df7b579d239c37bf`

## Steps

| Case | Result | Notes |
| --- | --- | --- |
| `ai.ask_real` | PASS | Ask AI with the real models: a transcribed recording answers a question with a source inside it, and an off-topic question is refused |

## Acceptance criteria and bug classes

| Item | Result | Cases |
| --- | --- | --- |
| ASK-1 | PASS | `ai.ask_real` |
| ASK-2 | PASS | `ai.ask_real` |
| ASK-3 | PASS | `ai.ask_real` |
| ASK-4 | PASS | `ai.ask_real` |

## Problems found

- None in the cases that ran.
## Not run

- Every selected case ran.

## Evidence of passing cases

- `ai.ask_real` (44906 ms): daemon pid 2068 answered after 290 ms; ask: exit 0 (0x00000000) found=true answer=We decided to ship the release on Friday. [1]; off-topic: found=false; log hygiene: 1 WARN line(s) in the case's logs

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
