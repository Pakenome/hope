//! Tipos de caixa e a tabela de knobs (não mudar a ordem: os projetos salvos dependem dela).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum ModuleKind {
    Input,
    Output,
    Resample,
    Granular,
    Chorus,
    Delay,
    Reverb,
    Lfo,
    Follow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KnobSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub default: f32,
}

const fn k(id: &'static str, label: &'static str, default: f32) -> KnobSpec {
    KnobSpec { id, label, default }
}

const RESAMPLE: &[KnobSpec] = &[
    k("captura", "captura", 0.5),
    k("inicio", "início", 0.3),
    k("speed", "speed", 0.5),
    k("vintage", "vintage", 0.0),
    k("khz", "kHz", 0.35),
    k("bits", "bits", 0.5),
    k("fita", "fita", 0.4),
];
const GRANULAR: &[KnobSpec] = &[k("tam", "tam", 0.4), k("dens", "dens", 0.6), k("pitch", "pitch", 0.5), k("spray", "spray", 0.3)];
const CHORUS: &[KnobSpec] = &[k("rate", "rate", 0.3), k("depth", "depth", 0.6), k("vozes", "vozes", 0.5)];
const DELAY: &[KnobSpec] = &[k("tempo", "tempo", 0.5), k("feedback", "feedb.", 0.45), k("tom", "tom", 0.6)];
const REVERB: &[KnobSpec] = &[k("tam", "tam", 0.7), k("abafar", "abafar", 0.4), k("pre", "pré", 0.2)];
const LFO: &[KnobSpec] = &[k("veloc", "veloc.", 0.5), k("forma", "forma", 0.3)];
const FOLLOW: &[KnobSpec] = &[k("sensib", "sensib.", 0.6), k("suave", "suave", 0.4)];

impl ModuleKind {
    pub const ALL: [ModuleKind; 9] = [
        ModuleKind::Input, ModuleKind::Output, ModuleKind::Resample, ModuleKind::Granular, ModuleKind::Chorus,
        ModuleKind::Delay, ModuleKind::Reverb, ModuleKind::Lfo, ModuleKind::Follow,
    ];

    pub fn knobs(self) -> &'static [KnobSpec] {
        match self {
            ModuleKind::Input | ModuleKind::Output => &[],
            ModuleKind::Resample => RESAMPLE,
            ModuleKind::Granular => GRANULAR,
            ModuleKind::Chorus => CHORUS,
            ModuleKind::Delay => DELAY,
            ModuleKind::Reverb => REVERB,
            ModuleKind::Lfo => LFO,
            ModuleKind::Follow => FOLLOW,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ModuleKind::Input => "ENTRADA",
            ModuleKind::Output => "SAÍDA",
            ModuleKind::Resample => "RESAMPLE",
            ModuleKind::Granular => "GRANULAR",
            ModuleKind::Chorus => "CHORUS",
            ModuleKind::Delay => "DELAY",
            ModuleKind::Reverb => "REVERB",
            ModuleKind::Lfo => "LFO",
            ModuleKind::Follow => "SEGUE VOLUME",
        }
    }

    pub fn is_mod_source(self) -> bool {
        matches!(self, ModuleKind::Lfo | ModuleKind::Follow)
    }
    pub fn has_audio_in(self) -> bool {
        !self.is_mod_source() && self != ModuleKind::Input
    }
    pub fn has_audio_out(self) -> bool {
        !self.is_mod_source() && self != ModuleKind::Output
    }
    pub fn removable(self) -> bool {
        !matches!(self, ModuleKind::Input | ModuleKind::Output)
    }

    /// Tamanho em unidades do protótipo (área de largura 300).
    pub fn size(self) -> (f32, f32) {
        match self {
            ModuleKind::Input | ModuleKind::Output => (70.0, 24.0),
            ModuleKind::Resample => (288.0, 84.0),
            ModuleKind::Lfo | ModuleKind::Follow => (140.0, 46.0),
            _ => (140.0, 70.0),
        }
    }
}
