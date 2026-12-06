//! hope-graph — o patch (caixas, cabos, presets) e o motor que executa o patch.
//!

pub mod engine;
pub mod kind;
pub mod msg;
mod nodes;
pub mod patch;
pub mod presets;
mod standin;

pub use engine::{compile, CompiledPatch, Engine, EngineHandle, CONTROL_BLOCK};
pub use kind::{KnobSpec, ModuleKind};
pub use msg::{EngineMsg, GlobalControls};
pub use patch::{
    Cable, Link, LinkSource, ModCable, Module, ModuleId, Patch, PatchError, AREA_WIDTH, MAX_MACROS, MAX_MODULES,
    PATCH_VERSION,
};
