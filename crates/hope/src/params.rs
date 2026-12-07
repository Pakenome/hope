//! Parâmetros que o FL vê (IDs estáveis: o FL guarda a automação por ID) e o patch salvo no projeto.

use hope_graph::{presets, Patch};
use hope_ui::Global;
use nih_plug::params::persist::PersistentField;
use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, RwLock};

/// IDs na ordem em que aparecem no host. Mudar um deles quebra a automação de projetos salvos.
pub const PARAM_IDS: [&str; 16] = [
    "x", "y", "mix", "volume", "pan", "stereo", "capture", "vintage", "macro1", "macro2", "macro3", "macro4",
    "macro5", "macro6", "macro7", "macro8",
];

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capture {
    #[name = "Livre"]
    Free,
    #[name = "Gravando"]
    Recording,
    #[name = "Congelado"]
    Frozen,
}

impl Capture {
    pub fn to_dsp(self) -> hope_dsp::CaptureState {
        match self {
            Capture::Free => hope_dsp::CaptureState::Free,
            Capture::Recording => hope_dsp::CaptureState::Recording,
            Capture::Frozen => hope_dsp::CaptureState::Frozen,
        }
    }
}

/// O patch do projeto. Vai para o estado do host como o JSON do `Patch`; um estado corrompido ou
/// de uma versão estranha vira a Neblina (`from_json_or_default`) em vez de quebrar o projeto.
pub struct PatchState {
    pub patch: Arc<RwLock<Patch>>,
    /// Sobe a cada vez que o host carrega um estado, para a tela atualizar o "valor de fábrica".
    pub generation: AtomicU32,
}

impl Default for PatchState {
    fn default() -> Self {
        PatchState { patch: Arc::new(RwLock::new(presets::neblina())), generation: AtomicU32::new(0) }
    }
}

impl PatchState {
    pub fn get(&self) -> Patch {
        self.patch.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl<'a> PersistentField<'a, String> for PatchState {
    fn set(&self, json: String) {
        let p = Patch::from_json_or_default(&json);
        *self.patch.write().unwrap_or_else(|e| e.into_inner()) = p;
        self.generation.fetch_add(1, Ordering::Release);
    }

    fn map<F, R>(&self, f: F) -> R
    where
        F: Fn(&String) -> R,
    {
        let json = self.patch.read().unwrap_or_else(|e| e.into_inner()).to_json();
        f(&json)
    }
}

const SMOOTH_MS: f32 = 20.0;

#[derive(Params)]
pub struct HopeParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<EguiState>,

    #[persist = "patch"]
    pub patch: PatchState,

    #[id = "x"]
    pub x: FloatParam,
    #[id = "y"]
    pub y: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "volume"]
    pub volume: FloatParam,
    #[id = "pan"]
    pub pan: FloatParam,
    #[id = "stereo"]
    pub stereo: FloatParam,
    #[id = "capture"]
    pub capture: EnumParam<Capture>,
    #[id = "vintage"]
    pub vintage: BoolParam,
    #[id = "macro1"]
    pub macro1: FloatParam,
    #[id = "macro2"]
    pub macro2: FloatParam,
    #[id = "macro3"]
    pub macro3: FloatParam,
    #[id = "macro4"]
    pub macro4: FloatParam,
    #[id = "macro5"]
    pub macro5: FloatParam,
    #[id = "macro6"]
    pub macro6: FloatParam,
    #[id = "macro7"]
    pub macro7: FloatParam,
    #[id = "macro8"]
    pub macro8: FloatParam,
}

fn unit_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_value_to_string(formatters::v2s_f32_rounded(2))
}

fn macro_param(i: usize) -> FloatParam {
    unit_param(&format!("Macro {i}"), 0.0)
}

impl Default for HopeParams {
    fn default() -> Self {
        HopeParams {
            editor_state: EguiState::from_size(360, 510),
            patch: PatchState::default(),
            x: unit_param("X", 0.5),
            y: unit_param("Y", 0.5),
            mix: FloatParam::new("Mix", 0.72, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage())
                .with_smoother(SmoothingStyle::Linear(SMOOTH_MS)),
            volume: FloatParam::new("Volume", 0.0, FloatRange::Linear { min: -24.0, max: 12.0 })
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1))
                .with_smoother(SmoothingStyle::Linear(SMOOTH_MS)),
            pan: FloatParam::new("Pan", 0.0, FloatRange::Linear { min: -1.0, max: 1.0 })
                .with_value_to_string(formatters::v2s_f32_panning())
                .with_string_to_value(formatters::s2v_f32_panning())
                .with_smoother(SmoothingStyle::Linear(SMOOTH_MS)),
            stereo: FloatParam::new("Stereo", 1.2, FloatRange::Linear { min: 0.0, max: 2.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage())
                .with_smoother(SmoothingStyle::Linear(SMOOTH_MS)),
            capture: EnumParam::new("Capturar", Capture::Free),
            vintage: BoolParam::new("Vintage", false),
            macro1: macro_param(1),
            macro2: macro_param(2),
            macro3: macro_param(3),
            macro4: macro_param(4),
            macro5: macro_param(5),
            macro6: macro_param(6),
            macro7: macro_param(7),
            macro8: macro_param(8),
        }
    }
}

impl HopeParams {
    pub fn macro_param(&self, i: usize) -> &FloatParam {
        match i {
            0 => &self.macro1,
            1 => &self.macro2,
            2 => &self.macro3,
            3 => &self.macro4,
            4 => &self.macro5,
            5 => &self.macro6,
            6 => &self.macro7,
            _ => &self.macro8,
        }
    }

    /// Valor normalizado (sem a modulação do host) de um controle global.
    pub fn global(&self, g: Global) -> f32 {
        match g {
            Global::X => self.x.unmodulated_normalized_value(),
            Global::Y => self.y.unmodulated_normalized_value(),
            Global::Mix => self.mix.unmodulated_normalized_value(),
            Global::Volume => self.volume.unmodulated_normalized_value(),
            Global::Pan => self.pan.unmodulated_normalized_value(),
            Global::Stereo => self.stereo.unmodulated_normalized_value(),
            Global::Capture => self.capture.unmodulated_normalized_value(),
            Global::Vintage => self.vintage.unmodulated_normalized_value(),
            Global::Macro(i) => self.macro_param(i as usize).unmodulated_normalized_value(),
        }
    }
}

/// Aplica `f` ao parâmetro do host que corresponde a um controle global.
macro_rules! with_global_param {
    ($params:expr, $g:expr, |$p:ident| $body:expr) => {
        match $g {
            hope_ui::Global::X => { let $p = &$params.x; $body }
            hope_ui::Global::Y => { let $p = &$params.y; $body }
            hope_ui::Global::Mix => { let $p = &$params.mix; $body }
            hope_ui::Global::Volume => { let $p = &$params.volume; $body }
            hope_ui::Global::Pan => { let $p = &$params.pan; $body }
            hope_ui::Global::Stereo => { let $p = &$params.stereo; $body }
            hope_ui::Global::Capture => { let $p = &$params.capture; $body }
            hope_ui::Global::Vintage => { let $p = &$params.vintage; $body }
            hope_ui::Global::Macro(i) => { let $p = $params.macro_param(i as usize); $body }
        }
    };
}
pub(crate) use with_global_param;
