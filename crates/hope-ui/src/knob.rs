//! O knob: círculo preto com uma lua crescente azul que gira de −135° a +135°.

use crate::theme::{self, BLUE, INK, KNOB_TEXT};
use nih_plug_egui::egui::{vec2, Align2, CursorIcon, Id, Painter, Pos2, Sense, Ui, Vec2};

/// Curso inteiro do knob, em px de arraste vertical.
pub const DRAG_TRAVEL_PX: f32 = 150.0;

/// Ângulo do marcador, em radianos: 0 → −135°, 1 → +135° (0 rad = para cima).
pub fn knob_angle(value: f32) -> f32 {
    (-135.0 + 270.0 * value.clamp(0.0, 1.0)).to_radians()
}

/// Novo valor depois de arrastar `dy_px` (positivo = para baixo) a partir de `start`.
/// 150 px = curso inteiro. Sempre dentro de 0..1.
pub fn drag_to_value(start: f32, dy_px: f32) -> f32 {
    let v = start - dy_px / DRAG_TRAVEL_PX;
    if v.is_nan() {
        return start.clamp(0.0, 1.0);
    }
    v.clamp(0.0, 1.0)
}

/// Pinta só o knob (sem interação), com diâmetro `d`.
pub fn paint_moon(painter: &Painter, center: Pos2, d: f32, value: f32) {
    let r = d * 0.5 - 1.0;
    painter.circle_filled(center, r, INK);
    let a = knob_angle(value);
    let (s, c) = a.sin_cos();
    // Gira um ponto (x, y) do desenho "em pé" pelo ângulo do knob.
    let rot = |x: f32, y: f32| center + vec2(x * c - y * s, x * s + y * c);
    painter.circle_filled(rot(0.0, -r * 0.55), r * 0.26, BLUE);
    painter.circle_filled(rot(r * 0.1, -r * 0.6), r * 0.22, INK);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KnobResponse {
    /// O valor mudou neste quadro (arraste ou dois cliques).
    pub changed: bool,
    /// Dois cliques: voltou ao `default`.
    pub reset: bool,
    /// Botão direito no knob.
    pub context_menu: bool,
}

#[derive(Clone, Copy, Default)]
struct KnobMem {
    start: f32,
    /// Mostrar o valor em azul até este instante (depois dos dois cliques).
    show_until: f64,
}

/// Knob da frente: lua de `diameter` px com a legenda embaixo (o valor em azul durante o arraste).
/// Arrastar para cima/baixo muda o valor; dois cliques voltam a `default`.
pub fn moon_knob(
    ui: &mut Ui,
    value: &mut f32,
    default: f32,
    diameter: f32,
    label: &str,
    format: &dyn Fn(f32) -> String,
) -> KnobResponse {
    let size = Vec2::new(diameter + 26.0, diameter + 4.0 + 11.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let id: Id = resp.id;
    let now = ui.input(|i| i.time);
    let mut mem: KnobMem = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let mut out = KnobResponse::default();

    if resp.drag_started() {
        mem.start = *value;
    }
    if resp.dragged() {
        if let (Some(origin), Some(p)) = (ui.input(|i| i.pointer.press_origin()), resp.interact_pointer_pos()) {
            let v = drag_to_value(mem.start, p.y - origin.y);
            if v != *value {
                *value = v;
                out.changed = true;
            }
        }
    }
    if resp.double_clicked() {
        *value = default;
        out.changed = true;
        out.reset = true;
        mem.show_until = now + 0.7;
    }
    if resp.secondary_clicked() {
        out.context_menu = true;
    }
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
    }
    let showing = mem.show_until > now;
    if showing {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
    ui.data_mut(|d| d.insert_temp(id, mem));

    let painter = ui.painter();
    let c = Pos2::new(rect.center().x, rect.top() + diameter * 0.5);
    paint_moon(painter, c, diameter, *value);
    let ly = rect.top() + diameter + 4.0 + 5.5;
    let active = resp.dragged() || showing;
    let (txt, col) = if active { (format(*value), BLUE) } else { (label.to_owned(), KNOB_TEXT) };
    theme::text(painter, Pos2::new(c.x, ly), Align2::CENTER_CENTER, &txt, theme::mono(8.5), col, 8.5 * 0.12);
    out
}
