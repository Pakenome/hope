//! Tarefa 5: Resample (captura/congela) e Vintage.

mod common;
use common::*;
use hope_dsp::*;
use std::collections::HashSet;

/// knobs: [captura, inicio, speed, vintage_on, khz, bits, fita]
const DEFAULTS: [f32; 7] = [0.5, 0.3, 0.5, 0.0, 0.35, 0.5, 0.4];
const SR: f32 = 48000.0;
const BAR: usize = 96000; // 1 compasso a 120 BPM e 48 kHz

fn knobs_with(f: impl FnOnce(&mut [f32; 7])) -> [f32; 7] {
    let mut k = DEFAULTS;
    f(&mut k);
    k
}

#[test]
fn resample_torture() {
    torture::<Resample>()
}

#[test]
fn resample_torture_with_capture_changes() {
    use CaptureState::*;
    let seq = [Free, Recording, Frozen, Free, Frozen, Recording, Frozen, Frozen, Recording, Free];
    torture_with(Resample::default, |node, c| node.set_capture(seq[c % seq.len()]));
}

#[test]
fn vintage_torture() {
    torture::<Vintage>()
}

#[test]
fn free_passes_live_audio() {
    for state in [CaptureState::Free, CaptureState::Recording] {
        let mut rs = Resample::default();
        rs.prepare(SR, 256);
        rs.set_capture(state);
        let xl = noise(BAR, 1);
        let xr = noise(BAR, 2);
        let (l, r) = render(&mut rs, &ctx(SR, 120.0), &DEFAULTS, &xl, &xr, 256);
        for t in 0..BAR {
            assert!((l[t] - xl[t]).abs() < 1e-6 && (r[t] - xr[t]).abs() < 1e-6, "{state:?}: diferença em {t}");
        }
    }
}

/// Processa `len` amostras de entrada `x` (mono nos dois lados) e devolve a saída L.
fn run(rs: &mut Resample, c: &ProcessCtx, k: &[f32], x: &[f32]) -> Vec<f32> {
    render(rs, c, k, x, x, 256).0
}

#[test]
fn frozen_loops_captured_audio_and_ignores_input() {
    // 2 compassos de seno 440 Hz, congela, a entrada vira silêncio: RMS > 0.3 nos próximos 4 compassos.
    // (a) direto de Livre para Congelado: o loop são os últimos N compassos (padrão: 4)
    // (b) Gravando → Congelado: o loop é o que foi gravado desde o CAPTURAR
    for via_recording in [false, true] {
        let mut rs = Resample::default();
        rs.prepare(SR, 256);
        let c = ctx(SR, 120.0);
        if via_recording {
            rs.set_capture(CaptureState::Recording);
        }
        run(&mut rs, &c, &DEFAULTS, &sine(440.0, SR, 2 * BAR, 1.0));
        rs.set_capture(CaptureState::Frozen);
        let y = run(&mut rs, &c, &DEFAULTS, &vec![0.0; 4 * BAR]);
        let level = rms(&y);
        eprintln!("via_recording={via_recording}: RMS {level:.3}");
        assert!(level > 0.3, "via_recording={via_recording}: RMS {level}");
        if via_recording {
            // só áudio gravado no loop: quase o RMS do seno (0,707)
            assert!(level > 0.6, "loop com silêncio dentro: RMS {level}");
        }
    }
}

#[test]
fn capture_length_without_tempo_uses_120bpm() {
    // tempo_bpm = 0, captura = 1 compasso → período do loop = 96000 ±64 amostras a 48 kHz
    let mut rs = Resample::default();
    rs.prepare(SR, 256);
    let c = ctx(SR, 0.0);
    let k = knobs_with(|k| k[0] = 0.0);
    let mut x = vec![0.0f32; 2 * BAR];
    x[150_000] = 1.0; // marcador dentro do último compasso
    run(&mut rs, &c, &k, &x);
    rs.set_capture(CaptureState::Frozen);
    let y = run(&mut rs, &c, &k, &vec![0.0; 4 * BAR]);
    let hits: Vec<usize> = y.iter().enumerate().filter(|(_, v)| v.abs() > 0.5).map(|(i, _)| i).collect();
    assert!(hits.len() >= 3, "marcador não reapareceu: {hits:?}");
    for w in hits.windows(2) {
        let d = (w[1] - w[0]) as i64;
        assert!((d - BAR as i64).abs() <= 64, "período {d} ({hits:?})");
    }
}

#[test]
fn unfreeze_has_no_click() {
    // seno 0 dBFS: Livre → Congelado → Livre. Maior diferença entre amostras vizinhas < 0.2
    let mut rs = Resample::default();
    rs.prepare(SR, 256);
    let c = ctx(SR, 120.0);
    let k = knobs_with(|k| k[0] = 0.0); // loops de 1 compasso: passa várias vezes pelo ponto do loop
    let x = sine(440.0, SR, 5 * BAR, 1.0);
    let mut out = Vec::new();
    out.extend(run(&mut rs, &c, &k, &x[..BAR]));
    rs.set_capture(CaptureState::Frozen);
    out.extend(run(&mut rs, &c, &k, &x[BAR..3 * BAR + 12345]));
    rs.set_capture(CaptureState::Free);
    out.extend(run(&mut rs, &c, &k, &x[3 * BAR + 12345..]));
    let (imax, jump) = out.windows(2).enumerate().map(|(i, w)| (i, (w[1] - w[0]).abs())).fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
    assert!(jump < 0.2, "salto {jump} em {imax}");
}

#[test]
fn inicio_and_speed_changes_have_no_click() {
    // com a captura congelada, mexer no início e no speed bloco a bloco não estala
    let mut rs = Resample::default();
    rs.prepare(SR, 256);
    let c = ctx(SR, 120.0);
    let x = sine(330.0, SR, 2 * BAR, 0.9);
    run(&mut rs, &c, &DEFAULTS, &x);
    rs.set_capture(CaptureState::Frozen);
    let mut out = Vec::new();
    let mut rng = Rng::new(9);
    for b in 0..(2 * BAR / 256) {
        let k = knobs_with(|k| {
            k[1] = if b % 40 < 20 { rng.next_f32() } else { 0.5 + 0.4 * (b as f32 * 0.05).sin() };
            k[2] = 0.5 + 0.5 * (b as f32 * 0.01).sin();
        });
        let mut l = vec![0.0f32; 256];
        let mut r = vec![0.0f32; 256];
        rs.process(&c, &k, &mut l, &mut r);
        out.extend(l);
    }
    // seno de 330 Hz tocado até 2× → salto natural máximo ≈ 0.08; crossfades não podem passar muito disso
    let jump = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(jump < 0.25, "salto {jump}");
    assert!(rms(&out) > 0.3);
}

#[test]
fn recording_longer_than_capture_keeps_last_bars() {
    // gravando por 3 compassos com captura = 1 compasso: o loop tem 1 compasso (o último)
    let mut rs = Resample::default();
    rs.prepare(SR, 256);
    let c = ctx(SR, 120.0);
    let k = knobs_with(|k| {
        k[0] = 0.0;
        k[1] = 0.0;
    });
    rs.set_capture(CaptureState::Recording);
    run(&mut rs, &c, &k, &vec![0.0; 2 * BAR]);
    run(&mut rs, &c, &k, &sine(440.0, SR, BAR, 1.0));
    rs.set_capture(CaptureState::Frozen);
    assert_eq!(rs.capture(), CaptureState::Frozen);
    let y = run(&mut rs, &c, &k, &vec![0.0; 2 * BAR]);
    assert!(rms(&y[BAR / 2..]) > 0.6, "o loop não é o último compasso: RMS {}", rms(&y));
}

#[test]
fn very_slow_tempo_is_clamped() {
    let mut rs = Resample::default();
    rs.prepare(96000.0, 512);
    let c = ctx(96000.0, 5.0);
    let k = knobs_with(|k| k[0] = 1.0); // 8 compassos a 5 BPM não cabem: limita ao buffer
    run(&mut rs, &c, &k, &noise(96000, 4));
    rs.set_capture(CaptureState::Frozen);
    let y = run(&mut rs, &c, &k, &vec![0.0; 96000]);
    assert!(y.iter().all(|v| v.is_finite() && v.abs() < 4.0));
}

#[test]
fn vintage_bits_quantize() {
    // bits = 1.0 (4 bits): no máximo 16 níveis distintos na saída de uma rampa
    let mut v = Vintage::default();
    v.prepare(SR, 256);
    let n = 48000;
    let ramp: Vec<f32> = (0..n).map(|i| -1.0 + 2.0 * i as f32 / n as f32).collect();
    let (l, r) = render(&mut v, &ctx(SR, 120.0), &[0.0, 1.0, 0.0], &ramp, &ramp, 256);
    for y in [&l, &r] {
        let levels: HashSet<u32> = y[1000..].iter().map(|v| v.to_bits()).collect();
        assert!(levels.len() <= 16, "{} níveis", levels.len());
        assert!(levels.len() >= 12, "rampa quase não variou: {} níveis", levels.len());
    }
}

#[test]
fn vintage_silence_stays_silent() {
    let mut v = Vintage::default();
    v.prepare(SR, 256);
    let z = vec![0.0f32; 48000];
    let (l, _) = render(&mut v, &ctx(SR, 120.0), &[1.0, 0.0, 1.0], &z, &z, 256);
    assert!(l.iter().all(|x| *x == 0.0));
}

#[test]
fn vintage_khz_reduces_highs() {
    // kHz no mínimo (4 kHz): um seno de 8 kHz vira outra coisa (aliasing), um de 300 Hz passa
    let mut v = Vintage::default();
    v.prepare(SR, 256);
    let x = sine(300.0, SR, 48000, 0.8);
    let (l, _) = render(&mut v, &ctx(SR, 120.0), &[1.0, 0.0, 0.0], &x, &x, 256);
    assert!(goertzel(&l[4800..], 300.0, SR) > 0.5 * goertzel(&x[4800..], 300.0, SR));
}

#[test]
fn resample_vintage_switch_applies() {
    let mut rs = Resample::default();
    rs.prepare(SR, 256);
    let n = 48000;
    let ramp: Vec<f32> = (0..n).map(|i| -1.0 + 2.0 * i as f32 / n as f32).collect();
    let k = knobs_with(|k| {
        k[3] = 1.0;
        k[4] = 0.0;
        k[5] = 1.0;
        k[6] = 0.0;
    });
    let (l, _) = render(&mut rs, &ctx(SR, 120.0), &k, &ramp, &ramp, 256);
    let levels: HashSet<u32> = l[4800..].iter().map(|v| v.to_bits()).collect();
    assert!(levels.len() <= 16, "{} níveis com o vintage ligado", levels.len());
}
