//! Lê o áudio para o portal (spec §5.4): espectro em 48 bandas log, volume e brilho.
//!
//! Roda na thread da tela. `push` só copia para um buffer circular; `frame` faz uma FFT de 1024
//! pontos (janela Hann) com `realfft`. Nada aloca depois de `new`.

use realfft::{num_complex::Complex, RealFftPlanner, RealToComplex};
use std::sync::Arc;

pub const BANDS: usize = 48;
pub const FFT_SIZE: usize = 1024;
const F_LO: f32 = 40.0;
const F_HI: f32 = 12_000.0;
/// Faixa em dB mapeada para 0..1 nas bandas (−72 dB → 0, −6 dB → 1).
const BAND_DB_FLOOR: f32 = -72.0;
const BAND_DB_SPAN: f32 = 66.0;
/// Faixa do volume (RMS) em dB: −60 dB → 0, 0 dB → 1.
const LEVEL_DB_FLOOR: f32 = -60.0;

/// O que o portal desenha num quadro. Tudo 0..1 e já suavizado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisFrame {
    pub bands: [f32; BANDS],
    pub level: f32,
    /// Centroide espectral (0 = grave/escuro, 1 = agudo/brilhante).
    pub brightness: f32,
}

impl Default for VisFrame {
    fn default() -> Self {
        VisFrame { bands: [0.0; BANDS], level: 0.0, brightness: 0.3 }
    }
}

pub struct Analyzer {
    sample_rate: f32,
    ring: Vec<f32>,
    pos: usize,
    fft: Arc<dyn RealToComplex<f32>>,
    input: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    window: Vec<f32>,
    mags: Vec<f32>,
    /// Bandas sem nenhum bin dentro (as graves, mais estreitas que um bin): bin fracionário do centro.
    empty_band_center: [Option<f32>; BANDS],
    raw: [f32; BANDS],
    out: VisFrame,
}

impl Analyzer {
    pub fn new(sample_rate: f32) -> Analyzer {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let input = fft.make_input_vec();
        let spectrum = fft.make_output_vec();
        let scratch = fft.make_scratch_vec();
        let window = (0..FFT_SIZE)
            .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / FFT_SIZE as f32).cos())
            .collect();
        let mut a = Analyzer {
            sample_rate: 48_000.0,
            ring: vec![0.0; FFT_SIZE],
            pos: 0,
            fft,
            input,
            spectrum,
            scratch,
            window,
            mags: vec![0.0; FFT_SIZE / 2 + 1],
            empty_band_center: [None; BANDS],
            raw: [0.0; BANDS],
            out: VisFrame::default(),
        };
        a.set_sample_rate(sample_rate);
        a
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = if sample_rate.is_finite() && sample_rate > 1000.0 { sample_rate } else { 48_000.0 };
        let bin_hz = self.sample_rate / FFT_SIZE as f32;
        for b in 0..BANDS {
            let lo = band_edge(b);
            let hi = band_edge(b + 1);
            let has_bin = (1..=FFT_SIZE / 2).any(|k| {
                let f = k as f32 * bin_hz;
                f >= lo && f < hi
            });
            self.empty_band_center[b] = if has_bin { None } else { Some((lo * hi).sqrt() / bin_hz) };
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Copia amostras mono para o buffer circular. Valores não finitos viram 0.
    pub fn push(&mut self, samples: &[f32]) {
        for &x in samples {
            self.ring[self.pos] = if x.is_finite() { x } else { 0.0 };
            self.pos += 1;
            if self.pos == FFT_SIZE {
                self.pos = 0;
            }
        }
    }

    /// Analisa as últimas 1024 amostras e devolve o quadro suavizado.
    pub fn frame(&mut self) -> VisFrame {
        // Volume: RMS da janela.
        let mut sum = 0.0f32;
        for i in 0..FFT_SIZE {
            let x = self.ring[(self.pos + i) % FFT_SIZE];
            sum += x * x;
            self.input[i] = x * self.window[i];
        }
        let rms = (sum / FFT_SIZE as f32).sqrt();
        let lv = if rms > 1e-7 { ((20.0 * rms.log10() - LEVEL_DB_FLOOR) / -LEVEL_DB_FLOOR).clamp(0.0, 1.0) } else { 0.0 };

        if self.fft.process_with_scratch(&mut self.input, &mut self.spectrum, &mut self.scratch).is_err() {
            return self.out;
        }
        // Hann: um seno de amplitude A dá |X| ≈ A·N/4 no bin do pico.
        let norm = 4.0 / FFT_SIZE as f32;
        for (m, c) in self.mags.iter_mut().zip(self.spectrum.iter()) {
            *m = c.norm() * norm;
        }

        let bin_hz = self.sample_rate / FFT_SIZE as f32;
        self.raw = [0.0; BANDS];
        let last = self.mags.len() - 1;
        for k in 1..last {
            let m = self.mags[k];
            if m <= 1e-9 {
                continue;
            }
            if let Some(b) = band_of(k as f32 * bin_hz) {
                self.raw[b] = self.raw[b].max(m);
            }
            // Pico local: estima a frequência e a altura verdadeiras (interpolação gaussiana),
            // para um seno cair na banda certa mesmo entre dois bins.
            let (ml, mr) = (self.mags[k - 1], self.mags[k + 1]);
            if m > ml && m >= mr {
                let (a, b, c) = (ml.max(1e-12).ln(), m.ln(), mr.max(1e-12).ln());
                let den = a - 2.0 * b + c;
                if den < -1e-9 {
                    let p = (0.5 * (a - c) / den).clamp(-0.5, 0.5);
                    let peak = (b - 0.25 * (a - c) * p).exp();
                    if let Some(bi) = band_of((k as f32 + p) * bin_hz) {
                        self.raw[bi] = self.raw[bi].max(peak);
                    }
                }
            }
        }
        for b in 0..BANDS {
            if let Some(center) = self.empty_band_center[b] {
                let i = (center.floor() as usize).min(last - 1);
                let t = (center - i as f32).clamp(0.0, 1.0);
                self.raw[b] = self.mags[i] * (1.0 - t) + self.mags[i + 1] * t;
            }
        }

        // dB → 0..1, suavização (sobe rápido, desce devagar) e centroide.
        let mut tot = 0.0;
        let mut weighted = 0.0;
        for b in 0..BANDS {
            let m = self.raw[b];
            let v = if m > 1e-9 { ((20.0 * m.log10() - BAND_DB_FLOOR) / BAND_DB_SPAN).clamp(0.0, 1.0) } else { 0.0 };
            let cur = self.out.bands[b];
            let mut nv = cur + (v - cur) * if v > cur { 0.5 } else { 0.25 };
            if nv < 1e-4 {
                nv = 0.0;
            }
            self.out.bands[b] = nv;
            tot += v;
            weighted += v * b as f32;
        }
        let cur = self.out.level;
        let mut nl = cur + (lv - cur) * if lv > cur { 0.35 } else { 0.08 };
        if nl < 1e-4 {
            nl = 0.0;
        }
        self.out.level = nl;
        if tot > 0.5 {
            let c = (weighted / tot / (BANDS - 1) as f32).clamp(0.0, 1.0);
            self.out.brightness += (c - self.out.brightness) * 0.1;
        }
        self.out
    }

    /// O último quadro calculado, sem analisar de novo.
    pub fn last(&self) -> VisFrame {
        self.out
    }
}

/// Borda inferior da banda `b` (b = 48 → 12 kHz), em Hz.
pub fn band_edge(b: usize) -> f32 {
    F_LO * (F_HI / F_LO).powf(b as f32 / BANDS as f32)
}

/// Banda que contém a frequência `f`, se estiver entre 40 Hz e 12 kHz.
pub fn band_of(f: f32) -> Option<usize> {
    if !(f >= F_LO && f < F_HI) {
        return None;
    }
    let b = (BANDS as f32 * (f / F_LO).ln() / (F_HI / F_LO).ln()).floor() as usize;
    Some(b.min(BANDS - 1))
}
