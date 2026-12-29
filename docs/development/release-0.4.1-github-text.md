# GitHub release text for 0.4.1 (draft, Dec 29, 2026)

Written from `specs/plans/release-0.4.1-plan.md` and the board `release-0.4.1-status.md`. Never write "passed" or "verified" without a stored report (CLAUDE.md wording rule). Steps: `release-day-0.4.1.md`.

**Open before publishing:** the commit and run numbers of the final files, the final regression rows (Windows and Linux files if rebuilt, the macOS DMG's own app, Linux aarch64), the gate result, and the date. Everything marked `[fill]` below.

- **Tag:** `v0.4.1` on the docs commit above the code commit. **Title:** `CaptureMann 0.4.1: Ask AI about one recording, and a faster live transcript`.
- **Files:** as 0.4.0 (25 assets, `scripts/check-release-assets.sh 0.4.1 <folder>`).

---

## Release body

# CaptureMann 0.4.1: Ask AI about one recording, and a faster live transcript

0.4.1 lets you ask a question about a recording and get an answer with the moment it was said, and makes the live transcript keep up. Files for **Windows 11, macOS 13+ (Apple Silicon and Intel) and Linux** (Ubuntu 24.04 and newer, x86_64 and aarch64). Ask AI is a **Preview** and is off by default.

## New

- **Ask AI (Preview).** Open a transcribed recording (screen or audio), choose the **Ask AI** tab and ask in your own words, for example "What did we decide?" or "Who owns each next step?". The answer is written by the built-in text model from that recording's transcript only. Every statement has a source chip with the speaker and the time: a click moves the playhead there. Each citation is checked against the transcript before it is shown, and a statement whose source does not check out is dropped. When the recording does not answer, the card says **Not found in this recording** and nothing is guessed. Everything runs on your computer; the recordings are indexed with a small search model (bge-m3, MIT, 635 MB, downloaded only when you press the button). Turn it on in Settings → AI models; it needs a text model (AI-7) as well.
- **For agents:** `ask_library` (with `capture_ids` for one recording; without them across the whole library, for agents and the CLI only), `get_ask_status`, `download_ask_model`, `remove_ask_model` (**99 MCP tools**); `capturemann ai ask "question" --capture <ID>`, `capturemann ai ask-model`.

## Fixed

- **The live transcript keeps up.** The speech engine now works on a window that fits the phrase and keeps the language once found. On the ThinkPad T490 the delay between the end of a phrase and its line was 2.0 s and 3.3 s in two runs, down from about 8 s (`verification/benchmarks/live-delay-0.4.1-2026-12-15.md`).
- **One app's sound on macOS** follows a process of that app that starts later, and says when the chosen app plays nothing (`app_silent`).
- **The command line no longer says it waits for a confirmation** when `start_recording` is set to Allow.
- **Linux:** a security advisory against the D-Bus library `zbus` (RUSTSEC-2026-0724) is closed by the update to 5.19.1.

## Known limits

- **Ask AI is a Preview.** It can name the wrong person when recordings look alike. On 32 answerable questions written for the test, 27 answers were right by reading, and 5 of 6 questions with a false premise were refused; off-topic questions were all "not found" (one Mac, English and Vietnamese reference transcripts, the built-in Gemma E2B model; `verification/benchmarks/ask-retrieval-0.4.1-2026-12-23.md`). The two helper programs need about 6 GB together while an answer is written.
- **One recording only in the app.** A question across all your recordings (chats, templates, a library page) needs a bigger plan and comes later; today only the command line and agents can ask across the library.
- **Ask AI after you edit a transcript:** the index follows within moments; an answer asked before that can still use the old words.
- Carried over from 0.4.0: the live transcript reads the microphone only and can invent lines on a nearly silent microphone; music beds can leak invented text; speaker echo is not removed; a browser is one app for one app's sound; the meeting notice needs macOS 14.
- Windows files are not code-signed (SmartScreen will warn). winget has no accepted package yet.
- Not run: [fill: Ask AI on a real model on Windows and Linux; Intel Mac hardware; NVIDIA or AMD; Windows 10; SmartScreen; Wayland; a second monitor; Safari, Zoom and Teams for one app's sound on macOS; the 20-minute live reading on macOS and Windows with a person's voice].

## What was checked

[fill: the commit of the code and the run ids of the Windows and Linux files.]

Reports in `verification/`, all **PARTIAL**:

| System | Report (`L1-*-0.4.1-*`) | Passed |
| --- | --- | --- |
| Windows 11 x64, installed CI package (run 52460947643 on `7c200123`) | `windows-0.4.1-regression-full-0.4.1-candidate` | 66 (15 skipped) |
| macOS arm64, development bundle | `macos-0.4.1-regression-full-0.4.1-candidate` | 57 (24 skipped) |
| macOS arm64, the notarized DMG's own app | [fill] | [fill] |
| Linux x86_64 X11 (ThinkPad), `.deb` installed | `linux-0.4.1-regression-full-x11-0.4.1-candidate`, `...-candidate-deb` | 65 (16 skipped), 1 |
| Linux aarch64, headless VM | [fill] | [fill] |

By eye (maintainer, as reported): the Ask AI tab on the macOS development bundle with an English meeting and English questions; no item-by-item record. The Vietnamese texts of Ask AI were read by a native reader (53 strings, 20 changed; `locales/vi-review-0.4.1-ask-reviewed.md`).

Full gate on `f74b5b45` (the tree below the release commits; run once): `cargo fmt --check` clean, clippy with `-D warnings` on Rust 1.101.0 clean, `cargo test --workspace` 5883 passed and 0 failed, `cargo deny check` clean, Trivy (vulnerabilities and secrets, critical) clean. A first gate run on `b045c85f` found two failures in the new Ask code (an unwrapped font name, three text rows that could not shrink) and CI found eight `then(|| ...)` lints in `cm-regress` under Rust 1.101; all are fixed. `ipc::tests::r2_7_stale_socket_is_replaced_live_one_is_not` failed once in that run and passed in four repeats (a flaky test, not investigated further).
