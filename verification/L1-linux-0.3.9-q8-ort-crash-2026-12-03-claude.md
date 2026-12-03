# Q-8: daemon abort `free(): invalid pointer` on Linux x86_64 (0.3.9), cause and fix

Date: Dec 3, 2026. Machine: ThinkPad T490 (Ubuntu 24.04, kernel 7.0.0-44, GCC 13.3), build tree `~/wt/m39` (`2c645f18` as a patch), release target `~/wt/release-target`. Private library, config dir and socket under `~/lab/q8` (removed afterwards). Material: the public AMI IS1009b clip (296 s file `ami_IS1009b.wav`), the pinned speaker models of `packaging/sherpa/out/models`, the pinned `dpdfnet2.onnx` (SHA-256 checked, 10,249,356 bytes). No microphone, camera or screen; no personal recordings. Result: **PARTIAL** (cause shown by the link map, symbol sizes and a fix that removes the abort; x86_64 only; aarch64 not run).

## Cause (shown, not only suspected)
Two C++ code bases are linked into `cm-daemon`: whisper.cpp (built on the lab with GCC 13, new libstdc++ string ABI) and the sherpa-onnx / ONNX Runtime static libraries (built with GCC 11.2 Red Hat, **old string ABI, `_GLIBCXX_USE_CXX11_ABI=0`**). Both instantiate `std::regex`. `std::__detail::_Scanner<char>` has the **same symbol name in both ABIs** but a different layout (it holds a `std::string`: 8 bytes with the old COW string, 32 with the new one). `_Compiler<regex_traits<char>>` has a different name per ABI (`std::regex_traits` in the sherpa objects, `std::__cxx11::regex_traits` in whisper's), so the two `_Compiler` copies never clash, but each embeds a `_Scanner<char>` and calls its constructor by name. The linker keeps **one** weak copy of `_Scanner<char>::_Scanner`:

- 0.3.9 (`d39.map`, linked with `-Wl,-Map`): `_Scanner<char>::_Scanner` comes from `libwhisper_rs_sys.rlib(whisper.cpp.o)` (size 0x2ed, new-ABI layout), while `_Compiler<std::regex_traits<char>>::_Compiler` comes from `libsherpa_onnx_sys.rlib(keyword-spotter-impl.cc.o)` (old-ABI layout). ONNX Runtime's `GetPciBusId` (`device_discovery.cc.o`) compiles a regex when the environment is created, so the old-layout `_Compiler` constructs its scanner with the new-layout constructor and writes past the object: `free(): invalid pointer`. That is the first ONNX Runtime environment of the process, so Clear voice and Find speakers both die (Find speakers: reproduced again, see below), not only the denoiser.
- 0.3.8 (the shipped `.deb` daemon, `nm -S`): `_Scanner<char>::_Scanner` is the sherpa copy (size 0x293, old layout), found next to sherpa's `_Compiler` (0x239d990); whisper's own regex then used the old-layout scanner (a latent mismatch in the other direction, never exercised).
- What flipped the winner: in 0.3.9 the whisper rlib comes before the sherpa rlib in the link (map line 33224 against 37516); in 0.3.8 it was the other way round. Which 0.3.9 change reordered the rlibs was not bisected (the diff of `crates/cm-ai`, `vendor` and `packaging` has no change to the sherpa or whisper link lines; `vendor/` is identical). The denoiser symbol itself is not the trigger: Find speakers dies on 0.3.9 without any enhance path.

## Evidence (what was run)
All on the lab, release builds.
1. 0.3.9 daemon as built (`cm-daemon.0.3.9.orig`): `import` of the clip, `export <id> --audio --clear-voice --loudness off --wait`: connection reset, daemon `Aborted (core dumped)`, `daemon.log` ends `free(): invalid pointer`. `ai speakers <id>` on a fresh library: the daemon aborted the same way.
2. Symbol sizes of the shipped 0.3.8 `.deb` daemon and the 0.3.9 daemon compared with the archive members (`nm -A -S -C`): as in Cause.
3. Fix (below), same two runs: **Clear voice export finished** (M4A 296.16 s, 4.67 MB, exit 0), **`ai speakers` job finished (`done`)**, daemon alive after both. Repeated on a second fresh library and again after rebuilding with the final form of the patch (`cm-daemon.fix`): same.
4. Whisper still works with the fix: `ai transcribe <40 s of the clip> --model small --wait`: 88 words, language en, daemon alive (the one run of whisper code on the patched build; a regex path in whisper was not forced).
5. aarch64: downloaded `sherpa-onnx-v2.0.1-linux-aarch64-static-lib` (not checked against the pinned SHA-256, only read with `nm`): its `_Compiler` is `std::__cxx11::regex_traits` (GCC 11.4, **new ABI**), so the flag must not be set there. Not built or run on aarch64.

Not run: the desktop app (`cm-desktop`) and `cm-mcp` linked with the patched crate, `cargo test`, `cargo clippy`, a package build (`release-build.sh`), Wayland, any listening to the cleaned audio, the aarch64 VM.

## Fix (working tree of the Mac repo, uncommitted; the same files are on the lab in `~/wt/m39`)
`vendor/whisper-rs-sys/build.rs`: whisper.cpp is built with the same string ABI as the x86_64 sherpa libraries, on Linux x86_64 only (the target is read from `CARGO_CFG_TARGET_*`, not `cfg!`):

```
+    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|v| v == "linux")
+        && env::var("CARGO_CFG_TARGET_ARCH").is_ok_and(|v| v == "x86_64")
+    {
+        config.cxxflag("-D_GLIBCXX_USE_CXX11_ABI=0");
+    }
```
(plus a comment block, and change 4 in `vendor/README-CaptureMann.md`.) With it every `std::regex` copy in the binary has the old layout, so whichever copy the linker keeps is the right one for both sides (checked with `nm`: `_Scanner<char>::_Scanner` 0x322 and `_Compiler<std::regex_traits<char>>` 0xa92, both from whisper.cpp.o now). whisper.cpp is only used through its C API, so the string ABI does not cross a Rust boundary. `python3 scripts/check_target_os.py` still reports ok (the build script reads env vars). `whisper-rs-sys` does not rebuild when `GGML_*` change but does when `build.rs` changes, so no `cargo clean -p` is needed; a package build on CI starts clean anyway.

Alternatives considered and not taken: linking sherpa before whisper (it is the 0.3.8 accident; whisper's regex would then run on the old-layout scanner), `--allow-multiple-definition` (not acceptable), patching the pinned sherpa archives (changes the pinned binaries).

## Q-8b: restart after a crash (shown)
After the abort the job row stays `running` (`attempts 1`, progress 0). `JobStore::recover` (`crates/cm-jobs/src/store.rs`) puts `running` jobs back to `queued` and **does not count the interrupted attempt** (`dec = true`), so the next start runs the export again. Run on the crashed library with the unfixed daemon: **three starts in a row, each one printed "the previous run of daemon did not end normally", listened, and aborted with `free(): invalid pointer` within 8 s with no client connected**; the row was unchanged afterwards (`running`, `attempts 1`). So the loop is real and does not end by itself (the 20-attempt cap is on failures, which never get recorded here). With the fixed daemon the same library resumed the job on start and it finished (`done`, M4A written, 63 s after start).

A crash-loop guard is warranted, separately from Q-8: any future native abort inside a job (whisper, ONNX Runtime, FFmpeg, GPU) turns that job into a poison pill that kills the daemon on every start before the user can delete or cancel it, and the app, CLI and MCP then all see `daemon_unavailable`. Suggested shape (not written): count crash recoveries per job (a small `recoveries` column or a field in `checkpoint`, no counting of a clean quit), and in `recover` mark a job `failed` with a code such as `job_failed` and reason "the daemon stopped N times while running this job" once the count reaches 2 or 3, with a log line; a user retry (`retry_job`) resets it. It needs a schema change in `jobs.sqlite`, so it was not put in this patch.

## Files
- `vendor/whisper-rs-sys/build.rs` (the fix), `vendor/README-CaptureMann.md` (change 4), both uncommitted.
- This report.

## Lab state
Daemons stopped; `~/lab/q8` (copies of the daemon, CLI, models, clip, libraries) and the `/tmp/q8-*.sock` sockets removed. `~/wt/m39` has the patch applied and `~/wt/release-target/release/cm-daemon` is the fixed 0.3.9 build (`capturemann` there is the 0.3.9 CLI). The maintainer's libraries and apps were not touched. The laptop stays on Ubuntu.
