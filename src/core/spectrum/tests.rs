use super::*;
use std::f32::consts::PI;

fn sine_wave(freq_hz: f32, sample_rate: u32, frames: usize, amp: f32) -> Vec<f32> {
    (0..frames)
        .map(|i| amp * (2.0 * PI * freq_hz * (i as f32) / (sample_rate as f32)).sin())
        .collect()
}

fn peak_band(bands: &[f32; SPECTRUM_BANDS]) -> (usize, f32) {
    bands
        .iter()
        .copied()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap_or((0, 0.0))
}

#[test]
fn sine_tones_hit_expected_low_mid_high_bands() {
    let sr = 48_000;
    let cases = [
        (60.0_f32, 0..=4),
        (1_000.0_f32, 9..=13),
        (8_000.0_f32, 16..=19),
    ];
    for (freq, expected_range) in cases {
        let mut analyzer = SpectrumAnalyzer::new(sr);
        assert_eq!(analyzer.fft_size(), 2048);
        let samples = sine_wave(freq, sr, 2048, 0.5);
        analyzer.push_samples(&samples);
        let mut bands = [0.0; SPECTRUM_BANDS];
        for _ in 0..8 {
            bands = analyzer.analyze(0.02);
        }
        let (idx, val) = peak_band(&bands);
        assert!(
            expected_range.contains(&idx) && val > 0.6,
            "freq={freq}Hz peaked at band {idx} ({val:.3}), expected {expected_range:?}, bands={bands:?}"
        );
    }
}

#[test]
fn high_sample_rate_96k_uses_4096_fft_and_separates_low_frequencies() {
    let sr = 96_000;
    assert_eq!(select_fft_size(44_100), 2048);
    assert_eq!(select_fft_size(48_000), 2048);
    assert_eq!(select_fft_size(96_000), 4096);
    assert_eq!(select_fft_size(192_000), 8192);

    let mut low_a = SpectrumAnalyzer::new(sr);
    assert_eq!(low_a.fft_size(), 4096);
    low_a.push_samples(&sine_wave(55.0, sr, 4096, 0.5));
    let mut bands_a = [0.0; SPECTRUM_BANDS];
    for _ in 0..8 {
        bands_a = low_a.analyze(0.02);
    }

    let mut low_b = SpectrumAnalyzer::new(sr);
    low_b.push_samples(&sine_wave(140.0, sr, 4096, 0.5));
    let mut bands_b = [0.0; SPECTRUM_BANDS];
    for _ in 0..8 {
        bands_b = low_b.analyze(0.02);
    }

    let (peak_a, val_a) = peak_band(&bands_a);
    let (peak_b, val_b) = peak_band(&bands_b);
    assert!(val_a > 0.6 && val_b > 0.6);
    assert!(
        peak_b >= peak_a + 2,
        "expected distinct low-frequency bands at 96kHz: 55Hz->{peak_a}, 140Hz->{peak_b}"
    );
}

#[test]
fn agc_keeps_amplitude_consistent_across_30db_attenuation() {
    let sr = 48_000;
    let loud = sine_wave(1_000.0, sr, 2048, 0.8);
    // -30 dB ≈ 10^(-30/20) ≈ 0.03162
    let quiet = sine_wave(1_000.0, sr, 2048, 0.8 * 10.0_f32.powf(-30.0 / 20.0));

    let mut a_loud = SpectrumAnalyzer::new(sr);
    a_loud.push_samples(&loud);
    let mut b_loud = [0.0; SPECTRUM_BANDS];
    for _ in 0..10 {
        b_loud = a_loud.analyze(0.02);
    }

    let mut a_quiet = SpectrumAnalyzer::new(sr);
    a_quiet.push_samples(&quiet);
    let mut b_quiet = [0.0; SPECTRUM_BANDS];
    for _ in 0..10 {
        b_quiet = a_quiet.analyze(0.02);
    }

    let (_, p_loud) = peak_band(&b_loud);
    let (_, p_quiet) = peak_band(&b_quiet);
    assert!(
        p_loud > 0.6 && p_quiet > 0.6 && (p_loud - p_quiet).abs() < 0.25,
        "AGC amplitude mismatch: loud={p_loud:.3}, quiet={p_quiet:.3}"
    );

    // 同一分析器从 100% 音量突然衰减 30 dB，经慢回落 AGC 后应重新恢复相近振幅
    a_loud.push_samples(&quiet);
    let mut b_after = [0.0; SPECTRUM_BANDS];
    for _ in 0..160 {
        b_after = a_loud.analyze(0.02);
    }
    let (_, p_after) = peak_band(&b_after);
    assert!(
        p_after > 0.6 && (p_loud - p_after).abs() < 0.25,
        "AGC decay mismatch: loud={p_loud:.3}, after_decay={p_after:.3}"
    );
}

#[test]
fn zero_input_settles_below_threshold_in_finite_steps() {
    let sr = 48_000;
    let mut analyzer = SpectrumAnalyzer::new(sr);
    analyzer.push_samples(&sine_wave(440.0, sr, 2048, 0.7));
    for _ in 0..6 {
        analyzer.analyze(0.02);
    }
    assert!(!analyzer.is_settled());

    analyzer.push_silence(2048);
    for _ in 0..80 {
        analyzer.analyze(0.02);
    }
    assert!(
        analyzer.is_settled(),
        "expected settled after silence decay, bands={:?}",
        analyzer.bands()
    );
}

#[test]
fn fft_matches_single_tone_energy_conservation() {
    let n = 256;
    let mut re: Vec<f32> = (0..n)
        .map(|i| (2.0 * PI * 8.0 * (i as f32) / (n as f32)).sin())
        .collect();
    let mut im = vec![0.0_f32; n];
    fft_radix2_in_place(&mut re, &mut im);
    let mag_at_8 = (re[8] * re[8] + im[8] * im[8]).sqrt();
    let mag_at_12 = (re[12] * re[12] + im[12] * im[12]).sqrt();
    assert!((mag_at_8 - (n as f32) * 0.5).abs() < 0.01);
    assert!(mag_at_12 < 0.01);
}
