//! As pílulas da frente: ● CAPTURAR (3 estados) e a chave VINTAGE.

use crate::icons;
use crate::theme::{self, BLUE, BLUE_HALO, BLUE_TINT, INK, LINE, SWITCH_OFF, WHITE, YELLOW};
use nih_plug_egui::egui::{Align2, CursorIcon, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CapturePill {
    #[default]
    Free,
    Recording,
    Frozen,
}

impl CapturePill {
    /// O próximo estado a cada clique: livre → gravando → congelado → livre.
    pub fn next(self) -> CapturePill {
        match self {
            CapturePill::Free => CapturePill::Recording,
            CapturePill::Recording => CapturePill::Frozen,
            CapturePill::Frozen => CapturePill::Free,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            CapturePill::Free => "CAPTURAR",
            CapturePill::Recording => "GRAVANDO…",
            CapturePill::Frozen => "CONGELADO", // o ❄ é desenhado antes
        }
    }
}

const PILL_H: f32 = 24.0;
const FONT: f32 = 9.0;
const LS: f32 = 9.0 * 0.12;
const SNOW_W: f32 = 12.0;

pub fn capture_pill_size(painter: &Painter, state: CapturePill) -> Vec2 {
    let mut w = theme::text_width(painter, state.label(), theme::mono(FONT), LS);
    if state == CapturePill::Frozen {
        w += SNOW_W;
    }
    Vec2::new(1.0 + 7.0 + 12.0 + 7.0 + w + 11.0 + 1.0, PILL_H)
}

pub fn vintage_pill_size(painter: &Painter) -> Vec2 {
    let w = theme::text_width(painter, "VINTAGE", theme::mono(FONT), LS);
    Vec2::new(1.0 + 7.0 + 22.0 + 7.0 + w + 11.0 + 1.0, PILL_H)
}

/// Pílula CAPTURAR no lugar indicado. Devolve `true` quando clicada (e habilitada).
pub fn capture_pill_at(ui: &mut Ui, rect: Rect, state: CapturePill, enabled: bool) -> bool {
    capture_pill_impl(ui, rect, state, enabled, true)
}

pub(crate) fn capture_pill_impl(ui: &mut Ui, rect: Rect, state: CapturePill, enabled: bool, interactive: bool) -> bool {
    let sense = if enabled && interactive { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, ui.id().with("hope-capture-pill"), sense);
    let enabled_click = enabled && interactive;
    if enabled_click && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let mut painter = ui.painter().clone();
    if !enabled {
        painter.multiply_opacity(0.35);
    }
    let (border, fg, bg) = match state {
        CapturePill::Free => (LINE, INK, WHITE),
        CapturePill::Recording => (BLUE, BLUE, WHITE),
        CapturePill::Frozen => (BLUE, BLUE, BLUE_TINT),
    };
    painter.rect(rect, 20.0, bg, Stroke::new(1.0f32, border), StrokeKind::Inside);
    let dot = Pos2::new(rect.left() + 1.0 + 7.0 + 6.0, rect.center().y);
    match state {
        CapturePill::Free => {
            painter.circle_filled(dot, 6.0, INK);
        }
        CapturePill::Recording => {
            let t = ui.input(|i| i.time);
            let f = (t % 1.0) as f32;
            let a = 1.0 - 0.65 * (1.0 - (2.0 * f - 1.0).abs());
            painter.circle_filled(dot, 9.0, theme::alpha(BLUE_HALO, a));
            painter.circle_filled(dot, 6.0, theme::alpha(BLUE, a));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
        CapturePill::Frozen => {
            painter.circle_filled(dot, 6.0, BLUE);
        }
    }
    let mut x = dot.x + 6.0 + 7.0;
    if state == CapturePill::Frozen {
        icons::snowflake(&painter, Pos2::new(x + 4.5, rect.center().y), 4.5, fg);
        x += SNOW_W;
    }
    theme::text(&painter, Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, state.label(), theme::mono(FONT), fg, LS);
    enabled_click && resp.clicked()
}

/// Pílula CAPTURAR com tamanho próprio, no fluxo do `ui`.
pub fn capture_pill(ui: &mut Ui, state: CapturePill, enabled: bool) -> bool {
    let size = capture_pill_size(ui.painter(), state);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    capture_pill_at(ui, rect, state, enabled)
}

/// Desenha só a chavinha (22×12 no protótipo) dentro de `rect`.
pub fn paint_switch(painter: &Painter, rect: Rect, on: bool) {
    let h = rect.height();
    painter.rect_filled(rect, h * 0.5, if on { YELLOW } else { SWITCH_OFF });
    let r = h * 0.5 - h / 6.0;
    let cx = if on { rect.right() - h * 0.5 } else { rect.left() + h * 0.5 };
    painter.circle_filled(Pos2::new(cx, rect.center().y), r, INK);
}

/// Chave VINTAGE no lugar indicado. Alterna `on` e devolve `true` quando clicada.
pub fn vintage_switch_at(ui: &mut Ui, rect: Rect, on: &mut bool, enabled: bool) -> bool {
    vintage_switch_impl(ui, rect, on, enabled, true)
}

pub(crate) fn vintage_switch_impl(ui: &mut Ui, rect: Rect, on: &mut bool, enabled: bool, interactive: bool) -> bool {
    let sense = if enabled && interactive { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, ui.id().with("hope-vintage-pill"), sense);
    if enabled && interactive && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let clicked = enabled && interactive && resp.clicked();
    if clicked {
        *on = !*on;
    }
    let mut painter = ui.painter().clone();
    if !enabled {
        painter.multiply_opacity(0.35);
    }
    painter.rect(rect, 20.0, WHITE, Stroke::new(1.0f32, if *on { INK } else { LINE }), StrokeKind::Inside);
    let sw = Rect::from_min_size(Pos2::new(rect.left() + 8.0, rect.center().y - 6.0), Vec2::new(22.0, 12.0));
    paint_switch(&painter, sw, *on);
    theme::text(
        &painter,
        Pos2::new(sw.right() + 7.0, rect.center().y),
        Align2::LEFT_CENTER,
        "VINTAGE",
        theme::mono(FONT),
        INK,
        LS,
    );
    clicked
}

pub fn vintage_switch(ui: &mut Ui, on: &mut bool, enabled: bool) -> bool {
    let size = vintage_pill_size(ui.painter());
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    vintage_switch_at(ui, rect, on, enabled)
}
