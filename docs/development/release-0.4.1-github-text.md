# GitHub release text for 0.4.1 (Dec 29, 2026)

Written from `specs/plans/release-0.4.1-plan.md` and the board `release-0.4.1-status.md`. Never write "passed" or "verified" without a stored report (CLAUDE.md wording rule). Steps: `release-day-0.4.1.md`.

**Open before publishing:** the date, and the SHA-256 lines of the final files (the staging step).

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
- Not run: Ask AI with the real models on Windows and Linux (the Mac was the only place answers were read; the other systems ran the switch-off case only); the live transcript delay end to end on macOS and Windows, with a person's voice, across a language change and over 20 minutes; Safari, Zoom and Teams for one app's sound on macOS; Intel Mac hardware (the Intel DMG was checked by script only); NVIDIA or AMD; Windows 10; SmartScreen; Wayland; a second monitor; mixed DPI.

## What was checked

Code of `fa574c3d` (the commits after it change only documents and reports). The Windows files are the GitHub "Windows package" run 52481742131 on that commit (unsigned); the Linux x86_64 and aarch64 tarballs and `.deb` files are the GitHub "Linux package" run 52481764855 on the same commit (signed with minisign by the maintainer); the macOS DMGs were built by the maintainer from the same code, signed with Developer ID, notarized and stapled.

Reports in `verification/`, all **PARTIAL** and all with 0 failed cases:

| System | Report (`L1-*-0.4.1-*`) | Passed |
| --- | --- | --- |
| Windows 11 x64, installed CI package (run 52481742131) | `windows-0.4.1-regression-full-final-fa574c3d` | 66 (full, 15 skipped) |
| macOS arm64, the notarized DMG's own app | `macos-0.4.1-regression-full-dmg-fa574c3d` | 58 (full, 23 skipped), including the DMG install case |
| macOS arm64 and x86_64 DMGs | `macos-0.4.1-dmg-verify-release-fa574c3d` | `verify-release.sh`: signature, notarization, stapling, version, architecture, 0 warnings each |
| macOS arm64, development bundle | `macos-0.4.1-regression-full-0.4.1-candidate` | 57 (24 skipped) |
| Linux x86_64 X11 (ThinkPad), CI `.deb` installed | `linux-0.4.1-regression-full-x11-final-fa574c3d`, `...-deb` | 65 (16 skipped), 1 |
| Linux aarch64, headless VM | `linux-aarch64-0.4.1-final-fa574c3d-regression-full`, `...-deb` | 45 (36 skipped), 1 |

Earlier candidates (Windows run 52460947643 on `7c200123`, the lab-built Linux x86_64 files of `6b7f0412`) gave the same results (66 and 65 passed) and are kept as reports of replaced builds.

The Intel DMG was checked by `verify-release.sh` only (no Intel Mac). The cases `ai.ask_setup` (switch off: exit 2 `ask_library_off`, no helper started) and `mcp.tools_list` (99 tools) pass on every system above.

By eye (maintainer, as reported): the Ask AI tab on the macOS development bundle with an English meeting and English questions; no item-by-item record. The Vietnamese texts of Ask AI were read by a native reader (53 strings, 20 changed; `locales/vi-review-0.4.1-ask-reviewed.md`).

Full gate on `f74b5b45` (the code tree; run once; `fa574c3d` adds only documents and reports): `cargo fmt --check` clean, clippy with `-D warnings` on Rust 1.101.0 clean, `cargo test --workspace` 5883 passed and 0 failed, `cargo deny check` clean, Trivy (vulnerabilities and secrets, critical) clean. A first gate run on `b045c85f` found two failures in the new Ask code (an unwrapped font name, three text rows that could not shrink) and CI found eight `then(|| ...)` lints in `cm-regress` under Rust 1.101; all are fixed. `ipc::tests::r2_7_stale_socket_is_replaced_live_one_is_not` failed once in that run and passed in four repeats (a flaky test, not investigated further).

## SHA-256 of the files

```text
2e61c12956bbdeec718ba3a1d4c4e3c7291429c2cb6f60effe11872c32249db6  capturemann_0.4.1_amd64.deb
4977386244415546e8ad5f8c06ebbf68e88dc4e5873e6dd05b510a5d39018680  capturemann_0.4.1_arm64.deb
4ec2a6261015bf1db6c2b2037bad787a272d24ab70959b271bf2cc14471a58e4  capturemann-0.4.1-linux-aarch64.tar.gz
9b3bd871735d599f97ba44c68455d092d3d932ccc9c7cbb1a26b09f54f9cec96  capturemann-0.4.1-linux-x86_64.tar.gz
d67214838e75b1392fda12caae28e9eb8fd65e8eea91d35f6c51334b976ab3ef  capturemann-0.4.1-windows-x64-setup.exe
a9d157c26efffa935c59898a5ee2e314f37a7098b46ad9f0e36ea3e28f911316  capturemann-0.4.1-windows-x64.zip
8bac3c7b379c9057a16c4c1032ee12b855feeb8a7c39adec9a005bd5681983d6  CaptureMann-v0.4.1-macos-arm64.dmg
e21af4535d25e8919cc365ebf3e526bedb05ea001e6276446342c2e94874b99c  CaptureMann-v0.4.1-macos-x86_64.dmg
```

The Linux files carry minisign signatures (`.minisig`; the key fingerprint is in the 0.3.0 release notes and `packaging/linux/minisign.pub`).
