# Release 0.4.1: QA plan

Status: **written Dec 23, 2026.** It follows `release-0.4.0-qa-plan.md` (rules, findings flow, exit). Findings are numbered `Q-1`, `Q-2`, ...; each is fixed, answered, or listed under Known limits in the release text.

**Wording rule.** A finding is "reproduced" only with steps and evidence in a report in `verification/`; never "verified" without one. Reports are named `verification/QA-0.4.1-<pass>-<system>-<date>-claude.md`.

## 1. Rules for every QA agent

Same as 0.4.0 section 1, with these changes:

- **Consent.** Real microphone and system-audio recordings are allowed only for pass 3 (F1 and F2 items), short, one at a time, media deleted once the numbers are stored. Screen or camera recording, injected input and clipboard use still need a question first.
- **Ask runs.** Real models only through `CM_LLAMA_SERVER`, `CM_ASK_EMBED_MODEL` and `CM_ASK_TEXT_MODEL`, from files already on disk; a download is a separate step the maintainer approves (the search model is 634 MB). Libraries are private and hold only test or public transcripts (the `tests/data/ask-eval` sets), never the maintainer's recordings.
- **Own data, macOS app under test, measure before changing, no hardcoded cases, privacy:** as in 0.4.0.

## 2. Systems and builds

| System | Build | Machine |
|---|---|---|
| macOS arm64 | `CaptureMann-dev.app` of the candidate | M4 Pro MacBook |
| Linux x86_64 | tarball or `.deb` | ThinkPad T490, Ubuntu 24.04 |
| Linux aarch64 | `.deb` | headless VM (no desktop-session cases) |
| Windows 11 | GitHub "Windows package" artifact | ThinkPad T490 |

Not run: Intel Mac, Windows 10, SmartScreen, NVIDIA/AMD, a 16 GB Mac.

## 3. Passes

1. **Ask your recordings (N5), script `tests/manual/ASK-1.md`.** Off by default and no network traffic or helper process while off; setup order (text model, then search model) and both downloads; indexing of new, edited and deleted recordings; per question: right answer with `[n]` markers that open the player at the time, "Not found" for off-topic, false-premise questions, Vietnamese; wrong-person answers recorded as findings or as the stated limit; both helpers on loopback only and gone after quit; peak memory (measured 5.9 GB on the M4 Pro: record on each system); CLI (`ai ask`, `ai ask-model`) and MCP (`ask_library` and three more) give the same result as the page; Preview label and Send feedback; screens by eye (Ask page, AI-page section, library button), keyboard and accessible names. Windows and Linux are untested so far: every case there is new.
2. **Live transcript fixes (F1).** Delay on macOS and ThinkPad against the 0.4.0 figures; a person's voice; a language change mid-recording; the 20-minute run; `mic.wav` unchanged against a run without live reading.
3. **One app's sound (F2).** macOS one-app capture and the `app_silent` warning with Safari, Zoom and Teams where installed (otherwise stand-in programs, stated in the report); Windows follow-on-restart unchanged; the system that cannot filter says so.
4. **CLI confirmation line (F3).** Each confirm-tier CLI command prints the confirmation line once, with the same text as the dialog; exit codes unchanged.
5. **Agents and CLI.** All 99 tools in `docs/reference/tools.json` with valid and invalid input; shared error codes; tiers as documented (the four Ask tools: `download_ask_model` and `remove_ask_model` locked Confirm); `gen_agent_reference.py --check` clean; `mcp.tools_list` case passes.
6. **Whole-app regression by area.** The 0.4.0 pass-7 checklist, plus the library button and the AI page after the Ask section; upgrade from 0.4.0 (a 0.4.0 library opened by 0.4.1, bundles and settings intact, `ask_*` tables created without touching old data).
7. **Soak and stress.** Index a library of about 100 recordings (time, memory, disk); `kill -9` during indexing, then restart (resumes, no duplicate chunks); a question while indexing; two jobs at once; a 20-minute live-reading recording.
8. **Localisation.** The 35 Ask strings in Vietnamese (the drafts are reviewed by the maintainer first) and the pseudo-locale on the Ask page, the AI-page section and the setup rows: no cut text, width tests pass.
9. **Install and update.** Fresh install and replace-over-0.4.0 on each system; version in About and `capturemann --version` (the dev build still says 0.4.0 until the bump); uninstall leaves the library and the downloaded models are listed for removal.

## 4. Findings flow and exit

As in 0.4.0 sections 4 and 5. Exit: no open high finding (crash, data loss, an answer shown as supported that the citation check should have removed, network traffic while Ask is off); everything else fixed, answered or under Known limits; all reports stored in `verification/` as PARTIAL with the not-run list above.

## 5. Already done (Dec 23, 2026)

- `cm-regress` standard on the macOS dev build: 48 passed, 0 failed, 17 skipped (`verification/L1-macos-0.4.1-dev-standard-ask-2026-12-23-claude.md`), including `ai.ask_setup` and `mcp.tools_list`.
- One real-model measurement on public transcripts: `verification/benchmarks/ask-retrieval-0.4.1-2026-12-23.md` (PARTIAL).
- Not yet: any pass above run by a QA agent; the full gate; Windows and Linux regression.
