//! Speech enhancement for exported audio ("Clear voice", 0.3.9): a local neural enhancer run on a
//! copy of the audio. Never used for the transcript or the speaker job, and the master is never
//! touched. The models are the sherpa-onnx speech enhancers (GTCRN, MIT; DPDFNet, Apache-2.0),
//! run through the engine the speaker models already use, so every object is created and destroyed
//! under `speaker_engine::ort_guard` (the process-wide ONNX Runtime environment must never reach
//! zero references; see that module).
//!
//! Pure with respect to the library: samples in, samples out. 16 kHz mono `f32` in `[-1, 1]`.

use std::path::{Path, PathBuf};

use cm_core::CmError;

/// Which enhancer family a model file belongs to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Enhancer {
    /// GTCRN (about 0.5 MB, MIT).
    Gtcrn,
    /// DPDFNet (about 9 to 15 MB, Apache-2.0); `attenuation_limit_db` 0 means no limit.
    DpdfNet { attenuation_limit_db: f32 },
}

/// Enhance `samples` (16 kHz mono) with the model at `model`. The result has the same sample
/// rate; its length may differ by a few samples (the engine's frame size), so callers that need the
/// exact length pad or trim.
#[cfg(feature = "sherpa")]
pub fn enhance_16k(kind: Enhancer, model: &Path, samples: &[f32]) -> Result<Vec<f32>, CmError> {
    use sherpa_onnx::{
        OfflineSpeechDenoiser, OfflineSpeechDenoiserConfig,
        OfflineSpeechDenoiserDpdfNetModelConfig, OfflineSpeechDenoiserGtcrnModelConfig,
        OfflineSpeechDenoiserModelConfig,
    };

    use crate::speaker_engine::ort_guard;

    let path = model
        .to_str()
        .ok_or_else(|| CmError::invalid_input("the enhancer model path is not text"))?
        .to_owned();
    let config = OfflineSpeechDenoiserConfig {
        model: OfflineSpeechDenoiserModelConfig {
            gtcrn: match kind {
                Enhancer::Gtcrn => OfflineSpeechDenoiserGtcrnModelConfig {
                    model: Some(path.clone()),
                },
                Enhancer::DpdfNet { .. } => OfflineSpeechDenoiserGtcrnModelConfig::default(),
            },
            dpdfnet: match kind {
                Enhancer::DpdfNet {
                    attenuation_limit_db,
                } => OfflineSpeechDenoiserDpdfNetModelConfig {
                    model: Some(path),
                    attenuation_limit_db,
                },
                Enhancer::Gtcrn => OfflineSpeechDenoiserDpdfNetModelConfig::default(),
            },
            num_threads: 2,
            ..Default::default()
        },
    };
    let keeper_config = config.clone();
    let denoiser = ort_guard::create_keeping(
        || match OfflineSpeechDenoiser::create(&keeper_config) {
            Some(k) => {
                // Never dropped: holds the environment open until the process ends.
                std::mem::forget(k);
                true
            }
            None => false,
        },
        || OfflineSpeechDenoiser::create(&config),
    )
    .ok_or_else(|| {
        CmError::invalid_input(format!(
            "{} is not a usable speech enhancer model",
            model.display()
        ))
    })?;
    let out = denoiser.run(samples, 16_000);
    ort_guard::destroy(denoiser);
    if out.samples.is_empty() && !samples.is_empty() {
        return Err(CmError::internal("the speech enhancer returned no audio"));
    }
    Ok(out.samples)
}

/// Without the speaker engine the enhancer is not built either.
#[cfg(not(feature = "sherpa"))]
pub fn enhance_16k(_kind: Enhancer, _model: &Path, _samples: &[f32]) -> Result<Vec<f32>, CmError> {
    Err(CmError::invalid_input(
        "this build has no speech enhancer (built without the sherpa engine)",
    ))
}

// ---- Clear voice on export (0.3.9) -------------------------------------------------------------

/// The enhancer that ships with the app: DPDFNet 2 (Apache-2.0, 16 kHz, no attenuation limit),
/// the model of the accepted listening samples. A file in the folder of the bundled speaker
/// models (`Resources/Models/speaker`, `packaging/sherpa/fetch-models.*`).
pub const MODEL_FILE: &str = "dpdfnet2.onnx";
pub const MODEL_SHA256: &str = "ce35d6025fc71df0ef10d1540e1b7916837bbfe5f6896deb744508d2cad487a9";
pub const MODEL_BYTES: u64 = 10_249_356;
/// Environment variable naming another enhancer file (tests, development); it is not checked
/// against the pins.
pub const ENV_ENHANCE_MODEL: &str = "CM_ENHANCE_MODEL";

/// Files already checked in this process: path -> `Ok` or what was wrong.
type ModelChecks = Vec<(PathBuf, Result<(), String>)>;
static MODEL_CHECKS: std::sync::Mutex<ModelChecks> = std::sync::Mutex::new(Vec::new());

/// Whether this build can run an enhancer at all (the speaker engine is built in).
pub const AVAILABLE: bool = cfg!(feature = "sherpa");

/// The enhancer model of this install: `CM_ENHANCE_MODEL`, else the bundled file checked against
/// its size and SHA-256 (once per process). `not_found` names what is missing, `internal` a
/// damaged file; a build without the speaker engine is `not_implemented`.
pub fn model_path() -> Result<PathBuf, CmError> {
    if !AVAILABLE {
        return Err(CmError::not_implemented(
            "Clear voice needs the speech enhancer, which this build does not include",
        ));
    }
    if let Some(v) = std::env::var_os(ENV_ENHANCE_MODEL).filter(|v| !v.is_empty()) {
        let p = PathBuf::from(v);
        return if p.is_file() {
            Ok(p)
        } else {
            Err(CmError::not_found(format!(
                "{ENV_ENHANCE_MODEL} names `{}`, which is not a file",
                p.display()
            )))
        };
    }
    let dir = crate::model::bundled_speaker_dir();
    model_in(dir.as_deref())
}

/// [`model_path`] for a given folder of bundled models (tests, tools).
pub fn model_in(dir: Option<&Path>) -> Result<PathBuf, CmError> {
    let missing = || {
        CmError::not_found(format!(
            "The Clear voice model ({MODEL_FILE}) is not part of this install. Reinstall \
             CaptureMann, or set {ENV_ENHANCE_MODEL} to the file."
        ))
    };
    let path = dir.ok_or_else(missing)?.join(MODEL_FILE);
    if !path.is_file() {
        return Err(missing());
    }
    let mut checks = MODEL_CHECKS.lock().unwrap_or_else(|p| p.into_inner());
    let result = match checks.iter().find(|(p, _)| *p == path) {
        Some((_, r)) => r.clone(),
        None => {
            let r = (|| {
                let len = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
                if len != MODEL_BYTES
                    || crate::model::sha256_hex(&path).map_err(|e| e.to_string())? != MODEL_SHA256
                {
                    return Err(format!(
                        "The Clear voice model ({}) does not match the expected file, so the \
                         app is damaged. Reinstall CaptureMann.",
                        path.display()
                    ));
                }
                Ok(())
            })();
            checks.push((path.clone(), r.clone()));
            r
        }
    };
    result.map(|()| path).map_err(CmError::internal)
}

/// The model the export uses: DPDFNet 2 without an attenuation limit.
pub const EXPORT_KIND: Enhancer = Enhancer::DpdfNet {
    attenuation_limit_db: 0.0,
};

/// An enhancer for one piece of 16 kHz mono audio (the real model, or a scripted one in tests).
pub type EnhanceFn<'a> = dyn FnMut(&[f32]) -> Result<Vec<f32>, CmError> + 'a;

/// Seconds of audio per piece of [`enhance_pieces`], and the overlap cross-faded between pieces.
const PIECE_SECS: usize = 120;
const OVERLAP_SECS: usize = 1;

/// Runs `enhance` over the whole of `samples` (16 kHz mono) in pieces of two minutes with one
/// second of context either side, cross-faded over the seam, so progress and cancel work between
/// pieces and the model never sees more than a piece. The result has exactly the length of
/// `samples`. `progress` gets 0..1; `cancel` is asked before every piece (`Ok(None)` when it says
/// stop).
pub fn enhance_pieces(
    samples: &[f32],
    enhance: &mut EnhanceFn<'_>,
    progress: &mut dyn FnMut(f64),
    cancel: &dyn Fn() -> bool,
) -> Result<Option<Vec<f32>>, CmError> {
    let piece = PIECE_SECS * 16_000;
    let overlap = OVERLAP_SECS * 16_000;
    let total = samples.len();
    let mut out = vec![0.0f32; total];
    let mut start = 0usize;
    while start < total {
        if cancel() {
            return Ok(None);
        }
        let end = (start + piece).min(total);
        let from = start.saturating_sub(overlap);
        let to = (end + overlap).min(total);
        let mut y = enhance(&samples[from..to])?;
        y.resize(to - from, 0.0);
        // This piece owns [start, end); a second either side is faded so that the weights of
        // two neighbouring pieces add up to 1 across the seam.
        let half = overlap / 2;
        for (i, v) in y.iter().enumerate() {
            let at = from + i;
            let lo = start.saturating_sub(half);
            let hi = (end + half).min(total);
            if at < lo || at >= hi {
                continue;
            }
            let w_in = if start == 0 {
                1.0
            } else {
                ((at + half - start) as f32 / overlap as f32).clamp(0.0, 1.0)
            };
            let w_out = if end == total {
                1.0
            } else {
                ((end + half - at) as f32 / overlap as f32).clamp(0.0, 1.0)
            };
            out[at] += v * w_in.min(w_out);
        }
        start = end;
        progress(start as f64 / total.max(1) as f64);
    }
    Ok(Some(out))
}

/// Writes `samples` (16 kHz mono) as a 16-bit WAV.
pub fn write_wav_16k(path: &Path, samples: &[f32]) -> Result<(), CmError> {
    use std::io::Write;
    let io = |e: std::io::Error| CmError::internal(format!("writing {}: {e}", path.display()));
    let data: Vec<u8> = samples
        .iter()
        .flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
        .collect();
    let n = u32::try_from(data.len())
        .map_err(|_| CmError::internal("the cleaned audio is too long for a WAV file"))?;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).map_err(io)?);
    let mut head = Vec::with_capacity(44);
    head.extend_from_slice(b"RIFF");
    head.extend_from_slice(&(36 + n).to_le_bytes());
    head.extend_from_slice(b"WAVEfmt ");
    head.extend_from_slice(&16u32.to_le_bytes());
    head.extend_from_slice(&1u16.to_le_bytes()); // PCM
    head.extend_from_slice(&1u16.to_le_bytes()); // mono
    head.extend_from_slice(&16_000u32.to_le_bytes());
    head.extend_from_slice(&32_000u32.to_le_bytes());
    head.extend_from_slice(&2u16.to_le_bytes());
    head.extend_from_slice(&16u16.to_le_bytes());
    head.extend_from_slice(b"data");
    head.extend_from_slice(&n.to_le_bytes());
    f.write_all(&head).map_err(io)?;
    f.write_all(&data).map_err(io)?;
    f.flush().map_err(io)
}

/// Clear voice for one file: decodes `src`, enhances it with `enhance` and writes `dst` (16 kHz
/// mono WAV, the same length). `Ok(false)` when cancelled (nothing is written).
pub fn clear_voice_file(
    src: &Path,
    dst: &Path,
    enhance: &mut EnhanceFn<'_>,
    progress: &mut dyn FnMut(f64),
    cancel: &dyn Fn() -> bool,
) -> Result<bool, CmError> {
    let samples = crate::audio::decode_16k_mono(src)?;
    match enhance_pieces(&samples, enhance, progress, cancel)? {
        Some(y) => {
            write_wav_16k(dst, &y)?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// The real enhancer as the export uses it: DPDFNet 2 from [`model_path`].
pub fn export_enhancer(model: PathBuf) -> impl FnMut(&[f32]) -> Result<Vec<f32>, CmError> {
    move |piece| enhance_16k(EXPORT_KIND, &model, piece)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pieces joined give the input back when the enhancer does nothing, whatever the length.
    #[test]
    fn pieces_are_joined_without_a_seam() {
        for secs in [1usize, 119, 120, 121, 250, 400] {
            let x: Vec<f32> = (0..secs * 16_000)
                .map(|i| ((i % 977) as f32) / 977.0)
                .collect();
            let mut calls = 0;
            let y = enhance_pieces(
                &x,
                &mut |p| {
                    calls += 1;
                    Ok(p.to_vec())
                },
                &mut |_| {},
                &|| false,
            )
            .unwrap()
            .unwrap();
            assert_eq!(y.len(), x.len());
            let worst = x
                .iter()
                .zip(&y)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0f32, f32::max);
            assert!(worst < 1e-4, "{secs} s: worst difference {worst}");
            assert_eq!(calls, secs.div_ceil(PIECE_SECS));
        }
    }

    /// The enhancer may return a few samples more or fewer: the result has the input's length.
    #[test]
    fn a_short_or_long_answer_is_fitted_to_the_input() {
        let x = vec![0.25f32; 300_000];
        let y = enhance_pieces(
            &x,
            &mut |p| Ok(p[..p.len() - 40].to_vec()),
            &mut |_| {},
            &|| false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(y.len(), x.len());
        let z = enhance_pieces(
            &x,
            &mut |p| Ok([p, &[0.0; 7]].concat()),
            &mut |_| {},
            &|| false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(z.len(), x.len());
    }

    /// Cancel stops before the next piece, and progress rises to 1.
    #[test]
    fn cancel_stops_and_progress_reaches_one() {
        let x = vec![0.1f32; 16_000 * 300];
        let mut seen = Vec::new();
        enhance_pieces(&x, &mut |p| Ok(p.to_vec()), &mut |f| seen.push(f), &|| {
            false
        })
        .unwrap();
        assert_eq!(seen.last().copied(), Some(1.0));
        let n = std::cell::Cell::new(0);
        let out = enhance_pieces(
            &x,
            &mut |p| {
                n.set(n.get() + 1);
                Ok(p.to_vec())
            },
            &mut |_| {},
            &|| n.get() >= 1,
        )
        .unwrap();
        assert!(out.is_none());
    }

    /// The model file is looked up by name and pinned; a missing or damaged file is an error that
    /// says so, never a silent skip.
    #[test]
    fn the_bundled_model_is_found_and_checked() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            model_in(None).unwrap_err().code(),
            cm_core::ErrorCode::NotFound
        );
        assert_eq!(
            model_in(Some(d.path())).unwrap_err().code(),
            cm_core::ErrorCode::NotFound
        );
        std::fs::write(d.path().join(MODEL_FILE), b"not the model").unwrap();
        assert_eq!(
            model_in(Some(d.path())).unwrap_err().code(),
            cm_core::ErrorCode::Internal
        );
    }
}
