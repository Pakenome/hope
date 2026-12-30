//! Presets de fábrica.
//!
//! Neblina, Vidro Quebrado e Coro Distante são transcritos de `presetNeblina`, `presetVidro` e
//! `presetCoro` em `docs/design/prototipo-hope.html`:
//! - ids na ordem das chamadas `mk(...)` do protótipo (1, 2, 3…);
//! - o RESAMPLE do protótipo tem 6 knobs (sem o knob `vintage`); aqui o `vintage` (índice 3) entra
//!   com o padrão 0 e os knobs seguintes andam uma casa (ver `proto_knob`);
//! - `xy:{x:[id,k], y:[id,k]}` vira `Link { min: 0, max: 1 }`; `px/py` vira `xy`; `vint` vira `vintage`;
//! - cabos de modulação do protótipo não têm "quanto": usam 0.5.

use crate::kind::ModuleKind;
use crate::patch::{Cable, Link, LinkSource, ModCable, ModuleId, Patch, PATCH_VERSION};

use ModuleKind::*;

/// Uma caixa do protótipo: tipo, x, y e os valores do protótipo (`None` = padrões).
type Proto = (ModuleKind, f32, f32, Option<&'static [f32]>);

/// Índice de knob do protótipo → índice da tabela de knobs do `hope-graph`.
fn proto_knob(kind: ModuleKind, i: u8) -> u8 {
    if kind == Resample && i >= 3 {
        i + 1
    } else {
        i
    }
}

/// Valores do protótipo → valores na ordem da tabela de knobs.
fn proto_values(kind: ModuleKind, vals: Option<&[f32]>) -> Vec<f32> {
    let spec = kind.knobs();
    let mut out: Vec<f32> = spec.iter().map(|k| k.default).collect();
    if let Some(vals) = vals {
        for (i, v) in vals.iter().enumerate() {
            out[proto_knob(kind, i as u8) as usize] = *v;
        }
    }
    out
}

struct PresetDef {
    name: &'static str,
    vintage: bool,
    modules: &'static [Proto],
    /// pares de ids (1-based, na ordem de `modules`)
    cables: &'static [(u32, u32)],
    /// (fonte, destino, knob do protótipo)
    mods: &'static [(u32, u32, u8)],
    /// (id, knob do protótipo)
    x: (u32, u8),
    y: (u32, u8),
    xy: (f32, f32),
}

fn build(p: &PresetDef) -> Patch {
    let mut patch = Patch::new(p.name);
    patch.modules.clear();
    patch.next_id = 1;
    for &(kind, x, y, vals) in p.modules {
        patch.push_module(kind, (x, y), Some(proto_values(kind, vals)));
    }
    let kind_of = |id: u32| p.modules[(id - 1) as usize].0;
    patch.cables = p.cables.iter().map(|&(a, b)| Cable { from: ModuleId(a), to: ModuleId(b) }).collect();
    patch.mods = p
        .mods
        .iter()
        .map(|&(s, d, k)| ModCable { src: ModuleId(s), dst: ModuleId(d), knob: proto_knob(kind_of(d), k), amount: 0.5 })
        .collect();
    patch.links = [(LinkSource::X, p.x), (LinkSource::Y, p.y)]
        .iter()
        .map(|&(source, (id, k))| Link { source, dst: ModuleId(id), knob: proto_knob(kind_of(id), k), min: 0.0, max: 1.0 })
        .collect();
    patch.xy = p.xy;
    patch.vintage = p.vintage;
    patch.version = PATCH_VERSION;
    debug_assert_eq!(patch.validate(), Ok(()), "preset {}", p.name);
    patch
}

/// `presetNeblina`: I R G C D V O L F.
pub fn neblina() -> Patch {
    build(&PresetDef {
        name: "NEBLINA",
        vintage: false,
        modules: &[
            (Input, 115.0, 0.0, None),
            (Resample, 6.0, 40.0, None),
            (Granular, 4.0, 150.0, None),
            (Chorus, 156.0, 150.0, None),
            (Delay, 4.0, 245.0, None),
            (Reverb, 156.0, 245.0, None),
            (Output, 115.0, 340.0, None),
            (Lfo, 4.0, 356.0, None),
            (Follow, 156.0, 356.0, None),
        ],
        // [I,R],[R,G],[R,C],[G,D],[D,V],[C,V],[V,O]
        cables: &[(1, 2), (2, 3), (2, 4), (3, 5), (5, 6), (4, 6), (6, 7)],
        // [L,R,1],[F,D,1]
        mods: &[(8, 2, 1), (9, 5, 1)],
        x: (3, 0),
        y: (6, 0),
        xy: (0.5, 0.5),
    })
}

/// `presetVidro`: I R G C D O L.
pub fn vidro_quebrado() -> Patch {
    build(&PresetDef {
        name: "VIDRO QUEBRADO",
        vintage: true,
        modules: &[
            (Input, 115.0, 0.0, None),
            (Resample, 6.0, 40.0, Some(&[0.3, 0.6, 0.7, 0.15, 0.25, 0.6])),
            (Granular, 80.0, 150.0, Some(&[0.15, 0.85, 0.75, 0.6])),
            (Chorus, 4.0, 245.0, Some(&[0.7, 0.8, 0.6])),
            (Delay, 156.0, 245.0, Some(&[0.3, 0.7, 0.8])),
            (Output, 115.0, 340.0, None),
            (Lfo, 80.0, 356.0, Some(&[0.8, 0.9])),
        ],
        // [I,R],[R,G],[G,C],[G,D],[C,O],[D,O]
        cables: &[(1, 2), (2, 3), (3, 4), (3, 5), (4, 6), (5, 6)],
        // [L,G,2]
        mods: &[(7, 3, 2)],
        x: (3, 1),
        y: (5, 1),
        xy: (0.7, 0.35),
    })
}

/// `presetCoro`: I C G V O F.
pub fn coro_distante() -> Patch {
    build(&PresetDef {
        name: "CORO DISTANTE",
        vintage: false,
        modules: &[
            (Input, 115.0, 0.0, None),
            (Chorus, 4.0, 60.0, Some(&[0.2, 0.9, 0.9])),
            (Granular, 156.0, 60.0, Some(&[0.8, 0.3, 0.5, 0.2])),
            (Reverb, 80.0, 170.0, Some(&[0.95, 0.7, 0.5])),
            (Output, 115.0, 280.0, None),
            (Follow, 80.0, 340.0, Some(&[0.8, 0.7])),
        ],
        // [I,C],[I,G],[C,V],[G,V],[V,O]
        cables: &[(1, 2), (1, 3), (2, 4), (3, 4), (4, 5)],
        // [F,C,1]
        mods: &[(6, 2, 1)],
        x: (2, 1),
        y: (4, 1),
        xy: (0.4, 0.65),
    })
}

/// Preset feito para o motor: valores e índices na ordem real da tabela de knobs, com o "quanto" de
/// cada cabo de modulação e a faixa do X e do Y.
struct FactoryDef {
    name: &'static str,
    vintage: bool,
    modules: &'static [(ModuleKind, f32, f32, &'static [f32])],
    /// pares de ids (1-based, na ordem de `modules`)
    cables: &'static [(u32, u32)],
    /// (fonte, destino, knob, quanto)
    mods: &'static [(u32, u32, u8, f32)],
    /// (id, knob, mín, máx)
    x: (u32, u8, f32, f32),
    y: (u32, u8, f32, f32),
    xy: (f32, f32),
}

fn factory(p: &FactoryDef) -> Patch {
    let mut patch = Patch::new(p.name);
    patch.modules.clear();
    patch.next_id = 1;
    for &(kind, x, y, vals) in p.modules {
        patch.push_module(kind, (x, y), Some(vals.to_vec()));
    }
    patch.cables = p.cables.iter().map(|&(a, b)| Cable { from: ModuleId(a), to: ModuleId(b) }).collect();
    patch.mods = p
        .mods
        .iter()
        .map(|&(s, d, knob, amount)| ModCable { src: ModuleId(s), dst: ModuleId(d), knob, amount })
        .collect();
    patch.links = [(LinkSource::X, p.x), (LinkSource::Y, p.y)]
        .iter()
        .map(|&(source, (id, knob, min, max))| Link { source, dst: ModuleId(id), knob, min, max })
        .collect();
    patch.xy = p.xy;
    patch.vintage = p.vintage;
    debug_assert_eq!(patch.validate(), Ok(()), "preset {}", p.name);
    patch
}

/// Fita velha: afina e desafina, perde agudo e se arrasta no eco.
pub fn fita_derretendo() -> Patch {
    factory(&FactoryDef {
        name: "FITA DERRETENDO",
        vintage: true,
        modules: &[
            (Input, 115.0, 0.0, &[]),
            (Resample, 6.0, 40.0, &[0.33, 0.0, 0.4, 0.0, 0.35, 0.3, 0.7]),
            (Chorus, 4.0, 150.0, &[0.12, 0.7, 0.35]),
            (Delay, 156.0, 150.0, &[0.5, 0.5, 0.3]),
            (Reverb, 80.0, 245.0, &[0.6, 0.6, 0.1]),
            (Output, 115.0, 340.0, &[]),
            (Lfo, 4.0, 372.0, &[1.0, 0.0]),
            (Follow, 156.0, 372.0, &[0.6, 0.7]),
        ],
        cables: &[(1, 2), (2, 3), (3, 4), (4, 5), (4, 6), (5, 6)],
        mods: &[(7, 2, 6, 0.3), (8, 3, 1, -0.3)],
        x: (2, 4, 0.1, 0.8),
        y: (4, 1, 0.1, 0.85),
        xy: (0.4, 0.5),
    })
}

/// Pingos curtos uma oitava acima, que caem em colcheias.
pub fn garoa() -> Patch {
    factory(&FactoryDef {
        name: "GAROA",
        vintage: false,
        modules: &[
            (Input, 115.0, 0.0, &[]),
            (Granular, 80.0, 40.0, &[0.12, 0.75, 1.0, 0.8]),
            (Delay, 80.0, 140.0, &[0.17, 0.5, 0.8]),
            (Reverb, 80.0, 240.0, &[0.6, 0.25, 0.1]),
            (Output, 115.0, 340.0, &[]),
            (Lfo, 80.0, 372.0, &[0.17, 1.0]),
        ],
        cables: &[(1, 2), (2, 3), (3, 4), (3, 5), (4, 5)],
        mods: &[(6, 2, 0, 0.12)],
        x: (2, 1, 0.4, 1.0),
        y: (4, 0, 0.3, 1.0),
        xy: (0.6, 0.5),
    })
}

/// Coro largo que enche e esvazia a cada quatro compassos.
pub fn mare() -> Patch {
    factory(&FactoryDef {
        name: "MARÉ",
        vintage: false,
        modules: &[
            (Input, 115.0, 0.0, &[]),
            (Chorus, 80.0, 40.0, &[0.15, 0.7, 1.0]),
            (Reverb, 80.0, 150.0, &[0.8, 0.5, 0.1]),
            (Output, 115.0, 250.0, &[]),
            (Lfo, 4.0, 282.0, &[1.0, 0.0]),
            (Lfo, 156.0, 282.0, &[0.83, 0.33]),
        ],
        cables: &[(1, 2), (2, 3), (2, 4), (3, 4)],
        mods: &[(5, 3, 1, -0.4), (6, 2, 1, 0.25)],
        x: (2, 0, 0.0, 0.6),
        y: (3, 0, 0.4, 1.0),
        xy: (0.3, 0.4),
    })
}

/// Eco de 1/16 com som quebrado: metálico, e mais seco quando o som é forte.
pub fn telha_de_zinco() -> Patch {
    factory(&FactoryDef {
        name: "TELHA DE ZINCO",
        vintage: true,
        modules: &[
            (Input, 115.0, 0.0, &[]),
            (Resample, 6.0, 40.0, &[0.0, 0.0, 0.5, 0.0, 0.55, 0.45, 0.1]),
            (Delay, 80.0, 150.0, &[0.0, 0.75, 0.9]),
            (Output, 115.0, 250.0, &[]),
            (Follow, 80.0, 282.0, &[0.4, 0.3]),
        ],
        cables: &[(1, 2), (2, 3), (3, 4)],
        mods: &[(5, 3, 1, -0.25)],
        x: (2, 4, 0.2, 0.85),
        y: (3, 1, 0.4, 0.95),
        xy: (0.5, 0.35),
    })
}

/// Oitava abaixo num salão enorme e escuro.
pub fn igreja_submersa() -> Patch {
    factory(&FactoryDef {
        name: "IGREJA SUBMERSA",
        vintage: false,
        modules: &[
            (Input, 115.0, 0.0, &[]),
            (Granular, 4.0, 40.0, &[0.8, 0.65, 0.0, 0.2]),
            (Chorus, 156.0, 40.0, &[0.2, 0.5, 0.5]),
            (Reverb, 80.0, 150.0, &[0.9, 0.7, 0.3]),
            (Output, 115.0, 250.0, &[]),
            (Lfo, 4.0, 282.0, &[0.83, 0.0]),
            (Follow, 156.0, 282.0, &[0.6, 0.6]),
        ],
        cables: &[(1, 2), (1, 3), (2, 4), (3, 4), (4, 5)],
        mods: &[(6, 4, 1, 0.15), (7, 2, 3, 0.3)],
        x: (2, 1, 0.4, 1.0),
        y: (4, 1, 0.95, 0.3),
        xy: (0.5, 0.4),
    })
}

/// Feito para o CAPTURAR: congelado, a agulha pula a cada colcheia.
pub fn disco_riscado() -> Patch {
    factory(&FactoryDef {
        name: "DISCO RISCADO",
        vintage: true,
        modules: &[
            (Input, 115.0, 0.0, &[]),
            (Resample, 6.0, 40.0, &[0.0, 0.5, 0.5, 0.0, 0.3, 0.35, 0.25]),
            (Delay, 4.0, 150.0, &[0.17, 0.35, 0.6]),
            (Reverb, 156.0, 150.0, &[0.3, 0.4, 0.0]),
            (Output, 115.0, 250.0, &[]),
            (Lfo, 4.0, 282.0, &[0.17, 1.0]),
            (Lfo, 156.0, 282.0, &[0.33, 0.67]),
        ],
        cables: &[(1, 2), (2, 3), (2, 4), (3, 5), (4, 5)],
        mods: &[(6, 2, 1, 0.5), (7, 2, 4, 0.25)],
        x: (2, 2, 0.25, 0.75),
        y: (3, 1, 0.1, 0.85),
        xy: (0.5, 0.6),
    })
}

/// Faíscas esparsas uma oitava acima; tocar mais forte acende mais.
pub fn vaga_lume() -> Patch {
    factory(&FactoryDef {
        name: "VAGA-LUME",
        vintage: false,
        modules: &[
            (Input, 115.0, 0.0, &[]),
            (Granular, 4.0, 40.0, &[0.4, 0.35, 1.0, 0.7]),
            (Chorus, 156.0, 40.0, &[0.2, 0.4, 0.5]),
            (Delay, 4.0, 140.0, &[0.67, 0.6, 0.9]),
            (Reverb, 4.0, 240.0, &[0.75, 0.15, 0.3]),
            (Output, 115.0, 340.0, &[]),
            (Follow, 80.0, 372.0, &[0.6, 0.5]),
        ],
        cables: &[(1, 2), (1, 3), (2, 4), (4, 5), (5, 6), (4, 6), (3, 6)],
        mods: &[(7, 2, 1, 0.4)],
        x: (2, 0, 0.15, 0.8),
        y: (4, 1, 0.2, 0.9),
        xy: (0.45, 0.4),
    })
}

/// Os grãos incham e murcham a cada compasso, como um peito.
pub fn respiro() -> Patch {
    factory(&FactoryDef {
        name: "RESPIRO",
        vintage: false,
        modules: &[
            (Input, 115.0, 0.0, &[]),
            (Granular, 80.0, 40.0, &[0.6, 0.75, 0.5, 0.15]),
            (Chorus, 4.0, 150.0, &[0.25, 0.5, 0.75]),
            (Reverb, 156.0, 150.0, &[0.65, 0.4, 0.2]),
            (Output, 115.0, 250.0, &[]),
            (Lfo, 4.0, 282.0, &[0.67, 0.33]),
            (Follow, 156.0, 282.0, &[0.7, 0.6]),
        ],
        cables: &[(1, 2), (2, 3), (2, 4), (3, 5), (4, 5)],
        mods: &[(6, 2, 0, 0.3), (7, 4, 1, 0.35)],
        x: (3, 1, 0.0, 1.0),
        y: (4, 0, 0.2, 0.95),
        xy: (0.5, 0.5),
    })
}

/// Duas camadas de grãos, uma oitava acima e outra abaixo, em volta do som.
pub fn dois_sois() -> Patch {
    factory(&FactoryDef {
        name: "DOIS SÓIS",
        vintage: false,
        modules: &[
            (Input, 115.0, 0.0, &[]),
            (Granular, 4.0, 40.0, &[0.45, 0.65, 1.0, 0.4]),
            (Granular, 156.0, 40.0, &[0.7, 0.6, 0.0, 0.2]),
            (Delay, 4.0, 140.0, &[0.33, 0.5, 0.7]),
            (Reverb, 80.0, 240.0, &[0.7, 0.35, 0.15]),
            (Output, 115.0, 340.0, &[]),
            (Lfo, 4.0, 372.0, &[0.67, 0.0]),
            (Follow, 156.0, 372.0, &[0.6, 0.5]),
        ],
        cables: &[(1, 2), (1, 3), (2, 4), (4, 5), (3, 5), (3, 6), (5, 6)],
        mods: &[(7, 2, 1, 0.25), (8, 3, 1, 0.25)],
        x: (2, 0, 0.1, 0.9),
        y: (5, 0, 0.3, 1.0),
        xy: (0.5, 0.45),
    })
}

/// Presets de fábrica, na ordem das setas `◀ ▶`.
pub fn all() -> Vec<Patch> {
    vec![
        neblina(),
        vidro_quebrado(),
        coro_distante(),
        fita_derretendo(),
        garoa(),
        mare(),
        telha_de_zinco(),
        igreja_submersa(),
        disco_riscado(),
        vaga_lume(),
        respiro(),
        dois_sois(),
    ]
}
