use std::f32::consts::TAU;

use super::*;

const RATE: f32 = 48_000.0;

fn pitch() -> Pitch {
    Pitch::new(27.5, 4186.0, 0.9, RATE)
}

/// `harmonics` as (multiple, amplitude) of `hz`, a quarter second of it.
fn wave(hz: f32, harmonics: &[(f32, f32)]) -> Vec<f32> {
    (0..12_000)
        .map(|i| {
            let t = i as f32 / RATE;
            harmonics
                .iter()
                .map(|(n, a)| a * (TAU * n * hz * t + 0.3 * n).sin())
                .sum()
        })
        .collect()
}

fn found(samples: &[f32]) -> Option<f32> {
    pitch().find(samples, RATE).unwrap()
}

fn assert_near(hz: Option<f32>, want: f32) {
    let hz = hz.unwrap_or_else(|| panic!("no pitch, want {want}"));
    // a twentieth of a semitone
    let cents = 1200.0 * (hz / want).log2();
    assert!(cents.abs() < 5.0, "{hz} for {want}");
}

#[test]
fn a_sine_is_found_across_the_range() {
    for hz in [30.0, 55.0, 110.0, 261.63, 440.0, 1000.0, 3520.0] {
        assert_near(found(&wave(hz, &[(1.0, 0.8)])), hz);
    }
}

#[test]
fn a_harmonic_wave_is_found_at_its_fundamental() {
    let saw: Vec<(f32, f32)> = (1..30).map(|n| (n as f32, 0.5 / n as f32)).collect();
    let square: Vec<(f32, f32)> = (1..30)
        .step_by(2)
        .map(|n| (n as f32, 0.5 / n as f32))
        .collect();
    // a weak fundamental under a strong octave
    let octave = [(1.0, 0.3), (2.0, 1.0), (3.0, 0.2)];
    for harmonics in [&saw[..], &square, &octave] {
        for hz in [82.41, 220.0, 659.25] {
            assert_near(found(&wave(hz, harmonics)), hz);
        }
    }
}

#[test]
fn a_dc_offset_does_not_hide_the_pitch() {
    let offset: Vec<f32> = wave(220.0, &[(1.0, 0.4)]).iter().map(|x| x + 0.5).collect();
    assert_near(found(&offset), 220.0);
}

#[test]
fn a_rate_change_is_followed() {
    let mut pitch = pitch();
    let at = |rate: f32| -> Vec<f32> {
        (0..12_000)
            .map(|i| (TAU * 440.0 * i as f32 / rate).sin())
            .collect()
    };
    assert_near(pitch.find(&at(44_100.0), 44_100.0).unwrap(), 440.0);
    assert_near(pitch.find(&at(96_000.0), 96_000.0).unwrap(), 440.0);
}

#[test]
fn silence_and_noise_have_no_pitch() {
    assert_eq!(found(&[0.0; 12_000]), None);
    assert_eq!(found(&[]), None);
    let mut seed: u32 = 1;
    let noise: Vec<f32> = (0..12_000)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 23) as f32 - 1.0
        })
        .collect();
    assert_eq!(found(&noise), None);
}

#[test]
fn outside_the_range_has_no_pitch() {
    assert_eq!(found(&wave(12.0, &[(1.0, 0.8)])), None);
    assert_eq!(found(&wave(8000.0, &[(1.0, 0.8)])), None);
}

#[test]
fn height_is_log_frequency_from_floor_to_ceil() {
    let pitch = pitch();
    assert_eq!(pitch.height(27.5), 0.0);
    assert_eq!(pitch.height(4186.0), 1.0);
    assert_eq!(pitch.height(10.0), 0.0);
    let middle = (27.5f32 * 4186.0).sqrt();
    assert!((pitch.height(middle) - 0.5).abs() < 1e-4);
}
