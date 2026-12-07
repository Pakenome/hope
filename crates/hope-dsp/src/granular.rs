//! GRANULAR — grãos com janela Hann lidos de um buffer circular de 2 s da própria entrada.
//!
//! knobs `[tam, dens, pitch, spray]`:
//! - tam 0..1 → grãos de 10 a 500 ms (escala exponencial);
//! - dens 0..1 → 1 a 40 grãos por segundo (escala exponencial);
//! - pitch 0..1 → −12 a +12 semitons (0,5 = sem mudança);
//! - spray 0..1 → aleatoriedade da posição (até 1 s para trás), do tempo entre grãos e do panorama.
//!
//! Saída só molhada (os grãos). No máximo 64 grãos, pré-alocados. RNG próprio com seed fixa.

use crate::util::{clean, knob, safety, Rng};
use crate::{ProcessCtx, SoundNode};

pub const MAX_GRAINS: usize = 64;
const BUF_SECONDS: f32 = 2.0;
const MAX_SPRAY_SECONDS: f32 = 1.0;
const WIN_LEN: usize = 2048;
/// Ganho para que grãos sobrepostos tenham nível parecido com a entrada.
const OUT_GAIN: f32 = 1.4;
const SEED: u64 = 0x6772_616E;

#[derive(Clone, Copy, Default)]
struct Grain {
    active: bool,
    pos: f64,
    inc: f64,
    age: f32,
    age_inc: f32,
    gl: f32,
    gr: f32,
}

pub struct Granular {
    sr: f32,
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    w: usize,
    grains: Vec<Grain>,
    active: usize,
    rng: Rng,
    countdown: f32,
    window: Vec<f32>,
    norm: f32,
    started: bool,
}

impl Default for Granular {
    fn default() -> Self {
        Granular {
            sr: 48000.0,
            buf_l: Vec::new(),
            buf_r: Vec::new(),
            w: 0,
            grains: Vec::new(),
            active: 0,
            rng: Rng::new(SEED),
            countdown: 0.0,
            window: Vec::new(),
            norm: 1.0,
            started: false,
        }
    }
}

impl Granular {
    /// Quantos grãos estão tocando agora (para testes e para a tela).
    pub fn active_grains(&self) -> usize {
        self.active
    }

    pub fn grain_seconds(tam: f32) -> f32 {
        0.01 * 50f32.powf(tam.clamp(0.0, 1.0))
    }
    pub fn grains_per_second(dens: f32) -> f32 {
        40f32.powf(dens.clamp(0.0, 1.0))
    }
    pub fn pitch_ratio(pitch: f32) -> f32 {
        2f32.powf((pitch.clamp(0.0, 1.0) * 24.0 - 12.0) / 12.0)
    }

    fn spawn(&mut self, len: f32, ratio: f32, spray: f32) {
        let Some(slot) = self.grains.iter_mut().position(|g| !g.active) else {
            return; // cheio: pula este grão
        };
        let buf_len = self.buf_l.len() as f32;
        let len = len.max(16.0);
        // começa atrás o bastante para nunca alcançar a cabeça de escrita
        let mut back = (ratio - 1.0).max(0.0) * len + 64.0 + spray * self.rng.next_f32() * MAX_SPRAY_SECONDS * self.sr;
        // e não tão atrás que a escrita o alcance
        let limit = buf_len - len * (1.0 - ratio).max(0.0) - 64.0;
        back = back.min(limit).max(2.0);
        let mut pos = self.w as f64 - back as f64;
        if pos < 0.0 {
            pos += buf_len as f64;
        }
        let pan = spray * 0.8 * self.rng.bipolar();
        self.grains[slot] = Grain {
            active: true,
            pos,
            inc: ratio as f64,
            age: 0.0,
            age_inc: WIN_LEN as f32 / len,
            gl: (1.0 - pan).sqrt(),
            gr: (1.0 + pan).sqrt(),
        };
        self.active += 1;
    }
}

impl SoundNode for Granular {
    fn prepare(&mut self, sample_rate: f32, _max_block: usize) {
        self.sr = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48000.0 };
        let len = (BUF_SECONDS * self.sr) as usize + 4;
        self.buf_l = vec![0.0; len];
        self.buf_r = vec![0.0; len];
        self.grains = vec![Grain::default(); MAX_GRAINS];
        self.window = (0..=WIN_LEN)
            .map(|i| {
                let x = i as f32 / WIN_LEN as f32;
                0.5 - 0.5 * (std::f32::consts::TAU * x).cos()
            })
            .collect();
        self.reset();
    }

    fn reset(&mut self) {
        self.buf_l.fill(0.0);
        self.buf_r.fill(0.0);
        self.w = 0;
        for g in self.grains.iter_mut() {
            g.active = false;
        }
        self.active = 0;
        self.rng = Rng::new(SEED);
        self.countdown = 0.0;
        self.started = false;
    }

    fn process(&mut self, _ctx: &ProcessCtx, knobs: &[f32], l: &mut [f32], r: &mut [f32]) {
        if self.buf_l.is_empty() || self.grains.len() != MAX_GRAINS {
            return;
        }
        let n = l.len().min(r.len());
        if n == 0 {
            return;
        }
        let size_s = Granular::grain_seconds(knob(knobs, 0, 0.4));
        let dens = Granular::grains_per_second(knob(knobs, 1, 0.6));
        let ratio = Granular::pitch_ratio(knob(knobs, 2, 0.5));
        let spray = knob(knobs, 3, 0.3);
        let len = size_s * self.sr;
        let interval = self.sr / dens;
        // Normalização: grãos em posições/tons diferentes somam em potência (1/√sobreposição);
        // com spray 0 e pitch 0 eles leem a mesma cópia atrasada e somam em amplitude
        // (soma das janelas Hann = 0,5 × sobreposição). Misturamos os dois pela "coerência".
        let overlap = dens * size_s;
        let semis = (knob(knobs, 2, 0.5) * 24.0 - 12.0).abs();
        let coherence = (1.0 - spray * 20.0).max(0.0) * (1.0 - semis).max(0.0);
        // um grão sozinho nunca fica mais alto que a fonte (ganho <= 1)
        let g_inc = (OUT_GAIN / overlap.max(1.0).sqrt()).min(1.0);
        let g_coh = 1.0 / (0.5 * overlap).max(1.0);
        let norm_t = g_inc.powf(1.0 - coherence) * g_coh.powf(coherence);
        if !self.started {
            self.started = true;
            self.norm = norm_t;
        }
        let norm0 = self.norm;
        self.norm += (norm_t - self.norm) * (1.0 - (-(n as f32) / (0.05 * self.sr)).exp());
        let norm1 = self.norm;
        let buf_len = self.buf_l.len();
        let buf_len_f = buf_len as f64;

        for i in 0..n {
            self.buf_l[self.w] = clean(l[i]);
            self.buf_r[self.w] = clean(r[i]);

            self.countdown -= 1.0;
            if self.countdown <= 0.0 {
                self.spawn(len, ratio, spray);
                let jitter = 1.0 + spray * 0.9 * self.rng.bipolar();
                self.countdown += (interval * jitter).max(1.0);
            }

            let (mut ol, mut or) = (0.0f32, 0.0f32);
            if self.active > 0 {
                for g in self.grains.iter_mut() {
                    if !g.active {
                        continue;
                    }
                    let wi = g.age as usize;
                    let wf = g.age - wi as f32;
                    let win = self.window[wi] + (self.window[wi + 1] - self.window[wi]) * wf;
                    let pi = g.pos as usize;
                    let pf = (g.pos - pi as f64) as f32;
                    let pj = if pi + 1 >= buf_len { 0 } else { pi + 1 };
                    let sl = self.buf_l[pi] + (self.buf_l[pj] - self.buf_l[pi]) * pf;
                    let sr = self.buf_r[pi] + (self.buf_r[pj] - self.buf_r[pi]) * pf;
                    ol += sl * win * g.gl;
                    or += sr * win * g.gr;
                    g.pos += g.inc;
                    if g.pos >= buf_len_f {
                        g.pos -= buf_len_f;
                    }
                    g.age += g.age_inc;
                    if g.age >= WIN_LEN as f32 {
                        g.active = false;
                        self.active -= 1;
                    }
                }
            }

            self.w += 1;
            if self.w >= buf_len {
                self.w = 0;
            }
            let norm = norm0 + (norm1 - norm0) * ((i + 1) as f32 / n as f32);
            l[i] = safety(ol * norm);
            r[i] = safety(or * norm);
        }
    }
}
