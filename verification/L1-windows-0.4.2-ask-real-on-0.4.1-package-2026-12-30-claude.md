# L1 windows 0.4.1 regression report (full)

- **Date:** 2026-12-30T14:21:40Z to 2026-12-30T14:22:55Z
- **Who:** cm-regress (automated)
- **Machine:** Microsoft Windows 11 Pro 10.0.26300 build 26300; GPU: Intel(R) UHD Graphics 620 (driver 31.0.101.2137)
- **Build:** commit unknown, package folder `C:\Users\trung\AppData\Local\Programs\CaptureMann`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --package-dir C:\Users\trung\AppData\Local\Programs\CaptureMann --tier full --only ai.ask_real --ask-models C:\lab\askmodels --whisper-model C:\lab\ggml-small.bin --speech C:\wt\cmp\ta\cmp\en_samantha.wav --ask-question When will the release ship? --out C:\wt\cmp\regress-askreal`, tier `full`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases
- **SHA-256 of the files under test:**
  - `capturemann.exe` `b1b8a36fec1b0a22de4c9faf1eae3363a539557374de09d096314016426a6054`
  - `cm-mcp.exe` `d98ac7be50621ab622bf6b10df549c27aaf527358b79c0a75cf5ba58ae6fdd03`
  - `cm-daemon.exe` `21d346993b3e135073e38e8bac1a38d4596db139cd1b33ad95c2cd1dc5f48ef7`
  - `cm-desktop.exe` `8571a9eafd44da135b38c27249aa4d993ba2bc9e3264258f8bb0dc27bb6f63ca`
  - `cm-overlay.exe` `eae8dcdf23e7b5d844cc7d1ac1f53a77bd5d4a005b9bf655aef65a4a0f4ab2ef`
  - `ffmpeg.exe` `5d2e52d344eff1663a70aaa3f6d0e2742c1a47ca45d8ed849ab27db6052fb5b6`
  - `ffprobe.exe` `b4e2b6d95f72a6a57c233f90c3266457fdce2217368b6ba5bf834073df6c2632`
  - `llama-server.exe` `aa30603f7e0908c69ad5febcea2c5aa00615cc5d11e96d183135b8375e3fa16c`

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

- `ai.ask_real` (71577 ms): daemon pid 12900 answered after 320 ms; ask: exit 0 (0x00000000) found=true answer=We decided to ship the release on Friday. [1]; off-topic: found=false; log hygiene: 1 WARN line(s) in the case's logs

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
