# L1 linux 0.4.1 regression report (full)

- **Date:** 2026-12-31T02:48:56Z to 2026-12-31T02:49:53Z
- **Who:** cm-regress (automated)
- **Machine:** Linux 7.0.0-44-generic x86_64; GPU: Intel Corporation WhiskeyLake-U GT2 [UHD Graphics 620]
- **Build:** commit unknown, package folder `/opt/capturemann/lib/capturemann`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --package-dir /opt/capturemann/lib/capturemann --tier full --only ai.ask_real --ask-models /home/<user>/lab/askmodels --whisper-model /home/<user>/lab/ggml-small.bin --speech /home/<user>/lab/en_samantha.wav --ask-question When will the release ship? --out /home/<user>/lab/regress-askreal`, tier `full`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases
- **SHA-256 of the files under test:**
  - `capturemann` `bea010c2fd5838bc3ca038d3638d723981e623d60c35d3776a3ca1eab7ddd4f7`
  - `cm-mcp` `f06701e1ce17ac1739daa13b9f010836ec0460e686a91a0bb617d92c0deeb04d`
  - `cm-daemon` `4c37a72333d88902c1cdd0bca44cbfd1c1db5ab53c8abb98e8684529aeb403e3`
  - `cm-desktop` `c235ed282b3bf7790cf83f05b0ffea5c10d371ba09232d40c777a183de632d6a`
  - `cm-overlay` `1fbd3a2d80657d75775d29f37ec5d903cee8509730f6f61a6963ea68af449a10`
  - `ffmpeg` `bb62099085136754b034f950580bb01029d7ed9aadc8d329208a307b2d8b7a57`
  - `ffprobe` `4b568f85cdbadd16df59ab7cddafdd0963908e55e1a48370e80f36a366ceec97`
  - `llama-server` `dcbee18be4d4cd130d80c159ffc15fd221ea263619271b8b7b87c8ee819e29e1`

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

- `ai.ask_real` (53175 ms): daemon pid 4100 answered after 281 ms; ask: exit 0 (0x00000000) found=true answer=We decided to ship the release on Friday. [1]; off-topic: found=false; log hygiene: 1 WARN line(s) in the case's logs

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
