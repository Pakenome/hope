//! DELAY — eco sincronizado ao andamento, com pingue-pongue leve e tom no feedback.
//!
//! knobs `[tempo, feedback, tom]`:
//! - tempo 0..1 → {1/16, 1/8, 1/8 pontuada, 1/4, 1/4 pontuada, 1/2, 1} compasso (degraus);
//! - feedback 0..1 → 0..0,92 (nunca chega a 1);
//! - tom 0..1 → passa-baixa de 800 Hz a 18 kHz dentro do feedback.
//!
//! Saída = seco + molhado (as caixas são em série; o MIX global faz o seco/molhado final).
//! Trocar o tempo faz um crossfade de 50 ms entre a leitura velha e a nova (sem estalo).

use crate::util::{clean, knob, safety, soft_clip, Smoother};
use crate::{ProcessCtx, SoundNode};

/// Duração de cada opção do knob tempo, em compassos.
pub const DELAY_BARS: [f32; 7] = [1.0 / 16.0, 1.0 / 8.0, 3.0 / 16.0, 1.0 / 4.0, 3.0 / 8.0, 1.0 / 2.0, 1.0];
/// Feedback máximo (knob em 1.0).
pub const MAX_FEEDBACK: f32 = 0.92;
/// Maior atraso: 1 compasso a 40 BPM.
const MAX_SECONDS: f32 = 6.0;
/// Nível do molhado somado ao seco.
const WET: f32 = 0.6;
/// Fração cruzada do feedback (pingue-pongue leve).
const PING: f32 = 0.3;
const XFADE_MS: f32 = 50.0;

pub struct Delay {
    sr: f32,
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    w: usize,
    cur: usize,
    next: usize,
    xf: f32,
    xf_step: f32,
    fading: bool,
    started: bool,
    lp_l: f32,
    lp_r: f32,
    fb: Smoother,
    tone: Smoother,
}

impl Default for Delay {
    fn default() -> Self {
        Delay {
            sr: 48000.0,
            buf_l: Vec::new(),
            buf_r: Vec::new(),
            w: 0,
            cur: 1,
            next: 1,
            xf: 0.0,
            xf_step: 0.0,
            fading: false,
            started: false,
            lp_l: 0.0,
            lp_r: 0.0,
            fb: Smoother::new(30.0),
            tone: Smoother::new(30.0),
        }
    }
}

impl Delay {
    /// Atraso em amostras para o knob de tempo e o andamento dados.
    pub fn delay_samples(tempo_knob: f32, bpm: f32, sr: f32) -> f32 {
        let idx = (tempo_knob.clamp(0.0, 1.0) * 6.0).round() as usize;
        DELAY_BARS[idx.min(6)] * 4.0 * 60.0 / bpm * sr
    }

    #[inline]
    fn read(buf: &[f32], w: usize, d: usize) -> f32 {
        let len = buf.len();
        let i = if w >= d { w - d } else { w + len - d };
        buf[i]
    }
}

impl SoundNode for Delay {
    fn prepare(&mut self, sample_rate: f32, _max_block: usize) {
        self.sr = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48000.0 };
        let len = (MAX_SECONDS * self.sr) as usize + 4;
        self.buf_l = vec![0.0; len];
        self.buf_r = vec![0.0; len];
        self.xf_step = 1.0 / (XFADE_MS * 0.001 * self.sr);
        self.fb.prepare(self.sr);
        self.tone.prepare(self.sr);
        self.reset();
    }

    fn reset(&mut self) {
        self.buf_l.fill(0.0);
        self.buf_r.fill(0.0);
        self.w = 0;
        self.fading = false;
        self.xf = 0.0;
        self.started = false;
        self.lp_l = 0.0;
        self.lp_r = 0.0;
    }

    fn process(&mut self, ctx: &ProcessCtx, knobs: &[f32], l: &mut [f32], r: &mut [f32]) {
        let len = self.buf_l.len();
        if len < 8 {
            return;
        }
        let n = l.len().min(r.len());
        let target = Delay::delay_samples(knob(knobs, 0, 0.5), ctx.tempo_or_default(), self.sr)
            .round()
            .clamp(1.0, (len - 2) as f32) as usize;
        let fb_t = knob(knobs, 1, 0.45) * MAX_FEEDBACK;
        let fc = 800.0 * (18000.0f32 / 800.0).powf(knob(knobs, 2, 0.6));
        let a_t = 1.0 - (-std::f32::consts::TAU * fc.min(0.45 * self.sr) / self.sr).exp();
        if !self.started {
            self.started = true;
            self.cur = target;
            self.fb.set_immediate(fb_t);
            self.tone.set_immediate(a_t);
        }
        self.fb.set_target(fb_t);
        self.tone.set_target(a_t);

        for i in 0..n {
            if !self.fading && target != self.cur {
                self.next = target;
                self.fading = true;
                self.xf = 0.0;
            }
            let mut yl = Delay::read(&self.buf_l, self.w, self.cur);
            let mut yr = Delay::read(&self.buf_r, self.w, self.cur);
            if self.fading {
                let nl = Delay::read(&self.buf_l, self.w, self.next);
                let nr = Delay::read(&self.buf_r, self.w, self.next);
                yl += (nl - yl) * self.xf;
                yr += (nr - yr) * self.xf;
                self.xf += self.xf_step;
                if self.xf >= 1.0 {
                    self.fading = false;
                    self.cur = self.next;
                }
            }
            let fb = self.fb.next();
            let a = self.tone.next();
            // pingue-pongue leve + passa-baixa no laço
            let cl = yl * (1.0 - PING) + yr * PING;
            let cr = yr * (1.0 - PING) + yl * PING;
            self.lp_l = clean(self.lp_l + (cl - self.lp_l) * a);
            self.lp_r = clean(self.lp_r + (cr - self.lp_r) * a);
            let (xl, xr) = (l[i], r[i]);
            // saturação suave no que entra na linha: o laço nunca cresce sem limite
            self.buf_l[self.w] = clean(2.0 * soft_clip(0.5 * (xl + fb * self.lp_l)));
            self.buf_r[self.w] = clean(2.0 * soft_clip(0.5 * (xr + fb * self.lp_r)));
            self.w += 1;
            if self.w >= len {
                self.w = 0;
            }
            l[i] = safety(xl + WET * yl);
            r[i] = safety(xr + WET * yr);
        }
    }
}
