//! hope-graph — o patch (caixas, cabos, presets) e o motor que executa o patch.
//!

pub mod kind;
pub mod patch;

pub use kind::{KnobSpec, ModuleKind};
pub use patch::{Cable, Link, LinkSource, ModCable, Module, ModuleId, Patch, PatchError, AREA_WIDTH, MAX_MODULES, PATCH_VERSION};
