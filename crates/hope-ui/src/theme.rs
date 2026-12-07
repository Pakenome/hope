//! Cores, fontes e ajudantes de texto (spec §5.1).

use nih_plug_egui::egui::{
    self, text::LayoutJob, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect,
    TextFormat,
};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(0xf7, 0xf7, 0xf4);
pub const BORDER: Color32 = Color32::from_rgb(0xd6, 0xd6, 0xcf);
pub const INK: Color32 = Color32::from_rgb(0x11, 0x11, 0x11);
pub const BLUE: Color32 = Color32::from_rgb(0x1f, 0x6b, 0xff);
pub const YELLOW: Color32 = Color32::from_rgb(0xff, 0xd8, 0x2a);

/// Tons secundários tirados do protótipo.
pub const LINE: Color32 = Color32::from_rgb(0xd4, 0xd4, 0xcc); // borda de pílulas e botões
pub const BOX_LINE: Color32 = Color32::from_rgb(0xd0, 0xd0, 0xc8);
pub const BLUE_TINT: Color32 = Color32::from_rgb(0xee, 0xf3, 0xff);
pub const BLUE_HALO: Color32 = Color32::from_rgb(0xdb, 0xe6, 0xff);
pub const RED: Color32 = Color32::from_rgb(0xee, 0x33, 0x33);
pub const GREY_TEXT: Color32 = Color32::from_rgb(0x55, 0x55, 0x55);
pub const KNOB_TEXT: Color32 = Color32::from_rgb(0x44, 0x44, 0x44);
pub const FAINT_TEXT: Color32 = Color32::from_rgb(0x99, 0x99, 0x99);
pub const SMALL_TEXT: Color32 = Color32::from_rgb(0x77, 0x77, 0x77);
pub const SWITCH_OFF: Color32 = Color32::from_rgb(0xdd, 0xdd, 0xdd);
pub const WHITE: Color32 = Color32::WHITE;

const PINYON: &[u8] = include_bytes!("../assets/PinyonScript-Regular.ttf");
const POPPINS_XB: &[u8] = include_bytes!("../assets/Poppins-ExtraBold.ttf");
const PLEX_MONO_SB: &[u8] = include_bytes!("../assets/IBMPlexMono-SemiBold.ttf");

/// Monoespaçada semibold das legendas (IBM Plex Mono SemiBold, OFL).
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("hope-mono".into()))
}
/// Sans extra-bold da palavra "hope" (Poppins ExtraBold, OFL).
pub fn title(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("hope-title".into()))
}
/// Caligrafia da assinatura (Pinyon Script, OFL).
pub fn script(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("hope-script".into()))
}

/// Instala as três fontes embutidas, mantendo as fontes padrão do egui como reserva
/// (para glifos como ◀ ▶ ❄ que as fontes embutidas não têm).
pub fn install_fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    defs.font_data.insert("hope-pinyon".into(), Arc::new(FontData::from_static(PINYON)));
    defs.font_data.insert("hope-poppins".into(), Arc::new(FontData::from_static(POPPINS_XB)));
    defs.font_data.insert("hope-plex".into(), Arc::new(FontData::from_static(PLEX_MONO_SB)));

    let mut fallback: Vec<String> = defs.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    for f in defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default() {
        if !fallback.contains(&f) {
            fallback.push(f);
        }
    }
    let fam = |first: &str| {
        let mut v = vec![first.to_string()];
        v.extend(fallback.iter().cloned());
        v
    };
    defs.families.insert(FontFamily::Name("hope-mono".into()), fam("hope-plex"));
    defs.families.insert(FontFamily::Name("hope-title".into()), fam("hope-poppins"));
    defs.families.insert(FontFamily::Name("hope-script".into()), fam("hope-pinyon"));
    ctx.set_fonts(defs);
}

/// Pinta texto numa linha, com espaçamento entre letras (em px), alinhado em `pos`.
/// Devolve o retângulo ocupado.
pub fn text(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    s: &str,
    font: FontId,
    color: Color32,
    letter_spacing: f32,
) -> Rect {
    let galley = if letter_spacing == 0.0 {
        painter.layout_no_wrap(s.to_owned(), font, color)
    } else {
        let mut job = LayoutJob::default();
        job.append(
            s,
            0.0,
            TextFormat { font_id: font, color, extra_letter_spacing: letter_spacing, ..Default::default() },
        );
        painter.layout_job(job)
    };
    // O espaçamento extra também entra depois da última letra; tira para centralizar certo.
    let mut size = galley.size();
    size.x -= letter_spacing.max(0.0);
    let rect = align.anchor_size(pos, size);
    painter.galley(rect.min, galley, color);
    rect
}

/// Largura que um texto ocuparia (mesmas regras de [`text`]).
pub fn text_width(painter: &Painter, s: &str, font: FontId, letter_spacing: f32) -> f32 {
    let galley = if letter_spacing == 0.0 {
        painter.layout_no_wrap(s.to_owned(), font, INK)
    } else {
        let mut job = LayoutJob::default();
        job.append(
            s,
            0.0,
            TextFormat { font_id: font, color: INK, extra_letter_spacing: letter_spacing, ..Default::default() },
        );
        painter.layout_job(job)
    };
    galley.size().x - letter_spacing.max(0.0)
}

/// Cor com alfa (0..1) aplicado, sem pré-multiplicar à mão.
pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Mistura linear entre duas cores opacas.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}
