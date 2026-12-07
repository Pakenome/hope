//! CHORUS — 1 a 4 vozes moduladas, espalhadas no estéreo.
//!
//! knobs `[rate, depth, vozes]`:
//! - rate 0..1 → 0,05 a 5 Hz (escala exponencial);
//! - depth 0..1 → 0 a 12 ms de varredura do atraso;
//! - vozes 0..1 → 1, 2, 3 ou 4 vozes.
//!
//! Saída só molhada (as vozes): com depth 0 e 1 voz é a entrada atrasada, sem cor.
//! Com 2+ vozes, elas desafinam entre si e formam o coro. Cada lado (L/R) de uma voz
//! tem a modulação defasada de 90°, e as vozes são panoramizadas em potência constante.

use crate::util::{clean, fast_sin_turns, hermite, knob, safety};
use crate::{ProcessCtx, SoundNode};

const VOICES: usize = 4;
const BASE_MS: [f32; VOICES] = [14.0, 19.3, 11.1, 23.7];
const RATE_MUL: [f32; VOICES] = [1.0, 1.17, 0.83, 1.31];
const PHASE0: [f32; VOICES] = [0.0, 0.37, 0.61, 0.13];
const MAX_DEPTH_MS: f32 = 12.0;
/// Panorama de cada voz para cada quantidade de vozes ativas.
const PANS: [[f32; VOICES]; VOICES] = [
    [0.0, 0.0, 0.0, 0.0],
    [-0.6, 0.6, 0.0, 0.0],
    [0.0, -0.7, 0.7, 0.0],
    [-0.3, -0.8, 0.8, 0.3],
];

pub struct Chorus {
    sr: f32,
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    mask: usize,
    w: usize,
    base: [f32; VOICES],
    phase: [f32; VOICES],
    /// estado suavizado por voz: (liga, pan)
    on: [f32; VOICES],
    pan: [f32; VOICES],
    depth: f32,
    started: bool,
}

impl Default for Chorus {
    fn default() -> Self {
        Chorus {
            sr: 48000.0,
            buf_l: Vec::new(),
            buf_r: Vec::new(),
            mask: 0,
            w: 0,
            base: [0.0; VOICES],
            phase: PHASE0,
            on: [0.0; VOICES],
            pan: [0.0; VOICES],
            depth: 0.0,
            started: false,
        }
    }
}

impl Chorus {
    #[inline]
    fn read(buf: &[f32], mask: usize, w: usize, d: f32) -> f32 {
        let di = d as usize; // d >= 1
        let f = d - di as f32;
        let i = w.wrapping_sub(di);
        let x0 = buf[i.wrapping_sub(2) & mask];
        let x1 = buf[i.wrapping_sub(1) & mask];
        let x2 = buf[i & mask];
        let x3 = buf[i.wrapping_add(1) & mask];
        hermite(x0, x1, x2, x3, 1.0 - f)
    }

    fn gains(on: &[f32; VOICES], pan: &[f32; VOICES]) -> [(f32, f32); VOICES] {
        let total: f32 = on.iter().sum();
        let norm = 1.0 / total.max(1.0).sqrt();
        let mut g = [(0.0, 0.0); VOICES];
        for v in 0..VOICES {
            let p = pan[v].clamp(-1.0, 1.0);
            g[v] = (on[v] * norm * (1.0 - p).sqrt(), on[v] * norm * (1.0 + p).sqrt());
        }
        g
    }
}

impl SoundNode for Chorus {
    fn prepare(&mut self, sample_rate: f32, _max_block: usize) {
        self.sr = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48000.0 };
        let need = ((BASE_MS[3] + MAX_DEPTH_MS + 5.0) * 0.001 * self.sr) as usize + 8;
        let len = need.next_power_of_two();
        self.buf_l = vec![0.0; len];
        self.buf_r = vec![0.0; len];
        self.mask = len - 1;
        for v in 0..VOICES {
            self.base[v] = (BASE_MS[v] * 0.001 * self.sr).round();
        }
        self.reset();
    }

    fn reset(&mut self) {
        self.buf_l.fill(0.0);
        self.buf_r.fill(0.0);
        self.w = 0;
        self.phase = PHASE0;
        self.started = false;
    }

    fn process(&mut self, _ctx: &ProcessCtx, knobs: &[f32], l: &mut [f32], r: &mut [f32]) {
        if self.buf_l.is_empty() {
            return;
        }
        let n = l.len().min(r.len());
        if n == 0 {
            return;
        }
        let rate_hz = 0.05 * 100f32.powf(knob(knobs, 0, 0.3));
        let depth_t = knob(knobs, 1, 0.6) * MAX_DEPTH_MS * 0.001 * self.sr;
        let nv = 1 + (knob(knobs, 2, 0.5) * 3.0).round() as usize;
        let mut on_t = [0.0f32; VOICES];
        for (v, o) in on_t.iter_mut().enumerate() {
            *o = if v < nv { 1.0 } else { 0.0 };
        }
        let pan_t = PANS[nv - 1];

        if !self.started {
            self.started = true;
            self.on = on_t;
            self.pan = pan_t;
            self.depth = depth_t;
        }

        // suaviza por bloco (constante de ~40 ms) e interpola linearmente dentro do bloco
        let k = 1.0 - (-(n as f32) / (0.04 * self.sr)).exp();
        let g0 = Chorus::gains(&self.on, &self.pan);
        let d0 = self.depth;
        for v in 0..VOICES {
            self.on[v] += (on_t[v] - self.on[v]) * k;
            self.pan[v] += (pan_t[v] - self.pan[v]) * k;
            if (self.on[v] - on_t[v]).abs() < 1e-4 {
                self.on[v] = on_t[v];
            }
        }
        self.depth += (depth_t - self.depth) * k;
        if (self.depth - depth_t).abs() < 1e-3 {
            self.depth = depth_t;
        }
        let g1 = Chorus::gains(&self.on, &self.pan);
        let d1 = self.depth;
        let inv_n = 1.0 / n as f32;

        let mut inc = [0.0f32; VOICES];
        for v in 0..VOICES {
            inc[v] = rate_hz * RATE_MUL[v] / self.sr;
        }

        for i in 0..n {
            let t = (i + 1) as f32 * inv_n;
            self.buf_l[self.w] = clean(l[i]);
            self.buf_r[self.w] = clean(r[i]);
            let depth = d0 + (d1 - d0) * t;
            let (mut ol, mut or) = (0.0f32, 0.0f32);
            for v in 0..VOICES {
                let gl = g0[v].0 + (g1[v].0 - g0[v].0) * t;
                let gr = g0[v].1 + (g1[v].1 - g0[v].1) * t;
                if gl == 0.0 && gr == 0.0 {
                    continue;
                }
                let p = self.phase[v];
                let ml = 0.5 * (1.0 + fast_sin_turns(p));
                let mr = 0.5 * (1.0 + fast_sin_turns(p + 0.25));
                let dl = self.base[v] + depth * ml;
                let dr = self.base[v] + depth * mr;
                ol += gl * Chorus::read(&self.buf_l, self.mask, self.w, dl);
                or += gr * Chorus::read(&self.buf_r, self.mask, self.w, dr);
            }
            for v in 0..VOICES {
                let p = self.phase[v] + inc[v];
                self.phase[v] = if p >= 1.0 { p - 1.0 } else { p };
            }
            self.w = (self.w + 1) & self.mask;
            l[i] = safety(ol);
            r[i] = safety(or);
        }
    }
}
