//! `export`: starts an export job and follows it to the end.

use cm_core::ErrorCode;
use serde_json::json;

use super::{ai, plain, Ctx};
use crate::args::{ExportArgs, Loudness};
use crate::error::CliError;

/// The `export_audio` input of `export <id> --audio [--format wav] [--tracks mic] ...`.
fn audio_params(a: &ExportArgs) -> Result<serde_json::Value, CliError> {
    let mut p = json!({ "capture_id": a.id });
    match a.format.as_deref() {
        None | Some("m4a" | "wav") => {}
        Some(other) => {
            return Err(CliError::invalid_input(format!(
                "--format {other} is a video format; use m4a or wav with --audio"
            )))
        }
    }
    if let Some(f) = &a.format {
        p["format"] = json!(f);
    }
    if let Some(t) = &a.tracks {
        p["tracks"] = json!(t);
    }
    match a.loudness {
        Some(Loudness::Lufs(l)) => p["loudness_lufs"] = json!(l),
        Some(Loudness::Off) => p["loudness_lufs"] = serde_json::Value::Null,
        None => {}
    }
    if a.clear_voice {
        p["clear_voice"] = json!(true);
    }
    if let Some(d) = &a.out_dir {
        let abs = std::path::absolute(d)
            .map_err(|e| CliError::invalid_input(format!("--out-dir `{}`: {e}", d.display())))?;
        p["out_dir"] = json!(abs.to_string_lossy());
    }
    Ok(p)
}

/// `export <id> --estimate [--format webm] [--size 720p]`: `estimate_export`, printed as
/// `About 14 MB, up to 35 MB (estimate) · WEBM · VP9 · 1152×720` (the typical size first when the
/// screen master could be measured, else `Up to 35 MB (estimate) · ...`); a GIF says there is
/// none.
async fn estimate(cx: &mut Ctx<'_>, a: ExportArgs) -> Result<(), CliError> {
    // `--preset gif` and `--preset webm` are the formats of the same name; the other presets
    // have their own frame and bit rate and no estimate.
    let format = match (a.format.as_deref(), a.preset.as_str()) {
        (Some(f), "quick") => f.to_owned(),
        (None, "quick") => "mp4".to_owned(),
        (None, p @ ("gif" | "webm")) => p.to_owned(),
        (Some(f), p) if f == p => f.to_owned(),
        _ => {
            return Err(CliError::invalid_input(
                "--estimate takes --format, --size, --width and --max-mb; a platform preset has its own size and no estimate",
            ))
        }
    };
    let mut p = json!({ "capture_id": a.id, "format": format });
    for (key, value) in [
        ("size", a.size.as_ref().map(|s| json!(s))),
        ("width", a.width.map(|w| json!(w))),
        ("max_mb", a.max_mb.map(|m| json!(m))),
    ] {
        if let Some(v) = value {
            p[key] = v;
        }
    }
    let mut c = cx.client().await?;
    let r = c.call("estimate_export", p).await?;
    cx.emit(&r, |r| {
        if r["known_after_export"] == json!(true) {
            return "No estimate for GIF: the size is known after the export.".to_owned();
        }
        let codec = match r["codec"].as_str() {
            Some("vp9") => "VP9",
            Some("h264") => "H.264",
            _ => "",
        };
        // "About 14 MB, up to 69 MB": the typical size and the bound; the bound alone when the
        // master could not be measured. "Under 5 MB" twice says it once.
        let size = match (r["typical_label"].as_str(), r["label"].as_str()) {
            (Some(t), Some(b)) if t == b => t.to_owned(),
            (Some(t), Some(b)) => format!("{t}, {}{}", b[..1].to_lowercase(), &b[1..]),
            (_, Some(b)) => b.to_owned(),
            _ => String::new(),
        };
        format!(
            "{size} (estimate) · {} · {} · {}×{}",
            plain(&r["format"]).to_uppercase(),
            codec,
            plain(&r["width"]),
            plain(&r["height"]),
        )
    });
    Ok(())
}

/// `export <id> [--preset quick] [--wait]`: `export_video`, then (with `--wait`) polls the job.
pub(super) async fn export_video(cx: &mut Ctx<'_>, a: ExportArgs) -> Result<(), CliError> {
    // `--captions srt|vtt|txt|md` writes the caption file (AI-1) instead of rendering a video.
    if let Some(format) = a.captions {
        if a.timestamps && format != "txt" {
            return Err(CliError::invalid_input(
                "--timestamps only applies to --captions txt (SRT and VTT always have times)",
            ));
        }
        if a.speaker_names && format != "srt" {
            return Err(CliError::invalid_input(
                "--speaker-names only applies to --captions srt (VTT, TXT and Markdown name the speakers on their own)",
            ));
        }
        return ai::export_captions(cx, a.id, format, a.timestamps, a.language, a.speaker_names)
            .await;
    }
    if a.estimate {
        if matches!(a.format.as_deref(), Some("m4a" | "wav")) {
            return Err(CliError::invalid_input(
                "--estimate is for video (mp4, webm, gif); the audio export has no estimate",
            ));
        }
        return estimate(cx, a).await;
    }
    let audio = a.audio || matches!(a.format.as_deref(), Some("m4a" | "wav"));
    if !audio && (a.tracks.is_some() || a.out_dir.is_some() || a.clear_voice) {
        return Err(CliError::invalid_input(
            "--tracks, --out-dir and --clear-voice belong to the audio export: add --audio",
        ));
    }
    let mut p = if audio {
        audio_params(&a)?
    } else {
        json!({ "capture_id": a.id, "preset": a.preset })
    };
    let method = if audio {
        "export_audio"
    } else {
        "export_video"
    };
    if audio {
        // Everything video-only was refused by the argument parser or does not apply.
    } else if let Some(f) = &a.format {
        // `--format gif` stands for the preset of that name; the default preset yields to it.
        if a.preset == "quick" && f != "mp4" {
            p["preset"] = json!(f);
        } else {
            p["format"] = json!(f);
        }
    }
    if !audio {
        match a.loudness {
            Some(Loudness::Lufs(l)) => p["loudness_lufs"] = json!(l),
            Some(Loudness::Off) => {
                return Err(CliError::invalid_input(
                    "--loudness off only applies to --audio (a video keeps the recorded level without --loudness)",
                ))
            }
            None => {}
        }
    }
    if audio {
        // No captions in an audio file.
    } else if a.burn_captions {
        p["captions"] = json!("burn");
    } else if a.no_captions {
        p["captions"] = json!("none");
    }
    for (key, value) in [
        ("width", a.width.map(|w| json!(w))),
        ("fps", a.fps.map(|f| json!(f))),
        ("max_mb", a.max_mb.map(|m| json!(m))),
        ("size", a.size.as_ref().map(|s| json!(s))),
    ] {
        if let Some(v) = value {
            p[key] = v;
        }
    }
    let params = cx.mutating(p, "");
    let mut c = cx.client().await?;
    let started = c.call(method, params).await?;
    if !a.wait {
        cx.emit(&started, |r| {
            format!(
                "Exporting {} ({}): job {}{}\n  watch it with `capturemann jobs get {}`",
                plain(&r["capture_id"]),
                if r["preset"].is_null() {
                    format!("audio {} {}", plain(&r["format"]), plain(&r["tracks"]))
                } else {
                    plain(&r["preset"])
                },
                plain(&r["job_id"]),
                if r["reused"] == json!(true) {
                    " (already running)"
                } else {
                    ""
                },
                plain(&r["job_id"]),
            )
        });
        return Ok(());
    }
    let job_id = plain(&started["job_id"]);
    let mut last_pct = -1i64;
    let mut last_held = false;
    let deadline = a
        .timeout
        .map(|s| tokio::time::Instant::now() + std::time::Duration::from_secs_f64(s));
    loop {
        let j = c.call("get_job", json!({ "job_id": job_id })).await?;
        match j["state"].as_str() {
            Some("done") => {
                cx.emit(&j, |j| {
                    // `codec_note` (a VP9 video) or `note` (an audio export whose chapters could
                    // not be written, 0.4.0 E2).
                    let note: String = ["codec_note", "note"]
                        .iter()
                        .filter_map(|k| j["result"][k].as_str())
                        .map(|n| format!("\n  note: {n}"))
                        .collect();
                    // EXP-5: what was estimated before the export, next to the real size.
                    let est = &j["result"]["estimate"];
                    let note = match (est["typical_bytes"].as_u64(), est["max_bytes"].as_u64()) {
                        (Some(t), Some(b)) => {
                            format!("{note}\n  estimate: about {t} bytes, up to {b} bytes")
                        }
                        (None, Some(b)) => format!("{note}\n  estimate: up to {b} bytes"),
                        _ => note,
                    };
                    format!(
                        "Exported {}\n  file: {}\n  size: {} bytes, {} s, {}{note}",
                        plain(&j["result"]["capture_id"]),
                        plain(&j["result"]["path"]),
                        plain(&j["result"]["size_bytes"]),
                        plain(&j["result"]["duration_s"]),
                        if j["result"]["encoder"].is_null() {
                            plain(&j["result"]["format"])
                        } else {
                            plain(&j["result"]["encoder"])
                        },
                    )
                });
                return Ok(());
            }
            Some("failed") => {
                let reason = j["error"]["reason"]
                    .as_str()
                    .unwrap_or("unknown")
                    .to_owned();
                let code = j["error"]["code"].as_str().unwrap_or("job_failed");
                // A missing FFmpeg stays `not_found` (exit 2) with its install hint; everything
                // else is `job_failed` (exit 6).
                let mut e = if code == "not_found" {
                    CliError::not_found(reason)
                } else {
                    CliError::new(ErrorCode::JobFailed, reason)
                };
                e.data = json!({ "job_id": job_id });
                return Err(e);
            }
            Some("cancelled") => {
                return Err(CliError::new(
                    ErrorCode::JobFailed,
                    "the export was cancelled",
                ));
            }
            _ => {}
        }
        // A recording running holds exports (EXP-4.AC2): say so instead of looking stuck.
        let held = j["held"] == json!(true) || j["state"] == json!("paused");
        if held && !last_held && !cx.json {
            let _ = writeln!(
                cx.env.err,
                "export is held (paused while a recording runs or by a user pause); waiting..."
            );
        }
        last_held = held;
        if let Some(d) = deadline {
            if tokio::time::Instant::now() >= d {
                let mut e = CliError::new(
                    ErrorCode::Busy,
                    format!(
                        "the export is still {} after {} s; it keeps running in the daemon (job {job_id})",
                        if held { "held" } else { "running" },
                        a.timeout.unwrap_or_default()
                    ),
                );
                e.data = json!({ "job_id": job_id, "state": j["state"], "timed_out": true });
                return Err(e);
            }
        }
        if !cx.json {
            let pct = (j["progress"].as_f64().unwrap_or(0.0) * 100.0).floor() as i64;
            if pct != last_pct {
                last_pct = pct;
                let line = format!("exporting... {pct}%");
                let _ = writeln!(cx.env.err, "{line}");
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
}
