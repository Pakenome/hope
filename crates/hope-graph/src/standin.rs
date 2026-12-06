//! Peças de DSP provisórias, usadas enquanto o `hope-dsp` não tem as de verdade.
//! Só `nodes.rs` usa este arquivo. Quando o Som entregar, troque lá e apague isto.

use hope_dsp::{CaptureState, ProcessCtx, SoundNode};

/// Caixa que não mexe no som (stand-in de Granular, Chorus, Delay e Reverb).
#[derive(Default)]
pub struct Passthrough;

impl SoundNode for Passthrough {
    fn prepare(&mut self, _sample_rate: f32, _max_block: usize) {}
    fn reset(&mut self) {}
    fn process(&mut self, _ctx: &ProcessCtx, _knobs: &[f32], _l: &mut [f32], _r: &mut [f32]) {}
}

/// Resample mínimo: em Free/Recording passa o som e grava num anel de 4 s; em Frozen toca em loop
/// os últimos `captura` compassos (limitados a 4 s). Sem vintage, sem início/speed, sem crossfade.
#[derive(Default)]
pub struct Resample {
    ring_l: Vec<f32>,
    ring_r: Vec<f32>,
    write: usize,
    state: CaptureState,
    frozen: bool,
    loop_start: usize,
    loop_len: usize,
    read: usize,
}

impl Resample {
    pub fn set_capture(&mut self, s: CaptureState) {
        self.state = s;
    }
}

impl SoundNode for Resample {
    fn prepare(&mut self, sample_rate: f32, _max_block: usize) {
        let n = (sample_rate.max(1.0) * 4.0) as usize;
        self.ring_l = vec![0.0; n];
        self.ring_r = vec![0.0; n];
        self.reset();
    }
    fn reset(&mut self) {
        self.ring_l.fill(0.0);
        self.ring_r.fill(0.0);
        self.write = 0;
        self.frozen = false;
        self.read = 0;
    }
    fn process(&mut self, ctx: &ProcessCtx, knobs: &[f32], l: &mut [f32], r: &mut [f32]) {
        let len = self.ring_l.len();
        if len == 0 {
            return;
        }
        let want_frozen = self.state == CaptureState::Frozen;
        if want_frozen && !self.frozen {
            let bars = [1.0f32, 2.0, 4.0, 8.0][((knobs.first().copied().unwrap_or(0.5) * 3.0).round() as usize).min(3)];
            let secs = bars * 4.0 * 60.0 / ctx.tempo_or_default();
            self.loop_len = ((secs * ctx.sample_rate) as usize).clamp(1, len);
            self.loop_start = (self.write + len - self.loop_len) % len;
            self.read = 0;
        }
        self.frozen = want_frozen;
        for i in 0..l.len().min(r.len()) {
            if self.frozen {
                let k = (self.loop_start + self.read) % len;
                l[i] = self.ring_l[k];
                r[i] = self.ring_r[k];
                self.read = (self.read + 1) % self.loop_len;
            } else {
                self.ring_l[self.write] = l[i];
                self.ring_r[self.write] = r[i];
                self.write = (self.write + 1) % len;
            }
        }
    }
}

/// LFO mínimo com a API do `hope_dsp::Lfo`: um valor -1..1 por bloco.
/// veloc. 0..1 → {4, 2, 1, 1/2, 1/4, 1/8, 1/16} compassos; forma → seno, triângulo, quadrada, S&H.
pub struct Lfo {
    sample_rate: f32,
    phase: f64,
    held: f32,
    rng: u32,
}

impl Default for Lfo {
    fn default() -> Self {
        Lfo { sample_rate: 48000.0, phase: 0.0, held: 0.0, rng: 0x1234_5678 }
    }
}

impl Lfo {
    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
    }
    pub fn reset(&mut self) {
        self.phase = 0.0;
    }
    pub fn next_block(&mut self, ctx: &ProcessCtx, knobs: &[f32], n: usize) -> f32 {
        const BARS: [f64; 7] = [4.0, 2.0, 1.0, 0.5, 0.25, 0.125, 0.0625];
        let rate = knobs.first().copied().unwrap_or(0.5).clamp(0.0, 1.0);
        let shape = knobs.get(1).copied().unwrap_or(0.0).clamp(0.0, 1.0);
        let bars = BARS[(rate * 6.0).round() as usize];
        let period = bars * 4.0 * 60.0 / ctx.tempo_or_default() as f64 * self.sample_rate as f64;
        let p = self.phase as f32;
        let v = match (shape * 3.0).round() as u32 {
            0 => (p * std::f32::consts::TAU).sin(),
            1 => 1.0 - 4.0 * (p - 0.5).abs(),
            2 => {
                if p < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            _ => self.held,
        };
        self.phase += n as f64 / period;
        if self.phase >= 1.0 {
            self.phase = self.phase.fract();
            self.rng ^= self.rng << 13;
            self.rng ^= self.rng >> 17;
            self.rng ^= self.rng << 5;
            self.held = (self.rng as f32 / u32::MAX as f32) * 2.0 - 1.0;
        }
        v.clamp(-1.0, 1.0)
    }
}

/// Segue-volume mínimo com a API do `hope_dsp::Follower`: um valor 0..1 por bloco.
pub struct Follower {
    sample_rate: f32,
    env: f32,
}

impl Default for Follower {
    fn default() -> Self {
        Follower { sample_rate: 48000.0, env: 0.0 }
    }
}

impl Follower {
    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
    }
    pub fn reset(&mut self) {
        self.env = 0.0;
    }
    pub fn next_block(&mut self, input_l: &[f32], input_r: &[f32], knobs: &[f32]) -> f32 {
        let sens = knobs.first().copied().unwrap_or(0.6).clamp(0.0, 1.0);
        let smooth = knobs.get(1).copied().unwrap_or(0.4).clamp(0.0, 1.0);
        let coef = |ms: f32| (-1.0 / (ms * 0.001 * self.sample_rate)).exp();
        let (att, rel) = (coef(5.0), coef(30.0 + 970.0 * smooth));
        for (a, b) in input_l.iter().zip(input_r) {
            let x = a.abs().max(b.abs());
            let x = if x.is_finite() { x.min(4.0) } else { 0.0 };
            let c = if x > self.env { att } else { rel };
            self.env = x + c * (self.env - x);
        }
        if self.env < 1e-12 {
            self.env = 0.0;
        }
        (self.env * (0.5 + 2.5 * sens)).clamp(0.0, 1.0)
    }
}

/// Limitador suave provisório (tanh). NaN vira 0. |y| <= 1.
pub fn soft_clip(x: f32) -> f32 {
    if x.is_nan() {
        0.0
    } else {
        x.tanh()
    }
}
