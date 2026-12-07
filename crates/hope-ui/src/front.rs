//! A frente (spec §5.1), 360×510 px lógicos, tudo centrado num eixo:
//! topo (limão · hope · salvar) → `◀ NOME ▶` → portal → `X → … · Y → …` → pílulas →
//! MIX/VOLUME/PAN/STEREO → "made by Pakenome".

use crate::analyzer::VisFrame;
use crate::icons::{self, lemon_cut_hover, lemon_whole_hover, save_icon};
use crate::knob::{moon_knob, KnobResponse};
use crate::pills::{capture_pill_impl, capture_pill_size, vintage_pill_size, vintage_switch_impl, CapturePill};
use crate::portal::{portal_at, PortalState};
use crate::theme::{self, BLUE, FAINT_TEXT, GREY_TEXT, INK, LINE};
use nih_plug_egui::egui::{pos2, vec2, Align2, CursorIcon, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder};

pub const WIDTH: f32 = 360.0;
pub const FRONT_HEIGHT: f32 = 510.0;
pub const PAD_X: f32 = 18.0;
pub const PAD_TOP: f32 = 14.0;
pub const PAD_BOTTOM: f32 = 8.0;
pub const PORTAL_D: f32 = 170.0;
/// Altura do topo + linha do preset (o mesmo na frente e atrás).
pub const HEADER_H: f32 = 79.0;

pub const MIX_DEFAULT: f32 = 0.72;
/// 0 dB numa faixa linear de −24 a +12 dB.
pub const VOLUME_DEFAULT: f32 = 24.0 / 36.0;
pub const PAN_DEFAULT: f32 = 0.5;
/// 120% numa faixa de 0 a 200%.
pub const STEREO_DEFAULT: f32 = 0.6;

pub fn fmt_mix(v: f32) -> String {
    format!("{}% efeito", (v * 100.0).round() as i32)
}
/// VOLUME normalizado → dB (−24 a +12, linear).
pub fn volume_db(v: f32) -> f32 {
    -24.0 + 36.0 * v.clamp(0.0, 1.0)
}
pub fn fmt_volume(v: f32) -> String {
    let db = volume_db(v);
    let db = if db.abs() < 0.05 { 0.0 } else { db };
    format!("{}{:.1} dB", if db > 0.0 { "+" } else { "" }, db)
}
pub fn fmt_pan(v: f32) -> String {
    let p = ((v - 0.5) * 200.0).round() as i32;
    match p {
        0 => "centro".to_owned(),
        p if p < 0 => format!("E {}", -p),
        p => format!("D {p}"),
    }
}
pub fn fmt_stereo(v: f32) -> String {
    format!("{}%", (v * 200.0).round() as i32)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct HeaderOut {
    pub lemon: bool,
    pub prev: bool,
    pub next: bool,
    pub save: bool,
    /// Botão direito no topo (menu de escala), com a posição.
    pub menu: Option<Pos2>,
}

#[derive(Clone, Copy, Default)]
struct HeaderMem {
    save_flash_until: f64,
}

/// Topo e seletor de preset, iguais na frente (`cut = false`) e atrás (`cut = true`).
pub fn header(ui: &mut Ui, origin: Pos2, name: &str, cut: bool, interactive: bool) -> HeaderOut {
    let mut out = HeaderOut::default();
    let id = Id::new(("hope-header", cut));
    let now = ui.input(|i| i.time);
    let mut mem: HeaderMem = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let painter = ui.painter().clone();
    let row = Rect::from_min_size(pos2(origin.x + PAD_X, origin.y + PAD_TOP), vec2(WIDTH - 2.0 * PAD_X, 33.0));

    let lemon_rect = if cut {
        Rect::from_min_size(row.min, vec2(33.0, 33.0))
    } else {
        Rect::from_min_size(row.min, vec2(44.0, 33.0))
    };
    let mut hover = false;
    if interactive {
        let row_resp = ui.interact(row, id.with("row"), Sense::click());
        if row_resp.secondary_clicked() {
            out.menu = row_resp.interact_pointer_pos();
        }
        let r = ui.interact(lemon_rect, id.with("lemon"), Sense::click());
        hover = r.hovered();
        if hover {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        out.lemon = r.clicked();
    }
    let h = ui.ctx().animate_bool_with_time(id.with("lemon-hover"), hover, 0.25);
    if cut {
        lemon_cut_hover(&painter, lemon_rect, h);
    } else {
        lemon_whole_hover(&painter, lemon_rect, h);
    }
    theme::text(
        &painter,
        pos2(lemon_rect.right() + 6.0, row.center().y),
        Align2::LEFT_CENTER,
        "hope",
        theme::title(26.0),
        INK,
        -26.0 * 0.03,
    );

    let save = Rect::from_min_size(pos2(row.right() - 28.0, row.center().y - 13.0), vec2(28.0, 26.0));
    let mut save_hot = false;
    if interactive {
        let r = ui.interact(save, id.with("save"), Sense::click());
        save_hot = r.hovered();
        if save_hot {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if r.clicked() {
            out.save = true;
            mem.save_flash_until = now + 0.6;
        }
    }
    let flash = mem.save_flash_until > now;
    if flash {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
    painter.rect_stroke(save, 8.0, Stroke::new(1.0f32, if flash || save_hot { BLUE } else { LINE }), StrokeKind::Inside);
    save_icon(&painter, Rect::from_center_size(save.center(), vec2(16.0, 16.0)));

    // ◀ NOME ▶ — 190 px, nome centrado exatamente entre as setas.
    let pr = Rect::from_center_size(pos2(origin.x + WIDTH / 2.0, origin.y + 67.0), vec2(190.0, 20.0));
    let left = Rect::from_min_size(pr.min, vec2(24.0, 20.0));
    let right = Rect::from_min_size(pos2(pr.right() - 24.0, pr.top()), vec2(24.0, 20.0));
    for (r, dir) in [(left, -1.0f32), (right, 1.0)] {
        let mut hot = false;
        if interactive {
            let resp = ui.interact(r, id.with(("arrow", dir as i32)), Sense::click());
            hot = resp.hovered();
            if hot {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if resp.clicked() {
                if dir < 0.0 {
                    out.prev = true;
                } else {
                    out.next = true;
                }
            }
        }
        icons::arrow(&painter, r.center(), 8.0, dir, if hot { BLUE } else { INK });
    }
    let upper = name.to_uppercase();
    theme::text(&painter, pr.center(), Align2::CENTER_CENTER, &upper, theme::mono(10.0), GREY_TEXT, 1.0);
    ui.data_mut(|d| d.insert_temp(id, mem));
    out
}

/// "made by Pakenome", centrada em `center`.
pub fn signature(ui: &Ui, center: Pos2, size: f32) {
    theme::text(ui.painter(), center, Align2::CENTER_CENTER, "made by Pakenome", theme::script(size), INK, 0.0);
}

/// O que a frente mostra e edita. Valores normalizados 0..1.
#[derive(Clone, Debug, PartialEq)]
pub struct FrontModel {
    pub preset_name: String,
    pub portal: PortalState,
    pub mix: f32,
    pub volume: f32,
    pub pan: f32,
    pub stereo: f32,
    pub capture: CapturePill,
    /// CAPTURAR e VINTAGE apagados quando o patch não tem RESAMPLE.
    pub capture_enabled: bool,
    /// Texto depois de `X → ` e `Y → ` (ex.: "granular tam").
    pub x_target: String,
    pub y_target: String,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FrontOut {
    pub header: HeaderOut,
    pub xy_changed: bool,
    pub capture_clicked: bool,
    pub vintage_clicked: bool,
    /// MIX, VOLUME, PAN, STEREO.
    pub knobs: [KnobResponse; 4],
    /// Botão direito no portal (menu de qualidade), com a posição.
    pub portal_menu: Option<Pos2>,
}

/// Desenha a frente com o canto superior esquerdo em `origin`.
pub fn front(ui: &mut Ui, origin: Pos2, m: &mut FrontModel, vis: &VisFrame, time: f64, interactive: bool) -> FrontOut {
    let mut out = FrontOut { header: header(ui, origin, &m.preset_name, false, interactive), ..Default::default() };
    let o = origin;

    // Portal, centrado no espaço entre o preset e a linha do X/Y.
    let pc = pos2(o.x + WIDTH / 2.0, o.y + (79.0 + 352.5) / 2.0);
    let prect = Rect::from_center_size(pc, vec2(PORTAL_D, PORTAL_D));
    let pr = portal_at(ui, prect, &mut m.portal, vis, time, interactive);
    out.xy_changed = pr.xy_changed;
    if pr.context_menu {
        out.portal_menu = ui.input(|i| i.pointer.interact_pos());
    }

    let painter = ui.painter().clone();
    let info = format!("X → {}   ·   Y → {}", m.x_target, m.y_target);
    theme::text(&painter, pos2(pc.x, o.y + 354.5), Align2::CENTER_CENTER, &info, theme::mono(8.5), FAINT_TEXT, 8.5 * 0.08);

    // Pílulas.
    let cs = capture_pill_size(&painter, m.capture);
    let vs = vintage_pill_size(&painter);
    let total = cs.x + 10.0 + vs.x;
    let left = pc.x - total / 2.0;
    let py = o.y + 368.5;
    let crect = Rect::from_min_size(pos2(left, py), cs);
    let vrect = Rect::from_min_size(pos2(left + cs.x + 10.0, py), vs);
    out.capture_clicked = capture_pill_impl(ui, crect, m.capture, m.capture_enabled, interactive);
    let mut vin = m.portal.vintage;
    out.vintage_clicked = vintage_switch_impl(ui, vrect, &mut vin, m.capture_enabled, interactive);
    m.portal.vintage = vin;

    // Knobs: quatro colunas de 72 px com "space-around" em 324 px.
    let names = ["MIX", "VOLUME", "PAN", "STEREO"];
    let defaults = [MIX_DEFAULT, VOLUME_DEFAULT, PAN_DEFAULT, STEREO_DEFAULT];
    let fmts: [&dyn Fn(f32) -> String; 4] = [&fmt_mix, &fmt_volume, &fmt_pan, &fmt_stereo];
    let vals: [&mut f32; 4] = [&mut m.mix, &mut m.volume, &mut m.pan, &mut m.stereo];
    let inner_w = WIDTH - 2.0 * PAD_X;
    let gap = (inner_w - 4.0 * 72.0) / 8.0;
    for (i, v) in vals.into_iter().enumerate() {
        let x = o.x + PAD_X + gap + i as f32 * (72.0 + 2.0 * gap);
        let r = Rect::from_min_size(pos2(x, o.y + 406.5), vec2(72.0, 61.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(r).id_salt(("hope-front-knob", i)));
        if interactive {
            out.knobs[i] = moon_knob(&mut child, v, defaults[i], 46.0, names[i], fmts[i]);
        } else {
            // Só desenho (durante a cortina): mesma aparência, sem interação.
            let c = pos2(r.center().x, r.top() + 23.0);
            crate::knob::paint_moon(&painter, c, 46.0, *v);
            theme::text(&painter, pos2(c.x, r.top() + 46.0 + 4.0 + 5.5), Align2::CENTER_CENTER, names[i], theme::mono(8.5), theme::KNOB_TEXT, 8.5 * 0.12);
        }
    }

    signature(ui, pos2(pc.x, o.y + FRONT_HEIGHT - PAD_BOTTOM - 16.0), 26.0);
    out
}
