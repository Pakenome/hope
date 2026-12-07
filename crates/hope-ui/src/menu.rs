//! Menu flutuante no estilo do protótipo (fundo branco, borda clara, item azul no hover).

use crate::theme::{self, alpha, BLUE, BLUE_TINT, INK, LINE, WHITE};
use nih_plug_egui::egui::{
    pos2, vec2, Align2, Area, Context, CursorIcon, Id, Key, Order, Pos2, Rect, Sense, Stroke, StrokeKind,
};

pub(crate) enum MenuOutcome {
    Open,
    Picked(usize),
    Closed,
}

const ITEM_H: f32 = 21.0;
const FONT: f32 = 9.0;
const LS: f32 = 9.0 * 0.06;

/// Desenha o menu em `pos` (canto superior esquerdo; é empurrado para dentro da janela).
/// `mark` destaca um item (por exemplo, a escala atual).
pub(crate) fn popup_menu(ctx: &Context, id: Id, pos: Pos2, items: &[&str], mark: Option<usize>) -> MenuOutcome {
    let painter = ctx.layer_painter(nih_plug_egui::egui::LayerId::new(Order::Foreground, id));
    let w = items.iter().map(|s| theme::text_width(&painter, s, theme::mono(FONT), LS)).fold(0.0, f32::max) + 24.0;
    let h = items.len() as f32 * ITEM_H;
    let screen = ctx.screen_rect();
    let x = pos.x.min(screen.right() - w - 2.0).max(screen.left() + 2.0);
    let y = pos.y.min(screen.bottom() - h - 2.0).max(screen.top() + 2.0);
    let rect = Rect::from_min_size(pos2(x, y), vec2(w, h));

    let mut picked = None;
    Area::new(id).order(Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
        let (_, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect.translate(vec2(0.0, 3.0)).expand(1.0), 9.0, alpha(INK, 0.06));
        p.rect(rect, 8.0, WHITE, Stroke::new(1.0f32, LINE), StrokeKind::Inside);
        for (i, s) in items.iter().enumerate() {
            let r = Rect::from_min_size(pos2(rect.left(), rect.top() + i as f32 * ITEM_H), vec2(w, ITEM_H));
            let resp = ui.interact(r, id.with(i), Sense::click());
            let hot = resp.hovered();
            if hot {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                p.rect_filled(r.shrink(1.0), 6.0, BLUE_TINT);
            }
            let col = if hot || mark == Some(i) { BLUE } else { INK };
            theme::text(p, pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, s, theme::mono(FONT), col, LS);
            if resp.clicked() {
                picked = Some(i);
            }
        }
    });
    if let Some(i) = picked {
        return MenuOutcome::Picked(i);
    }
    let outside_press = ctx.input(|i| {
        i.pointer.any_pressed() && i.pointer.interact_pos().map(|p| !rect.contains(p)).unwrap_or(true)
    });
    if outside_press || ctx.input(|i| i.key_pressed(Key::Escape)) {
        return MenuOutcome::Closed;
    }
    MenuOutcome::Open
}

/// Avisinho (preto, ou vermelho para erro) perto do ponteiro, como o `.tip` do protótipo.
pub(crate) fn tip(ctx: &Context, at: Pos2, text: &str, red: bool) {
    let painter = ctx.layer_painter(nih_plug_egui::egui::LayerId::new(Order::Tooltip, Id::new("hope-tip")));
    let font = theme::mono(9.0);
    let w = theme::text_width(&painter, text, font.clone(), 0.0) + 14.0;
    let h = 17.0;
    let screen = ctx.screen_rect();
    // transform: translate(-50%, -130%)
    let x = (at.x - w / 2.0).clamp(screen.left() + 2.0, (screen.right() - w - 2.0).max(screen.left() + 2.0));
    let y = (at.y - h * 1.3).max(screen.top() + 2.0);
    let r = Rect::from_min_size(pos2(x, y), vec2(w, h));
    painter.rect_filled(r, 6.0, if red { theme::RED } else { INK });
    theme::text(&painter, r.center(), Align2::CENTER_CENTER, text, font, WHITE, 0.0);
}
