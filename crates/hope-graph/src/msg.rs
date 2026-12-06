//! Mensagens da tela/host para o motor e os controles globais da frente.

use crate::engine::CompiledPatch;
use crate::patch::ModuleId;
use hope_dsp::CaptureState;

/// Controles da frente (e macros), lidos pelo motor a cada bloco. Tudo normalizado 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlobalControls {
    /// Bolinha do X/Y, eixo horizontal.
    pub x: f32,
    /// Bolinha do X/Y, eixo vertical, **como na tela** (cresce para baixo). O motor usa `1 - y`.
    pub y: f32,
    pub macros: [f32; 8],
    /// Vai para todas as caixas RESAMPLE.
    pub capture: CaptureState,
    /// `vintage_on` efetivo de todas as caixas RESAMPLE.
    pub vintage: bool,
}

impl Default for GlobalControls {
    fn default() -> Self {
        GlobalControls { x: 0.5, y: 0.5, macros: [0.0; 8], capture: CaptureState::Free, vintage: false }
    }
}

/// Tela/host → motor, pela fila sem trava de `EngineHandle::tx`.
pub enum EngineMsg {
    /// Valor base de um knob (sem recompilar).
    SetValue { module: ModuleId, knob: u8, value: f32 },
    /// "Quanto" de um cabo de modulação existente (sem recompilar). Clamp -1..1.
    SetModAmount { src: ModuleId, dst: ModuleId, knob: u8, amount: f32 },
    /// Troca o patch inteiro, com crossfade de 30 ms. O velho volta por `EngineHandle::garbage`.
    Load(Box<CompiledPatch>),
}
