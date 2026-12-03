use eqlazer_common::DspParams;
use eqlazer_dsp::dsp::biquad::{BiquadCoeffs, LinkwitzRiley4Stereo};
use eqlazer_dsp::dsp::MasteringEngine;
use std::f64::consts::PI;

fn sine_wave(freq_hz: f64, sr: f64, frames: usize, amp: f32) -> Vec<f32> {
    (0..frames)
        .map(|n| (2.0 * PI * freq_hz * (n as f64) / sr).sin() as f32 * amp)
        .collect()
}

fn rms_db(samples: &[f32]) -> f64 {
    let mean_sq = samples.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>()
        / samples.len().max(1) as f64;
    10.0 * (mean_sq + 1e-18).log10()
}

#[test]
fn biquad_bell_and_shelf_gain_match_theory() {
    let sr = 48000.0;
    let bell = BiquadCoeffs::design(0, 1000.0, 6.0, 1.2, sr);
    assert!((bell.magnitude_db_at(1000.0, sr) - 6.0).abs() < 0.05);
    assert!(bell.magnitude_db_at(50.0, sr).abs() < 0.1);

    let low_shelf = BiquadCoeffs::design(1, 80.0, 5.0, 0.71, sr);
    assert!((low_shelf.magnitude_db_at(20.0, sr) - 5.0).abs() < 0.25);

    let high_cut = BiquadCoeffs::design(3, 35.0, 0.0, 0.7071, sr);
    assert!(high_cut.magnitude_db_at(15.0, sr) < -12.0);
}

#[test]
fn linkwitz_riley_4_sums_flat() {
    let sr = 48000.0;
    let mut xover = LinkwitzRiley4Stereo::default();
    xover.configure(180.0, sr);

    for freq in [40.0, 180.0, 1000.0, 6000.0] {
        xover.reset();
        let input = sine_wave(freq, sr, 8192, 0.5);
        let mut summed = Vec::with_capacity(input.len());
        for &s in &input {
            let ((ll, _), (hl, _)) = xover.split(s as f64, s as f64);
            summed.push((ll + hl) as f32);
        }
        let in_db = rms_db(&input[2048..]);
        let sum_db = rms_db(&summed[2048..]);
        assert!(
            (sum_db - in_db).abs() < 0.06,
            "LR4 sum error at {freq} Hz: {sum_db} vs {in_db}"
        );
    }
}

#[test]
fn psychoacoustic_sub_generates_second_and_third_harmonics() {
    let sr = 48000.0;
    let mut p = DspParams::neutral_flat();
    p.subsonic_enabled = 1;
    p.subsonic_cut_hz = 32.0;
    p.sub_enabled = 1;
    p.sub_mode = 0; // MaxxBass
    p.sub_freq_hz = 60.0;
    p.sub_drive = 90.0;

    let mut engine = MasteringEngine::new(sr);
    engine.apply_params(p);

    let frames = 16384;
    let sig = sine_wave(60.0, sr, frames, 0.4);
    let mut out_l = vec![0.0; frames];
    let mut out_r = vec![0.0; frames];
    engine.process_block(&sig, &sig, &mut out_l, &mut out_r, None);

    // Measure energy at 120 Hz (2nd harmonic) and 180 Hz (3rd harmonic) via DFT correlation
    let tail = &out_l[8192..];
    let dft_mag = |target_hz: f64| -> f64 {
        let mut re = 0.0;
        let mut im = 0.0;
        for (i, &x) in tail.iter().enumerate() {
            let ph = 2.0 * PI * target_hz * (i as f64) / sr;
            re += (x as f64) * ph.cos();
            im += (x as f64) * ph.sin();
        }
        (re * re + im * im).sqrt() / (tail.len() as f64)
    };

    let h1 = dft_mag(60.0);
    let h2 = dft_mag(120.0);
    let h3 = dft_mag(180.0);
    assert!(h1 > 0.1, "Fundamental missing: {h1}");
    assert!(h2 > 0.005, "2nd harmonic missing: {h2}");
    assert!(h3 > 0.002, "3rd harmonic missing: {h3}");
}

#[test]
fn brickwall_limiter_prevents_clipping_on_massive_overload() {
    let sr = 48000.0;
    let mut p = DspParams::default();
    p.preamp_db = 18.0;
    p.limiter_enabled = 1;
    p.limiter_ceiling_db = -0.1;

    let mut engine = MasteringEngine::new(sr);
    engine.apply_params(p);

    let frames = 4096;
    let hot = sine_wave(440.0, sr, frames, 1.5);
    let mut out_l = vec![0.0; frames];
    let mut out_r = vec![0.0; frames];
    engine.process_block(&hot, &hot, &mut out_l, &mut out_r, None);

    let ceiling_lin = 10.0_f32.powf(-0.1 / 20.0) + 1e-4;
    let max_abs = out_l
        .iter()
        .chain(out_r.iter())
        .fold(0.0_f32, |acc, &x| acc.max(x.abs()));
    assert!(
        max_abs <= ceiling_lin,
        "Limiter breached ceiling: {max_abs} > {ceiling_lin}"
    );
    assert!(out_l.iter().all(|x| x.is_finite()));
    assert!(out_r.iter().all(|x| x.is_finite()));
}

#[test]
fn engine_handles_extreme_parameters_without_nan_or_inf() {
    let sr = 44100.0;
    let mut p = DspParams::default();
    p.stereo_width = 250.0;
    p.haas_depth = 100.0;
    p.reverb_enabled = 1;
    p.reverb_mix = 45.0;
    p.transient_attack = 100.0;
    p.exciter_warmth = 100.0;
    p.exciter_air = 100.0;
    p.comp_glue_amount = 100.0;
    p.comp_upward_amount = 100.0;
    p.delay_left_ms = 5.0;
    p.delay_right_ms = 0.0;

    let mut engine = MasteringEngine::new(sr);
    engine.apply_params(p);

    let frames = 2048;
    let l = sine_wave(95.0, sr, frames, 0.9);
    let r = sine_wave(3200.0, sr, frames, 0.9);
    let mut out_l = vec![0.0; frames];
    let mut out_r = vec![0.0; frames];
    engine.process_block(&l, &r, &mut out_l, &mut out_r, None);

    assert!(out_l.iter().all(|x| x.is_finite()));
    assert!(out_r.iter().all(|x| x.is_finite()));
}
