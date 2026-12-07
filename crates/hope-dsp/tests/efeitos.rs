//! Tarefas 2–4: Delay, Chorus, Reverb e Granular.

mod common;
use common::*;
use hope_dsp::*;

// ---------------------------------------------------------------- Delay

#[test]
fn delay_torture() {
    torture::<Delay>()
}

#[test]
fn delay_echo_arrives_on_time() {
    // 120 BPM, tempo = 1/4 de compasso (knob 0,5 → índice 3): eco em 0,5 s = 24000 amostras
    let sr = 48000.0;
    let mut d = Delay::default();
    d.prepare(sr, 256);
    let mut x = vec![0.0f32; 30000];
    x[0] = 1.0;
    let (l, r) = render(&mut d, &ctx(sr, 120.0), &[0.5, 0.45, 0.6], &x, &x, 256);
    for y in [&l, &r] {
        let (imax, _) = y[100..].iter().enumerate().fold((0, 0.0f32), |a, (i, v)| if v.abs() > a.1 { (i, v.abs()) } else { a });
        let imax = imax + 100;
        assert!((imax as i64 - 24000).abs() <= 2, "pico em {imax}");
    }
    // o seco passa inteiro (mix interno = molhado somado ao seco)
    assert!((l[0] - 1.0).abs() < 1e-6);
}

#[test]
fn delay_max_feedback_decays() {
    let sr = 48000.0;
    let mut d = Delay::default();
    d.prepare(sr, 256);
    let n = 30 * 48000;
    let mut x = vec![0.0f32; n];
    x[0] = 1.0;
    // feedback no máximo e tom no mais aberto (pior caso)
    let (l, _) = render(&mut d, &ctx(sr, 120.0), &[0.5, 1.0, 1.0], &x, &x, 256);
    let first = rms(&l[48000..96000]);
    let last = rms(&l[n - 48000..]);
    assert!(last < first, "último segundo {last} >= segundo 1 {first}");
    assert!(l.iter().all(|v| v.is_finite() && v.abs() < 4.0));
}

#[test]
fn delay_silence_tail_has_no_denormals() {
    let sr = 48000.0;
    for fb in [1.0f32, 0.3] {
        let mut d = Delay::default();
        d.prepare(sr, 256);
        let n = 60 * 48000;
        let mut x = vec![0.0f32; n];
        x[0] = 1.0;
        let (l, r) = render(&mut d, &ctx(sr, 120.0), &[0.5, fb, 0.6], &x, &x, 256);
        for y in [&l, &r] {
            let last = *y.last().unwrap();
            assert!(last == 0.0 || last.abs() > 1e-30, "fb={fb}: última amostra {last:e}");
            // nenhuma amostra na faixa dos denormais
            assert!(y.iter().all(|v| *v == 0.0 || v.abs() > 1e-30), "fb={fb}: amostra minúscula na cauda");
        }
        if fb < 0.5 {
            // com pouco feedback, a cauda chega a zero de verdade
            assert!(l[n - 48000..].iter().all(|v| *v == 0.0), "a cauda não zerou");
        }
    }
}

#[test]
fn delay_tempo_change_does_not_click() {
    // trocar o knob de tempo no meio de um seno: sem saltos maiores que os do próprio seno + eco
    let sr = 48000.0;
    let mut d = Delay::default();
    d.prepare(sr, 256);
    let x = sine(220.0, sr, 4 * 48000, 0.5);
    let mut l = x.clone();
    let mut r = x.clone();
    let mut t = 0;
    while t < l.len() {
        let k = if (t / 24000) % 2 == 0 { 0.2 } else { 0.9 };
        d.process(&ctx(sr, 120.0), &[k, 0.45, 0.6], &mut l[t..t + 256], &mut r[t..t + 256]);
        t += 256;
    }
    let max_jump = l.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(max_jump < 0.2, "salto {max_jump}");
}

// ---------------------------------------------------------------- Chorus

#[test]
fn chorus_torture() {
    torture::<Chorus>()
}

#[test]
fn chorus_depth_zero_is_transparent() {
    // depth = 0 e 1 voz: a saída é a entrada atrasada (erro < 1e-3)
    let sr = 48000.0;
    for sr in [sr, 44100.0] {
        let mut c = Chorus::default();
        c.prepare(sr, 256);
        let xl = noise(48000, 7);
        let xr = noise(48000, 8);
        let (l, r) = render(&mut c, &ctx(sr, 120.0), &[0.3, 0.0, 0.0], &xl, &xr, 256);
        let mut best = (usize::MAX, f32::MAX);
        for lag in 0..4000 {
            let err = (lag..48000)
                .step_by(7)
                .map(|t| (l[t] - xl[t - lag]).abs().max((r[t] - xr[t - lag]).abs()))
                .fold(0.0, f32::max);
            if err < best.1 {
                best = (lag, err);
            }
        }
        assert!(best.1 < 1e-3, "sr={sr}: melhor atraso {} com erro {}", best.0, best.1);
    }
}

#[test]
fn chorus_voices_spread_stereo() {
    // entrada mono, várias vozes: L e R ficam diferentes
    let sr = 48000.0;
    let mut c = Chorus::default();
    c.prepare(sr, 256);
    let x = noise(48000, 3);
    let (l, r) = render(&mut c, &ctx(sr, 120.0), &[0.5, 0.8, 1.0], &x, &x, 256);
    let diff: Vec<f32> = l.iter().zip(&r).map(|(a, b)| a - b).collect();
    assert!(rms(&diff[24000..]) > 0.05 * rms(&l[24000..]), "sem espalhamento estéreo");
    // nível parecido com a entrada (nem some, nem explode)
    let g = rms(&l[24000..]) / rms(&x[24000..]);
    assert!(g > 0.4 && g < 1.6, "ganho {g}");
}

// ---------------------------------------------------------------- Reverb

#[test]
fn reverb_torture() {
    torture::<Reverb>()
}

/// Resposta ao impulso (L) do reverb, com os knobs dados.
fn reverb_ir(knobs: &[f32], seconds: f32) -> (Vec<f32>, Vec<f32>) {
    let sr = 48000.0;
    let mut v = Reverb::default();
    v.prepare(sr, 256);
    let n = (seconds * sr) as usize;
    let mut x = vec![0.0f32; n];
    x[0] = 1.0;
    render(&mut v, &ctx(sr, 120.0), knobs, &x, &x, 256)
}

/// RT60 estimado por T30 (de −5 a −35 dB na curva de Schroeder) × 2.
fn rt60(ir: &[f32], sr: f32) -> f32 {
    let mut edc = vec![0.0f64; ir.len()];
    let mut acc = 0.0f64;
    for i in (0..ir.len()).rev() {
        acc += (ir[i] as f64).powi(2);
        edc[i] = acc;
    }
    let e0 = edc[0];
    let t = |db: f64| edc.iter().position(|e| 10.0 * (e / e0).log10() <= db).unwrap_or(ir.len()) as f32 / sr;
    2.0 * (t(-35.0) - t(-5.0))
}

#[test]
fn reverb_rt60_tracks_size() {
    let sr = 48000.0;
    let (s0, _) = reverb_ir(&[0.0, 0.4, 0.0], 4.0);
    let (s5, _) = reverb_ir(&[0.5, 0.4, 0.0], 12.0);
    let (s1, _) = reverb_ir(&[1.0, 0.4, 0.0], 30.0);
    let (r0, r5, r1) = (rt60(&s0, sr), rt60(&s5, sr), rt60(&s1, sr));
    eprintln!("RT60: tam 0 → {r0:.2} s, tam 0,5 → {r5:.2} s, tam 1 → {r1:.2} s");
    assert!(r0 < r5 && r5 < r1, "RT60 não cresce com o tamanho: {r0} {r5} {r1}");
    assert!(r0 < 1.0, "tam 0 longo demais: {r0}");
    assert!((6.0..=18.0).contains(&r1), "tam 1: RT60 {r1} fora de 6..18 s");
}

#[test]
fn reverb_predelay() {
    // pre = 1.0 (200 ms): nada acima de −60 dB antes de 190 ms
    let (l, r) = reverb_ir(&[0.7, 0.4, 1.0], 1.0);
    let cut = (0.190 * 48000.0) as usize;
    let early = l[..cut].iter().chain(&r[..cut]).fold(0.0f32, |a, v| a.max(v.abs()));
    assert!(early < 1e-3, "energia antes de 190 ms: {early}");
    assert!(rms(&l[cut..]) > 1e-3, "nada depois do pré-delay");
}

#[test]
fn reverb_is_stereo_and_level_sane() {
    let sr = 48000.0;
    let mut v = Reverb::default();
    v.prepare(sr, 256);
    let x = noise(4 * 48000, 11);
    let (l, r) = render(&mut v, &ctx(sr, 120.0), &[0.7, 0.4, 0.2], &x, &x, 256);
    let diff: Vec<f32> = l.iter().zip(&r).map(|(a, b)| a - b).collect();
    assert!(rms(&diff[96000..]) > 0.2 * rms(&l[96000..]), "reverb quase mono");
    let g = rms(&l[96000..]) / rms(&x[96000..]);
    eprintln!("ganho do reverb (ruído, padrões): {g:.2}");
    assert!(g > 0.3 && g < 2.0, "ganho {g}");
}

// ---------------------------------------------------------------- Granular

#[test]
fn granular_torture() {
    torture::<Granular>()
}

fn peak_freq(y: &[f32], sr: f32, lo: f32, hi: f32) -> f32 {
    let mut best = (0.0, 0.0);
    let mut f = lo;
    while f <= hi {
        let m = goertzel(y, f, sr);
        if m > best.1 {
            best = (f, m);
        }
        f += 2.0;
    }
    best.0
}

#[test]
fn granular_pitch_up_octave() {
    let sr = 48000.0;
    let mut g = Granular::default();
    g.prepare(sr, 256);
    let x = sine(440.0, sr, 3 * 48000, 0.8);
    let (l, r) = render(&mut g, &ctx(sr, 120.0), &[0.4, 0.6, 1.0, 0.0], &x, &x, 256);
    for y in [&l, &r] {
        let f = peak_freq(&y[48000..], sr, 300.0, 1400.0);
        assert!((860.0..=900.0).contains(&f), "pico em {f} Hz");
    }
}

#[test]
fn granular_unison_and_octave_down() {
    let sr = 48000.0;
    // grãos longos (tam 0,8) para que a modulação de amplitude dos grãos não domine o espectro
    for (pitch, lo, hi) in [(0.5, 430.0, 450.0), (0.0, 208.0, 232.0)] {
        let mut g = Granular::default();
        g.prepare(sr, 256);
        let x = sine(440.0, sr, 3 * 48000, 0.8);
        let (l, _) = render(&mut g, &ctx(sr, 120.0), &[0.8, 0.6, pitch, 0.0], &x, &x, 256);
        let f = peak_freq(&l[48000..], sr, 150.0, 1400.0);
        assert!((lo..=hi).contains(&f), "pitch {pitch}: pico em {f} Hz");
    }
}

#[test]
fn granular_never_exceeds_64_grains() {
    let sr = 48000.0;
    let mut g = Granular::default();
    g.prepare(sr, 512);
    let x = noise(512, 5);
    let mut max_seen = 0;
    for (i, knobs) in [[1.0, 1.0, 0.5, 0.0], [1.0, 1.0, 1.0, 1.0], [1.0, 1.0, 0.0, 1.0]].iter().enumerate() {
        for _ in 0..(10 * 48000 / 512) {
            let (mut l, mut r) = (x.clone(), x.clone());
            g.process(&ctx(sr, 120.0), knobs, &mut l, &mut r);
            let n = g.active_grains();
            assert!(n <= 64, "knobs {i}: {n} grãos");
            max_seen = max_seen.max(n);
        }
    }
    assert!(max_seen >= 10, "densidade máxima deveria sobrepor vários grãos (viu {max_seen})");
}

#[test]
fn granular_level_is_sane() {
    let sr = 48000.0;
    for knobs in [[0.4f32, 0.6, 0.5, 0.3], [1.0, 1.0, 0.5, 0.0], [1.0, 1.0, 0.52, 0.02], [0.0, 0.0, 0.5, 0.0], [0.7, 0.8, 0.8, 0.5]] {
        let mut g = Granular::default();
        g.prepare(sr, 256);
        let x = noise(4 * 48000, 9);
        let (l, _) = render(&mut g, &ctx(sr, 120.0), &knobs, &x, &x, 256);
        let gain = rms(&l[48000..]) / rms(&x[48000..]);
        eprintln!("granular {knobs:?}: ganho {gain:.2}");
        assert!(gain < 2.0, "{knobs:?}: ganho {gain}");
    }
}
