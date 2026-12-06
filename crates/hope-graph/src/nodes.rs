//! O ÚNICO lugar que liga `ModuleKind` ao DSP. Para trocar os stand-ins pelas peças do `hope-dsp`,
//! mude só este arquivo (os `use standin::...` abaixo) e apague `standin.rs`.
//!
//! Hoje, TODAS as peças são stand-ins (o `hope-dsp` ainda não tinha nenhuma quando isto foi escrito):
//! - Granular, Chorus, Delay, Reverb → `standin::Passthrough`
//! - Resample → `standin::Resample` (loop simples, sem vintage/início/speed)
//! - LFO → `standin::Lfo`, Segue Volume → `standin::Follower`
//! - limitador da saída → `standin::soft_clip`

use crate::kind::ModuleKind;
use crate::standin;
use hope_dsp::{CaptureState, ProcessCtx, SoundNode};

/// Uma caixa de som como o motor a enxerga: um `SoundNode` que pode receber o estado do CAPTURAR.
pub(crate) trait GraphNode: SoundNode {
    fn set_capture(&mut self, _s: CaptureState) {}
}

// Troca: `impl GraphNode for hope_dsp::Granular {}` etc.
impl GraphNode for standin::Passthrough {}

// Troca: `impl GraphNode for hope_dsp::Resample { fn set_capture(&mut self, s) { hope_dsp::Resample::set_capture(self, s) } }`
impl GraphNode for standin::Resample {
    fn set_capture(&mut self, s: CaptureState) {
        standin::Resample::set_capture(self, s)
    }
}

/// Caixa de som de cada tipo. Input/Output/Lfo/Follow nunca viram nó de som (o motor não chama para eles).
pub(crate) fn make_node(kind: ModuleKind) -> Box<dyn GraphNode> {
    match kind {
        ModuleKind::Resample => Box::new(standin::Resample::default()),
        ModuleKind::Granular => Box::new(standin::Passthrough),
        ModuleKind::Chorus => Box::new(standin::Passthrough),
        ModuleKind::Delay => Box::new(standin::Passthrough),
        ModuleKind::Reverb => Box::new(standin::Passthrough),
        ModuleKind::Input | ModuleKind::Output | ModuleKind::Lfo | ModuleKind::Follow => Box::new(standin::Passthrough),
    }
}

type LfoImpl = standin::Lfo; // troca: hope_dsp::Lfo
type FollowerImpl = standin::Follower; // troca: hope_dsp::Follower

/// Fonte de modulação (LFO em -1..1, Segue Volume em 0..1).
pub(crate) enum ModSource {
    Lfo(LfoImpl),
    Follow(FollowerImpl),
}

impl ModSource {
    /// Pode alocar. `None` se `kind` não é fonte de modulação.
    pub(crate) fn new(kind: ModuleKind, sample_rate: f32) -> Option<ModSource> {
        match kind {
            ModuleKind::Lfo => {
                let mut l = LfoImpl::default();
                l.prepare(sample_rate);
                Some(ModSource::Lfo(l))
            }
            ModuleKind::Follow => {
                let mut f = FollowerImpl::default();
                f.prepare(sample_rate);
                Some(ModSource::Follow(f))
            }
            _ => None,
        }
    }

    pub(crate) fn reset(&mut self) {
        match self {
            ModSource::Lfo(l) => l.reset(),
            ModSource::Follow(f) => f.reset(),
        }
    }

    /// `live_l/live_r` = entrada ao vivo do plugin (o Segue Volume lê sempre a entrada ao vivo).
    pub(crate) fn next_block(&mut self, ctx: &ProcessCtx, knobs: &[f32], live_l: &[f32], live_r: &[f32]) -> f32 {
        let v = match self {
            ModSource::Lfo(l) => l.next_block(ctx, knobs, live_l.len()),
            ModSource::Follow(f) => f.next_block(live_l, live_r, knobs),
        };
        if v.is_finite() {
            v.clamp(-1.0, 1.0)
        } else {
            0.0
        }
    }
}

/// Limitador suave da saída. Troca: `hope_dsp::soft_clip`.
/// O clamp final garante |y| <= 1 mesmo com erro de arredondamento em f32 (o `hope_dsp::soft_clip`
/// de 2026-12-06 devolve 1.0000001 perto de |x| = 2.98).
#[inline]
pub(crate) fn soft_clip(x: f32) -> f32 {
    standin::soft_clip(x).clamp(-1.0, 1.0)
}
