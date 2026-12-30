//! Entrada de demonstração e WAVs, usados por `render` e pelo `render_presets` do crate `hope`.

use std::path::{Path, PathBuf};

pub const SR: f32 = 48000.0;
pub const INPUT_SECONDS: f32 = 16.0;

// ---------------------------------------------------------------- entrada de teste

fn midi(m: i32) -> f32 {
    440.0 * 2f32.powf((m - 69) as f32 / 12.0)
}

/// Pad de serras (4 notas por acorde, 4 s cada) num passa-baixa ressonante que varre
/// 300 → 3800/400 Hz, mais uma melodia de triângulo começando em 2 s. Mono nos dois lados.
pub fn demo_input() -> (Vec<f32>, Vec<f32>) {
    let n = (INPUT_SECONDS * SR) as usize;
    let chords: [[i32; 4]; 4] = [[57, 60, 64, 67], [53, 57, 60, 64], [55, 59, 62, 67], [52, 55, 59, 64]];
    let mel: [Option<i32>; 16] = [
        Some(76), Some(79), Some(81), Some(79), Some(76), Some(74), Some(72), Some(74),
        Some(76), None, Some(79), Some(83), Some(81), None, Some(79), Some(76),
    ];
    let mut pad = vec![0.0f32; n];
    let mut phases = [0.0f32; 4];
    for (t, out) in pad.iter_mut().enumerate() {
        let s = t as f32 / SR;
        let ci = ((s / 4.0) as usize).min(3);
        let local = s - ci as f32 * 4.0;
        let env = if local < 1.2 { local / 1.2 } else { (1.0 - (local - 1.2) / 2.8).max(0.0) };
        // cada acorde some até zero antes do próximo (sem degrau na emenda)
        let mut v = 0.0;
        for (k, &m) in chords[ci].iter().enumerate() {
            phases[k] = (phases[k] + midi(m) / SR) % 1.0;
            v += 2.0 * phases[k] - 1.0;
        }
        *out = v * 0.05 * env;
    }
    // filtro ressonante (RBJ, Q = 6) varrendo
    let (mut x1, mut x2, mut y1, mut y2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for (t, v) in pad.iter_mut().enumerate() {
        let s = t as f32 / SR;
        let seg = (s / 4.0).floor();
        let from = if seg == 0.0 { 300.0 } else if (seg as i32 - 1) % 2 == 1 { 400.0 } else { 3800.0 };
        let to = if (seg as i32) % 2 == 1 { 400.0 } else { 3800.0 };
        let fc = from + (to - from) * ((s - seg * 4.0) / 4.0);
        let w0 = std::f32::consts::TAU * fc / SR;
        let alpha = w0.sin() / (2.0 * 6.0);
        let cw = w0.cos();
        let a0 = 1.0 + alpha;
        let b0 = (1.0 - cw) / 2.0 / a0;
        let b1 = (1.0 - cw) / a0;
        let a1 = -2.0 * cw / a0;
        let a2 = (1.0 - alpha) / a0;
        let x0 = *v;
        let y0 = b0 * x0 + b1 * x1 + b0 * x2 - a1 * y1 - a2 * y2;
        x2 = x1;
        x1 = x0;
        y2 = y1;
        y1 = y0;
        *v = y0;
    }
    // melodia de triângulo
    for (i, m) in mel.iter().enumerate() {
        let Some(m) = m else { continue };
        let start = ((2.0 + i as f32) * SR) as usize;
        let f = midi(*m);
        for k in 0..(0.95 * SR) as usize {
            let t = start + k;
            if t >= n {
                break;
            }
            let s = k as f32 / SR;
            let env = if s < 0.02 { s / 0.02 * 0.09 } else { 0.09 * (0.001f32 / 0.09).powf((s - 0.02) / 0.88).max(0.0) };
            let p = (f * s) % 1.0;
            let tri = 1.0 - 4.0 * (p - 0.5).abs();
            pad[t] += tri * env;
        }
    }
    // normaliza para pico de −3 dBFS
    let peak = pad.iter().fold(0.0f32, |a, v| a.max(v.abs())).max(1e-6);
    let g = 0.707 / peak;
    let l: Vec<f32> = pad.iter().map(|v| v * g).collect();
    (l.clone(), l)
}

// ---------------------------------------------------------------- arquivos

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("raiz do repositório")
}

pub fn write_wav(path: &Path, l: &[f32], r: &[f32]) {
    let spec = hound::WavSpec { channels: 2, sample_rate: SR as u32, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec).expect("criar WAV");
    for (a, b) in l.iter().zip(r) {
        for v in [a, b] {
            let s = (v.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            w.write_sample(s).unwrap();
        }
    }
    w.finalize().unwrap();
}
