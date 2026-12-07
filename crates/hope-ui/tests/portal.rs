use hope_ui::analyzer::{band_edge, Analyzer, BANDS};
use hope_ui::portal::{fake_frame, petals, ring_radius_ex, RINGS, XY_MAX_R};
use hope_ui::{clamp_xy, ring_radius};

fn sine(freq: f32, sr: f32, amp: f32, n: usize) -> Vec<f32> {
    (0..n).map(|i| amp * (2.0 * std::f32::consts::PI * freq * i as f32 / sr).sin()).collect()
}

fn loudest_band(freq: f32, sr: f32) -> usize {
    let mut a = Analyzer::new(sr);
    let s = sine(freq, sr, 0.5, 4096);
    let mut f = a.frame();
    for chunk in s.chunks(512) {
        a.push(chunk);
        f = a.frame();
    }
    let mut best = 0;
    for b in 0..BANDS {
        if f.bands[b] > f.bands[best] {
            best = b;
        }
    }
    best
}

#[test]
fn analyzer_sine_lights_the_right_band() {
    for sr in [44_100.0, 48_000.0, 96_000.0] {
        let b = loudest_band(1000.0, sr);
        assert!(band_edge(b) <= 1000.0 && 1000.0 < band_edge(b + 1), "sr {sr}: banda {b} = {}..{} Hz", band_edge(b), band_edge(b + 1));
    }
    // Outras frequências, longe das bordas das bandas.
    for f in [300.0f32, 4500.0] {
        let b = loudest_band(f, 48_000.0);
        assert!(band_edge(b) <= f && f < band_edge(b + 1), "{f} Hz caiu na banda {b}");
    }
}

#[test]
fn analyzer_silence_is_zero() {
    let mut a = Analyzer::new(48_000.0);
    a.push(&vec![0.0; 4096]);
    let f = a.frame();
    assert!(f.bands.iter().all(|&b| b == 0.0));
    assert_eq!(f.level, 0.0);
    // Depois de som, o silêncio volta a zero.
    a.push(&sine(440.0, 48_000.0, 0.8, 4096));
    let loud = a.frame();
    assert!(loud.level > 0.3);
    a.push(&vec![0.0; 4096]);
    let mut f = a.frame();
    for _ in 0..300 {
        f = a.frame();
    }
    assert!(f.bands.iter().all(|&b| b == 0.0));
    assert_eq!(f.level, 0.0);
}

#[test]
fn analyzer_output_is_finite_and_in_range_with_garbage_input() {
    let mut a = Analyzer::new(48_000.0);
    let junk: Vec<f32> = (0..3000).map(|i| match i % 5 {
        0 => f32::NAN,
        1 => f32::INFINITY,
        2 => 1e9,
        3 => -1e9,
        _ => 0.3,
    }).collect();
    a.push(&junk);
    for _ in 0..10 {
        let f = a.frame();
        assert!(f.bands.iter().all(|b| b.is_finite() && (0.0..=1.0).contains(b)));
        assert!(f.level.is_finite() && (0.0..=1.0).contains(&f.level));
        assert!(f.brightness.is_finite() && (0.0..=1.0).contains(&f.brightness));
    }
}

#[test]
fn analyzer_brightness_follows_centroid() {
    let mut low = Analyzer::new(48_000.0);
    let mut high = Analyzer::new(48_000.0);
    let (mut fl, mut fh) = (low.frame(), high.frame());
    for _ in 0..60 {
        low.push(&sine(120.0, 48_000.0, 0.5, 1024));
        high.push(&sine(6000.0, 48_000.0, 0.5, 1024));
        fl = low.frame();
        fh = high.frame();
    }
    assert!(fh.brightness > fl.brightness + 0.2, "agudo {} vs grave {}", fh.brightness, fl.brightness);
}

#[test]
fn rings_stay_inside_circle() {
    for diameter in [60.0f32, 150.0, 170.0, 255.0] {
        for band in [0.0f32, 0.5, 1.0] {
            for level in [0.0f32, 1.0] {
                for y_amp in [0.0f32, 1.0] {
                    for ring in 0..RINGS {
                        for vintage in [false, true] {
                            let r = ring_radius_ex(band, ring, level, y_amp, diameter, vintage);
                            assert!(r <= diameter / 2.0 - 2.0, "d {diameter} anel {ring}: r {r}");
                            assert!(r >= 0.0);
                        }
                        assert_eq!(ring_radius(band, ring, level, y_amp, diameter), ring_radius_ex(band, ring, level, y_amp, diameter, false));
                    }
                }
            }
        }
    }
    // Entradas absurdas não escapam do círculo.
    for v in [f32::NAN, f32::INFINITY, -5.0, 9.0] {
        let r = ring_radius(v, 99, v, v, 170.0);
        assert!(r.is_finite() && r <= 83.0);
    }
}

#[test]
fn rings_grow_outward_and_with_level() {
    let d = 170.0;
    for k in 1..RINGS {
        assert!(ring_radius(0.0, k, 0.0, 0.5, d) > ring_radius(0.0, k - 1, 0.0, 0.5, d));
    }
    assert!(ring_radius(0.5, 2, 1.0, 0.5, d) > ring_radius(0.5, 2, 0.0, 0.5, d));
    assert!(ring_radius(1.0, 2, 0.5, 0.5, d) > ring_radius(0.0, 2, 0.5, 0.5, d));
}

#[test]
fn xy_clamped_to_circle() {
    for &(x, y) in &[(0.0, 0.0), (1.0, 1.0), (0.5, -3.0), (2.0, 0.5), (0.5, 0.5), (0.6, 0.4), (f32::NAN, 0.2)] {
        let (cx, cy) = clamp_xy((x, y));
        let d = ((cx - 0.5).powi(2) + (cy - 0.5).powi(2)).sqrt();
        assert!(d <= XY_MAX_R + 1e-5, "({x},{y}) → ({cx},{cy}) d {d}");
        assert!(cx.is_finite() && cy.is_finite());
    }
    // Dentro do círculo não mexe.
    assert_eq!(clamp_xy((0.6, 0.4)), (0.6, 0.4));
    // Fora, mantém a direção.
    let (cx, cy) = clamp_xy((1.0, 0.5));
    assert!((cx - (0.5 + XY_MAX_R)).abs() < 1e-6 && (cy - 0.5).abs() < 1e-6);
}

#[test]
fn petals_go_from_3_to_7() {
    assert_eq!(petals(0.0), 3);
    assert_eq!(petals(0.5), 5);
    assert_eq!(petals(1.0), 7);
    assert_eq!(petals(-1.0), 3);
}

#[test]
fn fake_frame_is_in_range() {
    for i in 0..500 {
        let f = fake_frame(i as f64 * 0.033);
        assert!(f.bands.iter().all(|b| (0.0..=1.0).contains(b)));
        assert!((0.0..=1.0).contains(&f.level) && (0.0..=1.0).contains(&f.brightness));
    }
}
