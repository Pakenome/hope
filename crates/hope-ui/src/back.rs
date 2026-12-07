//! A parte de trás editável (spec §5.3): macros M1–M8, caixas, cabos e o botão + ADICIONAR CAIXA.
//!
//! Toda a área de caixas é um único `interact` do egui; o alvo de cada clique/arraste é achado à
//! mão (bolinha → × → chave → anel do knob → knob → título → cabo), na mesma ordem do protótipo.

use crate::knob::{drag_to_value, knob_angle, paint_moon};
use crate::layout::{
    audio_in_pos, audio_out_pos, bezier_point, cable_path, clamp_module_pos, content_height, drawn_knobs, free_spot,
    jacks, knob_center, knob_jack_pos, mod_out_pos, module_rect, nearest_compatible, Jack, JackKind,
};
use crate::menu::{self, popup_menu, MenuOutcome};
use crate::pills::{paint_switch, CapturePill};
use crate::theme::{self, alpha, BLUE, BLUE_TINT, BOX_LINE, INK, LINE, RED, SMALL_TEXT, WHITE};
use crate::icons;
use hope_graph::{LinkSource, ModuleId, ModuleKind, Patch, PatchError, AREA_WIDTH, MAX_MODULES};
use nih_plug_egui::egui::{
    pos2, vec2, Align2, Color32, CursorIcon, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
};

/// O que mudou na parte de trás neste quadro.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BackAction {
    /// Mudança estrutural (caixa, cabo, modulação, ligação): recompilar o patch.
    Changed,
    /// Só o valor base de um knob: mandar `EngineMsg::SetValue`, sem recompilar.
    Value { module: ModuleId, knob: u8, value: f32 },
    /// O "quanto" de um cabo de modulação (arraste no anel do knob): mandar
    /// `EngineMsg::SetModAmount`, sem recompilar.
    ModAmount { src: ModuleId, dst: ModuleId, knob: u8, amount: f32 },
    /// A operação foi recusada (o aviso já aparece na tela).
    Rejected(PatchError),
}

/// Valor das macros depois dos dois cliques.
pub const MACRO_DEFAULT: f32 = 0.0;
pub const LOOP_WARNING: &str = "isso faria o som voltar em loop infinito";
pub const LIMIT_WARNING: &str = "limite de caixas (pra não pesar)";
pub const ADD_LABEL: &str = "+ ADICIONAR CAIXA";

const MACROS_H: f32 = 36.0;
const AREA_GAP: f32 = 4.0;
const TOOLS_H: f32 = 4.0 + 19.0 + 2.0;
const ADDABLE: [ModuleKind; 7] = [
    ModuleKind::Granular,
    ModuleKind::Chorus,
    ModuleKind::Delay,
    ModuleKind::Reverb,
    ModuleKind::Resample,
    ModuleKind::Lfo,
    ModuleKind::Follow,
];

/// Opções extras de [`back_panel_ex`].
#[derive(Clone, Copy)]
pub struct BackOptions<'a> {
    /// O patch como foi carregado do preset: os dois cliques num knob voltam ao valor dele.
    /// `None` (ou caixa que não existe nele) → o padrão da tabela de knobs.
    pub reference: Option<&'a Patch>,
    /// Estado do CAPTURAR, para o selo da caixa RESAMPLE.
    pub capture: CapturePill,
    /// Cabos com o traço andando (desligue na qualidade "desligada").
    pub animate: bool,
    /// `false` = só desenha (durante a cortina).
    pub interactive: bool,
}

impl Default for BackOptions<'_> {
    fn default() -> Self {
        BackOptions { reference: None, capture: CapturePill::Free, animate: true, interactive: true }
    }
}

/// Altura em px que [`back_panel`] ocupa com a largura `width`.
pub fn back_panel_height(patch: &Patch, width: f32) -> f32 {
    MACROS_H + AREA_GAP + content_height(patch) * width / AREA_WIDTH + TOOLS_H
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum CableRef {
    Audio(usize),
    Mod(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Jack(Jack),
    Del(ModuleId),
    Vintage,
    Amount(ModuleId, u8),
    Knob(ModuleId, u8),
    Grip(ModuleId),
    Box,
    Cable(CableRef),
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Drag {
    #[default]
    None,
    Box { id: ModuleId, start: (f32, f32) },
    Knob { id: ModuleId, knob: u8, start: f32 },
    Amount { index: usize, start: f32 },
    Cable { from: Jack, cur: Pos2, snap: Option<Jack> },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Menu {
    Knob { id: ModuleId, knob: u8, pos: Pos2 },
    Add { pos: Pos2 },
}

#[derive(Clone, Copy, Default)]
struct BackMem {
    drag: Drag,
    menu: Option<Menu>,
    /// Aviso (texto, onde, até quando, vermelho?).
    tip: Option<(&'static str, Pos2, f64, bool)>,
    /// Avisos com número (valor do knob depois dos dois cliques).
    tip_value: Option<(ModuleId, u8, Pos2, f64)>,
    macro_start: [f32; 8],
    macro_show_until: [f64; 8],
}

struct Geo {
    origin: Pos2,
    k: f32,
}
impl Geo {
    fn px(&self, u: Pos2) -> Pos2 {
        pos2(self.origin.x + u.x * self.k, self.origin.y + u.y * self.k)
    }
    fn u(&self, p: Pos2) -> Pos2 {
        pos2((p.x - self.origin.x) / self.k, (p.y - self.origin.y) / self.k)
    }
}

fn cable_points(patch: &Patch) -> Vec<(CableRef, [Pos2; 4])> {
    let mut v = Vec::with_capacity(patch.cables.len() + patch.mods.len());
    for (i, c) in patch.cables.iter().enumerate() {
        if let (Some(a), Some(b)) = (patch.module(c.from), patch.module(c.to)) {
            v.push((CableRef::Audio(i), cable_path(audio_out_pos(a), audio_in_pos(b), false)));
        }
    }
    for (i, c) in patch.mods.iter().enumerate() {
        if let (Some(a), Some(b)) = (patch.module(c.src), patch.module(c.dst)) {
            if let Some(kj) = knob_jack_pos(b, c.knob) {
                v.push((CableRef::Mod(i), cable_path(mod_out_pos(a), kj, true)));
            }
        }
    }
    v
}

fn dist_to_bezier(p: Pos2, b: &[Pos2; 4]) -> f32 {
    let mut best = f32::MAX;
    let mut prev = b[0];
    for i in 1..=24 {
        let q = bezier_point(b, i as f32 / 24.0);
        let ab = q - prev;
        let t = if ab.length_sq() > 0.0 { ((p - prev).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
        best = best.min(p.distance(prev + ab * t));
        prev = q;
    }
    best
}

fn is_modulated(patch: &Patch, id: ModuleId, knob: u8) -> bool {
    patch.mods.iter().any(|m| m.dst == id && m.knob == knob)
}

fn hit_test(patch: &Patch, js: &[Jack], cables: &[(CableRef, [Pos2; 4])], p: Pos2) -> Hit {
    // Bolinhas por cima de tudo.
    let mut best: Option<(f32, Jack)> = None;
    for j in js {
        let d = j.pos.distance(p);
        if d <= j.kind.radius() + 3.0 && best.map(|(bd, _)| d < bd).unwrap_or(true) {
            best = Some((d, *j));
        }
    }
    if let Some((_, j)) = best {
        return Hit::Jack(j);
    }
    for m in patch.modules.iter().rev() {
        let r = module_rect(m);
        if !r.expand(8.0).contains(p) {
            continue;
        }
        let (w, h) = m.kind.size();
        let (x, y) = m.pos;
        if m.kind.removable() && Rect::from_min_max(pos2(x + w - 16.0, y + 1.0), pos2(x + w - 2.0, y + 15.0)).contains(p) {
            return Hit::Del(m.id);
        }
        if m.kind == ModuleKind::Resample && Rect::from_min_size(pos2(x + 198.0, y + 2.0), vec2(24.0, 14.0)).contains(p) {
            return Hit::Vintage;
        }
        for &k in drawn_knobs(m.kind) {
            if let Some((c, kr)) = knob_center(m, k) {
                let d = c.distance(p);
                if d > kr + 1.0 && d <= kr + 6.0 && is_modulated(patch, m.id, k) {
                    return Hit::Amount(m.id, k);
                }
                if d <= kr + 1.5 {
                    return Hit::Knob(m.id, k);
                }
            }
        }
        if r.contains(p) {
            let grip_w = if m.kind.removable() { w - 14.0 } else { w };
            let grip_h = if h < 30.0 { h } else { 16.0 };
            if Rect::from_min_size(pos2(x, y), vec2(grip_w, grip_h)).contains(p) {
                return Hit::Grip(m.id);
            }
            return Hit::Box;
        }
    }
    let mut best: Option<(f32, CableRef)> = None;
    for (r, b) in cables {
        let d = dist_to_bezier(p, b);
        if d <= 4.5 && best.map(|(bd, _)| d < bd).unwrap_or(true) {
            best = Some((d, *r));
        }
    }
    best.map(|(_, r)| Hit::Cable(r)).unwrap_or(Hit::None)
}

fn reference_value(reference: Option<&Patch>, patch: &Patch, id: ModuleId, knob: u8) -> f32 {
    let m = patch.module(id);
    if let (Some(r), Some(m)) = (reference.and_then(|r| r.module(id)), m) {
        if r.kind == m.kind {
            if let Some(v) = r.values.get(knob as usize) {
                return *v;
            }
        }
    }
    m.and_then(|m| m.kind.knobs().get(knob as usize)).map(|k| k.default).unwrap_or(0.0)
}

fn knob_label(patch: &Patch, id: ModuleId, knob: u8) -> &'static str {
    patch.module(id).and_then(|m| m.kind.knobs().get(knob as usize)).map(|k| k.label).unwrap_or("")
}

fn link_letter(src: LinkSource) -> &'static str {
    const M: [&str; 8] = ["M1", "M2", "M3", "M4", "M5", "M6", "M7", "M8"];
    match src {
        LinkSource::X => "X",
        LinkSource::Y => "Y",
        LinkSource::Macro(i) => M[(i as usize).min(7)],
    }
}

/// Parte de trás com as opções padrão.
pub fn back_panel(ui: &mut Ui, patch: &mut Patch, macros: &mut [f32; 8]) -> Vec<BackAction> {
    back_panel_ex(ui, patch, macros, &BackOptions::default())
}

/// Parte de trás. Ocupa a largura disponível (a área de 300 unidades é escalada para ela) e
/// [`back_panel_height`] de altura. Edita `patch` e `macros` direto e devolve o que mudou.
/// A chave VINTAGE da caixa RESAMPLE alterna `patch.vintage`.
pub fn back_panel_ex(ui: &mut Ui, patch: &mut Patch, macros: &mut [f32; 8], opts: &BackOptions) -> Vec<BackAction> {
    let mut actions = Vec::new();
    let width = ui.available_width();
    let k = width / AREA_WIDTH;
    let total_h = back_panel_height(patch, width);
    let (rect, _) = ui.allocate_exact_size(vec2(width, total_h), Sense::hover());
    let id = ui.id().with("hope-back");
    let now = ui.input(|i| i.time);
    let mut mem: BackMem = ui.data(|d| d.get_temp(id)).unwrap_or_default();

    let macros_rect = Rect::from_min_size(rect.min, vec2(width, MACROS_H));
    let area_rect = Rect::from_min_size(pos2(rect.left(), macros_rect.bottom() + AREA_GAP), vec2(width, content_height(patch) * k));
    let geo = Geo { origin: area_rect.min, k };

    // ---------------- macros ----------------
    let painter = ui.painter().clone();
    for (i, mv) in macros.iter_mut().enumerate() {
        let c = pos2(rect.left() + width / 16.0 + i as f32 * width / 8.0, macros_rect.top() + 11.0);
        let r = Rect::from_center_size(pos2(c.x, c.y + 6.0), vec2(30.0, 32.0));
        let mut active = false;
        if opts.interactive {
            let resp = ui.interact(r, id.with(("macro", i)), Sense::click_and_drag());
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
            }
            if resp.drag_started() {
                mem.macro_start[i] = *mv;
            }
            if resp.dragged() {
                if let (Some(o), Some(p)) = (ui.input(|i| i.pointer.press_origin()), resp.interact_pointer_pos()) {
                    *mv = drag_to_value(mem.macro_start[i], p.y - o.y);
                }
                active = true;
            }
            if resp.double_clicked() {
                *mv = MACRO_DEFAULT;
                mem.macro_show_until[i] = now + 0.7;
            }
        }
        active |= mem.macro_show_until[i] > now;
        paint_moon(&painter, c, 18.0, *mv);
        let ly = macros_rect.top() + 27.0;
        if active {
            let s = format!("{}%", (*mv * 100.0).round() as i32);
            theme::text(&painter, pos2(c.x, ly), Align2::CENTER_CENTER, &s, theme::mono(7.5), BLUE, 0.6);
        } else {
            const M: [&str; 8] = ["M1", "M2", "M3", "M4", "M5", "M6", "M7", "M8"];
            theme::text(&painter, pos2(c.x, ly), Align2::CENTER_CENTER, M[i], theme::mono(7.5), SMALL_TEXT, 0.6);
        }
    }

    // ---------------- interação na área ----------------
    let js = jacks(patch);
    let cables = cable_points(patch);
    let hover_px = ui.input(|i| i.pointer.hover_pos());
    let mut hover = Hit::None;
    if opts.interactive {
        let resp = ui.interact(area_rect.expand(6.0), id.with("area"), Sense::click_and_drag());
        if mem.drag == Drag::None && mem.menu.is_none() {
            if let Some(p) = hover_px.filter(|p| area_rect.expand(6.0).contains(*p)) {
                hover = hit_test(patch, &js, &cables, geo.u(p));
            }
        }
        match (hover, mem.drag) {
            (_, Drag::Box { .. }) => ui.ctx().set_cursor_icon(CursorIcon::Move),
            (_, Drag::Knob { .. } | Drag::Amount { .. }) => ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical),
            (_, Drag::Cable { .. }) => ui.ctx().set_cursor_icon(CursorIcon::Crosshair),
            (Hit::Jack(_), _) => ui.ctx().set_cursor_icon(CursorIcon::Crosshair),
            (Hit::Knob(..) | Hit::Amount(..), _) => ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical),
            (Hit::Grip(_), _) => ui.ctx().set_cursor_icon(CursorIcon::Move),
            (Hit::Del(_) | Hit::Vintage | Hit::Cable(_), _) => ui.ctx().set_cursor_icon(CursorIcon::PointingHand),
            _ => {}
        }

        let origin_px = ui.input(|i| i.pointer.press_origin());
        if resp.drag_started() && resp.drag_started_by(nih_plug_egui::egui::PointerButton::Primary) {
            if let Some(o) = origin_px {
                let ou = geo.u(o);
                mem.drag = match hit_test(patch, &js, &cables, ou) {
                    Hit::Jack(j) => Drag::Cable { from: j, cur: ou, snap: None },
                    Hit::Amount(mid, kn) => match patch.mods.iter().rposition(|c| c.dst == mid && c.knob == kn) {
                        Some(index) => Drag::Amount { index, start: patch.mods[index].amount },
                        None => Drag::None,
                    },
                    Hit::Knob(mid, kn) => match patch.module(mid).and_then(|m| m.values.get(kn as usize)) {
                        Some(v) => Drag::Knob { id: mid, knob: kn, start: *v },
                        None => Drag::None,
                    },
                    Hit::Grip(mid) => match patch.module(mid) {
                        Some(m) => Drag::Box { id: mid, start: m.pos },
                        None => Drag::None,
                    },
                    _ => Drag::None,
                };
            }
        }
        if resp.dragged() {
            if let (Some(o), Some(p)) = (origin_px, resp.interact_pointer_pos()) {
                match &mut mem.drag {
                    Drag::None => {}
                    Drag::Cable { from, cur, snap } => {
                        *cur = geo.u(p);
                        *snap = nearest_compatible(&js, from.kind, *cur, from.module).copied();
                    }
                    Drag::Knob { id: mid, knob, start } => {
                        let v = drag_to_value(*start, p.y - o.y);
                        let old = patch.module(*mid).and_then(|m| m.values.get(*knob as usize)).copied();
                        if old != Some(v) {
                            patch.set_value(*mid, *knob, v);
                            actions.push(BackAction::Value { module: *mid, knob: *knob, value: v });
                        }
                    }
                    Drag::Amount { index, start } => {
                        let a = (*start - (p.y - o.y) / 75.0).clamp(-1.0, 1.0);
                        if let Some(c) = patch.mods.get(*index).copied() {
                            if c.amount != a {
                                patch.set_mod_amount(*index, a);
                                actions.push(BackAction::ModAmount { src: c.src, dst: c.dst, knob: c.knob, amount: a });
                            }
                        }
                    }
                    Drag::Box { id: mid, start } => {
                        let d = (p - o) / k;
                        if let Some(m) = patch.modules.iter_mut().find(|m| m.id == *mid) {
                            m.pos = clamp_module_pos(m.kind, (start.0 + d.x, start.1 + d.y));
                        }
                    }
                }
            }
        }
        if resp.drag_stopped() {
            match mem.drag {
                Drag::Cable { from, snap: Some(to), .. } => {
                    let res = match from.kind {
                        JackKind::AudioOut => patch.connect(from.module, to.module),
                        JackKind::AudioIn => patch.connect(to.module, from.module),
                        JackKind::ModOut => patch.connect_mod(from.module, to.module, to.knob),
                        JackKind::KnobIn => patch.connect_mod(to.module, from.module, from.knob),
                    };
                    match res {
                        Ok(()) => actions.push(BackAction::Changed),
                        Err(PatchError::Duplicate) => {}
                        Err(e) => {
                            if e == PatchError::WouldLoop {
                                let at = resp.interact_pointer_pos().or(hover_px).unwrap_or(area_rect.center());
                                mem.tip = Some((LOOP_WARNING, at, now + 1.3, true));
                            }
                            actions.push(BackAction::Rejected(e));
                        }
                    }
                }
                _ => {}
            }
            mem.drag = Drag::None;
        }
        if !resp.dragged() && !resp.drag_stopped() && !ui.input(|i| i.pointer.any_down()) {
            mem.drag = Drag::None;
        }

        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                match hit_test(patch, &js, &cables, geo.u(p)) {
                    Hit::Del(mid) => match patch.remove_module(mid) {
                        Ok(()) => actions.push(BackAction::Changed),
                        Err(e) => actions.push(BackAction::Rejected(e)),
                    },
                    Hit::Vintage => patch.vintage = !patch.vintage,
                    Hit::Cable(CableRef::Audio(i)) => {
                        patch.disconnect(i);
                        actions.push(BackAction::Changed);
                    }
                    Hit::Cable(CableRef::Mod(i)) => {
                        patch.disconnect_mod(i);
                        actions.push(BackAction::Changed);
                    }
                    _ => {}
                }
            }
        }
        if resp.double_clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                if let Hit::Knob(mid, kn) | Hit::Amount(mid, kn) = hit_test(patch, &js, &cables, geo.u(p)) {
                    let v = reference_value(opts.reference, patch, mid, kn);
                    patch.set_value(mid, kn, v);
                    actions.push(BackAction::Value { module: mid, knob: kn, value: v });
                    mem.tip_value = Some((mid, kn, p, now + 0.8));
                }
            }
        }
        if resp.secondary_clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                if let Hit::Knob(mid, kn) | Hit::Amount(mid, kn) = hit_test(patch, &js, &cables, geo.u(p)) {
                    mem.menu = Some(Menu::Knob { id: mid, knob: kn, pos: p });
                }
            }
        }
    }

    // ---------------- desenho ----------------
    let js = jacks(patch);
    let cables = cable_points(patch);
    let hover_cable = match hover {
        Hit::Cable(r) => Some(r),
        _ => None,
    };
    for m in &patch.modules {
        paint_module(&painter, &geo, patch, m.id, opts.capture, hover == Hit::Del(m.id));
    }
    let t = if opts.animate { now as f32 } else { 0.0 };
    for (r, b) in &cables {
        let pts: Vec<Pos2> = (0..=24).map(|i| geo.px(bezier_point(b, i as f32 / 24.0))).collect();
        let red = hover_cable == Some(*r);
        match r {
            CableRef::Audio(_) => {
                let off = (t / 1.6 * 22.0).rem_euclid(11.0) * k;
                let col = if red { RED } else { INK };
                painter.extend(Shape::dashed_line_with_offset(&pts, Stroke::new(2.0 * k, col), &[4.0 * k], &[7.0 * k], off));
            }
            CableRef::Mod(_) => {
                let off = (t / 1.1 * 22.0).rem_euclid(6.0) * k;
                dotted(&painter, &pts, 6.0 * k, off, 0.75 * k, if red { RED } else { BLUE });
            }
        }
    }
    let hover_jack = match hover {
        Hit::Jack(j) => Some(j),
        _ => None,
    };
    for j in &js {
        let hot = hover_jack.map(|h| h.module == j.module && h.kind == j.kind && h.knob == j.knob).unwrap_or(false);
        let (line, width) = if j.kind.is_mod() { (BLUE, 1.2) } else { (INK, 1.3) };
        painter.circle(geo.px(j.pos), j.kind.radius() * k, if hot { line } else { WHITE }, Stroke::new(width * k, line));
    }
    if let Drag::Cable { from, cur, snap } = mem.drag {
        let is_mod = from.kind.is_mod();
        let end = snap.map(|s| s.pos).unwrap_or(cur);
        let rev = matches!(from.kind, JackKind::AudioIn | JackKind::KnobIn);
        let b = if rev { cable_path(end, from.pos, is_mod) } else { cable_path(from.pos, end, is_mod) };
        let pts: Vec<Pos2> = (0..=24).map(|i| geo.px(bezier_point(&b, i as f32 / 24.0))).collect();
        if is_mod {
            dotted(&painter, &pts, 6.0 * k, 0.0, 0.75 * k, BLUE);
        } else {
            painter.extend(Shape::dashed_line(&pts, Stroke::new(2.0 * k, INK), 4.0 * k, 7.0 * k));
        }
        if let Some(s) = snap {
            painter.circle_stroke(geo.px(s.pos), 8.0 * k, Stroke::new(1.5f32, if is_mod { BLUE } else { INK }));
        }
    }

    // ---------------- + ADICIONAR CAIXA ----------------
    let font = theme::mono(8.5);
    let bw = theme::text_width(&painter, ADD_LABEL, font.clone(), 8.5 * 0.08) + 16.0 + 2.0;
    let brect = Rect::from_center_size(pos2(rect.center().x, area_rect.bottom() + 4.0 + 9.5), vec2(bw, 19.0));
    let mut bhot = false;
    if opts.interactive {
        let resp = ui.interact(brect, id.with("add"), Sense::click());
        bhot = resp.hovered();
        if bhot {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            mem.menu = match mem.menu {
                Some(Menu::Add { .. }) => None,
                _ => Some(Menu::Add { pos: pos2(brect.left(), brect.top() - 4.0 - ADDABLE.len() as f32 * 21.0) }),
            };
        }
    }
    let bcol = if bhot { BLUE } else { INK };
    painter.rect(brect, 12.0, WHITE, Stroke::new(1.0f32, if bhot { BLUE } else { LINE }), StrokeKind::Inside);
    theme::text(&painter, brect.center(), Align2::CENTER_CENTER, ADD_LABEL, font, bcol, 8.5 * 0.08);

    // ---------------- avisos ----------------
    let ctx = ui.ctx().clone();
    if let Drag::Knob { id: mid, knob, .. } = mem.drag {
        if let (Some(p), Some(v)) = (hover_px, patch.module(mid).and_then(|m| m.values.get(knob as usize))) {
            menu::tip(&ctx, p, &format!("{} {}%", knob_label(patch, mid, knob), (v * 100.0).round() as i32), false);
        }
    }
    if let Drag::Amount { index, .. } = mem.drag {
        if let (Some(p), Some(c)) = (hover_px, patch.mods.get(index)) {
            let pct = (c.amount * 100.0).round() as i32;
            menu::tip(&ctx, p, &format!("quanto {}{}%", if pct > 0 { "+" } else { "" }, pct), false);
        }
    }
    if let Some((mid, kn, p, until)) = mem.tip_value {
        if until > now {
            if let Some(v) = patch.module(mid).and_then(|m| m.values.get(kn as usize)) {
                let s = format!("{} {}% · padrão", knob_label(patch, mid, kn), (v * 100.0).round() as i32);
                menu::tip(&ctx, p, &s, false);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        } else {
            mem.tip_value = None;
        }
    }
    if let Some((s, p, until, red)) = mem.tip {
        if until > now {
            menu::tip(&ctx, p, s, red);
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        } else {
            mem.tip = None;
        }
    }
    if mem.macro_show_until.iter().any(|&u| u > now) {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    // ---------------- menus ----------------
    match mem.menu {
        Some(Menu::Knob { id: mid, knob, pos }) if opts.interactive => {
            let linked = patch.links.iter().find(|l| l.dst == mid && l.knob == knob).map(|l| l.source);
            let mut items: Vec<String> = vec!["ligar ao X".into(), "ligar ao Y".into()];
            for i in 1..=8 {
                items.push(format!("ligar à Macro {i}"));
            }
            if linked.is_some() {
                items.push("desligar".into());
            }
            items.push("voltar ao padrão".into());
            let mark = linked.map(|s| match s {
                LinkSource::X => 0,
                LinkSource::Y => 1,
                LinkSource::Macro(i) => 2 + (i as usize).min(7),
            });
            let refs: Vec<&str> = items.iter().map(|s| s.as_str()).collect();
            match popup_menu(&ctx, id.with("knob-menu"), pos, &refs, mark) {
                MenuOutcome::Open => {}
                MenuOutcome::Closed => mem.menu = None,
                MenuOutcome::Picked(i) => {
                    mem.menu = None;
                    let n = items.len();
                    if i == n - 1 {
                        let v = reference_value(opts.reference, patch, mid, knob);
                        patch.set_value(mid, knob, v);
                        actions.push(BackAction::Value { module: mid, knob, value: v });
                    } else if linked.is_some() && i == n - 2 {
                        patch.unlink(mid, knob);
                        actions.push(BackAction::Changed);
                    } else {
                        let src = match i {
                            0 => LinkSource::X,
                            1 => LinkSource::Y,
                            m => LinkSource::Macro((m - 2) as u8),
                        };
                        patch.link(src, mid, knob);
                        actions.push(BackAction::Changed);
                    }
                }
            }
        }
        Some(Menu::Add { pos }) if opts.interactive => {
            let labels: [&str; 7] = [
                ADDABLE[0].label(),
                ADDABLE[1].label(),
                ADDABLE[2].label(),
                ADDABLE[3].label(),
                ADDABLE[4].label(),
                ADDABLE[5].label(),
                ADDABLE[6].label(),
            ];
            match popup_menu(&ctx, id.with("add-menu"), pos, &labels, None) {
                MenuOutcome::Open => {}
                MenuOutcome::Closed => {
                    // O clique que fecha pode ser no próprio botão: não reabrir no mesmo quadro.
                    mem.menu = None;
                }
                MenuOutcome::Picked(i) => {
                    mem.menu = None;
                    let kind = ADDABLE[i];
                    if patch.modules.len() >= MAX_MODULES {
                        mem.tip = Some((LIMIT_WARNING, brect.center_top(), now + 1.3, true));
                        actions.push(BackAction::Rejected(PatchError::TooManyModules));
                    } else {
                        let pos = free_spot(patch, kind);
                        match patch.add_module(kind, pos) {
                            Ok(_) => actions.push(BackAction::Changed),
                            Err(e) => {
                                if e == PatchError::TooManyModules {
                                    mem.tip = Some((LIMIT_WARNING, brect.center_top(), now + 1.3, true));
                                }
                                actions.push(BackAction::Rejected(e));
                            }
                        }
                    }
                }
            }
        }
        Some(_) => mem.menu = None,
        None => {}
    }

    ui.data_mut(|d| d.insert_temp(id, mem));
    actions
}

/// Pontinhos andando ao longo de uma polilinha (`offset` desloca o padrão para frente).
fn dotted(painter: &Painter, pts: &[Pos2], spacing: f32, offset: f32, radius: f32, color: Color32) {
    let mut next = offset;
    let mut walked = 0.0;
    for w in pts.windows(2) {
        let seg = w[1] - w[0];
        let len = seg.length();
        while next <= walked + len {
            let t = if len > 0.0 { (next - walked) / len } else { 0.0 };
            painter.circle_filled(w[0] + seg * t, radius, color);
            next += spacing;
        }
        walked += len;
    }
}

fn rounded_rect_path(r: Rect, rad: f32) -> Vec<Pos2> {
    let mut v = Vec::with_capacity(4 * 7 + 1);
    let corners = [
        (pos2(r.right() - rad, r.top() + rad), -90.0f32),
        (pos2(r.right() - rad, r.bottom() - rad), 0.0),
        (pos2(r.left() + rad, r.bottom() - rad), 90.0),
        (pos2(r.left() + rad, r.top() + rad), 180.0),
    ];
    for (c, a0) in corners {
        for i in 0..=6 {
            let a = (a0 + 90.0 * i as f32 / 6.0).to_radians();
            v.push(c + vec2(a.cos(), a.sin()) * rad);
        }
    }
    v.push(v[0]);
    v
}

fn paint_module(painter: &Painter, geo: &Geo, patch: &Patch, id: ModuleId, capture: CapturePill, del_hot: bool) {
    let Some(m) = patch.module(id) else { return };
    let k = geo.k;
    let (w, h) = m.kind.size();
    let (x, y) = m.pos;
    let r = Rect::from_min_max(geo.px(pos2(x, y)), geo.px(pos2(x + w, y + h)));
    let small = h < 30.0;
    let rad = if small { 6.0 } else { 8.0 } * k;
    let is_mod = m.kind.is_mod_source();
    if is_mod {
        painter.rect_filled(r, rad, WHITE);
        painter.extend(Shape::dashed_line(&rounded_rect_path(r, rad), Stroke::new(1.2 * k, BLUE), 3.0 * k, 3.0 * k));
    } else if m.kind == ModuleKind::Resample {
        painter.rect(r, rad, WHITE, Stroke::new(1.5 * k, INK), StrokeKind::Middle);
    } else {
        painter.rect(r, rad, WHITE, Stroke::new(1.2 * k, BOX_LINE), StrokeKind::Middle);
    }
    let title_font = theme::mono(8.5 * k);
    let tl = geo.px(pos2(x + if small { 12.0 } else { 9.0 }, y + if small { 12.5 } else { 9.0 }));
    theme::text(painter, tl, Align2::LEFT_CENTER, m.kind.label(), title_font.clone(), if is_mod { BLUE } else { INK }, 8.5 * k * 0.1);
    if m.kind.removable() {
        let c = geo.px(pos2(x + w - 8.5, y + 8.0));
        theme::text(painter, c, Align2::CENTER_CENTER, "×", theme::mono(10.0 * k), if del_hot { RED } else { Color32::from_rgb(0xbb, 0xbb, 0xbb) }, 0.0);
    }

    if m.kind == ModuleKind::Resample {
        painter.line_segment(
            [geo.px(pos2(x + 140.0, y + 18.0)), geo.px(pos2(x + 140.0, y + h - 6.0))],
            Stroke::new(1.0f32, Color32::from_rgb(0xe4, 0xe4, 0xdc)),
        );
        let small_font = theme::mono(7.0 * k);
        match capture {
            CapturePill::Recording => {
                let b = Rect::from_min_max(geo.px(pos2(x + 70.0, y + 4.0)), geo.px(pos2(x + 124.0, y + 15.0)));
                painter.rect_filled(b, b.height() / 2.0, BLUE);
                painter.circle_filled(pos2(b.left() + 7.0 * k, b.center().y), 2.2 * k, WHITE);
                theme::text(painter, pos2(b.center().x + 4.0 * k, b.center().y), Align2::CENTER_CENTER, "GRAVANDO", small_font, WHITE, 0.0);
            }
            CapturePill::Frozen => {
                let b = Rect::from_min_max(geo.px(pos2(x + 70.0, y + 4.0)), geo.px(pos2(x + 128.0, y + 15.0)));
                painter.rect(b, b.height() / 2.0, BLUE_TINT, Stroke::new(0.8 * k, BLUE), StrokeKind::Middle);
                icons::snowflake(painter, pos2(b.left() + 7.0 * k, b.center().y), 3.0 * k, BLUE);
                theme::text(painter, pos2(b.center().x + 4.0 * k, b.center().y), Align2::CENTER_CENTER, "CONGELADO", small_font, BLUE, 0.0);
            }
            CapturePill::Free => {}
        }
        theme::text(painter, geo.px(pos2(x + 150.0, y + 9.0)), Align2::LEFT_CENTER, "VINTAGE", title_font, INK, 8.5 * k * 0.1);
        let sw = Rect::from_min_max(geo.px(pos2(x + 200.0, y + 4.0)), geo.px(pos2(x + 220.0, y + 14.0)));
        paint_switch(painter, sw, patch.vintage);
    }

    let label_font = theme::mono(7.0 * k);
    for &kn in drawn_knobs(m.kind) {
        let Some((cu, kr)) = knob_center(m, kn) else { continue };
        let c = geo.px(cu);
        let v = m.values.get(kn as usize).copied().unwrap_or(0.0);
        if let Some(l) = patch.links.iter().find(|l| l.dst == m.id && l.knob == kn) {
            painter.circle_stroke(c, (kr + 4.0) * k, Stroke::new(1.3 * k, BLUE));
            theme::text(painter, geo.px(pos2(cu.x - kr - 6.0, cu.y - kr - 1.5)), Align2::CENTER_CENTER, link_letter(l.source), theme::mono(7.0 * k), BLUE, 0.0);
        }
        if let Some(mc) = patch.mods.iter().rev().find(|c| c.dst == m.id && c.knob == kn) {
            // Arco do "quanto": do valor base até base + quanto.
            let a0 = knob_angle(v);
            let a1 = knob_angle((v + mc.amount).clamp(0.0, 1.0));
            let rr = (kr + 2.5) * k;
            let n = 16;
            let pts: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let a = a0 + (a1 - a0) * i as f32 / n as f32;
                    c + vec2(a.sin(), -a.cos()) * rr
                })
                .collect();
            if (a1 - a0).abs() < 0.05 {
                painter.circle_filled(pts[0], 1.2 * k, BLUE);
            } else {
                painter.add(Shape::line(pts, Stroke::new(1.6 * k, alpha(BLUE, 0.9))));
            }
        }
        paint_moon(painter, c, kr * 2.0 * k, v);
        let lbl = m.kind.knobs().get(kn as usize).map(|s| s.label).unwrap_or("");
        theme::text(painter, geo.px(pos2(cu.x, cu.y + kr + 6.5)), Align2::CENTER_CENTER, lbl, label_font.clone(), SMALL_TEXT, 0.0);
    }

    if m.kind == ModuleKind::Lfo {
        // M96 12 q4 -7 8 0 t8 0 t8 0
        let mut pts = Vec::with_capacity(3 * 8 + 1);
        let mut sx = x + 96.0;
        for i in 0..3 {
            let cy = if i % 2 == 0 { y + 5.0 } else { y + 19.0 };
            for j in 0..=8 {
                if i > 0 && j == 0 {
                    continue;
                }
                let t = j as f32 / 8.0;
                let u = 1.0 - t;
                let px = u * u * sx + 2.0 * u * t * (sx + 4.0) + t * t * (sx + 8.0);
                let py = u * u * (y + 12.0) + 2.0 * u * t * cy + t * t * (y + 12.0);
                pts.push(geo.px(pos2(px, py)));
            }
            sx += 8.0;
        }
        painter.add(Shape::line(pts, Stroke::new(1.2 * k, BLUE)));
    } else if m.kind == ModuleKind::Follow {
        let v0 = m.values.first().copied().unwrap_or(0.0);
        let bg = Rect::from_min_max(geo.px(pos2(x + 96.0, y + 6.0)), geo.px(pos2(x + 122.0, y + 11.0)));
        painter.rect_filled(bg, 2.5 * k, BLUE_TINT);
        let fg = Rect::from_min_max(geo.px(pos2(x + 96.0, y + 6.0)), geo.px(pos2(x + 96.0 + 8.0 + v0 * 18.0, y + 11.0)));
        painter.rect_filled(fg, 2.5 * k, BLUE);
    }
}
