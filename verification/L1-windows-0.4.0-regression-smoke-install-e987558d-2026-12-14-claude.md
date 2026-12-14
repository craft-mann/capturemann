# L1 windows 0.4.0 regression report (smoke)

- **Date:** 2026-12-14T03:33:09Z to 2026-12-14T03:33:35Z
- **Who:** claude
- **Machine:** Microsoft Windows 11 Pro 10.0.26300 build 26300; GPU: Intel(R) UHD Graphics 620 (driver 31.0.101.2137)
- **Build:** commit e987558d, package folder `C:\Users\trung\AppData\Local\Programs\CaptureMann`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --tier smoke --out C:\lab\regress-out\20261214T033304Z --who claude --verdict PARTIAL --commit e987558d`, tier `smoke`
- **Result:** 12 passed, 0 failed, 2 skipped of 14 cases
- **SHA-256 of the files under test:**
  - `capturemann.exe` `d0b791d8a337b2f59c9e56ca5242a1c197d5e39e75bb262234962f5e3288d193`
  - `cm-mcp.exe` `b898ba360a50166a7e0c9e022b636af0cbf4fc4d6793ff5936505ac7d0c56f98`
  - `cm-daemon.exe` `dbaee7392574e14866bd57e03394f3b0428d5a44c9c79f6569cb10b95acecc03`
  - `cm-desktop.exe` `d3d827ac2186134b7c4a7acf181cc65ddf8862ae7e72c7dd6d3da13121aa976e`
  - `cm-overlay.exe` `e13388fda7f28e5b238a106861905cb72fc088ae97735f3c0b8825bc96b88599`
  - `ffmpeg.exe` `0ea699ddc18913ce79958668ab30fdd3c0b8e5b6ac1975ef6619c64f5ebc44b0`
  - `ffprobe.exe` `ad85a0d32c0118c55952af5a61bb721201c4734af478fb868d01e3821629ff71`
  - `llama-server.exe` `9f343eaf79e7c026829b50158df58d95a47e1ba8f7574599771ef57f6cbbb129`

## Steps

| Case | Result | Notes |
| --- | --- | --- |
| `pkg.files` | PASS | the package holds the programs, FFmpeg, the helper and the licences |
| `pkg.startup` | PASS | every program starts without a crash (illegal instruction, fast fail) |
| `pkg.diagnostics` | PASS | diagnostics reports app, system, models and engines, FFmpeg and the helper |
| `daemon.lifecycle` | PASS | daemon starts on a private endpoint, answers, stops, and the endpoint is gone |
| `daemon.library_created` | PASS | a fresh library is created and lists no captures; no helper program runs while idle |
| `settings.roundtrip` | PASS | settings set and get round trip, and survive a daemon restart |
| `targets.list` | PASS | targets lists displays and windows with readable names and real sizes |
| `shot.display` | SKIP | a display screenshot is a valid PNG of the display's physical size: needs --allow screen |
| `lib.manifest` | PASS | the library lists a bundle; manifest.json has the schema keys; export of the image is a valid PNG |
| `mcp.handshake` | PASS | initialize answers with the server name, the product version and tool support |
| `mcp.tools_list` | PASS | tools/list matches the tool table of the spec (no drift either way) |
| `ai.llama_version` | PASS | the bundled llama-server runs --version and is not started by the daemon |
| `linux.session` | SKIP | the run sees a desktop session; the report names X11 or Wayland, the desktop and the portal: not implemented for windows |
| `zz.crash_events` | PASS | no crash of a CaptureMann program was logged (Windows event log, macOS DiagnosticReports) during the whole run |

## Acceptance criteria and bug classes

| Item | Result | Cases |
| --- | --- | --- |
| AGT-1 | PASS | `daemon.lifecycle`, `settings.roundtrip` |
| AGT-2 | PASS | `mcp.handshake`, `mcp.tools_list` |
| AI-7 | PASS | `ai.llama_version` |
| AI-7: the text engine starts only when asked | PASS | `daemon.library_created` |
| CAP-1 | PASS | `targets.list` |
| CAP-1.AC1 | not run | `shot.display` |
| CAP-3 | PASS | `targets.list` |
| CAP-4: export_image | PASS | `lib.manifest` |
| DIAG-1 | PASS | `pkg.diagnostics` |
| LIB-1 | PASS | `daemon.library_created`, `lib.manifest` |
| LINUX-1 | not run | `linux.session` |
| MCP protocol | PASS | `mcp.handshake` |
| NFR-licence | PASS | `pkg.files` |
| PKG-contents | PASS | `pkg.files` |
| R2-8 | PASS | `daemon.lifecycle` |
| bug class: llama-server missing in the Windows package | PASS | `ai.llama_version` |
| bug: 0xC0000409 at start | PASS | `pkg.startup` |
| bug: Transcribe illegal instruction (AVX-512 in the build) | PASS | `pkg.startup` |
| bug: Windows Terminal Host name | PASS | `targets.list` |
| bug: illegal instruction | PASS | `zz.crash_events` |
| bug: recording stop crash 0xC0000409 | PASS | `zz.crash_events` |
| bug: window name garbled | PASS | `targets.list` |
| data model: bundles are the source of truth | PASS | `lib.manifest` |
| platform-acceptance | not run | `linux.session` |
| specs/02-agent-interface.md tool table | PASS | `mcp.tools_list` |

## Problems found

- None in the cases that ran.
## Not run

- needs --allow screen (1): shot.display
- not implemented for windows (1): linux.session

## Evidence of passing cases

- `pkg.files` (658 ms): capturemann.exe: 5498368 bytes; cm-mcp.exe: 9447424 bytes; cm-daemon.exe: 66448896 bytes; cm-desktop.exe: 111936512 bytes; cm-overlay.exe: 4128768 bytes; licence: Some("C:\\Users\\trung\\AppData\\Local\\Programs\\CaptureMann\\doc\\LICENSE"), third party: Some("C:\\Users\\trung\\AppData\\Local\\Programs\\CaptureMann\\doc\\THIRD_PARTY_LICENSES.md"), notice: Some("C:\\Users\\trung\\AppData\\Local\\Programs\\CaptureMann\\doc\\NOTICE")
- `pkg.startup` (2233 ms): capturemann --version: exit 0 (0x00000000) in 33 ms; cm-mcp --bogus: exit 2 (0x00000002) in 270 ms; cm-daemon --bogus: exit 2 (0x00000002) in 118 ms; cm-overlay --help: exit 0 (0x00000000) in 181 ms; ffmpeg -hide_banner -version: exit 0 (0x00000000) in 33 ms; ffprobe -hide_banner -version: exit 0 (0x00000000) in 346 ms; llama-server --version: exit 0 (0x00000000) in 542 ms
- `pkg.diagnostics` (1674 ms): version 0.4.0; daemon pid 9692 answered after 606 ms; - windows x86_64; - GPU Intel(R) UHD Graphics 620, driver 31.0.101.2137, 134 MB dedicated memory, vendor id 0x8086; - GPU Microsoft Basic Render Driver (software renderer: no hardware GPU is in use), driver 10.0.26100.10248, vendor id 0x1414; - speech model speaker-segmentation (6 MB); - speech model speaker-embedding (29 MB); - ffmpeg at ~\AppData\Local\Programs\CaptureMann\ffmpeg.exe; - llama-server at ~\AppData\Local\Programs\CaptureMann\l...
- `daemon.lifecycle` (2024 ms): daemon pid 1448 answered after 321 ms; pid 1448, 107 actions; stop: killed (Windows has no signal for a hidden process); log hygiene: 1 WARN line(s) in the case's logs
- `daemon.library_created` (2200 ms): daemon pid 11448 answered after 321 ms; log hygiene: 1 WARN line(s) in the case's logs
- `settings.roundtrip` (1817 ms): daemon pid 5520 answered after 321 ms; daemon pid 9932 answered after 318 ms; recording.fps=47: exit 0 (0x00000000) None; 47 was accepted: {"settings":{"recording.fps":47}}; log hygiene: 2 WARN line(s) in the case's logs
- `targets.list` (1181 ms): daemon pid 6744 answered after 321 ms; display 65537 'Display 1' 1920x1080 at (0,0) scale 1.5 primary; 1 windows; capabilities {"capture_region":true,"capture_window":true,"list_windows":true,"pick":false}; apps: Windows Terminal; log hygiene: 1 WARN line(s) in the case's logs
- `lib.manifest` (1220 ms): daemon pid 1272 answered after 322 ms; manifest keys ok; exported PNG 1000x260, 35254 bytes; log hygiene: 1 WARN line(s) in the case's logs
- `mcp.handshake` (1286 ms): daemon pid 11608 answered after 321 ms; server capturemann 0.4.0, protocol "2025-06-18"; log hygiene: 1 WARN line(s) in the case's logs
- `mcp.tools_list` (1238 ms): daemon pid 6788 answered after 320 ms; 95 tools; log hygiene: 1 WARN line(s) in the case's logs
- `ai.llama_version` (2036 ms): llama-server --version: exit 0 (0x00000000) version: 0.7.0-dev (build 0, commit unknown) built with GNU 16.2.0 for Windows AMD64; daemon pid 12024 answered after 322 ms; log hygiene: 1 WARN line(s) in the case's logs

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
