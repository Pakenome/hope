//! hope-dsp — o som do hope, em Rust puro (sem nih-plug).
//!
//! listados no plano (util, modsrc, delay, chorus, reverb, granular, resample, vintage)
//! e os declara aqui, sem mudar as assinaturas abaixo.

/// Informações do host para um bloco de áudio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProcessCtx {
    pub sample_rate: f32,
    /// Andamento informado pelo host. Pode ser 0, negativo ou NaN quando o host não informa.
    pub tempo_bpm: f32,
    pub playing: bool,
    /// Posição em semínimas (quarter notes) desde o início da música.
    pub beat_pos: f64,
}

impl ProcessCtx {
    /// Andamento válido para cálculos: 120 BPM quando o host não informa.
    pub fn tempo_or_default(&self) -> f32 {
        if self.tempo_bpm.is_finite() && self.tempo_bpm > 0.0 {
            self.tempo_bpm
        } else {
            120.0
        }
    }
}

/// Estado do CAPTURAR (frente) aplicado a todas as caixas RESAMPLE.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum CaptureState {
    #[default]
    Free,
    Recording,
    Frozen,
}

/// Toda caixa de som implementa isto.
/// `knobs` = valores normalizados 0..1, na ordem da tabela de knobs do `hope-graph`.
pub trait SoundNode: Send {
    /// Pode alocar. Chamado fora da thread de áudio.
    fn prepare(&mut self, sample_rate: f32, max_block: usize);
    /// Limpa o estado interno (buffers, fases). Não aloca.
    fn reset(&mut self);
    /// Processa no lugar (`l`, `r` têm o mesmo tamanho, <= max_block). Não aloca, não trava.
    fn process(&mut self, ctx: &ProcessCtx, knobs: &[f32], l: &mut [f32], r: &mut [f32]);
}
