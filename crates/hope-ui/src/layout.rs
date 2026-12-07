//! Geometria da parte de trás, em unidades do protótipo (área de largura 300, viewBox `0 0 300 H`).
//! Funções puras: posições das bolinhas, caminho dos cabos, espaço livre e altura do conteúdo.

use hope_graph::{Module, ModuleId, ModuleKind, Patch, AREA_WIDTH};
use nih_plug_egui::egui::{pos2, Pos2, Rect};

/// Altura mínima da área de caixas (o viewBox inicial do protótipo).
pub const MIN_AREA_H: f32 = 410.0;
/// Raio em que um cabo "gruda" numa bolinha.
pub const SNAP_RADIUS: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JackKind {
    /// Bolinha preta no topo de uma caixa de som.
    AudioIn,
    /// Bolinha preta embaixo de uma caixa de som.
    AudioOut,
    /// Bolinha azul no topo de um LFO / SEGUE VOLUME.
    ModOut,
    /// Bolinha azul pequena junto de cada knob de uma caixa de som.
    KnobIn,
}

impl JackKind {
    /// O tipo de bolinha em que um cabo puxado desta pode terminar.
    pub fn pair(self) -> JackKind {
        match self {
            JackKind::AudioIn => JackKind::AudioOut,
            JackKind::AudioOut => JackKind::AudioIn,
            JackKind::ModOut => JackKind::KnobIn,
            JackKind::KnobIn => JackKind::ModOut,
        }
    }
    pub fn is_mod(self) -> bool {
        matches!(self, JackKind::ModOut | JackKind::KnobIn)
    }
    /// Raio desenhado, em unidades.
    pub fn radius(self) -> f32 {
        if self == JackKind::KnobIn {
            2.8
        } else {
            4.2
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jack {
    pub kind: JackKind,
    pub module: ModuleId,
    /// Índice do knob (em `kind.knobs()`), só para `KnobIn`; 0 nos outros.
    pub knob: u8,
    pub pos: Pos2,
}

/// Índices (em `kind.knobs()`) dos knobs desenhados. A caixa RESAMPLE não desenha o knob
/// `vintage` (índice 3): no lugar dele fica a chave VINTAGE do título.
pub fn drawn_knobs(kind: ModuleKind) -> &'static [u8] {
    const RES: &[u8] = &[0, 1, 2, 4, 5, 6];
    const ALL: [u8; 7] = [0, 1, 2, 3, 4, 5, 6];
    if kind == ModuleKind::Resample {
        RES
    } else {
        &ALL[..kind.knobs().len().min(ALL.len())]
    }
}

pub fn module_rect(m: &Module) -> Rect {
    let (w, h) = m.kind.size();
    Rect::from_min_size(pos2(m.pos.0, m.pos.1), nih_plug_egui::egui::vec2(w, h))
}

/// Centro e raio do knob `knob` (índice em `kind.knobs()`), ou `None` se não é desenhado.
pub fn knob_center(m: &Module, knob: u8) -> Option<(Pos2, f32)> {
    let slots = drawn_knobs(m.kind);
    let slot = slots.iter().position(|&k| k == knob)?;
    let (x, y) = m.pos;
    if m.kind == ModuleKind::Resample {
        const XS: [f32; 6] = [26.0, 66.0, 106.0, 170.0, 210.0, 250.0];
        return Some((pos2(x + XS[slot], y + 48.0), 10.0));
    }
    let (w, _) = m.kind.size();
    let n = slots.len() as f32;
    let is_mod = m.kind.is_mod_source();
    Some((
        pos2(x + (w / (n + 1.0)) * (slot as f32 + 1.0), y + if is_mod { 28.0 } else { 40.0 }),
        if is_mod { 8.0 } else { 11.0 },
    ))
}

pub fn audio_in_pos(m: &Module) -> Pos2 {
    let (w, _) = m.kind.size();
    pos2(m.pos.0 + w / 2.0, m.pos.1)
}
pub fn audio_out_pos(m: &Module) -> Pos2 {
    let (w, h) = m.kind.size();
    pos2(m.pos.0 + w / 2.0, m.pos.1 + h)
}
pub fn mod_out_pos(m: &Module) -> Pos2 {
    audio_in_pos(m)
}
pub fn knob_jack_pos(m: &Module, knob: u8) -> Option<Pos2> {
    let (c, r) = knob_center(m, knob)?;
    Some(pos2(c.x + r * 0.8, c.y + r * 0.8))
}

/// Todas as bolinhas do patch, nas mesmas posições do protótipo.
pub fn jacks(patch: &Patch) -> Vec<Jack> {
    let mut v = Vec::with_capacity(patch.modules.len() * 4);
    for m in &patch.modules {
        if m.kind.is_mod_source() {
            v.push(Jack { kind: JackKind::ModOut, module: m.id, knob: 0, pos: mod_out_pos(m) });
            continue;
        }
        for &k in drawn_knobs(m.kind) {
            if let Some(pos) = knob_jack_pos(m, k) {
                v.push(Jack { kind: JackKind::KnobIn, module: m.id, knob: k, pos });
            }
        }
        if m.kind.has_audio_in() {
            v.push(Jack { kind: JackKind::AudioIn, module: m.id, knob: 0, pos: audio_in_pos(m) });
        }
        if m.kind.has_audio_out() {
            v.push(Jack { kind: JackKind::AudioOut, module: m.id, knob: 0, pos: audio_out_pos(m) });
        }
    }
    v
}

/// A bolinha compatível mais próxima de `p` (até 14 unidades), fora da caixa `exclude`.
/// `from` é o tipo da bolinha de onde o cabo saiu.
pub fn nearest_compatible(jacks: &[Jack], from: JackKind, p: Pos2, exclude: ModuleId) -> Option<&Jack> {
    let want = from.pair();
    let mut best: Option<&Jack> = None;
    let mut bd = SNAP_RADIUS;
    for j in jacks {
        if j.kind != want || j.module == exclude {
            continue;
        }
        let d = j.pos.distance(p);
        if d < bd {
            bd = d;
            best = Some(j);
        }
    }
    best
}

/// Bézier vertical de `a` (saída) até `b` (entrada). Os pontos de controle ficam na mesma coluna
/// das pontas, então o cabo nunca sai pela lateral. O som desce (sai para baixo e entra por cima);
/// a modulação sobe (sai para cima e entra no knob por baixo).
pub fn cable_path(a: Pos2, b: Pos2, is_mod: bool) -> [Pos2; 4] {
    let d = (b.y - a.y).abs().max(44.0) / 2.0; // max(22, |dy|/2)
    let s = if is_mod { -1.0 } else { 1.0 };
    [a, pos2(a.x, a.y + s * d), pos2(b.x, b.y - s * d), b]
}

/// Ponto da cúbica em `t`.
pub fn bezier_point(p: &[Pos2; 4], t: f32) -> Pos2 {
    let u = 1.0 - t;
    let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    pos2(
        w0 * p[0].x + w1 * p[1].x + w2 * p[2].x + w3 * p[3].x,
        w0 * p[0].y + w1 * p[1].y + w2 * p[2].y + w3 * p[3].y,
    )
}

fn overlaps(patch: &Patch, x: f32, y: f32, w: f32, h: f32) -> bool {
    patch.modules.iter().any(|m| {
        let (uw, uh) = m.kind.size();
        x < m.pos.0 + uw + 8.0 && x + w + 8.0 > m.pos.0 && y < m.pos.1 + uh + 14.0 && y + h + 14.0 > m.pos.1
    })
}

/// Fundo da caixa mais baixa (0 sem caixas).
pub fn lowest_bottom(patch: &Patch) -> f32 {
    patch.modules.iter().map(|m| m.pos.1 + m.kind.size().1).fold(0.0, f32::max)
}

/// Onde uma caixa nova de `kind` entra: o primeiro espaço livre de cima para baixo (com folga de
/// 8 na horizontal e 14 na vertical); se não houver, logo abaixo da caixa mais baixa.
pub fn free_spot(patch: &Patch, kind: ModuleKind) -> (f32, f32) {
    let (w, h) = kind.size();
    let xs: &[f32] = if w > 200.0 { &[6.0] } else { &[4.0, 156.0] };
    let xs: Vec<f32> = xs.iter().map(|&x| x.min(AREA_WIDTH - w).max(0.0)).collect();
    let bottom = lowest_bottom(patch);
    let mut y = 40.0;
    while y <= bottom - h {
        for &x in &xs {
            if !overlaps(patch, x, y, w, h) {
                return (x, y);
            }
        }
        y += 6.0;
    }
    (xs[0], bottom + 22.0)
}

/// Altura da área de caixas: `max(410, fundo da caixa mais baixa + 12)`.
pub fn content_height(patch: &Patch) -> f32 {
    (lowest_bottom(patch) + 12.0).max(MIN_AREA_H)
}

/// Prende a posição de uma caixa dentro da área (largura fixa; até 1400 para baixo).
pub fn clamp_module_pos(kind: ModuleKind, pos: (f32, f32)) -> (f32, f32) {
    let (w, _) = kind.size();
    let f = |v: f32| if v.is_finite() { v } else { 0.0 };
    (f(pos.0).clamp(0.0, AREA_WIDTH - w), f(pos.1).clamp(0.0, 1400.0))
}
