//! VINTAGE — fita (wow/flutter) → redução de taxa (sample-and-hold) → redução de bits.
//!
//! knobs `[khz, bits, fita]`:
//! - khz 0..1 → taxa de 44,1 kHz a 4 kHz (escala exponencial), por sample-and-hold, sem filtro (aliasing de propósito);
//! - bits 0..1 → 16 a 4 bits (quantização no meio do degrau: o silêncio continua silêncio);
//! - fita 0..1 → oscilação de 0 a ±30 cents (80% wow lento a 0,55 Hz, 20% flutter a 6,3 Hz).
//!
//! A fita usa uma linha de atraso fixa de 6 ms (latência constante, para nada pular quando o knob muda).
//! A saída é limitada a −1..1 pelo quantizador (como um conversor digital).

use crate::util::{clean, fast_sin_turns, knob, safety};
use crate::{ProcessCtx, SoundNode};

const BASE_MS: f32 = 6.0;
const WOW_HZ: f32 = 0.55;
const FLUTTER_HZ: f32 = 6.3;
const MAX_CENTS: f32 = 30.0;

pub struct Vintage {
    sr: f32,
    dl: Vec<f32>,
    dr: Vec<f32>,
    mask: usize,
    w: usize,
    base: f32,
    wow_ph: f32,
    flut_ph: f32,
    sh_acc: f32,
    hold_l: f32,
    hold_r: f32,
    // parâmetros do bloco
    rate: f32,
    step: f32,
    half: f32,
    depth_wow: f32,
    depth_flut: f32,
}

impl Default for Vintage {
    fn default() -> Self {
        Vintage {
            sr: 48000.0,
            dl: Vec::new(),
            dr: Vec::new(),
            mask: 0,
            w: 0,
            base: 0.0,
            wow_ph: 0.0,
            flut_ph: 0.0,
            sh_acc: 0.0,
            hold_l: 0.0,
            hold_r: 0.0,
            rate: 1.0,
            step: 2.0 / 65536.0,
            half: 32768.0,
            depth_wow: 0.0,
            depth_flut: 0.0,
        }
    }
}

impl Vintage {
    pub fn is_prepared(&self) -> bool {
        !self.dl.is_empty()
    }

    /// Lê `[khz, bits, fita]` (uma vez por bloco).
    pub fn set_params(&mut self, knobs: &[f32]) {
        let khz = knob(knobs, 0, 0.35);
        let bits = 16.0 - 12.0 * knob(knobs, 1, 0.5);
        let cents = knob(knobs, 2, 0.4) * MAX_CENTS;
        let target_rate = 44100.0 * (4000.0f32 / 44100.0).powf(khz);
        self.rate = (target_rate / self.sr).min(1.0);
        let levels = 2f32.powf(bits);
        self.step = 2.0 / levels;
        self.half = (levels * 0.5).floor().max(1.0);
        // atraso senoidal D·sin(2πft) → desvio de tom máximo 2πfD
        let dev = |c: f32| 2f32.powf(c / 1200.0) - 1.0;
        self.depth_wow = dev(cents * 0.8) / (std::f32::consts::TAU * WOW_HZ) * self.sr;
        self.depth_flut = dev(cents * 0.2) / (std::f32::consts::TAU * FLUTTER_HZ) * self.sr;
    }

    #[inline]
    fn read(buf: &[f32], mask: usize, w: usize, d: f32) -> f32 {
        let di = d as usize;
        let f = d - di as f32;
        let a = buf[w.wrapping_sub(di) & mask];
        let b = buf[w.wrapping_sub(di + 1) & mask];
        a + (b - a) * f
    }

    #[inline]
    fn quantize(&self, x: f32) -> f32 {
        // `+ 0.0` transforma −0.0 em 0.0 (um nível só para o zero)
        (x / self.step).round().clamp(-self.half, self.half - 1.0) * self.step + 0.0
    }

    /// Só alimenta a linha da fita (mantém o estado "quente" enquanto o vintage está desligado).
    #[inline]
    pub fn feed(&mut self, l: f32, r: f32) {
        if self.dl.is_empty() {
            return;
        }
        self.dl[self.w] = clean(l);
        self.dr[self.w] = clean(r);
        self.w = (self.w + 1) & self.mask;
    }

    /// Processa uma amostra estéreo.
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        if self.dl.is_empty() {
            return (l, r);
        }
        self.dl[self.w] = clean(l);
        self.dr[self.w] = clean(r);
        let m = self.depth_wow * fast_sin_turns(self.wow_ph) + self.depth_flut * fast_sin_turns(self.flut_ph);
        let d = (self.base + m).max(1.0);
        let yl = Vintage::read(&self.dl, self.mask, self.w, d);
        let yr = Vintage::read(&self.dr, self.mask, self.w, d);
        self.w = (self.w + 1) & self.mask;
        self.wow_ph += WOW_HZ / self.sr;
        if self.wow_ph >= 1.0 {
            self.wow_ph -= 1.0;
        }
        self.flut_ph += FLUTTER_HZ / self.sr;
        if self.flut_ph >= 1.0 {
            self.flut_ph -= 1.0;
        }
        self.sh_acc += self.rate;
        if self.sh_acc >= 1.0 {
            self.sh_acc -= 1.0;
            self.hold_l = yl;
            self.hold_r = yr;
        }
        (self.quantize(self.hold_l), self.quantize(self.hold_r))
    }
}

impl SoundNode for Vintage {
    fn prepare(&mut self, sample_rate: f32, _max_block: usize) {
        self.sr = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48000.0 };
        self.base = (BASE_MS * 0.001 * self.sr).round();
        let len = ((BASE_MS * 2.0 + 4.0) * 0.001 * self.sr) as usize + 4;
        let len = len.next_power_of_two();
        self.dl = vec![0.0; len];
        self.dr = vec![0.0; len];
        self.mask = len - 1;
        self.set_params(&[]);
        self.reset();
    }

    fn reset(&mut self) {
        self.dl.fill(0.0);
        self.dr.fill(0.0);
        self.w = 0;
        self.wow_ph = 0.0;
        self.flut_ph = 0.25;
        self.sh_acc = 0.0;
        self.hold_l = 0.0;
        self.hold_r = 0.0;
    }

    fn process(&mut self, _ctx: &ProcessCtx, knobs: &[f32], l: &mut [f32], r: &mut [f32]) {
        if self.dl.is_empty() {
            return;
        }
        self.set_params(knobs);
        let n = l.len().min(r.len());
        for i in 0..n {
            let (a, b) = self.tick(l[i], r[i]);
            l[i] = safety(a);
            r[i] = safety(b);
        }
    }
}
