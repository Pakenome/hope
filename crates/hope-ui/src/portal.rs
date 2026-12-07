//! O portal (spec §5.4): seis anéis azul/preto sobre uma aquarela azul clara, com a bolinha do X/Y.
//!
//! - Formato dos anéis = espectro (`VisFrame::bands`), num padrão espelhado que se repete
//!   `3 + round(x·4)` vezes ao redor — sempre simétrico.
//! - Cor e intensidade = brilho. Tamanho e força = volume.
//! - Sem blur: a aquarela é uma textura de gradiente radial de 64×64 criada uma vez só.
//! - Por quadro: 6 `Vec<Pos2>` com capacidade exata (uma alocação por anel, exigida pelo egui)
//!   e senos/cossenos tirados de tabelas fixas.

use crate::analyzer::{VisFrame, BANDS};
use crate::theme::{self, alpha, BLUE, INK};
use nih_plug_egui::egui::{
    pos2, Color32, ColorImage, Context, CursorIcon, Id, Painter, Pos2, Rect, Sense, Shape, Stroke, TextureHandle,
    TextureOptions, Ui, Vec2,
};
use std::f32::consts::PI;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AnimQuality {
    /// 30 quadros/s, 80 pontos por anel, aquarela com 3 manchas.
    #[default]
    Full,
    /// 15 quadros/s, 40 pontos por anel, 1 mancha.
    Light,
    /// Desenho parado (anéis redondos), sem pedir quadros novos.
    Off,
}

impl AnimQuality {
    /// Intervalo mínimo entre quadros da animação.
    pub fn frame_interval(self) -> Option<std::time::Duration> {
        match self {
            AnimQuality::Full => Some(std::time::Duration::from_millis(33)),
            AnimQuality::Light => Some(std::time::Duration::from_millis(66)),
            AnimQuality::Off => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortalState {
    /// Bolinha do X/Y, 0..1 em cada eixo (y para baixo). Fica dentro do círculo (ver [`clamp_xy`]).
    pub xy: (f32, f32),
    pub frozen: bool,
    pub vintage: bool,
    pub quality: AnimQuality,
}

impl Default for PortalState {
    fn default() -> Self {
        PortalState { xy: (0.5, 0.5), frozen: false, vintage: false, quality: AnimQuality::Full }
    }
}

pub const RINGS: usize = 6;
/// Raio máximo da bolinha, em fração do lado do portal (igual ao protótipo).
pub const XY_MAX_R: f32 = 0.42;

/// Mantém a bolinha dentro do círculo de raio 0,42 em volta do centro.
pub fn clamp_xy(xy: (f32, f32)) -> (f32, f32) {
    let (x, y) = (if xy.0.is_finite() { xy.0 } else { 0.5 }, if xy.1.is_finite() { xy.1 } else { 0.5 });
    let (dx, dy) = (x - 0.5, y - 0.5);
    let d = (dx * dx + dy * dy).sqrt();
    if d > XY_MAX_R {
        (0.5 + dx / d * XY_MAX_R, 0.5 + dy / d * XY_MAX_R)
    } else {
        (x, y)
    }
}

/// Número de pétalas do padrão: X muda de 3 a 7.
pub fn petals(x: f32) -> usize {
    3 + (x.clamp(0.0, 1.0) * 4.0).round() as usize
}

/// Raio de um ponto do anel `ring` (0..6), em px, para um portal de `diameter`.
/// `band_value`, `level` e `y_amp` em 0..1. Nunca passa de `diameter/2 - 2`.
pub fn ring_radius(band_value: f32, ring: usize, level: f32, y_amp: f32, diameter: f32) -> f32 {
    ring_radius_ex(band_value, ring, level, y_amp, diameter, false)
}

/// Como [`ring_radius`], com o VINTAGE: amplitude em degraus de 5 unidades.
pub fn ring_radius_ex(band_value: f32, ring: usize, level: f32, y_amp: f32, diameter: f32, vintage: bool) -> f32 {
    let f = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    let (band, level, y_amp) = (f(band_value), f(level), f(y_amp));
    let s = ((diameter * 0.5 - 8.0) / 150.0).max(0.0);
    let amp = (4.0 + y_amp * 26.0) * (0.4 + 0.6 * level); // até 30 unidades
    let mut n = band * amp;
    if vintage {
        n = (n / 5.0).round() * 5.0;
    }
    (36.0 + ring.min(RINGS - 1) as f32 * 15.0 + level * 8.0 + n) * s
}

struct Tables {
    full: Vec<(f32, f32)>,
    light: Vec<(f32, f32)>,
    vintage: Vec<(f32, f32)>,
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let mk = |n: usize| {
            (0..n)
                .map(|i| {
                    let a = i as f32 / n as f32 * 2.0 * PI - PI / 2.0;
                    (a.cos(), a.sin())
                })
                .collect()
        };
        Tables { full: mk(80), light: mk(40), vintage: mk(24) }
    })
}

/// Mancha de aquarela: gradiente radial branco → transparente, criado uma vez por contexto.
fn blob_texture(ctx: &Context) -> TextureHandle {
    let id = Id::new("hope-portal-blob");
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return t;
    }
    const N: usize = 64;
    let mut px = Vec::with_capacity(N * N);
    for y in 0..N {
        for x in 0..N {
            let dx = (x as f32 + 0.5) / N as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / N as f32 * 2.0 - 1.0;
            let a = (1.0 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            px.push(Color32::from_white_alpha((a * 255.0) as u8));
        }
    }
    let img = ColorImage { size: [N, N], pixels: px };
    let t = ctx.load_texture("hope-portal-blob", img, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

#[derive(Clone, Copy, Default)]
struct PortalMem {
    /// Tempo e quadro do momento em que congelou (o portal para ali).
    frozen_time: f64,
    frozen_vis: Option<VisFrame>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PortalResponse {
    pub xy_changed: bool,
    pub context_menu: bool,
    /// A bolinha está sendo arrastada.
    pub dragging: bool,
}

/// Portal com a bolinha arrastável. Devolve `true` quando o X/Y mudou.
pub fn portal(ui: &mut Ui, st: &mut PortalState, vis: &VisFrame, time: f64, diameter: f32) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::hover());
    portal_at(ui, rect, st, vis, time, true).xy_changed
}

/// Portal desenhado em `rect` (quadrado). `interactive = false` só desenha.
pub fn portal_at(ui: &mut Ui, rect: Rect, st: &mut PortalState, vis: &VisFrame, time: f64, interactive: bool) -> PortalResponse {
    let mut out = PortalResponse::default();
    let id = ui.id().with("hope-portal");
    if interactive {
        let resp = ui.interact(rect, id, Sense::click_and_drag());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(if resp.dragged() { CursorIcon::Grabbing } else { CursorIcon::Grab });
        }
        if resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down()) {
            if let Some(p) = resp.interact_pointer_pos() {
                let nxy = clamp_xy(((p.x - rect.left()) / rect.width(), (p.y - rect.top()) / rect.height()));
                if nxy != st.xy {
                    st.xy = nxy;
                    out.xy_changed = true;
                }
                out.dragging = true;
            }
        }
        out.context_menu = resp.secondary_clicked();
    }

    let mut mem: PortalMem = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let (t, vis) = if st.frozen {
        let v = *mem.frozen_vis.get_or_insert(*vis);
        if mem.frozen_time == 0.0 {
            mem.frozen_time = time;
        }
        (mem.frozen_time, v)
    } else {
        mem.frozen_time = 0.0;
        mem.frozen_vis = None;
        (time, *vis)
    };
    ui.data_mut(|d| d.insert_temp(id, mem));
    let (t, vis) = if st.quality == AnimQuality::Off { (0.0, VisFrame::default()) } else { (t, vis) };

    paint_portal(&ui.painter().with_clip_rect(rect), rect, st, &vis, t as f32);
    out
}

fn paint_portal(painter: &Painter, rect: Rect, st: &PortalState, vis: &VisFrame, t: f32) {
    let d = rect.width();
    let c = rect.center();
    let unit = d / 170.0; // o protótipo desenha num canvas de 170 px
    let s = ((d * 0.5 - 8.0) / 150.0).max(0.0);
    let (px, py) = clamp_xy(st.xy);
    let lvl = vis.level.clamp(0.0, 1.0);
    let bright = vis.brightness.clamp(0.0, 1.0);

    // Aquarela.
    if st.quality != AnimQuality::Off {
        let tex = blob_texture(painter.ctx());
        let cols: [(Color32, f32); 3] = [
            (Color32::from_rgb(31, 107, 255), 0.55 * (1.4 - 0.8 * bright)),
            (Color32::from_rgb(0, 170, 255), 0.45 * (0.6 + 0.8 * bright)),
            (Color32::from_rgb(120, 170, 255), 0.5),
        ];
        let n = if st.quality == AnimQuality::Light { 1 } else { 3 };
        let strength = 0.3 + 0.45 * lvl;
        for (k, (col, a)) in cols.iter().enumerate().take(n) {
            let kf = k as f32;
            let ang = t * (0.2 + kf * 0.08) + kf * 2.1;
            let rad = (70.0 + lvl * 40.0) * s;
            let x = c.x + ang.cos() * rad * 0.25 + (px - 0.5) * 30.0 * unit;
            let y = c.y + (ang * 1.3).sin() * rad * 0.25 + (py - 0.5) * 30.0 * unit;
            let r = Rect::from_center_size(pos2(x, y), Vec2::splat(rad * 2.0));
            painter.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), alpha(*col, a * strength));
        }
    }

    // Anéis.
    let tab = tables();
    let pts: &[(f32, f32)] = if st.vintage {
        &tab.vintage
    } else if st.quality == AnimQuality::Light {
        &tab.light
    } else {
        &tab.full
    };
    let np = pts.len();
    let pet = petals(px) as f32;
    let y_amp = 1.0 - py;
    let ring_blue = theme::mix(BLUE, Color32::from_rgb(0, 150, 255), bright * 0.7);
    let intensity = 0.75 + 0.25 * bright;
    for k in 0..RINGS {
        let kf = k as f32;
        let mut ring = Vec::with_capacity(np);
        for (i, &(cos, sin)) in pts.iter().enumerate() {
            let mut u = (i as f32 / np as f32 * pet).fract();
            u = if u < 0.5 { u * 2.0 } else { (1.0 - u) * 2.0 };
            // Espectro espelhado, cada anel um pouco "atrasado" para dentro do espectro.
            let f = (u * (BANDS - 1) as f32 - kf).max(0.0);
            let j = f as usize;
            let band = if j >= BANDS - 1 {
                vis.bands[BANDS - 1]
            } else {
                let r = f - j as f32;
                vis.bands[j] * (1.0 - r) + vis.bands[j + 1] * r
            };
            // Uma onda lenta e pequena para o portal não ficar morto no silêncio.
            let wave = ((u * 6.0 - t * 1.2 + kf * 0.6).sin() * 0.5 + 0.5) * (0.25 + 0.75 * lvl);
            let v = band * 0.82 + wave * 0.18;
            let r = ring_radius_ex(v, k, lvl, y_amp, d, st.vintage);
            ring.push(pos2(c.x + r * cos, c.y + r * sin));
        }
        let col = if st.frozen {
            alpha(BLUE, 0.95 - kf * 0.1)
        } else if k % 2 == 1 {
            alpha(INK, (0.75 - kf * 0.08) * intensity)
        } else {
            alpha(ring_blue, (0.95 - kf * 0.1) * intensity)
        };
        painter.add(Shape::closed_line(ring, Stroke::new(1.2f32, col)));
    }

    // Contorno fininho.
    painter.circle_stroke(c, d * 0.5 - 2.0, Stroke::new(1.0f32, alpha(INK, 0.12)));

    // Bolinha do X/Y.
    let p = pos2(rect.left() + px * d, rect.top() + py * d);
    painter.circle_filled(p, 6.0 * unit.max(0.8), INK);
    painter.circle_stroke(p, 10.0 * unit.max(0.8), Stroke::new(1.4f32, BLUE));
}

/// Para testes/vitrine: um quadro falso animado, parecido com um pad + melodia.
pub fn fake_frame(time: f64) -> VisFrame {
    let t = time as f32;
    let mut v = VisFrame::default();
    let breath = 0.5 + 0.35 * (t * 0.7).sin() + 0.15 * (t * 2.3).sin();
    v.level = breath.clamp(0.0, 1.0);
    let centre = 14.0 + 10.0 * (t * 0.25).sin();
    for (b, x) in v.bands.iter_mut().enumerate() {
        let bf = b as f32;
        let pad = (-((bf - centre) / 7.0).powi(2)).exp();
        let mel = (-((bf - (28.0 + 6.0 * (t * 0.9).sin())) / 2.0).powi(2)).exp() * (0.5 + 0.5 * (t * 3.1).sin()).max(0.0);
        *x = ((pad * 0.8 + mel * 0.6) * (0.5 + 0.5 * v.level)).clamp(0.0, 1.0);
    }
    v.brightness = (0.35 + 0.25 * (t * 0.4).sin()).clamp(0.0, 1.0);
    v
}
