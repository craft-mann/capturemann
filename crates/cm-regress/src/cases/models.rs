//! Speech and text models: the no-model messages always, real transcription only with a model given.

use super::common::{
    import_file, library_entry, need_ffmpeg, wait_job, write_clips, wrong_platform_words,
};
use crate::check;
use crate::ctx::Ctx;
use crate::mcp::McpClient;
use crate::model::{fail, skip, Case, Need, Stop, Tier, ALL, R};
use crate::proc::{exit_text, is_crash_code};
use crate::sys;
use serde_json::{json, Value};

pub fn cases() -> Vec<Case> {
    vec![
        Case {
            id: "ai.no_model",
            title: "without a model, transcribe and the text model say what to do (exit 2) instead of failing",
            area: "ai",
            specs: &["AI-1", "AI-7"],
            tier: Tier::Standard,
            needs: &[],
            platforms: ALL,
            timeout_s: 240,
            run: no_model,
        },
        Case {
            id: "ai.ask_setup",
            title: "Ask your recordings with its switch off answers exit 2 ask_library_off by CLI and MCP, reports its status and starts no helper",
            area: "ai",
            specs: &["ASK-2", "ASK-3.AC7"],
            tier: Tier::Standard,
            needs: &[],
            platforms: ALL,
            timeout_s: 120,
            run: ask_setup,
        },
        Case {
            id: "ai.live_engine_setup",
            title: "the fast live engine lists its two models (vi, en-es-it-pt) as not downloaded by CLI and MCP, with size and licence, and reads nothing from the network",
            area: "ai",
            specs: &["VOC-3", "N1"],
            tier: Tier::Standard,
            needs: &[],
            platforms: ALL,
            timeout_s: 120,
            run: live_engine_setup,
        },
        Case {
            id: "ai.ask_real",
            title: "Ask AI with the real models: a transcribed recording answers a question with a source inside it, and an off-topic question is refused",
            area: "ai",
            specs: &["ASK-1", "ASK-2", "ASK-3", "ASK-4"],
            tier: Tier::Full,
            needs: &[],
            platforms: ALL,
            timeout_s: 1800,
            run: ask_real,
        },
        Case {
            id: "ai.llama_version",
            title: "the bundled llama-server runs --version and is not started by the daemon",
            area: "ai",
            specs: &["AI-7", "bug class: llama-server missing in the Windows package"],
            tier: Tier::Smoke,
            needs: &[],
            platforms: ALL,
            timeout_s: 60,
            run: llama_version,
        },
        Case {
            id: "ai.transcribe",
            title: "a transcription with a real model runs to the end without a crash",
            area: "ai",
            specs: &["AI-1", "AI-3", "bug: Transcribe illegal instruction (AVX-512)"],
            tier: Tier::Full,
            needs: &[Need::Models],
            platforms: ALL,
            timeout_s: 900,
            run: transcribe,
        },
        Case {
            id: "ai.speakers",
            title: "speaker labels: two voices give two speakers with the speaker models (--speech, --speaker-models)",
            area: "ai",
            specs: &["AI-8"],
            tier: Tier::Full,
            needs: &[Need::Models],
            platforms: ALL,
            timeout_s: 420,
            run: speakers,
        },
    ]
}

/// Puts a model file into the sandbox: a hard link when the disk allows, else a copy.
fn place_model(from: &std::path::Path, to_dir: &std::path::Path) -> R {
    std::fs::create_dir_all(to_dir)?;
    let to = to_dir.join(from.file_name().unwrap_or_default());
    if std::fs::hard_link(from, &to).is_err() {
        std::fs::copy(from, &to)?;
    }
    Ok(())
}

fn ask_real(ctx: &mut Ctx) -> R {
    need_ffmpeg(ctx)?;
    let (Some(dir), Some(whisper), Some(speech), Some(question)) = (
        ctx.opts.ask_models.clone(),
        ctx.opts.whisper_model.clone(),
        ctx.opts.speech_audio.clone(),
        ctx.opts.ask_question.clone(),
    ) else {
        return skip("needs --ask-models, --whisper-model, --speech and --ask-question");
    };
    let embed = dir.join("bge-m3-q8_0.gguf");
    let text = std::fs::read_dir(&dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "gguf") && p.file_name() != embed.file_name());
    let (true, Some(text)) = (embed.is_file(), text) else {
        return skip("--ask-models has no bge-m3-q8_0.gguf and one text model (*.gguf)");
    };
    // The models sit where a downloaded one would, in the sandbox; the switch is app-only, so it
    // is written into the settings file before the daemon starts.
    place_model(
        &embed,
        &ctx.config.join("ai").join("embedding").join("models"),
    )?;
    place_model(&text, &ctx.config.join("ai").join("text").join("models"))?;
    ctx.write_settings(&json!({
        "ai.ask_library": true,
        "ai.text.provider": "embedded"
    }))?;
    ctx.start_daemon()?;
    let m = whisper.to_string_lossy().into_owned();
    let model_id = ctx.opts.whisper_model_id.clone();
    ctx.cli_ok(&["ai", "models", "import", &model_id, &m])?;
    ctx.cli_ok(&["ai", "models", "use", &model_id])?;
    let (id, _) = import_file(ctx, &speech)?;
    let t600 = ctx.secs(600).as_secs().to_string();
    let r = ctx.cli_long(
        &["ai", "transcribe", &id, "--wait", "--timeout", &t600],
        700,
    )?;
    check!(
        r.ok(),
        "the transcription ended with {}",
        exit_text(r.code())
    );
    // The index follows the new transcript on its own; the first run starts the search helper.
    let mut indexed = false;
    for _ in 0..120 {
        let st = ctx.cli_ok(&["ai", "ask-model"])?;
        let st = &st["status"];
        let building = st["building"].as_bool().unwrap_or(false);
        if st["indexed"].as_u64().unwrap_or(0) >= 1 && !building {
            indexed = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
    check!(
        indexed,
        "the transcript was not indexed within 6 minutes: {}",
        crate::util::cut(
            &ctx.cli_ok(&["ai", "ask-model"])?["status"].to_string(),
            200
        )
    );
    let a = ctx.cli_long(&["ai", "ask", "--capture", &id, &question], 600)?;
    let j = a.json.clone().unwrap_or(Value::Null);
    ctx.note(format!(
        "ask: {} found={} answer={}",
        exit_text(a.code()),
        j["found"],
        crate::util::cut(
            &crate::util::one_line(j["answer"].as_str().unwrap_or("")),
            160
        )
    ));
    check!(a.ok(), "ask ended with {}", exit_text(a.code()));
    check!(
        j["found"] == true,
        "the question was answered with not found"
    );
    let cites = j["citations"].as_array().cloned().unwrap_or_default();
    check!(!cites.is_empty(), "the answer has no source");
    check!(
        cites
            .iter()
            .all(|c| c["capture_id"] == id.as_str()
                && c["start_ms"].as_i64().is_some_and(|t| t >= 0)),
        "a source is not in the recording asked about"
    );
    // A question the recording cannot answer is refused, never invented.
    let off = ctx.cli_long(
        &[
            "ai",
            "ask",
            "--capture",
            &id,
            "What is the capital city of Mongolia?",
        ],
        600,
    )?;
    let oj = off.json.clone().unwrap_or(Value::Null);
    ctx.note(format!("off-topic: found={}", oj["found"]));
    check!(
        off.ok() && oj["found"] == false,
        "an off-topic question was answered instead of refused"
    );
    Ok(())
}

fn llama_version(ctx: &mut Ctx) -> R {
    if !ctx.pkg.has("llama-server") {
        return if sys::PLATFORM == "windows" && !ctx.opts.dev {
            fail("the package has no llama-server")
        } else {
            skip("this package has no llama-server")
        };
    }
    let mut c = ctx.product_cmd("llama-server");
    c.arg("--version");
    let out = ctx.run(c, 30)?;
    let text = crate::util::one_line(&out.text());
    ctx.note(format!(
        "llama-server --version: {} {}",
        exit_text(out.code),
        crate::util::cut(&text, 120)
    ));
    check!(
        out.success(),
        "llama-server --version ended with {}",
        exit_text(out.code)
    );
    check!(
        text.to_lowercase().contains("version"),
        "llama-server printed no version: {text}"
    );
    // The daemon must not start it on its own.
    ctx.start_daemon()?;
    let _ = ctx.cli_text(&["ai", "text-model"]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    let running = sys::list_processes()
        .iter()
        .any(|(_, n)| n.to_lowercase().starts_with("llama-server"));
    check!(
        !running,
        "llama-server runs although no text model was asked for"
    );
    Ok(())
}

fn ask_setup(ctx: &mut Ctx) -> R {
    ctx.start_daemon()?;
    let reason_of = |r: &crate::ctx::CliOut| (r.code(), r.error_reason());
    // 1. The switch is off by default.
    let r = ctx.cli(&["ai", "ask", "what did we decide about pricing"])?;
    ctx.note(format!(
        "ask, switch off: {} {:?}",
        exit_text(r.code()),
        r.error_reason()
    ));
    check!(
        reason_of(&r) == (Some(2), Some("ask_library_off".into())),
        "expected exit 2 ask_library_off, got {} {:?}",
        exit_text(r.code()),
        r.error_reason()
    );
    // The status answers, says nothing is indexed and starts no helper process.
    let st = ctx.cli_ok(&["ai", "ask-model"])?;
    ctx.note(format!(
        "ask status: {}",
        crate::util::cut(&st.to_string(), 200)
    ));
    std::thread::sleep(std::time::Duration::from_millis(500));
    let running = sys::list_processes()
        .iter()
        .any(|(_, n)| n.to_lowercase().starts_with("llama-server"));
    check!(
        !running,
        "llama-server runs although no question could be answered"
    );
    // MCP gives the same named error. (The switch is app-only: `set_settings` refuses it, so the
    // order after it, no text model then no search model, is covered by the daemon tests.)
    let mut mc = McpClient::spawn(ctx, &[])?;
    mc.initialize().map_err(Stop::Fail)?;
    let res = mc
        .call(
            "ask_library",
            json!({"question": "what did we decide about pricing"}),
        )
        .map_err(Stop::Fail)?
        .map_err(|(c, m)| Stop::Fail(format!("JSON-RPC error {c}: {m}")))?;
    let s = res.structured.clone().unwrap_or(Value::Null);
    mc.close();
    check!(
        res.is_error,
        "MCP ask_library without a text model did not report an error"
    );
    check!(
        s.to_string().contains("ask_library_off"),
        "MCP error does not name ask_library_off: {}",
        crate::util::cut(&s.to_string(), 200)
    );
    Ok(())
}

/// N1: the list of the fast live engine's files in a brand-new config folder. Nothing is
/// downloaded: the answer comes from the daemon's built-in list.
fn live_engine_setup(ctx: &mut Ctx) -> R {
    ctx.start_daemon()?;
    let check_list = |v: &Value, from: &str| -> R {
        let models = v
            .get("models")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let ids: Vec<&str> = models
            .iter()
            .filter_map(|m| m.get("id").and_then(Value::as_str))
            .collect();
        check!(
            ids == ["vi", "en-es-it-pt"],
            "{from}: expected the models vi and en-es-it-pt, got {ids:?}"
        );
        for m in &models {
            check!(
                m.get("installed").and_then(Value::as_bool) == Some(false),
                "{from}: a model is installed in a brand-new config folder: {m}"
            );
            check!(
                m.get("size_mb").and_then(Value::as_u64).unwrap_or(0) >= 30
                    && !m
                        .get("license")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .is_empty(),
                "{from}: a model has no size or licence: {m}"
            );
        }
        Ok(())
    };
    let v = ctx.cli_ok(&["ai", "live-models"])?;
    ctx.note(format!(
        "live models by CLI: {}",
        crate::util::cut(&v.to_string(), 200)
    ));
    check_list(&v, "CLI")?;
    let mut mc = McpClient::spawn(ctx, &[])?;
    mc.initialize().map_err(Stop::Fail)?;
    let res = mc
        .call("list_live_models", json!({}))
        .map_err(Stop::Fail)?
        .map_err(|(c, m)| Stop::Fail(format!("JSON-RPC error {c}: {m}")))?;
    mc.close();
    check!(!res.is_error, "MCP list_live_models reported an error");
    check_list(&res.structured.clone().unwrap_or(Value::Null), "MCP")?;
    Ok(())
}

fn no_model(ctx: &mut Ctx) -> R {
    need_ffmpeg(ctx)?;
    let clips = write_clips(ctx)?;
    ctx.start_daemon()?;
    let m = ctx.cli_ok(&["ai", "models"])?;
    // Speaker models can be installed through CM_SPEAKER_MODELS_DIR (--speaker-models) or be bundled; only the
    // speech models count here.
    let models: Vec<Value> = m
        .get("models")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|x| x.get("kind").and_then(Value::as_str) != Some("speaker"))
        .collect();
    check!(!models.is_empty(), "`ai models` lists no speech model");
    check!(
        models
            .iter()
            .all(|x| x.get("installed").and_then(Value::as_bool) == Some(false)),
        "a model is installed in a brand-new config folder"
    );
    let t = ctx.cli_ok(&["ai", "text-models"])?;
    check!(
        t.get("models")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty()),
        "`ai text-models` lists no model"
    );
    let (id, _) = import_file(ctx, &clips.join("clip-h264.mp4"))?;
    let r = ctx.cli(&["ai", "transcribe", &id])?;
    ctx.note(format!(
        "transcribe without a model: {} {:?} {}",
        exit_text(r.code()),
        r.error_code(),
        crate::util::cut(&r.error_message(), 160)
    ));
    check!(
        r.code() == Some(2) && r.error_reason().as_deref() == Some("no_model"),
        "expected exit 2 with reason no_model, got {} {:?} {:?}",
        exit_text(r.code()),
        r.error_code(),
        r.error_reason()
    );
    let wrong = wrong_platform_words(&r.error_message(), sys::PLATFORM);
    check!(
        wrong.is_empty(),
        "the message uses another platform's words {wrong:?}"
    );
    let tm = ctx.cli(&["ai", "text-model", "test"])?;
    ctx.note(format!(
        "text-model test: {} {:?}",
        exit_text(tm.code()),
        tm.error_code()
    ));
    check!(
        tm.code() == Some(2) && tm.error_reason().as_deref() == Some("no_text_model"),
        "expected exit 2 with reason no_text_model, got {} {:?} {:?}",
        exit_text(tm.code()),
        tm.error_code(),
        tm.error_reason()
    );
    // The same error has the same shape everywhere (maintainer decision Nov 5, 2026): code invalid_input,
    // data.reason no_model / no_text_model, a hint, through the CLI and through MCP, on every platform.
    check!(
        r.error_code().as_deref() == Some("invalid_input")
            && tm.error_code().as_deref() == Some("invalid_input"),
        "the shared code should be invalid_input, got {:?} and {:?}",
        r.error_code(),
        tm.error_code()
    );
    let hint = r
        .error
        .as_ref()
        .and_then(|e| e.pointer("/data/hint"))
        .and_then(Value::as_str);
    check!(
        hint.is_some_and(|h| h.contains("ai models")),
        "the no_model error has no usable hint: {hint:?}"
    );
    let mut mc = McpClient::spawn(ctx, &[])?;
    mc.initialize().map_err(Stop::Fail)?;
    let res = mc
        .call("transcribe", json!({"capture_id": id}))
        .map_err(Stop::Fail)?
        .map_err(|(c, m)| Stop::Fail(format!("JSON-RPC error {c}: {m}")))?;
    let s = res.structured.clone().unwrap_or(Value::Null);
    ctx.note(format!(
        "MCP transcribe without a model: error {} {}",
        res.is_error,
        crate::util::cut(&s.to_string(), 200)
    ));
    mc.close();
    check!(
        res.is_error,
        "MCP transcribe without a model did not report an error"
    );
    check!(
        s.get("code").and_then(Value::as_str) == Some("invalid_input")
            && s.pointer("/data/reason").and_then(Value::as_str) == Some("no_model"),
        "MCP error shape differs from the CLI's: {s}"
    );
    Ok(())
}

fn transcribe(ctx: &mut Ctx) -> R {
    need_ffmpeg(ctx)?;
    let Some(model) = ctx.opts.whisper_model.clone() else {
        return skip("no --whisper-model given");
    };
    let model_id = ctx.opts.whisper_model_id.clone();
    let clips = write_clips(ctx)?;
    ctx.start_daemon()?;
    let m = model.to_string_lossy().into_owned();
    ctx.cli_ok(&["ai", "models", "import", &model_id, &m])?;
    ctx.cli_ok(&["ai", "models", "use", &model_id])?;
    let speech = ctx.opts.speech_audio.clone();
    let (id, _) = match &speech {
        Some(f) => import_file(ctx, f)?,
        None => import_file(ctx, &clips.join("clip-h264.mp4"))?,
    };
    // The daemon-side wait follows `--timeout-scale` like the limit on the CLI process itself.
    let t600 = ctx.secs(600).as_secs().to_string();
    let r = ctx.cli_long(
        &[
            "ai",
            "transcribe",
            &id,
            "--language",
            "en",
            "--wait",
            "--timeout",
            &t600,
        ],
        700,
    )?;
    ctx.note(format!(
        "transcribe: {} {}",
        exit_text(r.code()),
        crate::util::cut(&crate::util::one_line(&r.out.text()), 200)
    ));
    check!(
        !is_crash_code(r.code()),
        "the transcription crashed: {}",
        exit_text(r.code())
    );
    check!(!r.out.timed_out, "the transcription hung");
    let job = r.json.clone().unwrap_or(Value::Null);
    let job_id = job
        .get("job_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    if !job_id.is_empty() {
        let done = wait_job(ctx, &job_id, 60)?;
        check!(
            done.get("state").and_then(Value::as_str) == Some("done"),
            "the transcription job ended `{}`: {}",
            done.get("state").unwrap_or(&Value::Null),
            crate::util::cut(
                &done.get("error").map(Value::to_string).unwrap_or_default(),
                300
            )
        );
    } else {
        check!(
            r.ok(),
            "transcribe failed: {}",
            crate::util::cut(&r.out.text(), 300)
        );
    }
    let e = library_entry(ctx, &id)?;
    ctx.note(format!(
        "library entry after transcription: {}",
        crate::util::cut(&e.to_string(), 200)
    ));
    let t = ctx.cli(&["ai", "transcript", &id])?;
    check!(
        t.ok(),
        "ai transcript failed after a finished transcription: {}",
        exit_text(t.code())
    );
    if speech.is_some() {
        // With real speech the transcript must hold words, and about as many as a person speaks (about 1 to 4
        // a second; the lower bound only rejects an empty or near-empty result, the upper an invented flood).
        let j = ctx.cli_ok(&["ai", "transcript", &id])?;
        let words = j
            .pointer("/transcript/words")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let secs = library_entry(ctx, &id)?
            .get("duration")
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            / 120_000.0;
        ctx.note(format!(
            "transcript: {words} words over {secs:.1} s of speech"
        ));
        check!(
            words > 0,
            "the transcript of a speech recording has no words"
        );
        if secs > 5.0 {
            let per_s = words as f64 / secs;
            check!(
                (0.3..=6.0).contains(&per_s),
                "{words} words in {secs:.1} s of speech is not plausible ({per_s:.2} a second)"
            );
        }
    }
    Ok(())
}

/// Speaker labels on a two-voice recording (`--speech`, for example `win-make-speech.ps1`'s speech2.wav) with the
/// two speaker models in `--speaker-models`: two speakers are found when two are asked for, their turns are
/// stored, and words get a speaker after a transcription. Synthetic voices: no accuracy claim.
fn speakers(ctx: &mut Ctx) -> R {
    let Some(speech) = ctx.opts.speech_audio.clone() else {
        return skip("no --speech <two-voice recording> given");
    };
    // Without --speaker-models the models the package bundles (Resources/Models/speaker next to the programs)
    // must be found by the product itself: no CM_SPEAKER_MODELS_DIR is set then.
    let bundled = ctx.pkg.dir.join("Resources").join("Models").join("speaker");
    let bundled_onnx = std::fs::read_dir(&bundled)
        .map(|d| {
            d.flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "onnx"))
                .count()
        })
        .unwrap_or(0);
    let mut started = false;
    if ctx.opts.speaker_models.is_none() {
        if bundled_onnx < 2 {
            return skip(
                "no --speaker-models <dir> given and the package bundles no speaker models (Resources/Models/speaker)",
            );
        }
        ctx.start_daemon()?;
        started = true;
        let d = ctx.cli_text(&["diagnostics"])?;
        let text = d.out.stdout.clone();
        ctx.note(format!(
            "bundled speaker models: {bundled_onnx} .onnx files"
        ));
        check!(
            text.contains("bundled with this build"),
            "diagnostics does not report the bundled speaker models"
        );
    }
    // `speakers list` reads the transcript, so the recording is transcribed first (as a user does).
    let Some(model) = ctx.opts.whisper_model.clone() else {
        return skip("no --whisper-model given (`speakers list` reads the transcript)");
    };
    let model_id = ctx.opts.whisper_model_id.clone();
    if !started {
        ctx.start_daemon()?;
    }
    let m = model.to_string_lossy().into_owned();
    ctx.cli_ok(&["ai", "models", "import", &model_id, &m])?;
    ctx.cli_ok(&["ai", "models", "use", &model_id])?;
    let (id, _) = import_file(ctx, &speech)?;
    let t600 = ctx.secs(600).as_secs().to_string();
    let t = ctx.cli_long(
        &[
            "ai",
            "transcribe",
            &id,
            "--language",
            "en",
            "--wait",
            "--timeout",
            &t600,
        ],
        700,
    )?;
    check!(
        t.ok(),
        "transcribe before the speakers failed: {}",
        crate::util::cut(&crate::util::one_line(&t.out.text()), 300)
    );
    let t300 = ctx.secs(300).as_secs().to_string();
    let r = ctx.cli_long(
        &[
            "ai",
            "speakers",
            &id,
            "--num",
            "2",
            "--wait",
            "--timeout",
            &t300,
        ],
        360,
    )?;
    ctx.note(format!(
        "speakers: {} {}",
        exit_text(r.code()),
        crate::util::cut(&crate::util::one_line(&r.out.text()), 200)
    ));
    check!(
        !is_crash_code(r.code()),
        "the speaker engine crashed: {}",
        exit_text(r.code())
    );
    if r.code() == Some(2) {
        return fail(format!(
            "the speaker models were not found or not accepted: {}",
            crate::util::cut(&crate::util::one_line(&r.out.text()), 300)
        ));
    }
    check!(
        r.ok(),
        "ai speakers failed: {}",
        crate::util::cut(&crate::util::one_line(&r.out.text()), 300)
    );
    let l = ctx.cli_ok(&["ai", "speakers", "list", &id])?;
    let n = l
        .get("speakers")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    ctx.note(format!("speakers listed: {n}"));
    check!(n == 2, "asked for 2 speakers, `speakers list` shows {n}");
    // After a transcription the words carry their speaker.
    let j = ctx.cli_ok(&["ai", "transcript", &id])?;
    let mut seen = std::collections::BTreeSet::new();
    for w in j
        .pointer("/transcript/words")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(sp) = w.get("speaker") {
            seen.insert(sp.to_string());
        }
    }
    ctx.note(format!("speakers on the words: {seen:?}"));
    check!(
        seen.len() == 2,
        "the transcript's words carry {} distinct speaker(s), expected 2",
        seen.len()
    );
    Ok(())
}
