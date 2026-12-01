//! Speech enhancement for exported audio ("Clear voice", 0.3.9): a local neural enhancer run on a
//! copy of the audio. Never used for the transcript or the speaker job, and the master is never
//! touched. The models are the sherpa-onnx speech enhancers (GTCRN, MIT; DPDFNet, Apache-2.0),
//! run through the engine the speaker models already use, so every object is created and destroyed
//! under `speaker_engine::ort_guard` (the process-wide ONNX Runtime environment must never reach
//! zero references; see that module).
//!
//! Pure with respect to the library: samples in, samples out. 16 kHz mono `f32` in `[-1, 1]`.

use std::path::Path;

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
