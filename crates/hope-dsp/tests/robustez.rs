//! Tarefa 1 — base do som: util (soft_clip, Smoother, tempo) e fontes de modulação (Lfo, Follower).

use hope_dsp::*;

fn ctx48() -> ProcessCtx {
    ProcessCtx { sample_rate: 48000.0, tempo_bpm: 120.0, playing: false, beat_pos: 0.0 }
}

#[test]
fn soft_clip_is_bounded() {
    for x in [-1e6, -3.0, 0.0, 0.5, 3.0, 1e6, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(soft_clip(x).abs() <= 1.0, "soft_clip({x}) = {}", soft_clip(x));
    }
    assert!(soft_clip(f32::NAN).is_finite());
    // varredura densa: -10..10 em passos de 1e-4 (inclui a região perto de |x| = 3)
    for i in -100_000..=100_000 {
        let x = i as f32 * 1e-4;
        let y = soft_clip(x);
        assert!(y.abs() <= 1.0, "soft_clip({x}) = {y}");
    }
    // vizinhança exata de 2,9834 em ulps
    let mut x = 2.98f32;
    while x < 3.01 {
        assert!(soft_clip(x) <= 1.0 && soft_clip(-x) >= -1.0, "soft_clip(±{x})");
        x = f32::from_bits(x.to_bits() + 1);
    }
    for x in [f32::MAX, f32::MIN, f32::MIN_POSITIVE, -f32::MIN_POSITIVE, 1e-40] {
        assert!(soft_clip(x).abs() <= 1.0);
    }
    // safety: sempre < 4 e finito
    for i in -100_000..=100_000 {
        let x = i as f32 * 1e-3;
        assert!(safety(x).abs() < 4.0);
    }
    assert_eq!(safety(f32::NAN), 0.0);
    assert_eq!(safety(f32::INFINITY), 0.0);
    // perto de zero é quase linear
    assert!((soft_clip(0.01) - 0.01).abs() < 1e-5);
}

#[test]
fn tempo_fallback() {
    let c = ProcessCtx { sample_rate: 48000., tempo_bpm: 0., playing: false, beat_pos: 0. };
    assert_eq!(c.tempo_or_default(), 120.0);
    let c = ProcessCtx { tempo_bpm: f32::NAN, ..c };
    assert_eq!(c.tempo_or_default(), 120.0);
    let c = ProcessCtx { tempo_bpm: -5.0, ..c };
    assert_eq!(c.tempo_or_default(), 120.0);
    let c = ProcessCtx { tempo_bpm: 93.0, ..c };
    assert_eq!(c.tempo_or_default(), 93.0);
}

#[test]
fn db_to_gain_basics() {
    assert!((db_to_gain(0.0) - 1.0).abs() < 1e-6);
    assert!((db_to_gain(-6.0206) - 0.5).abs() < 1e-3);
    assert!((db_to_gain(20.0) - 10.0).abs() < 1e-4);
}

#[test]
fn lfo_quarter_note_period_at_120bpm() {
    // rate 2/6 → índice 2 da tabela {1/16, 1/8, 1/4, 1/2, 1, 2, 4} compassos = 1/4 de compasso = 1 semínima.
    // A 120 BPM e 48 kHz: 0,5 s = 24000 amostras por ciclo.
    let mut lfo = Lfo::default();
    lfo.prepare(48000.0);
    let ctx = ctx48();
    let knobs = [2.0 / 6.0, 0.0]; // seno
    let n = 64;
    let mut prev = lfo.next_block(&ctx, &knobs, n);
    let mut crossings = Vec::new();
    for b in 1..(48000 * 4 / n) {
        let v = lfo.next_block(&ctx, &knobs, n);
        if prev < 0.0 && v >= 0.0 {
            crossings.push(b * n);
        }
        prev = v;
    }
    assert!(crossings.len() >= 6, "poucos cruzamentos: {crossings:?}");
    for w in crossings.windows(2) {
        let d = (w[1] - w[0]) as i64;
        assert!((d - 24000).abs() <= 64, "período {d} (cruzamentos {crossings:?})");
    }
}

#[test]
fn lfo_follows_host_beat_when_playing() {
    // Tocando: a fase vem de beat_pos. Uma semínima inteira depois, a fase é a mesma.
    let mut lfo = Lfo::default();
    lfo.prepare(48000.0);
    let knobs = [2.0 / 6.0, 0.0];
    let mut c = ProcessCtx { playing: true, beat_pos: 7.25, ..ctx48() };
    let a = lfo.next_block(&c, &knobs, 64);
    c.beat_pos = 8.25;
    let b = lfo.next_block(&c, &knobs, 64);
    assert!((a - b).abs() < 1e-4, "{a} vs {b}");
    assert!((a - 1.0).abs() < 1e-3, "fase 0,25 do seno deveria ser 1, veio {a}");
}

#[test]
fn lfo_output_in_range() {
    let mut lfo = Lfo::default();
    lfo.prepare(48000.0);
    for shape in 0..=20 {
        for rate in [0.0, 0.33, 0.5, 1.0] {
            for tempo in [0.0, 60.0, 120.0, 300.0, f32::NAN] {
                let ctx = ProcessCtx { tempo_bpm: tempo, ..ctx48() };
                lfo.reset();
                let knobs = [rate, shape as f32 / 20.0];
                // 10 s em blocos de 128
                for _ in 0..(480000 / 128) {
                    let v = lfo.next_block(&ctx, &knobs, 128);
                    assert!(v.is_finite() && (-1.0..=1.0).contains(&v), "v={v} shape={shape} rate={rate}");
                }
            }
        }
    }
    // knobs vazios ou estranhos não quebram
    let v = lfo.next_block(&ctx48(), &[], 64);
    assert!((-1.0..=1.0).contains(&v));
    let v = lfo.next_block(&ctx48(), &[f32::NAN, 7.0], 64);
    assert!((-1.0..=1.0).contains(&v));
}

#[test]
fn follower_rises_on_sine_and_falls_on_silence() {
    let sr = 48000.0;
    let mut f = Follower::default();
    f.prepare(sr);
    let knobs = [0.6, 0.4]; // padrões da tabela
    let n = 256;
    let mut l = vec![0.0f32; n];
    let mut r = vec![0.0f32; n];
    let mut t = 0usize;
    let mut v = 0.0;
    // 0,5 s de seno 0 dBFS
    for _ in 0..(24000 / n) {
        for i in 0..n {
            let s = (2.0 * std::f32::consts::PI * 440.0 * (t + i) as f32 / sr).sin();
            l[i] = s;
            r[i] = s;
        }
        t += n;
        v = f.next_block(&l, &r, &knobs);
        assert!((0.0..=1.0).contains(&v));
    }
    assert!(v > 0.7, "depois do seno: {v}");
    // mais 2 s de silêncio
    l.fill(0.0);
    r.fill(0.0);
    for _ in 0..(96000 / n) {
        v = f.next_block(&l, &r, &knobs);
        assert!((0.0..=1.0).contains(&v));
    }
    assert!(v < 0.05, "depois do silêncio: {v}");
}

#[test]
fn smoother_reaches_target_without_overshoot() {
    let mut s = Smoother::new(20.0);
    s.prepare(48000.0);
    s.set_immediate(0.0);
    s.set_target(1.0);
    let mut prev = 0.0;
    for _ in 0..48000 {
        let v = s.next();
        assert!(v >= prev && v <= 1.0, "v={v} prev={prev}");
        prev = v;
    }
    assert_eq!(prev, 1.0);
    // e descendo
    s.set_target(-0.5);
    for _ in 0..48000 {
        let v = s.next();
        assert!(v <= prev && v >= -0.5);
        prev = v;
    }
    assert_eq!(prev, -0.5);
    // alvo NaN é ignorado
    s.set_target(f32::NAN);
    assert_eq!(s.next(), -0.5);
}

#[test]
fn rng_is_deterministic_and_in_range() {
    let mut a = Rng::new(42);
    let mut b = Rng::new(42);
    for _ in 0..10000 {
        let x = a.next_f32();
        assert_eq!(x, b.next_f32());
        assert!((0.0..1.0).contains(&x));
    }
}

#[test]
fn ftz_guard_flushes_denormals() {
    let _g = enable_ftz();
    let tiny = std::hint::black_box(1e-38f32);
    let y = std::hint::black_box(tiny) * std::hint::black_box(1e-3f32);
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    assert_eq!(y, 0.0);
    let _ = y;
    assert_eq!(ftz(1e-30), 0.0);
    assert_eq!(ftz(0.25), 0.25);
}
