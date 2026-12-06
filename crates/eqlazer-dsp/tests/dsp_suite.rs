use eqlazer_common::mic::MicParams;
use eqlazer_common::DspParams;
use eqlazer_dsp::dsp::biquad::{BiquadCoeffs, LinkwitzRiley4Stereo};
use eqlazer_dsp::dsp::MasteringEngine;
use eqlazer_dsp::mic_dsp::MicDspEngine;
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

#[test]
fn mic_extreme_40db_boost_respects_limiter_ceiling() {
    let sr = 48000.0;
    let mut p = MicParams::default();
    p.mic_enabled = 1;
    p.gate_enabled = 0;
    p.preamp_db = 40.0;
    p.limiter_ceiling_db = -0.3;

    let mut eng = MicDspEngine::new(sr);
    eng.apply_params(p);

    let frames = 2048;
    let sig = sine_wave(350.0, sr, frames, 0.25);
    let mut out_l = vec![0.0; frames];
    let mut out_r = vec![0.0; frames];
    eng.process_block(&sig, &mut out_l, &mut out_r);

    let ceiling = 10.0_f32.powf(-0.3 / 20.0) + 1e-4;
    let max_out = out_l
        .iter()
        .chain(out_r.iter())
        .fold(0.0_f32, |a, &x| a.max(x.abs()));
    assert!(max_out <= ceiling, "Mic ceiling breached: {max_out} > {ceiling}");
    assert!(max_out > 0.5, "40 dB boost output too quiet: {max_out}");
    assert!(out_l.iter().all(|x| x.is_finite()));
}

#[test]
fn mic_pitch_robot_echo_produce_clean_finite_signal() {
    let sr = 48000.0;
    let mut p = MicParams::default();
    p.mic_enabled = 1;
    p.gate_enabled = 0;
    p.pitch_semitones = -5.0;
    p.sub_octave_mix = 40.0;
    p.robot_enabled = 1;
    p.robot_freq_hz = 80.0;
    p.echo_enabled = 1;
    p.echo_time_ms = 60.0;
    p.echo_feedback = 45.0;
    p.echo_mix = 35.0;
    p.reverb_enabled = 1;
    p.reverb_mix = 25.0;

    let mut eng = MicDspEngine::new(sr);
    eng.apply_params(p);

    let frames = 4096;
    let sig = sine_wave(220.0, sr, frames, 0.35);
    let mut out_l = vec![0.0; frames];
    let mut out_r = vec![0.0; frames];
    let tel = eng.process_block(&sig, &mut out_l, &mut out_r);

    assert!(tel.algo_latency_ms > 10.0);
    assert!(out_l.iter().all(|x| x.is_finite()));
    assert!(out_r.iter().all(|x| x.is_finite()));
    assert!(rms_db(&out_l[1024..]) > -30.0);
}

#[test]
fn mic_bleep_mutes_input_and_outputs_1khz_tone() {
    let sr = 48000.0;
    let mut p = MicParams::default();
    p.mic_enabled = 1;
    p.gate_enabled = 0;
    p.preamp_db = 0.0;

    let mut eng = MicDspEngine::new(sr);
    eng.apply_params(p);
    eng.set_bleep(true);

    // Silence on input -> bleep must inject 1000 Hz tone cleanly
    let frames = 4096;
    let silence = vec![0.0_f32; frames];
    let mut out_l = vec![0.0; frames];
    let mut out_r = vec![0.0; frames];
    eng.process_block(&silence, &mut out_l, &mut out_r);

    let tail = &out_l[1024..];
    let mut re = 0.0_f64;
    let mut im = 0.0_f64;
    for (i, &x) in tail.iter().enumerate() {
        let ph = 2.0 * PI * 1000.0 * (i as f64) / sr;
        re += (x as f64) * ph.cos();
        im += (x as f64) * ph.sin();
    }
    let mag_1khz = (re * re + im * im).sqrt() / (tail.len() as f64);
    assert!(mag_1khz > 0.15, "Expected 1000 Hz bleep tone, got {mag_1khz}");
}

#[test]
fn mic_phrase_recorder_plays_exact_reverse() {
    let sr = 48000.0;
    let mut p = MicParams::default();
    p.mic_enabled = 1;
    p.gate_enabled = 0;
    p.comp_enabled = 0;
    p.preamp_db = 0.0;
    p.highpass_hz = 20.0;
    p.warmth_db = 0.0;
    p.presence_db = 0.0;

    let mut eng = MicDspEngine::new(sr);
    eng.apply_params(p);

    // Ramp from 0.05 up to 0.50: reversed playback must start loud and decay!
    let n = 1024;
    let phrase: Vec<f32> = (0..n)
        .map(|i| 0.05 + 0.45 * (i as f32 / (n - 1) as f32))
        .collect();
    eng.load_phrase_samples_for_test(&phrase);
    eng.play_phrase(true, false, 1.0);

    let silence = vec![0.0_f32; n];
    let mut out_l = vec![0.0; n];
    let mut out_r = vec![0.0; n];
    eng.process_block(&silence, &mut out_l, &mut out_r);

    let first_chunk_rms = rms_db(&out_l[32..256]);
    let last_chunk_rms = rms_db(&out_l[n - 256..n - 32]);
    assert!(
        first_chunk_rms > last_chunk_rms + 6.0,
        "Reversed phrase should be louder at start than end: {first_chunk_rms} vs {last_chunk_rms}"
    );
}

#[test]
fn mic_10ms_streaming_blocks_have_no_clicks_or_gate_chatter() {
    use std::f64::consts::TAU;

    let sr = 48000.0;
    let mut p = MicParams::default();
    p.mic_enabled = 1;
    p.gate_enabled = 1;
    p.gate_threshold_db = -50.0;
    p.warmth_db = 3.0;
    p.presence_db = 2.5;
    p.comp_enabled = 1;
    p.comp_amount = 55.0;

    let mut eng = MicDspEngine::new(sr);
    eng.apply_params(p);

    let block_len = 480usize;
    let total_blocks = 80usize;
    let dip_start = 25 * block_len;
    let dip_end = 29 * block_len;
    let ramp = 240usize; // 5 ms natural vocal amplitude transition into/out of quiet consonant
    let mut all_out = Vec::with_capacity(block_len * total_blocks);
    let mut out_l = vec![0.0_f32; block_len];
    let mut out_r = vec![0.0_f32; block_len];
    let mut gate_remained_open_during_dip = true;

    let mut sample_idx = 0usize;
    for blk in 0..total_blocks {
        let mut inp = vec![0.0_f32; block_len];
        for i in 0..block_len {
            let t = sample_idx as f64 / sr;
            // Smooth speech-like carrier (220 Hz + 550 Hz) with a 40 ms quiet consonant dip (-54 dB = 0.002)
            let env = if sample_idx >= dip_start && sample_idx < dip_start + ramp {
                let u = (sample_idx - dip_start) as f64 / ramp as f64;
                0.25 * (1.0 - u) + 0.002 * u
            } else if sample_idx >= dip_start + ramp && sample_idx < dip_end - ramp {
                0.002
            } else if sample_idx >= dip_end - ramp && sample_idx < dip_end {
                let u = (sample_idx - (dip_end - ramp)) as f64 / ramp as f64;
                0.002 * (1.0 - u) + 0.25 * u
            } else {
                0.25
            };
            let sig = env * ((TAU * 220.0 * t).sin() + 0.5 * (TAU * 550.0 * t).sin());
            inp[i] = sig as f32;
            sample_idx += 1;
        }
        let tel = eng.process_block(&inp, &mut out_l, &mut out_r);
        if (26..28).contains(&blk) && !tel.gate_open {
            gate_remained_open_during_dip = false;
        }
        all_out.extend_from_slice(&out_l);
    }

    assert!(
        gate_remained_open_during_dip,
        "Gate chattered closed during a 40 ms quiet syllable dip despite 140 ms hold"
    );

    let mut max_delta = 0.0_f32;
    for i in 201..all_out.len() {
        assert!(all_out[i].is_finite(), "Non-finite output sample at {i}");
        let d = (all_out[i] - all_out[i - 1]).abs();
        if d > max_delta {
            max_delta = d;
        }
    }
    assert!(
        max_delta < 0.08,
        "Click / discontinuity detected in 10 ms streamed output: max_delta={max_delta}"
    );
}
