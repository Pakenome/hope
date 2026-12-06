//! O patch: caixas, cabos de som, cabos de modulação e ligações a X/Y/macros.

use crate::kind::ModuleKind;
use serde::{Deserialize, Serialize};

pub const MAX_MODULES: usize = 14;
pub const PATCH_VERSION: u32 = 1;
/// Largura da área de caixas, em unidades do protótipo.
pub const AREA_WIDTH: f32 = 300.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, PartialOrd, Ord)]
pub struct ModuleId(pub u32);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Module {
    pub id: ModuleId,
    pub kind: ModuleKind,
    /// Canto superior esquerdo, em unidades do protótipo.
    pub pos: (f32, f32),
    /// Valores base 0..1, um por knob de `kind.knobs()`.
    pub values: Vec<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cable {
    pub from: ModuleId,
    pub to: ModuleId,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModCable {
    pub src: ModuleId,
    pub dst: ModuleId,
    pub knob: u8,
    /// -1..1. Padrão 0.5.
    pub amount: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum LinkSource {
    X,
    Y,
    /// 0..8
    Macro(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub source: LinkSource,
    pub dst: ModuleId,
    pub knob: u8,
    pub min: f32,
    pub max: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub name: String,
    pub version: u32,
    pub modules: Vec<Module>,
    pub cables: Vec<Cable>,
    pub mods: Vec<ModCable>,
    pub links: Vec<Link>,
    /// Posição da bolinha do X/Y, 0..1 em cada eixo (y cresce para baixo, como na tela).
    pub xy: (f32, f32),
    pub vintage: bool,
    pub(crate) next_id: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatchError {
    TooManyModules,
    WouldLoop,
    NotRemovable,
    NoSuchModule,
    IncompatiblePorts,
    Duplicate,
    /// JSON inválido ou versão desconhecida.
    BadData,
}

impl Patch {
    pub fn module(&self, id: ModuleId) -> Option<&Module> {
        self.modules.iter().find(|m| m.id == id)
    }
    pub fn add_module(&mut self, _kind: ModuleKind, _pos: (f32, f32)) -> Result<ModuleId, PatchError> {
        todo!("Tarefa 7")
    }
    pub fn remove_module(&mut self, _id: ModuleId) -> Result<(), PatchError> {
        todo!("Tarefa 7")
    }
    pub fn connect(&mut self, _from: ModuleId, _to: ModuleId) -> Result<(), PatchError> {
        todo!("Tarefa 7")
    }
    pub fn disconnect(&mut self, _index: usize) {
        todo!("Tarefa 7")
    }
    pub fn connect_mod(&mut self, _src: ModuleId, _dst: ModuleId, _knob: u8) -> Result<(), PatchError> {
        todo!("Tarefa 7")
    }
    pub fn disconnect_mod(&mut self, _index: usize) {
        todo!("Tarefa 7")
    }
    /// Substitui um link existente no mesmo knob.
    pub fn link(&mut self, _source: LinkSource, _dst: ModuleId, _knob: u8) {
        todo!("Tarefa 7")
    }
    pub fn unlink(&mut self, _dst: ModuleId, _knob: u8) {
        todo!("Tarefa 7")
    }
    /// clamp 0..1
    pub fn set_value(&mut self, _id: ModuleId, _knob: u8, _v: f32) {
        todo!("Tarefa 7")
    }
    pub fn to_json(&self) -> String {
        todo!("Tarefa 7")
    }
    pub fn from_json(_s: &str) -> Result<Patch, PatchError> {
        todo!("Tarefa 7")
    }
    /// JSON corrompido ou versão desconhecida → `presets::neblina()`.
    pub fn from_json_or_default(_s: &str) -> Patch {
        todo!("Tarefa 7")
    }
}
