//! The audio quality gate (0.3.8, A2): `cm-regress --tier audio` (or `--only audio.gate`) measures
//! the public sets with the product's engines through the `gate_run` runner and compares the
//! numbers with a stored baseline, per metric and per language. Heavy (about an hour on an Apple
//! M4 Pro), so it is a tier of its own that no other tier includes. Details and how to rebuild the
//! sets and the baseline: `docs/development/audio-gate.md`.

use crate::audio_gate::{aggregate, compare, summary, Kind};
use crate::ctx::Ctx;
use crate::model::{fail, skip, Case, Need, Tier, ALL, R};
use crate::sys;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn cases() -> Vec<Case> {
    vec![Case {
        id: "audio.gate",
        title: "audio quality gate: WER, DER, speaker count, invented words, speed and memory on the public sets against the stored baseline",
        area: "audio",
        specs: &["AI-1", "AI-8", "release-0.3.8-plan A2"],
        tier: Tier::Audio,
        needs: &[Need::Models],
        platforms: ALL,
        timeout_s: 4 * 3600,
        run: gate,
    }]
}

/// The (set, system) pairs to run, in manifest order: every set is transcribed, and the sets with
/// reference turns are also given to the speaker engine.
pub fn plan(manifest: &Value) -> Vec<(String, &'static str)> {
    let mut sets: Vec<(String, bool)> = Vec::new();
    for c in manifest
        .get("clips")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(set) = c.get("set").and_then(Value::as_str) else {
            continue;
        };
        let has_turns = c.get("rttm").is_some_and(|r| r.is_string());
        match sets.iter_mut().find(|(s, _)| s == set) {
            Some(e) => e.1 |= has_turns,
            None => sets.push((set.to_owned(), has_turns)),
        }
    }
    let mut out = Vec::new();
    for (set, _) in &sets {
        out.push((set.clone(), "asr"));
    }
    for (set, turns) in sets {
        if turns {
            out.push((set, "diar"));
        }
    }
    out
}

/// The JSON objects among the runner's output lines.
pub fn parse_rows(stdout: &str) -> Vec<Value> {
    stdout
        .lines()
        .filter(|l| l.starts_with('{'))
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// The runner program: the option, else `gate_run` of a release build next to the working folder or
/// beside this program.
fn find_runner(ctx: &Ctx) -> Option<PathBuf> {
    if let Some(p) = &ctx.opts.audio_gate_runner {
        return p.is_file().then(|| p.clone());
    }
    let name = sys::exe_name("gate_run");
    let mut candidates = vec![PathBuf::from("target/release/examples").join(&name)];
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        candidates.push(dir.join("examples").join(&name));
        candidates.push(dir.join(&name));
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn gate(ctx: &mut Ctx) -> R {
    let Some(sets) = ctx.opts.audio_gate_sets.clone() else {
        return skip("needs --audio-gate-sets <folder with manifest.json> (build it with tests/tools/audio_gate_build_sets.py)");
    };
    let manifest_path = sets.join("manifest.json");
    let Ok(text) = std::fs::read_to_string(&manifest_path) else {
        return skip(format!(
            "{} not found: the sets are not built",
            manifest_path.display()
        ));
    };
    let manifest: Value = serde_json::from_str(&text)?;
    let Some(model) = ctx.opts.whisper_model.clone() else {
        return skip("needs --whisper-model <ggml file>");
    };
    if !model.is_file() {
        return skip(format!("the speech model {} is not there", model.display()));
    }
    let Some(speaker_models) = ctx.opts.speaker_models.clone() else {
        return skip("needs --speaker-models <folder with the two speaker .onnx files>");
    };
    if !speaker_models.is_dir() {
        return skip(format!(
            "the speaker model folder {} is not there",
            speaker_models.display()
        ));
    }
    let Some(runner) = find_runner(ctx) else {
        return skip("the runner is not built: cargo build --release -p cm-ai --example gate_run (or --audio-gate-runner <file>)");
    };
    let baseline = match &ctx.opts.audio_gate_baseline {
        Some(p) => Some(serde_json::from_str::<Value>(
            &std::fs::read_to_string(p)
                .map_err(|e| format!("cannot read the baseline {}: {e}", p.display()))?,
        )?),
        None => None,
    };
    // A prefix such as `/tmp/cm-gpu nice -n 10` keeps one heavy process at a time on a shared Mac.
    let wrap: Vec<String> = std::env::var("CM_GATE_WRAP")
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_owned)
        .collect();

    let mut rows: Vec<Value> = Vec::new();
    let started = std::time::Instant::now();
    for (set, system) in plan(&manifest) {
        let mut parts: Vec<String> = wrap.clone();
        parts.push(runner.to_string_lossy().into_owned());
        let mut cmd = match parts.split_first() {
            Some((first, rest)) => {
                let mut c = Command::new(first);
                c.args(rest);
                c
            }
            None => return fail("no runner command"),
        };
        cmd.args([
            "--sets",
            &sets.to_string_lossy(),
            "--set",
            &set,
            "--system",
            system,
        ]);
        if system == "asr" {
            cmd.args([
                "--model",
                &model.to_string_lossy(),
                "--model-id",
                &ctx.opts.whisper_model_id,
            ]);
        } else {
            cmd.args(["--sherpa", &speaker_models.to_string_lossy()]);
        }
        sys::hide_console(&mut cmd);
        let t = std::time::Instant::now();
        let out = ctx.run(cmd, 3 * 3600)?;
        if !out.success() {
            return fail(format!(
                "the runner failed on {set} ({system}): {}",
                crate::util::cut(&crate::util::one_line(&out.text()), 400)
            ));
        }
        let got = parse_rows(&out.stdout);
        ctx.note(format!(
            "{set} {system}: {} rows in {:.0} s",
            got.len(),
            t.elapsed().as_secs_f64()
        ));
        rows.extend(got);
    }

    let groups = aggregate(&rows);
    let machine = crate::util::one_line(&crate::command_output("uname", &["-srm"]));
    let run_json = json!({
        "schema": 1,
        "kind": "audio-gate-run",
        "meta": {
            "model_id": ctx.opts.whisper_model_id,
            "machine": machine,
            "uptime": crate::util::one_line(&crate::command_output("uptime", &[])),
            "commit": ctx.opts.commit.clone().or_else(|| std::env::var("CM_REGRESS_COMMIT").ok()),
            "wall_secs": started.elapsed().as_secs_f64(),
            "wrap": std::env::var("CM_GATE_WRAP").unwrap_or_default(),
        },
        "groups": groups,
        "rows": rows,
    });
    let out_path = ctx
        .opts
        .audio_gate_out
        .clone()
        .unwrap_or_else(|| ctx.opts.out_dir.join("audio-gate-run.json"));
    if let Some(dir) = out_path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&out_path, serde_json::to_vec_pretty(&run_json)?)?;
    ctx.note(format!("fresh run written to {}", out_path.display()));

    let Some(baseline) = baseline else {
        ctx.note("no --audio-gate-baseline: the run is recorded and not compared");
        return Ok(());
    };
    let findings = compare(&baseline, &groups).map_err(crate::model::Stop::Fail)?;
    let text = summary(&findings);
    ctx.note(text.clone());
    if findings.iter().any(|f| f.fails()) {
        let bad = findings
            .iter()
            .filter(|f| f.kind != Kind::Within && f.fails())
            .count();
        return fail(format!(
            "{bad} audio numbers are worse than the baseline by more than the margin\n{text}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plan_transcribes_every_set_and_diarizes_the_ones_with_turns() {
        let m = json!({"clips": [
            {"set": "en_a", "rttm": "a.rttm.txt"}, {"set": "en_a"}, {"set": "vi_b"},
            {"set": "probe_room"}, {"set": "vi_mix", "rttm": "m.rttm.txt"},
        ]});
        let p = plan(&m);
        let asr: Vec<_> = p
            .iter()
            .filter(|x| x.1 == "asr")
            .map(|x| x.0.as_str())
            .collect();
        let diar: Vec<_> = p
            .iter()
            .filter(|x| x.1 == "diar")
            .map(|x| x.0.as_str())
            .collect();
        assert_eq!(asr, ["en_a", "vi_b", "probe_room", "vi_mix"]);
        assert_eq!(diar, ["en_a", "vi_mix"]);
    }

    #[test]
    fn rows_are_the_json_lines_of_the_output() {
        let out = "warning: something\n{\"type\":\"asr\",\"clip\":\"a\"}\nnot json {\n{\"type\":\"summary\"}\n";
        let r = parse_rows(out);
        assert_eq!(r.len(), 2);
        assert_eq!(r[1]["type"], "summary");
    }
}
