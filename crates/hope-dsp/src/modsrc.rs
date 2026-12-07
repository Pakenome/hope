//! Fontes de modulação: LFO (sincronizado ao andamento) e Segue Volume.
//! Ambas devolvem um valor por bloco; o motor soma esse valor aos knobs.

use crate::util::{knob, Rng};
use crate::ProcessCtx;

/// Período do LFO em compassos (4 semínimas), escolhido pelo knob `veloc.` em degraus.
pub const LFO_BARS: [f64; 7] = [1.0 / 16.0, 1.0 / 8.0, 1.0 / 4.0, 1.0 / 2.0, 1.0, 2.0, 4.0];

/// LFO sincronizado. knobs `[veloc, forma]`:
/// - veloc 0..1 → {1/16, 1/8, 1/4, 1/2, 1, 2, 4} compassos (degraus), pelo `tempo_or_default`;
/// - forma 0..1 → seno → triângulo → quadrada → sample&hold, com transição contínua.
///
/// Com o host tocando, a fase segue `beat_pos` (fica travada na música); parado, corre livre.
#[derive(Clone, Debug)]
pub struct Lfo {
    sample_rate: f32,
    phase: f64,
    held: f32,
    rng: Rng,
}

impl Default for Lfo {
    fn default() -> Self {
        Lfo { sample_rate: 48000.0, phase: 0.0, held: 0.0, rng: Rng::new(0x4C46_4F00) }
    }
}

impl Lfo {
    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48000.0 };
        self.reset();
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.rng = Rng::new(0x4C46_4F00);
        self.held = self.rng.bipolar();
    }

    /// Período em semínimas para o knob de velocidade.
    pub fn period_quarters(rate: f32) -> f64 {
        let idx = (rate.clamp(0.0, 1.0) * 6.0).round() as usize;
        LFO_BARS[idx.min(6)] * 4.0
    }

    /// Valor do LFO para este bloco (em −1..1) e avança `n` amostras.
    pub fn next_block(&mut self, ctx: &ProcessCtx, knobs: &[f32], n: usize) -> f32 {
        let rate = knob(knobs, 0, 0.5);
        let shape = knob(knobs, 1, 0.3);
        let period_q = Self::period_quarters(rate);

        let prev = self.phase;
        if ctx.playing && ctx.beat_pos.is_finite() {
            let p = ctx.beat_pos / period_q;
            self.phase = p - p.floor();
        }
        // virou o ciclo (ou o host pulou para trás): novo valor do sample&hold.
        // A folga de 0,25 ignora pequenas diferenças entre a fase livre e a do host.
        if self.phase + 0.25 < prev {
            self.held = self.rng.bipolar();
        }

        let v = shape_value(self.phase as f32, shape, self.held);

        // avança (modo livre; tocando, o próximo bloco recalcula pela posição do host)
        let tempo = ctx.tempo_or_default() as f64;
        let period_samples = period_q * 60.0 / tempo * self.sample_rate as f64;
        let mut ph = self.phase + n as f64 / period_samples.max(1.0);
        if ph >= 1.0 {
            ph -= ph.floor();
            self.held = self.rng.bipolar();
        }
        self.phase = ph;
        v.clamp(-1.0, 1.0)
    }
}

fn shape_value(p: f32, shape: f32, held: f32) -> f32 {
    let sine = (p * std::f32::consts::TAU).sin();
    let tri = if p < 0.25 {
        4.0 * p
    } else if p < 0.75 {
        2.0 - 4.0 * p
    } else {
        4.0 * p - 4.0
    };
    let square = if p < 0.5 { 1.0 } else { -1.0 };
    let w = [sine, tri, square, held];
    let pos = shape * 3.0;
    let i = (pos.floor() as usize).min(2);
    let t = pos - i as f32;
    w[i] + (w[i + 1] - w[i]) * t
}

/// Segue Volume. knobs `[sensib, suave]`:
/// - sensib 0..1 → piso de −12 dB (pouco sensível) a −72 dB (muito sensível); 0 dBFS dá 1.0;
/// - suave 0..1 → tempo de descida de 20 ms a 1 s (subida 4× mais rápida).
///
/// Devolve 0..1, um valor por bloco.
#[derive(Clone, Debug)]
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
        self.sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48000.0 };
        self.reset();
    }

    pub fn reset(&mut self) {
        self.env = 0.0;
    }

    pub fn next_block(&mut self, input_l: &[f32], input_r: &[f32], knobs: &[f32]) -> f32 {
        let sens = knob(knobs, 0, 0.6);
        let suave = knob(knobs, 1, 0.4);
        let n = input_l.len().min(input_r.len());
        if n == 0 {
            return self.value(sens);
        }
        let mut sum = 0.0f32;
        for i in 0..n {
            let m = 0.5 * (input_l[i] + input_r[i]);
            sum += m * m;
        }
        let mut rms = (sum / n as f32).sqrt();
        if !rms.is_finite() {
            rms = 1.0;
        }
        let rms = rms.min(4.0);
        let release_s = 0.02 * 50f32.powf(suave);
        let attack_s = (release_s * 0.25).max(0.005);
        let tau = if rms > self.env { attack_s } else { release_s };
        let k = (-(n as f32) / (tau * self.sample_rate)).exp();
        self.env = rms + (self.env - rms) * k;
        if self.env < 1e-9 {
            self.env = 0.0;
        }
        self.value(sens)
    }

    fn value(&self, sens: f32) -> f32 {
        // seno de 0 dBFS tem RMS de −3 dB; compensamos para que ele chegue perto de 1.
        let level_db = 20.0 * (self.env.max(1e-6) * std::f32::consts::SQRT_2).log10();
        let floor_db = -12.0 - 60.0 * sens;
        ((level_db - floor_db) / -floor_db).clamp(0.0, 1.0)
    }
}
