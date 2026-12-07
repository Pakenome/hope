//! O ÚNICO lugar que liga `ModuleKind` ao DSP do `hope-dsp`.

use crate::kind::ModuleKind;
use hope_dsp::{CaptureState, ProcessCtx, SoundNode};

/// Uma caixa de som como o motor a enxerga: um `SoundNode` que pode receber o estado do CAPTURAR.
pub(crate) trait GraphNode: SoundNode {
    fn set_capture(&mut self, _s: CaptureState) {}
}

impl GraphNode for hope_dsp::Granular {}
impl GraphNode for hope_dsp::Chorus {}
impl GraphNode for hope_dsp::Delay {}
impl GraphNode for hope_dsp::Reverb {}

impl GraphNode for hope_dsp::Resample {
    fn set_capture(&mut self, s: CaptureState) {
        hope_dsp::Resample::set_capture(self, s)
    }
}

/// Nó vazio para tipos que nunca viram caixa de som (o motor não os processa).
struct Silent;
impl SoundNode for Silent {
    fn prepare(&mut self, _sr: f32, _max_block: usize) {}
    fn reset(&mut self) {}
    fn process(&mut self, _c: &ProcessCtx, _k: &[f32], _l: &mut [f32], _r: &mut [f32]) {}
}
impl GraphNode for Silent {}

/// Caixa de som de cada tipo. Input/Output/Lfo/Follow nunca viram nó de som (o motor não chama para eles).
pub(crate) fn make_node(kind: ModuleKind) -> Box<dyn GraphNode> {
    match kind {
        ModuleKind::Resample => Box::new(hope_dsp::Resample::default()),
        ModuleKind::Granular => Box::new(hope_dsp::Granular::default()),
        ModuleKind::Chorus => Box::new(hope_dsp::Chorus::default()),
        ModuleKind::Delay => Box::new(hope_dsp::Delay::default()),
        ModuleKind::Reverb => Box::new(hope_dsp::Reverb::default()),
        ModuleKind::Input | ModuleKind::Output | ModuleKind::Lfo | ModuleKind::Follow => Box::new(Silent),
    }
}

type LfoImpl = hope_dsp::Lfo;
type FollowerImpl = hope_dsp::Follower;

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

/// Limitador suave da saída (o clamp é redundante com o `hope_dsp::soft_clip` atual; fica por segurança).
#[inline]
pub(crate) fn soft_clip(x: f32) -> f32 {
    hope_dsp::soft_clip(x).clamp(-1.0, 1.0)
}
