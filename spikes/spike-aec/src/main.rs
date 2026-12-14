//! 0.3.9 echo spike: runs WebRTC AEC3 offline. `spike-aec <far.wav> <mic.wav> <out.wav>`; all 16 kHz mono
//! 16-bit. The far file is what the speakers played (the system track), the mic file is what the
//! microphone recorded. Prints the number of frames and the energy ratio of the output to the input.
use webrtc_audio_processing::Processor;
use webrtc_audio_processing_config::{Config, EchoCanceller};

fn read(p: &str) -> (u32, Vec<f32>) {
    let mut r = hound::WavReader::open(p).expect("open wav");
    let s = r.spec();
    assert!(s.channels == 1 && matches!(s.sample_rate, 16_000 | 48_000) && s.bits_per_sample == 16, "{s:?}");
    (s.sample_rate, r.samples::<i16>().map(|x| x.unwrap() as f32 / 32768.0).collect())
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let ((rate, far), (_, mic)) = (read(&a[1]), read(&a[2]));
    let tune = std::env::var("AEC_TUNE").ok();
    let ap = match tune.as_deref() {
        None => Processor::new(rate).expect("processor"),
        Some(t) => {
            let mut c = webrtc_audio_processing::experimental::EchoCanceller3Config::default();
            // t = "enr,snr,hold": dominant near-end detection thresholds (defaults 0.25, 30, 25).
            let v: Vec<f32> = t.split(',').map(|x| x.parse().unwrap()).collect();
            c.suppressor.dominant_nearend_detection.enr_threshold = v[0];
            c.suppressor.dominant_nearend_detection.snr_threshold = v[1];
            c.suppressor.dominant_nearend_detection.hold_duration = v[2] as i32;
            c.suppressor.dominant_nearend_detection.trigger_threshold = 1;
            c.suppressor.nearend_tuning.max_dec_factor_lf = v.get(3).copied().unwrap_or(0.25);
            assert!(c.validate(), "config changed by validate");
            Processor::with_aec3_config(rate, c).expect("processor")
        }
    };
    let echo_canceller = match std::env::var("AEC_MODE").as_deref() {
        Ok("full60") => EchoCanceller::Full { stream_delay_ms: Some(60) },
        Ok("mobile60") => EchoCanceller::Mobile { stream_delay_ms: 60 },
        _ => EchoCanceller::default(),
    };
    ap.set_config(Config { echo_canceller: Some(echo_canceller), ..Default::default() });
    let n = ap.num_samples_per_frame();
    let frames = far.len().min(mic.len()) / n;
    let mut out: Vec<f32> = Vec::with_capacity(frames * n);
    for i in 0..frames {
        let mut render = vec![far[i * n..(i + 1) * n].to_vec()];
        ap.process_render_frame(&mut render).expect("render");
        let mut cap = vec![mic[i * n..(i + 1) * n].to_vec()];
        ap.process_capture_frame(&mut cap).expect("capture");
        out.extend_from_slice(&cap[0]);
    }
    let spec = hound::WavSpec { channels: 1, sample_rate: rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(&a[3], spec).expect("create");
    for s in &out {
        w.write_sample((s.clamp(-1.0, 1.0) * 32767.0) as i16).unwrap();
    }
    w.finalize().unwrap();
    let e = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32;
    println!("frames {frames} of {n} samples; energy out/in {:.3}", e(&out) / e(&mic[..out.len()]));
}
