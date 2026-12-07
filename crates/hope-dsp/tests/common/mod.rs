//! Ajudantes compartilhados pelos testes de som.
#![allow(dead_code)]

use hope_dsp::{ProcessCtx, Rng, SoundNode};

pub const MAX_BLOCK: usize = 512;

pub fn ctx(sr: f32, bpm: f32) -> ProcessCtx {
    ProcessCtx { sample_rate: sr, tempo_bpm: bpm, playing: false, beat_pos: 0.0 }
}

#[derive(Clone, Copy, Debug)]
pub enum Input {
    Silence,
    Impulse,
    Noise,
    Sine1k,
}
pub const INPUTS: [Input; 4] = [Input::Silence, Input::Impulse, Input::Noise, Input::Sine1k];

fn fill(kind: Input, t0: usize, sr: f32, rng: &mut Rng, l: &mut [f32], r: &mut [f32]) {
    for i in 0..l.len() {
        let t = t0 + i;
        let (a, b) = match kind {
            Input::Silence => (0.0, 0.0),
            Input::Impulse => {
                let v = if t == 0 { 1.0 } else { 0.0 };
                (v, v)
            }
            Input::Noise => (rng.bipolar(), rng.bipolar()),
            Input::Sine1k => {
                let s = (std::f32::consts::TAU * 1000.0 * t as f32 / sr).sin();
                (s, s)
            }
        };
        l[i] = a;
        r[i] = b;
    }
}

/// Roda `len` amostras de `kind` com blocos aleatórios de 1..=MAX_BLOCK e confere cada amostra.
pub fn run_checked<N: SoundNode>(
    node: &mut N,
    c: &ProcessCtx,
    knobs: &[f32],
    kind: Input,
    len: usize,
    rng: &mut Rng,
    l: &mut [f32],
    r: &mut [f32],
    what: &str,
) {
    let mut t = 0;
    while t < len {
        let n = (1 + (rng.next_u32() as usize % MAX_BLOCK)).min(len - t);
        fill(kind, t, c.sample_rate, rng, &mut l[..n], &mut r[..n]);
        node.process(c, knobs, &mut l[..n], &mut r[..n]);
        for i in 0..n {
            let (a, b) = (l[i], r[i]);
            assert!(
                a.is_finite() && b.is_finite() && a.abs() < 4.0 && b.abs() < 4.0,
                "{what}: amostra ruim ({a}, {b}) em t={} sr={} entrada={kind:?} knobs={knobs:?}",
                t + i,
                c.sample_rate
            );
        }
        t += n;
    }
}

/// Teste de tortura genérico (Tarefas 2–5).
pub fn torture<N: SoundNode + Default>() {
    torture_with(N::default, |_, _| {});
}

/// Como `torture`, com um gancho chamado antes de cada combinação aleatória
/// (o Resample usa para trocar o estado da captura).
pub fn torture_with<N: SoundNode>(make: impl Fn() -> N, mut hook: impl FnMut(&mut N, usize)) {
    let mut l = vec![0.0f32; MAX_BLOCK];
    let mut r = vec![0.0f32; MAX_BLOCK];
    for sr in [48000.0f32, 44100.0] {
        let mut rng = Rng::new(1234);
        let mut node = make();
        node.prepare(sr, MAX_BLOCK);
        // bloco vazio não quebra
        node.process(&ctx(sr, 120.0), &[0.5; 8], &mut [], &mut []);

        // extremos: tudo 0 e tudo 1, cada entrada por 1,5 s, com andamentos estranhos
        for (ki, k) in [[0.0f32; 8], [1.0f32; 8]].iter().enumerate() {
            for (ii, kind) in INPUTS.iter().enumerate() {
                let bpm = [120.0, 0.0, 300.0, f32::NAN][(ki + ii) % 4];
                node.reset();
                run_checked(&mut node, &ctx(sr, bpm), k, *kind, (sr * 1.5) as usize, &mut rng, &mut l, &mut r, "extremo");
            }
        }

        // 1000 combinações aleatórias, sem reset entre elas (testa as transições)
        for c in 0..1000 {
            if c % 250 == 249 {
                node.reset();
            }
            if c % 400 == 399 {
                node.prepare(sr, MAX_BLOCK);
            }
            hook(&mut node, c);
            let mut k = [0.0f32; 8];
            for v in k.iter_mut() {
                *v = rng.next_f32();
            }
            let bpm = 40.0 + rng.next_f32() * 200.0;
            run_checked(&mut node, &ctx(sr, bpm), &k, INPUTS[c % 4], 2048, &mut rng, &mut l, &mut r, "aleatório");
        }
    }
}

/// Processa um sinal inteiro (estéreo) em blocos de `block`, devolvendo a saída.
pub fn render<N: SoundNode>(
    node: &mut N,
    c: &ProcessCtx,
    knobs: &[f32],
    input_l: &[f32],
    input_r: &[f32],
    block: usize,
) -> (Vec<f32>, Vec<f32>) {
    let mut l = input_l.to_vec();
    let mut r = input_r.to_vec();
    let mut t = 0;
    while t < l.len() {
        let n = block.min(l.len() - t);
        node.process(c, knobs, &mut l[t..t + n], &mut r[t..t + n]);
        t += n;
    }
    (l, r)
}

pub fn rms(x: &[f32]) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

pub fn sine(freq: f32, sr: f32, len: usize, amp: f32) -> Vec<f32> {
    (0..len).map(|t| amp * (std::f32::consts::TAU * freq * t as f32 / sr).sin()).collect()
}

pub fn noise(len: usize, seed: u64) -> Vec<f32> {
    let mut rng = Rng::new(seed);
    (0..len).map(|_| rng.bipolar()).collect()
}

/// Magnitude de uma frequência por Goertzel.
pub fn goertzel(x: &[f32], freq: f32, sr: f32) -> f32 {
    let w = std::f64::consts::TAU * freq as f64 / sr as f64;
    let c = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0f64, 0.0f64);
    for &v in x {
        let s0 = v as f64 + c * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    ((s1 * s1 + s2 * s2 - c * s1 * s2).max(0.0)).sqrt() as f32
}
