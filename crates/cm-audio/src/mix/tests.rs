use cm_core::edit::{EditContext, EditList, Span};
use cm_core::{MediaTime, PauseGap};

use super::*;

const RATE: u32 = 48_000;

fn secs(s: i64) -> MediaTime {
    MediaTime::from_secs(s)
}

fn list(end_s: i64, gaps: &[PauseGap]) -> EditList {
    EditList::full(&EditContext {
        end: secs(end_s),
        live_at: None,
        gaps,
    })
}

fn sine(freq: f64, amp: f64, seconds: f64) -> Vec<f32> {
    (0..(seconds * f64::from(RATE)) as usize)
        .map(|i| {
            (amp * (2.0 * std::f64::consts::PI * freq * i as f64 / f64::from(RATE)).sin()) as f32
        })
        .collect()
}

fn track(samples: &[f32], channels: u16) -> TrackAudio<'_> {
    TrackAudio {
        samples,
        channels,
        sample_rate: RATE,
        start: MediaTime::ZERO,
        gain_db: 0.0,
        mute: false,
    }
}

fn mono_params() -> MixParams {
    MixParams {
        out_channels: 1,
        ..MixParams::default()
    }
}

/// Amplitude of the `freq` component of mono `x`, in dB (least-squares projection).
fn component_db(x: &[f32], freq: f64) -> f64 {
    let (mut s, mut c) = (0f64, 0f64);
    for (i, v) in x.iter().enumerate() {
        let ph = 2.0 * std::f64::consts::PI * freq * i as f64 / f64::from(RATE);
        s += f64::from(*v) * ph.sin();
        c += f64::from(*v) * ph.cos();
    }
    let amp = 2.0 * (s * s + c * c).sqrt() / x.len() as f64;
    20.0 * amp.log10()
}

/// AUD-4.AC1: mic at 0 dB and system at -6 dB come out 6 dB apart (within 0.5 dB).
#[test]
fn aud4_ac1_gains_are_reflected_in_the_mix() {
    let mic = sine(1000.0, 0.2, 4.0);
    let sys = sine(3000.0, 0.2, 4.0);
    let tl = list(4, &[]).timeline();
    let mut s = track(&sys, 1);
    s.gain_db = -6.0;
    let out = mix_tracks(&[track(&mic, 1), s], &[], &tl, &mono_params()).unwrap();
    let diff = component_db(&out.samples, 3000.0) - component_db(&out.samples, 1000.0);
    assert!((diff + 6.0).abs() < 0.5, "{diff}");
    assert_eq!(out.samples.len(), 4 * RATE as usize);
}

/// AUD-4.AC4: a muted system track is absent, bit for bit.
#[test]
fn aud4_ac4_a_muted_track_is_absent() {
    let mic = sine(1000.0, 0.2, 3.0);
    let sys = sine(3000.0, 0.2, 3.0);
    let tl = list(3, &[]).timeline();
    let mut s = track(&sys, 1);
    s.mute = true;
    let with = mix_tracks(&[track(&mic, 1), s], &[], &tl, &mono_params()).unwrap();
    let without = mix_tracks(&[track(&mic, 1)], &[], &tl, &mono_params()).unwrap();
    assert_eq!(with.samples, without.samples);
}

/// AUD-4.AC2: normalising to -14 LUFS lands within 1 LU and the true peak stays under -1 dBTP.
#[test]
fn aud4_ac2_normalises_to_minus_14_lufs() {
    // Quiet speech-like material: a 300 Hz tone with a slow envelope.
    let x: Vec<f32> = sine(300.0, 0.04, 12.0)
        .iter()
        .enumerate()
        .map(|(i, v)| v * (0.6 + 0.4 * (i as f32 / RATE as f32 * 2.0).sin()))
        .collect();
    let tl = list(12, &[]).timeline();
    let params = MixParams {
        loudness_lufs: Some(PLATFORM_LUFS),
        ..MixParams::default()
    };
    let out = mix_tracks(&[track(&x, 1)], &[], &tl, &params).unwrap();
    let l = out.integrated_lufs.unwrap();
    assert!((l + 14.0).abs() < 1.0, "{l}");
    assert!(out.true_peak_dbtp <= -1.0 + 1e-3, "{}", out.true_peak_dbtp);
    assert!(out.normalise_gain_db > 10.0);
}

/// AUD-4.AC2: material with loud transients still ends under the ceiling.
#[test]
fn aud4_ac2_peaky_material_stays_under_the_ceiling() {
    let mut x = sine(250.0, 0.05, 10.0);
    for i in (0..x.len()).step_by(RATE as usize / 2) {
        x[i] = 0.9;
    }
    let tl = list(10, &[]).timeline();
    let params = MixParams {
        loudness_lufs: Some(PLATFORM_LUFS),
        ..MixParams::default()
    };
    let out = mix_tracks(&[track(&x, 1)], &[], &tl, &params).unwrap();
    assert!(out.true_peak_dbtp <= -1.0 + 1e-3, "{}", out.true_peak_dbtp);
}

/// "Source" (no target): the level is untouched while the limiter still guards the ceiling.
#[test]
fn aud4_source_preset_keeps_the_level() {
    let x = sine(440.0, 0.1, 3.0);
    let tl = list(3, &[]).timeline();
    let out = mix_tracks(&[track(&x, 1)], &[], &tl, &mono_params()).unwrap();
    assert_eq!(out.normalise_gain_db, 0.0);
    assert!((component_db(&out.samples, 440.0) - 20.0 * 0.1f64.log10()).abs() < 0.05);
}

/// A track that starts 1 s after the origin is silent until then (`TrackInfo.start`).
#[test]
fn track_start_offsets_the_samples() {
    let x = sine(1000.0, 0.5, 2.0);
    let tl = list(3, &[]).timeline();
    let mut t = track(&x, 1);
    t.start = secs(1);
    let out = render_track(&t, &[], &tl, &mono_params()).unwrap();
    assert!(out[..RATE as usize - 100].iter().all(|v| v.abs() < 1e-6));
    assert!(out[RATE as usize + 1000..RATE as usize + 2000]
        .iter()
        .any(|v| v.abs() > 0.3));
}

/// REC-4: after a pause the file is compacted. Session 4 s is file 3 s, and the pause itself is silent.
#[test]
fn pause_gaps_are_mapped_through_the_manifest() {
    let ramp: Vec<f32> = (0..4 * RATE as usize)
        .map(|i| i as f32 / (4.0 * RATE as f32))
        .collect();
    let gaps = [PauseGap {
        from: secs(2),
        to: secs(3),
    }];
    let tl = list(5, &gaps).timeline();
    let out = render_track(&track(&ramp, 1), &gaps, &tl, &mono_params()).unwrap();
    let at = |s: f64| out[(s * f64::from(RATE)) as usize];
    // Before the pause: session = file.
    assert!((at(1.0) - 0.25).abs() < 1e-3, "{}", at(1.0));
    // Inside the pause: silence.
    assert!(out[2 * RATE as usize + 500..3 * RATE as usize - 500]
        .iter()
        .all(|v| *v == 0.0));
    // After it: session 4 s reads file 3 s.
    assert!((at(4.0) - 0.75).abs() < 1e-3, "{}", at(4.0));
}

/// EDT-1.AC2: a cut is skipped, and the audio after it is the audio from after the cut.
#[test]
fn edt1_ac2_cut_ranges_are_skipped() {
    let ramp: Vec<f32> = (0..4 * RATE as usize)
        .map(|i| i as f32 / (4.0 * RATE as f32))
        .collect();
    let l = list(4, &[]).cut(&[Span::new(secs(1), secs(2))]).unwrap();
    let tl = l.timeline();
    let out = render_track(&track(&ramp, 1), &[], &tl, &mono_params()).unwrap();
    assert_eq!(out.len(), 3 * RATE as usize);
    // Output 1.5 s is source 2.5 s.
    assert!((out[(1.5 * f64::from(RATE)) as usize] - 0.625).abs() < 1e-3);
    // Output 0.5 s is source 0.5 s.
    assert!((out[(0.5 * f64::from(RATE)) as usize] - 0.125).abs() < 1e-3);
}

/// EDT-2.AC1: a 2 s segment at 2x lasts 1 s of audio, and the pitch is kept.
#[test]
fn edt2_ac1_sped_up_audio_has_the_output_length_and_pitch() {
    let x = sine(440.0, 0.4, 6.0);
    let l = list(6, &[])
        .set_speed(Span::new(secs(2), secs(4)), 2.0, false)
        .unwrap();
    let tl = l.timeline();
    let out = render_track(&track(&x, 1), &[], &tl, &mono_params()).unwrap();
    assert_eq!(out.len(), 5 * RATE as usize);
    // The sped segment is output 2..3 s; its middle still holds 440 Hz.
    let mid = &out[2 * RATE as usize + 4800..3 * RATE as usize - 4800];
    let db = component_db(mid, 440.0);
    assert!(db > -9.0, "{db}"); // amplitude 0.4 = -8 dB; a shifted pitch would be far lower
}

/// EDT-2.AC3: above 2x the audio is muted unless `keep_audio`.
#[test]
fn edt2_ac3_audio_is_muted_above_2x_unless_kept() {
    let x = sine(440.0, 0.4, 8.0);
    let span = Span::new(secs(2), secs(6));
    let muted = list(8, &[]).set_speed(span, 4.0, false).unwrap().timeline();
    let kept = list(8, &[]).set_speed(span, 4.0, true).unwrap().timeline();
    let m = render_track(&track(&x, 1), &[], &muted, &mono_params()).unwrap();
    let k = render_track(&track(&x, 1), &[], &kept, &mono_params()).unwrap();
    // The 4 s at 4x is output 2..3 s.
    let region = 2 * RATE as usize + 2000..3 * RATE as usize - 2000;
    assert!(m[region.clone()].iter().all(|v| *v == 0.0));
    assert!(k[region].iter().any(|v| v.abs() > 0.2));
    assert_eq!(m.len(), k.len());
}

/// A mono mic mixes to a duplicated stereo pair; stereo folds to mono by averaging.
#[test]
fn channel_layouts_are_converted() {
    let mono = sine(500.0, 0.3, 1.0);
    let tl = list(1, &[]).timeline();
    let st = render_track(&track(&mono, 1), &[], &tl, &MixParams::default()).unwrap();
    assert!(st.chunks(2).all(|f| f[0] == f[1]));
    let stereo: Vec<f32> = mono.iter().flat_map(|v| [*v, 0.0]).collect();
    let m = render_track(&track(&stereo, 2), &[], &tl, &mono_params()).unwrap();
    assert!((m[100] - mono[100] * 0.5).abs() < 1e-6 || m[100].abs() < 0.02);
}

/// Edge case: tracks shorter than the video are padded with silence to the video length.
#[test]
fn shorter_tracks_are_padded_to_the_video_length() {
    let x = sine(500.0, 0.3, 1.0);
    let tl = list(3, &[]).timeline();
    let out = mix_tracks(&[track(&x, 1)], &[], &tl, &mono_params()).unwrap();
    assert_eq!(out.samples.len(), 3 * RATE as usize);
    assert!(out.samples[2 * RATE as usize..].iter().all(|v| *v == 0.0));
}

#[test]
fn bad_input_is_refused() {
    let x = sine(500.0, 0.3, 1.0);
    let tl = list(1, &[]).timeline();
    let mut t = track(&x, 1);
    t.sample_rate = 44_100;
    assert!(mix_tracks(&[t], &[], &tl, &mono_params()).is_err());
    let mut t = track(&x, 1);
    t.gain_db = 20.0;
    assert!(mix_tracks(&[t], &[], &tl, &mono_params()).is_err());
    assert!(mix_tracks(&[track(&x, 3)], &[], &tl, &mono_params()).is_err());
    let bad = MixParams {
        out_channels: 6,
        ..MixParams::default()
    };
    assert!(mix_tracks(&[track(&x, 1)], &[], &tl, &bad).is_err());
}

/// Silence normalises to nothing and does not divide by zero.
#[test]
fn silence_mixes_to_silence() {
    let x = vec![0.0f32; RATE as usize * 2];
    let tl = list(2, &[]).timeline();
    let params = MixParams {
        loudness_lufs: Some(PLATFORM_LUFS),
        ..MixParams::default()
    };
    let out = mix_tracks(&[track(&x, 1)], &[], &tl, &params).unwrap();
    assert!(out.samples.iter().all(|v| *v == 0.0));
    assert_eq!(out.integrated_lufs, None);
}

/// The preview mix (seen on Oct 28, 2026: an 88 minute recording took 45 s and 12 GB to mix, and
/// Play was silent until it was ready): a quiet mix is the exporter's mix, bit for bit, without
/// the measurements.
#[test]
fn a_quiet_preview_mix_equals_the_exported_mix() {
    let mic = sine(440.0, 0.3, 3.0);
    let sys = sine(1500.0, 0.2, 3.0);
    let tl = list(3, &[]).timeline();
    let export = mix_tracks(&[track(&mic, 1), track(&sys, 1)], &[], &tl, &mono_params()).unwrap();
    let preview = MixParams {
        preview: true,
        ..mono_params()
    };
    let p = mix_tracks(&[track(&mic, 1), track(&sys, 1)], &[], &tl, &preview).unwrap();
    assert_eq!(p.samples, export.samples);
    assert_eq!(p.integrated_lufs, None, "not measured");
    assert!(export.integrated_lufs.is_some());
    // The sample peak in dBFS stands in for the true peak.
    let peak = p.samples.iter().fold(0f32, |m, v| m.max(v.abs()));
    assert!((p.true_peak_dbtp - 20.0 * f64::from(peak).log10()).abs() < 1e-6);
}

/// A loud preview mix is bent under the ceiling, and what is below the knee is not touched.
#[test]
fn a_loud_preview_mix_is_soft_clipped_under_the_ceiling() {
    let mut x = sine(250.0, 0.05, 4.0);
    for i in (0..x.len()).step_by(RATE as usize / 2) {
        x[i] = 1.4;
        x[i + 1] = -1.4;
    }
    let tl = list(4, &[]).timeline();
    let params = MixParams {
        preview: true,
        ..mono_params()
    };
    let out = mix_tracks(&[track(&x, 1)], &[], &tl, &params).unwrap();
    let ceiling = 10f32.powf(TRUE_PEAK_CEILING_DBTP as f32 / 20.0);
    assert!(
        out.samples.iter().all(|v| v.abs() <= ceiling + 1e-6),
        "over the ceiling"
    );
    // (Away from the 2 ms fades every render puts on its first and last samples.)
    let edge = 500;
    let inner = edge..x.len() - edge;
    for (i, (a, b)) in x.iter().zip(&out.samples).enumerate() {
        if inner.contains(&i) && a.abs() <= SOFT_KNEE {
            assert_eq!(a, b, "a sample below the knee changed at {i}");
        }
    }
    let mid = RATE as usize / 2;
    assert!(
        out.samples[mid] > SOFT_KNEE,
        "the peak is bent, not removed"
    );
}

/// The first track is the mix and the others are added: the sum of two tracks is still the sum.
#[test]
fn tracks_still_add_up() {
    let a = sine(440.0, 0.2, 2.0);
    let b = sine(880.0, 0.1, 2.0);
    let tl = list(2, &[]).timeline();
    let both = mix_tracks(&[track(&a, 1), track(&b, 1)], &[], &tl, &mono_params()).unwrap();
    let only_a = mix_tracks(&[track(&a, 1)], &[], &tl, &mono_params()).unwrap();
    let only_b = mix_tracks(&[track(&b, 1)], &[], &tl, &mono_params()).unwrap();
    for i in 0..both.samples.len() {
        assert!((both.samples[i] - only_a.samples[i] - only_b.samples[i]).abs() < 1e-6);
    }
    // No tracks at all is silence of the timeline's length.
    let none = mix_tracks(&[], &[], &tl, &mono_params()).unwrap();
    assert_eq!(none.samples.len(), 2 * RATE as usize);
    assert!(none.samples.iter().all(|v| *v == 0.0));
}

/// AU-4: a cut is joined by a crossfade that makes the output no longer or shorter, leaves the
/// audio away from the join as it was, and does not dip at the join when both sides are the same
/// (a join of identical material is not heard); with the crossfade off there is the old short
/// dip at the join.
#[test]
fn au4_a_cut_is_crossfaded_without_changing_the_length_or_the_audio_away_from_it() {
    let dc = vec![0.5_f32; 4 * RATE as usize];
    let l = list(4, &[]).cut(&[Span::new(secs(1), secs(2))]).unwrap();
    let tl = l.timeline();
    let out = render_track(&track(&dc, 1), &[], &tl, &mono_params()).unwrap();
    assert_eq!(out.len(), 3 * RATE as usize);
    let join = RATE as usize;
    // The whole crossfade (12 ms) around the join stays at the level: no dip, no bump.
    let half = (RATE as usize * 12 / 1000) / 2;
    for (i, v) in out[join - half - 4..join + half + 4].iter().enumerate() {
        assert!((v - 0.5).abs() < 1e-3, "frame {i} of the join is {v}");
    }
    // Without it the join dips to silence (the 2 ms fade out and in).
    let off = MixParams {
        join_crossfade_ms: 0.0,
        ..mono_params()
    };
    let dip = render_track(&track(&dc, 1), &[], &tl, &off).unwrap();
    assert!(
        dip[join - 1] < 0.05 && dip[join] < 0.05,
        "{} {}",
        dip[join - 1],
        dip[join]
    );
    // Away from the join nothing differs from the version without the crossfade.
    for i in (100..join - 2 * half).chain(join + 2 * half..out.len() - 100) {
        assert_eq!(out[i], dip[i], "frame {i}");
    }
}

/// AU-4: the two ends of a cut fade over each other: before the join the first side is heard
/// and fades out, after it the second side is heard and has faded in.
#[test]
fn au4_the_crossfade_goes_from_the_first_side_to_the_second() {
    // 0..1 s is 0.2, 1..2 s (cut away) is 0.5, 2..4 s is 0.8.
    let rate = RATE as usize;
    let x: Vec<f32> = (0..4 * rate)
        .map(|i| match i / rate {
            0 => 0.2,
            1 => 0.5,
            _ => 0.8,
        })
        .collect();
    let l = list(4, &[]).cut(&[Span::new(secs(1), secs(2))]).unwrap();
    let out = render_track(&track(&x, 1), &[], &l.timeline(), &mono_params()).unwrap();
    let half = (rate * 12 / 1000) / 2;
    // Well before the join: the first side; well after it: the second.
    assert!((out[rate - half - 50] - 0.2).abs() < 1e-6);
    assert!((out[rate + half + 50] - 0.8).abs() < 1e-6);
    // The first frame of the crossfade is still (almost) the first side, the last (almost) the
    // second.
    assert!(
        (out[rate - half] - 0.2).abs() < 0.02,
        "{}",
        out[rate - half]
    );
    assert!(
        (out[rate + half - 1] - 0.8).abs() < 0.02,
        "{}",
        out[rate + half - 1]
    );
}

/// A speed change is not a cut: it keeps the short fade, and a cut next to the start of the
/// recording (nothing to read before it) falls back to it too.
#[test]
fn au4_only_cuts_at_normal_speed_are_crossfaded() {
    let dc = vec![0.5_f32; 6 * RATE as usize];
    let l = list(6, &[])
        .set_speed(Span::new(secs(2), secs(4)), 2.0, false)
        .unwrap();
    let out = render_track(&track(&dc, 1), &[], &l.timeline(), &mono_params()).unwrap();
    // Output 2 s is where the sped-up part starts: the old fade (a dip of 2 ms) is there.
    let at = 2 * RATE as usize;
    let dipped = out[at - 3..at + 3].iter().any(|v| *v < 0.45);
    assert!(dipped, "{:?}", &out[at - 3..at + 3]);
    // A cut at the very start leaves the first side with nothing before it to read.
    let l = list(6, &[]).cut(&[Span::new(secs(0), secs(1))]).unwrap();
    let out = render_track(&track(&dc, 1), &[], &l.timeline(), &mono_params()).unwrap();
    assert_eq!(out.len(), 5 * RATE as usize);
}

/// AU-4: the editor's preview and the export are the same mix, crossfaded cuts included, so
/// what is heard while reviewing pauses is what is exported.
#[test]
fn au4_the_preview_and_the_export_have_the_same_crossfade() {
    let mic = sine(440.0, 0.3, 4.0);
    let sys = sine(1500.0, 0.2, 4.0);
    let l = list(4, &[]).cut(&[Span::new(secs(1), secs(2))]).unwrap();
    let tl = l.timeline();
    let export = mix_tracks(&[track(&mic, 1), track(&sys, 1)], &[], &tl, &mono_params()).unwrap();
    let preview = MixParams {
        preview: true,
        ..mono_params()
    };
    let p = mix_tracks(&[track(&mic, 1), track(&sys, 1)], &[], &tl, &preview).unwrap();
    assert_eq!(p.samples, export.samples);
    assert_eq!(p.samples.len(), 3 * RATE as usize);
}
