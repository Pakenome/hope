//! REVERB — FDN de 8 linhas com difusão na entrada, amortecimento das altas e pré-delay.
//!
//! knobs `[tam, abafar, pre]`:
//! - tam 0..1 → RT60 de 0,3 a 12 s (escala exponencial);
//! - abafar 0..1 → passa-baixa dentro do laço, de 20 kHz a 1,2 kHz (as altas morrem antes);
//! - pre 0..1 → pré-delay de 0 a 200 ms.
//!
//! Saída só molhada (a cauda). O MIX global devolve o seco.
//! Custo: 8 linhas + 6 passa-tudos + 4 modulações lentas por amostra (bem abaixo de 3% de um núcleo).

use crate::util::{clean, fast_sin_turns, knob, safety, Smoother};
use crate::{ProcessCtx, SoundNode};

const N: usize = 8;
const LINE_MS: [f32; N] = [31.7, 37.9, 41.3, 47.9, 53.3, 61.1, 67.7, 73.9];
/// Varredura lenta em 4 linhas (quebra o som metálico da cauda longa).
const MOD_MS: f32 = 0.35;
const MOD_HZ: [f32; 4] = [0.31, 0.43, 0.57, 0.71];
const AP_MS: [[f32; 3]; 2] = [[4.77, 3.59, 12.73], [4.91, 3.31, 12.11]];
const AP_G: f32 = 0.62;
const MAX_PRE_MS: f32 = 200.0;
const IN_GAIN: f32 = 0.45;
/// Ganho de saída no tamanho padrão; compensado por (RT de referência / RT)^0,25.
const OUT_GAIN: f32 = 1.25;
const REF_RT: f32 = 3.9;
/// Padrões de saída (duas linhas de Hadamard, ortogonais: L e R descorrelacionados).
const OUT_L: [f32; N] = [1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0];
const OUT_R: [f32; N] = [1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0];

#[derive(Default)]
struct Line {
    buf: Vec<f32>,
    w: usize,
    len: usize,
}

impl Line {
    fn new(len: usize, extra: usize) -> Self {
        Line { buf: vec![0.0; len + extra + 2], w: 0, len }
    }
    #[inline]
    fn read_int(&self, d: usize) -> f32 {
        let i = if self.w >= d { self.w - d } else { self.w + self.buf.len() - d };
        self.buf[i]
    }
    #[inline]
    fn read_frac(&self, d: f32) -> f32 {
        let di = d as usize;
        let f = d - di as f32;
        let a = self.read_int(di);
        let b = self.read_int(di + 1);
        a + (b - a) * f
    }
    #[inline]
    fn push(&mut self, x: f32) {
        self.buf[self.w] = x;
        self.w += 1;
        if self.w >= self.buf.len() {
            self.w = 0;
        }
    }
}

struct Allpass {
    buf: Vec<f32>,
    i: usize,
}

impl Allpass {
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let d = self.buf[self.i];
        let v = clean(x + AP_G * d);
        let y = d - AP_G * v;
        self.buf[self.i] = v;
        self.i += 1;
        if self.i >= self.buf.len() {
            self.i = 0;
        }
        y
    }
}

pub struct Reverb {
    sr: f32,
    lines: Vec<Line>,
    lp: [f32; N],
    ap: Vec<Allpass>,
    pre_l: Line,
    pre_r: Line,
    pre: Smoother,
    mod_phase: [f32; 4],
    mod_depth: f32,
    started: bool,
}

impl Default for Reverb {
    fn default() -> Self {
        Reverb {
            sr: 48000.0,
            lines: Vec::new(),
            lp: [0.0; N],
            ap: Vec::new(),
            pre_l: Line::default(),
            pre_r: Line::default(),
            pre: Smoother::new(60.0),
            mod_phase: [0.0, 0.25, 0.5, 0.75],
            mod_depth: 0.0,
            started: false,
        }
    }
}

impl Reverb {
    pub fn rt60_seconds(size: f32) -> f32 {
        0.3 * 40f32.powf(size.clamp(0.0, 1.0))
    }
}

impl SoundNode for Reverb {
    fn prepare(&mut self, sample_rate: f32, _max_block: usize) {
        self.sr = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48000.0 };
        let ms = |m: f32| (m * 0.001 * self.sr).round().max(1.0) as usize;
        self.mod_depth = MOD_MS * 0.001 * self.sr;
        let extra = self.mod_depth.ceil() as usize + 2;
        self.lines = LINE_MS.iter().map(|&m| Line::new(ms(m), extra)).collect();
        self.ap = AP_MS.iter().flatten().map(|&m| Allpass { buf: vec![0.0; ms(m)], i: 0 }).collect();
        let pre_len = ms(MAX_PRE_MS) + 4;
        self.pre_l = Line::new(pre_len, 2);
        self.pre_r = Line::new(pre_len, 2);
        self.pre.prepare(self.sr);
        self.reset();
    }

    fn reset(&mut self) {
        for l in self.lines.iter_mut().chain([&mut self.pre_l, &mut self.pre_r]) {
            l.buf.fill(0.0);
            l.w = 0;
        }
        for a in self.ap.iter_mut() {
            a.buf.fill(0.0);
            a.i = 0;
        }
        self.lp = [0.0; N];
        self.mod_phase = [0.0, 0.25, 0.5, 0.75];
        self.started = false;
    }

    fn process(&mut self, _ctx: &ProcessCtx, knobs: &[f32], l: &mut [f32], r: &mut [f32]) {
        if self.lines.len() != N || self.ap.len() != 6 {
            return;
        }
        let n = l.len().min(r.len());
        let rt = Reverb::rt60_seconds(knob(knobs, 0, 0.7));
        let fc = 20000.0 * (1200.0f32 / 20000.0).powf(knob(knobs, 1, 0.4));
        let damp = 1.0 - (-std::f32::consts::TAU * fc.min(0.45 * self.sr) / self.sr).exp();
        let pre_t = (knob(knobs, 2, 0.2) * MAX_PRE_MS * 0.001 * self.sr).max(1.0);
        if !self.started {
            self.started = true;
            self.pre.set_immediate(pre_t);
        }
        self.pre.set_target(pre_t);

        let mut g = [0.0f32; N];
        let mut base = [0.0f32; N];
        for i in 0..N {
            let len = self.lines[i].len as f32;
            g[i] = 10f32.powf(-3.0 * len / (rt * self.sr));
            base[i] = len;
        }
        let mut mod_inc = [0.0f32; 4];
        for k in 0..4 {
            mod_inc[k] = MOD_HZ[k] / self.sr;
        }
        let norm = 1.0 / (N as f32).sqrt();
        let out_gain = OUT_GAIN * (REF_RT / rt).powf(0.25) * norm;

        for s in 0..n {
            // pré-delay
            self.pre_l.push(clean(l[s]));
            self.pre_r.push(clean(r[s]));
            let pd = self.pre.next();
            let mut xl = self.pre_l.read_frac(pd);
            let mut xr = self.pre_r.read_frac(pd);
            // difusão na entrada
            for k in 0..3 {
                xl = self.ap[k].process(xl);
                xr = self.ap[3 + k].process(xr);
            }
            xl *= IN_GAIN;
            xr *= IN_GAIN;

            // lê as linhas (4 com modulação lenta)
            let mut o = [0.0f32; N];
            for i in 0..N {
                o[i] = if i < 4 {
                    let m = 0.5 * (1.0 + fast_sin_turns(self.mod_phase[i]));
                    self.lines[i].read_frac(base[i] - self.mod_depth * m)
                } else {
                    self.lines[i].read_int(self.lines[i].len)
                };
            }
            for k in 0..4 {
                let p = self.mod_phase[k] + mod_inc[k];
                self.mod_phase[k] = if p >= 1.0 { p - 1.0 } else { p };
            }

            // saída
            let (mut ol, mut or) = (0.0f32, 0.0f32);
            for i in 0..N {
                ol += o[i] * OUT_L[i];
                or += o[i] * OUT_R[i];
            }

            // mistura de Hadamard (ortogonal, normalizada)
            let mut h = o;
            let mut step = 1;
            while step < N {
                let mut i = 0;
                while i < N {
                    for j in i..i + step {
                        let (a, b) = (h[j], h[j + step]);
                        h[j] = a + b;
                        h[j + step] = a - b;
                    }
                    i += 2 * step;
                }
                step *= 2;
            }

            for i in 0..N {
                let v = h[i] * norm * g[i];
                self.lp[i] = clean(self.lp[i] + (v - self.lp[i]) * damp);
                let inj = if i % 2 == 0 { xl } else { xr };
                let inj = if i & 2 == 0 { inj } else { -inj };
                self.lines[i].push(clean(safety(self.lp[i] + inj)));
            }

            l[s] = safety(ol * out_gain);
            r[s] = safety(or * out_gain);
        }
    }
}
