//! Peças pequenas usadas por todas as caixas: suavizador, limitadores, RNG, flush-to-zero.

/// Saturação suave tipo tanh, |y| <= 1. Exatamente 1 a partir de |x| = 3. NaN vira 0.
#[inline]
pub fn soft_clip(x: f32) -> f32 {
    if x.is_nan() {
        return 0.0;
    }
    let x = x.clamp(-3.0, 3.0);
    let x2 = x * x;
    // o arredondamento de f32 pode passar de 1.0 por um ulp perto de |x| = 3: limita o resultado
    (x * (27.0 + x2) / (27.0 + 9.0 * x2)).clamp(-1.0, 1.0)
}

/// Proteção de saída das caixas: linear até |x| = 2 e depois satura suavemente até 3,9.
/// Garante |y| < 4 e troca NaN/inf por 0. Transparente para sinais normais.
#[inline]
pub fn safety(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let a = x.abs();
    if a <= 2.0 {
        x
    } else {
        (2.0 + 1.9 * soft_clip((a - 2.0) / 1.9)).copysign(x)
    }
}

/// Zera valores minúsculos (evita denormais em laços de realimentação mesmo sem FTZ no processador).
#[inline]
pub fn ftz(x: f32) -> f32 {
    if x.abs() < 1e-15 {
        0.0
    } else {
        x
    }
}

/// Como [`ftz`], mas também troca NaN/inf por 0. Para escrever em buffers de realimentação.
#[inline]
pub fn clean(x: f32) -> f32 {
    if x.is_finite() && x.abs() >= 1e-15 {
        x
    } else {
        0.0
    }
}

#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// Lê o knob `i` (0..1). Ausente ou NaN → `default`. Fora da faixa → limitado.
#[inline]
pub fn knob(knobs: &[f32], i: usize, default: f32) -> f32 {
    match knobs.get(i) {
        Some(v) if v.is_finite() => v.clamp(0.0, 1.0),
        _ => default,
    }
}

/// Seno rápido de uma fase em voltas (1.0 = 2π). Erro máximo ~1e-3. Para LFOs internos.
#[inline]
pub fn fast_sin_turns(p: f32) -> f32 {
    // leva para [-0.5, 0.5) voltas
    let p = p - (p + 0.5).floor();
    let x = p * std::f32::consts::TAU; // [-π, π)
    const B: f32 = 4.0 / std::f32::consts::PI;
    const C: f32 = -4.0 / (std::f32::consts::PI * std::f32::consts::PI);
    let y = B * x + C * x * x.abs();
    0.225 * (y * y.abs() - y) + y
}

/// Interpolação cúbica de Hermite (4 pontos, x entre `x1` e `x2`).
#[inline]
pub fn hermite(x0: f32, x1: f32, x2: f32, x3: f32, t: f32) -> f32 {
    let c1 = 0.5 * (x2 - x0);
    let c2 = x0 - 2.5 * x1 + 2.0 * x2 - 0.5 * x3;
    let c3 = 0.5 * (x3 - x0) + 1.5 * (x1 - x2);
    ((c3 * t + c2) * t + c1) * t + x1
}

/// Suavizador de um polo. Nunca passa do alvo; encosta exatamente no alvo quando chega perto.
/// Estado interno em f64 para não "travar" a um passo do alvo por falta de precisão.
#[derive(Clone, Debug)]
pub struct Smoother {
    time_ms: f32,
    coef: f64,
    current: f64,
    target: f64,
}

impl Smoother {
    /// `time_ms` = constante de tempo (63% do caminho).
    pub fn new(time_ms: f32) -> Self {
        let mut s = Smoother { time_ms: time_ms.max(0.0), coef: 0.0, current: 0.0, target: 0.0 };
        s.prepare(48000.0);
        s
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        let n = self.time_ms as f64 * 0.001 * sample_rate.max(1.0) as f64;
        self.coef = if n > 0.0 { (-1.0 / n).exp() } else { 0.0 };
    }

    pub fn set_target(&mut self, t: f32) {
        if t.is_finite() {
            self.target = t as f64;
        }
    }

    /// Pula direto para `v` (sem suavizar).
    pub fn set_immediate(&mut self, v: f32) {
        if v.is_finite() {
            self.current = v as f64;
            self.target = v as f64;
        }
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        let d = self.current - self.target;
        if d.abs() < 1e-7 {
            self.current = self.target;
        } else {
            self.current = self.target + d * self.coef;
        }
        self.current as f32
    }

    /// Avança `n` amostras de uma vez (para parâmetros lidos uma vez por bloco).
    pub fn skip(&mut self, n: usize) -> f32 {
        let d = self.current - self.target;
        let nd = d * self.coef.powi(n.min(i32::MAX as usize) as i32);
        self.current = if nd.abs() < 1e-7 { self.target } else { self.target + nd };
        self.current as f32
    }

    pub fn current(&self) -> f32 {
        self.current as f32
    }
    pub fn target(&self) -> f32 {
        self.target as f32
    }
    pub fn is_smoothing(&self) -> bool {
        self.current != self.target
    }
}

/// RNG pequeno e determinístico (xorshift64*). Sem alocação, sem estado global.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub const fn new(seed: u64) -> Self {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15 | 1)
    }
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }
    /// Uniforme em [0, 1).
    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
    /// Uniforme em [-1, 1).
    #[inline]
    pub fn bipolar(&mut self) -> f32 {
        self.next_f32() * 2.0 - 1.0
    }
}

/// Enquanto viver, liga flush-to-zero / denormals-are-zero no processador (x86_64 e aarch64).
/// Ao sair de escopo, devolve o estado anterior.
pub struct FtzGuard {
    #[allow(dead_code)]
    old: u64,
}

#[cfg(target_arch = "x86_64")]
pub fn enable_ftz() -> FtzGuard {
    #[allow(deprecated)]
    unsafe {
        use std::arch::x86_64::{_mm_getcsr, _mm_setcsr};
        let old = _mm_getcsr();
        _mm_setcsr(old | 0x8040); // FTZ (bit 15) + DAZ (bit 6)
        FtzGuard { old: old as u64 }
    }
}

#[cfg(target_arch = "aarch64")]
pub fn enable_ftz() -> FtzGuard {
    unsafe {
        let old: u64;
        std::arch::asm!("mrs {}, fpcr", out(reg) old, options(nomem, nostack));
        std::arch::asm!("msr fpcr, {}", in(reg) old | (1 << 24), options(nomem, nostack));
        FtzGuard { old }
    }
}

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
pub fn enable_ftz() -> FtzGuard {
    FtzGuard { old: 0 }
}

impl Drop for FtzGuard {
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        #[allow(deprecated)]
        unsafe {
            std::arch::x86_64::_mm_setcsr(self.old as u32);
        }
        #[cfg(target_arch = "aarch64")]
        unsafe {
            std::arch::asm!("msr fpcr, {}", in(reg) self.old, options(nomem, nostack));
        }
    }
}
