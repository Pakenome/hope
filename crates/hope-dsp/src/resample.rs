//! RESAMPLE — captura o som num buffer circular e, congelado, toca em loop.
//!
//! knobs `[captura, inicio, speed, vintage_on, khz, bits, fita]`:
//! - captura 0..1 → {1, 2, 4, 8} compassos (degraus), pelo `tempo_or_default` no momento de congelar;
//! - inicio 0..1 → deslocamento do ponto de leitura dentro do loop (troca com crossfade de 10 ms);
//! - speed 0..1 → 0,25× a 2× (0,5 = 1×, escala exponencial), como fita: tom e velocidade juntos;
//! - vintage_on > 0,5 → aplica o [`Vintage`] (knobs khz, bits, fita) na saída da caixa, nos três estados.
//!
//! Estados ([`CaptureState`], via [`Resample::set_capture`]):
//! - **Free**: passa o som ao vivo e grava continuamente em segundo plano;
//! - **Recording**: igual, e marca o início da captura na hora;
//! - **Frozen**: para de gravar e toca em loop os últimos N compassos (ou só o que foi gravado
//!   desde a marca, se for menos), com crossfade de 10 ms no ponto do loop. A entrada é ignorada.
//!
//! Entrar e sair do congelado faz crossfade de 20 ms. O buffer comporta 8 compassos a 40 BPM
//! (48 s) na taxa de `prepare`, pré-alocado.

use crate::util::{clean, knob, safety, Smoother};
use crate::vintage::Vintage;
use crate::{CaptureState, ProcessCtx, SoundNode};

pub const CAPTURE_BARS: [f32; 4] = [1.0, 2.0, 4.0, 8.0];
const BUF_SECONDS: f32 = 48.0;
const LOOP_XF_MS: f32 = 10.0;
const OFFSET_XF_MS: f32 = 10.0;
const FREEZE_XF_MS: f32 = 20.0;
const VINTAGE_XF_MS: f32 = 10.0;
const MIN_LOOP_MS: f32 = 50.0;

pub struct Resample {
    sr: f32,
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    cap: usize,
    w: usize,
    written: u64,
    state: CaptureState,
    rec_mark: Option<u64>,
    freeze_pending: bool,
    // loop
    loop_start: usize,
    loop_len: f64,
    loop_xf: f64,
    ph: f64,
    off_cur: f64,
    off_next: f64,
    off_xf: f32,
    off_step: f32,
    off_fading: bool,
    speed: Smoother,
    frz: f32,
    frz_step: f32,
    // vintage
    vint: Vintage,
    vmix: f32,
    vstep: f32,
}

impl Default for Resample {
    fn default() -> Self {
        Resample {
            sr: 48000.0,
            buf_l: Vec::new(),
            buf_r: Vec::new(),
            cap: 0,
            w: 0,
            written: 0,
            state: CaptureState::Free,
            rec_mark: None,
            freeze_pending: false,
            loop_start: 0,
            loop_len: 1.0,
            loop_xf: 1.0,
            ph: 0.0,
            off_cur: 0.0,
            off_next: 0.0,
            off_xf: 0.0,
            off_step: 0.0,
            off_fading: false,
            speed: Smoother::new(20.0),
            frz: 0.0,
            frz_step: 0.0,
            vint: Vintage::default(),
            vmix: 0.0,
            vstep: 0.0,
        }
    }
}

impl Resample {
    /// Chamado pelo motor antes de `process`, com o estado do CAPTURAR.
    pub fn set_capture(&mut self, s: CaptureState) {
        use CaptureState::*;
        let old = self.state;
        if old == s {
            return;
        }
        match s {
            Recording => self.rec_mark = Some(self.written),
            Free => self.rec_mark = None,
            Frozen => self.freeze_pending = true,
        }
        if old == Frozen {
            self.freeze_pending = false;
        }
        self.state = s;
    }

    pub fn capture(&self) -> CaptureState {
        self.state
    }

    /// Tamanho do loop atual em amostras (0 se nunca congelou).
    pub fn loop_len(&self) -> usize {
        self.loop_len as usize
    }

    pub fn speed_ratio(speed: f32) -> f32 {
        let s = speed.clamp(0.0, 1.0);
        if s <= 0.5 {
            0.25 * 4f32.powf(2.0 * s)
        } else {
            2f32.powf(2.0 * (s - 0.5))
        }
    }

    fn freeze_now(&mut self, ctx: &ProcessCtx, captura: f32) {
        let bars = CAPTURE_BARS[((captura * 3.0).round() as usize).min(3)];
        let mut len = (bars * 4.0 * 60.0 / ctx.tempo_or_default() * self.sr) as f64;
        let min_len = (MIN_LOOP_MS * 0.001 * self.sr) as f64;
        if let Some(m) = self.rec_mark {
            let recorded = (self.written - m) as f64;
            len = len.min(recorded.max(min_len));
        }
        // precisa sobrar espaço para o crossfade do loop e para voltar a gravar sem pisar no loop
        let max_len = (self.cap as f64 - self.loop_xf - FREEZE_XF_MS as f64 * 0.002 * self.sr as f64 - 8.0).max(min_len);
        self.loop_len = len.clamp(min_len, max_len).round();
        let back = self.loop_len as usize % self.cap;
        self.loop_start = if self.w >= back { self.w - back } else { self.w + self.cap - back };
        self.ph = 0.0;
        self.off_fading = false;
        self.freeze_pending = false;
    }

    /// Amostra do buffer na posição `x` (relativa ao início do loop, pode ser negativa), interpolada.
    #[inline]
    fn tap(&self, x: f64) -> (f32, f32) {
        let fl = x.floor();
        let f = (x - fl) as f32;
        let cap = self.cap as i64;
        let mut i = (self.loop_start as i64 + fl as i64) % cap;
        if i < 0 {
            i += cap;
        }
        let i = i as usize;
        let j = if i + 1 >= self.cap { 0 } else { i + 1 };
        let (a, b) = (self.buf_l[i], self.buf_l[j]);
        let (c, d) = (self.buf_r[i], self.buf_r[j]);
        (a + (b - a) * f, c + (d - c) * f)
    }

    /// Leitura do loop com o deslocamento `off`, com crossfade no ponto do loop.
    #[inline]
    fn read_loop(&self, off: f64) -> (f32, f32) {
        let len = self.loop_len;
        let mut rel = (self.ph + off) % len;
        if rel < 0.0 {
            rel += len;
        }
        let xs = len - self.loop_xf;
        if rel >= xs {
            let a = ((rel - xs) / self.loop_xf) as f32;
            let (l1, r1) = self.tap(rel);
            let (l2, r2) = self.tap(rel - len);
            (l1 + (l2 - l1) * a, r1 + (r2 - r1) * a)
        } else {
            self.tap(rel)
        }
    }
}

impl SoundNode for Resample {
    fn prepare(&mut self, sample_rate: f32, max_block: usize) {
        self.sr = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48000.0 };
        self.cap = (BUF_SECONDS * self.sr) as usize + (self.sr as usize);
        self.buf_l = vec![0.0; self.cap];
        self.buf_r = vec![0.0; self.cap];
        self.loop_xf = (LOOP_XF_MS * 0.001 * self.sr) as f64;
        self.off_step = 1.0 / (OFFSET_XF_MS * 0.001 * self.sr);
        self.frz_step = 1.0 / (FREEZE_XF_MS * 0.001 * self.sr);
        self.vstep = 1.0 / (VINTAGE_XF_MS * 0.001 * self.sr);
        self.speed.prepare(self.sr);
        self.vint.prepare(self.sr, max_block);
        self.reset();
    }

    fn reset(&mut self) {
        self.buf_l.fill(0.0);
        self.buf_r.fill(0.0);
        self.w = 0;
        self.written = 0;
        self.state = CaptureState::Free;
        self.rec_mark = None;
        self.freeze_pending = false;
        self.loop_len = (MIN_LOOP_MS * 0.001 * self.sr) as f64;
        self.loop_start = 0;
        self.ph = 0.0;
        self.off_fading = false;
        self.frz = 0.0;
        self.vmix = 0.0;
        self.speed.set_immediate(1.0);
        self.vint.reset();
    }

    fn process(&mut self, ctx: &ProcessCtx, knobs: &[f32], l: &mut [f32], r: &mut [f32]) {
        if self.cap == 0 || self.buf_l.len() != self.cap {
            return;
        }
        let n = l.len().min(r.len());
        let captura = knob(knobs, 0, 0.5);
        let inicio = knob(knobs, 1, 0.3) as f64;
        self.speed.set_target(Resample::speed_ratio(knob(knobs, 2, 0.5)));
        let vint_on = knob(knobs, 3, 0.0) > 0.5;
        if knobs.len() >= 7 {
            self.vint.set_params(&knobs[4..7]);
        } else {
            self.vint.set_params(&[]);
        }

        if self.freeze_pending && self.state == CaptureState::Frozen {
            self.freeze_now(ctx, captura);
            self.off_cur = inicio * self.loop_len;
        }
        let frozen = self.state == CaptureState::Frozen;
        let off_target = inicio * self.loop_len;
        let frz_target = if frozen { 1.0 } else { 0.0 };
        let v_target = if vint_on { 1.0 } else { 0.0 };

        for i in 0..n {
            let (xl, xr) = (l[i], r[i]);
            if !frozen {
                self.buf_l[self.w] = clean(xl);
                self.buf_r[self.w] = clean(xr);
                self.w += 1;
                if self.w >= self.cap {
                    self.w = 0;
                }
                self.written += 1;
            }

            // crossfade ao vivo ↔ loop
            if self.frz < frz_target {
                self.frz = (self.frz + self.frz_step).min(1.0);
            } else if self.frz > frz_target {
                self.frz = (self.frz - self.frz_step).max(0.0);
            }

            let (mut ol, mut or) = (xl, xr);
            if self.frz > 0.0 {
                if frozen && !self.off_fading && (off_target - self.off_cur).abs() > 0.5 {
                    self.off_next = off_target;
                    self.off_fading = true;
                    self.off_xf = 0.0;
                }
                let (mut ll, mut lr) = self.read_loop(self.off_cur);
                if self.off_fading {
                    let (nl, nr) = self.read_loop(self.off_next);
                    ll += (nl - ll) * self.off_xf;
                    lr += (nr - lr) * self.off_xf;
                    self.off_xf += self.off_step;
                    if self.off_xf >= 1.0 {
                        self.off_fading = false;
                        self.off_cur = self.off_next;
                    }
                }
                self.ph += self.speed.next() as f64;
                if self.ph >= self.loop_len {
                    self.ph -= self.loop_len;
                }
                if self.frz >= 1.0 {
                    ol = ll;
                    or = lr;
                } else {
                    ol = xl + (ll - xl) * self.frz;
                    or = xr + (lr - xr) * self.frz;
                }
            }

            // vintage na saída da caixa (com crossfade ao ligar/desligar)
            if self.vmix < v_target {
                self.vmix = (self.vmix + self.vstep).min(1.0);
            } else if self.vmix > v_target {
                self.vmix = (self.vmix - self.vstep).max(0.0);
            }
            if self.vmix > 0.0 {
                let (vl, vr) = self.vint.tick(ol, or);
                if self.vmix >= 1.0 {
                    ol = vl;
                    or = vr;
                } else {
                    ol += (vl - ol) * self.vmix;
                    or += (vr - or) * self.vmix;
                }
            } else {
                self.vint.feed(ol, or);
            }

            l[i] = safety(ol);
            r[i] = safety(or);
        }
    }
}
