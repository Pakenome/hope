//! Ícones desenhados com formas do egui: o limão (versão B, folha preta, de
//! `docs/design/limao.html`), o disquete de salvar, as setas e o floco de neve.

use crate::theme::{alpha, BLUE, INK, YELLOW};
use nih_plug_egui::egui::{epaint::Mesh, Color32, Painter, Pos2, Rect, Shape, Stroke};
use std::f32::consts::PI;

const Y2: Color32 = Color32::from_rgb(0xf3, 0xbf, 0x00);
const PITH: Color32 = Color32::from_rgb(0xff, 0xfb, 0xea);
const PULP: Color32 = Color32::from_rgb(0xff, 0xe7, 0x66);
// Versão B: folha preta, nervura branca, semente creme.
const LEAF: Color32 = INK;
const VEIN: Color32 = Color32::WHITE;
const SEED: Color32 = PITH;

/// Transformação afim 2D: x' = a·x + c·y + e, y' = b·x + d·y + f.
#[derive(Clone, Copy)]
struct Tf {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Tf {
    fn translate(x: f32, y: f32) -> Tf {
        Tf { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: x, f: y }
    }
    fn scale(s: f32) -> Tf {
        Tf { a: s, b: 0.0, c: 0.0, d: s, e: 0.0, f: 0.0 }
    }
    /// Rotação em graus, no sentido do SVG (horário com y para baixo), em torno de (cx, cy).
    fn rotate_about(deg: f32, cx: f32, cy: f32) -> Tf {
        let (s, c) = deg.to_radians().sin_cos();
        Tf::translate(cx, cy).then_before(Tf { a: c, b: s, c: -s, d: c, e: 0.0, f: 0.0 }).then_before(Tf::translate(-cx, -cy))
    }
    /// `self ∘ inner`: aplica `inner` primeiro, depois `self`.
    fn then_before(self, inner: Tf) -> Tf {
        Tf {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }
    fn p(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }
    /// Fator de escala médio (para espessura de traço).
    fn k(&self) -> f32 {
        ((self.a * self.d - self.b * self.c).abs()).sqrt()
    }
}

/// Amostra uma cúbica (sem o ponto inicial) em `n` passos.
fn cubic(out: &mut Vec<(f32, f32)>, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), n: usize) {
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let u = 1.0 - t;
        let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        out.push((
            w0 * p0.0 + w1 * p1.0 + w2 * p2.0 + w3 * p3.0,
            w0 * p0.1 + w1 * p1.1 + w2 * p2.1 + w3 * p3.1,
        ));
    }
}

/// Caminho feito só de cúbicas: começa em `start`, cada item é (c1, c2, fim).
fn path(start: (f32, f32), segs: &[((f32, f32), (f32, f32), (f32, f32))], n: usize) -> Vec<(f32, f32)> {
    let mut v = Vec::with_capacity(1 + segs.len() * n);
    v.push(start);
    let mut cur = start;
    for &(c1, c2, end) in segs {
        cubic(&mut v, cur, c1, c2, end, n);
        cur = end;
    }
    v
}

fn map(tf: &Tf, pts: &[(f32, f32)]) -> Vec<Pos2> {
    pts.iter().map(|&(x, y)| tf.p(x, y)).collect()
}

/// Preenche um polígono em forma de estrela (todo raio a partir de `center` cruza a borda uma vez)
/// com um leque de triângulos. Serve para formas não convexas como o contorno do limão.
fn fill_star(painter: &Painter, center: Pos2, pts: &[Pos2], color: Color32) {
    let mut mesh = Mesh::default();
    mesh.reserve_vertices(pts.len() + 1);
    mesh.reserve_triangles(pts.len());
    mesh.colored_vertex(center, color);
    for p in pts {
        mesh.colored_vertex(*p, color);
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(Shape::mesh(mesh));
}

/// Preenche a faixa entre duas curvas com o mesmo número de pontos.
fn fill_strip(painter: &Painter, a: &[Pos2], b: &[Pos2], color: Color32) {
    let n = a.len().min(b.len());
    if n < 2 {
        return;
    }
    let mut mesh = Mesh::default();
    for i in 0..n {
        mesh.colored_vertex(a[i], color);
        mesh.colored_vertex(b[i], color);
    }
    for i in 0..(n as u32 - 1) {
        let (a0, b0, a1, b1) = (2 * i, 2 * i + 1, 2 * i + 2, 2 * i + 3);
        mesh.add_triangle(a0, a1, b0);
        mesh.add_triangle(b0, a1, b1);
    }
    painter.add(Shape::mesh(mesh));
}

fn ellipse(tf: &Tf, cx: f32, cy: f32, rx: f32, ry: f32, rot_deg: f32) -> Vec<Pos2> {
    let (s, c) = rot_deg.to_radians().sin_cos();
    (0..16)
        .map(|i| {
            let t = i as f32 / 16.0 * 2.0 * PI;
            let (x, y) = (rx * t.cos(), ry * t.sin());
            tf.p(cx + x * c - y * s, cy + x * s + y * c)
        })
        .collect()
}

fn round_line(painter: &Painter, pts: Vec<Pos2>, width: f32, color: Color32) {
    if let (Some(a), Some(b)) = (pts.first().copied(), pts.last().copied()) {
        painter.circle_filled(a, width * 0.5, color);
        painter.circle_filled(b, width * 0.5, color);
    }
    painter.add(Shape::line(pts, Stroke::new(width, color)));
}

/// Encaixa um viewBox `vw×vh` centralizado em `rect`, com rotação/escala extra em torno do centro
/// (o efeito de hover do protótipo: `rotate(-10deg) scale(1.1)`).
fn fit(rect: Rect, vw: f32, vh: f32, hover_rot: f32, hover_scale: f32) -> Tf {
    let s = (rect.width() / vw).min(rect.height() / vh);
    let c = rect.center();
    let base = Tf::translate(c.x - vw * s * 0.5, c.y - vh * s * 0.5).then_before(Tf::scale(s));
    Tf::rotate_about(hover_rot, c.x, c.y)
        .then_before(Tf::translate(c.x, c.y))
        .then_before(Tf::scale(hover_scale))
        .then_before(Tf::translate(-c.x, -c.y))
        .then_before(base)
}

/// Limão inteiro, versão B (folha preta). Abre a parte de trás.
pub fn lemon_whole(painter: &Painter, rect: Rect) {
    lemon_whole_hover(painter, rect, 0.0)
}

/// `hover` 0..1 aplica o giro de −10° e a escala de 1,1 do protótipo.
pub fn lemon_whole_hover(painter: &Painter, rect: Rect, hover: f32) {
    let tf = fit(rect, 130.0, 90.0, -10.0 * hover, 1.0 + 0.1 * hover).then_before(Tf::rotate_about(-8.0, 62.0, 46.0));
    let k = tf.k();

    let body = path(
        (8.0, 48.0),
        &[
            ((8.0, 45.0), (10.0, 43.0), (13.0, 42.5)),
            ((18.0, 27.0), (37.0, 15.0), (60.0, 15.0)),
            ((82.0, 15.0), (100.0, 25.0), (107.0, 40.0)),
            ((111.0, 40.5), (114.0, 42.5), (114.0, 45.5)),
            ((114.0, 48.5), (111.0, 50.5), (107.5, 51.0)),
            ((101.0, 66.0), (83.0, 77.0), (60.0, 77.0)),
            ((37.0, 77.0), (19.0, 67.0), (13.5, 54.0)),
            ((10.5, 53.5), (8.0, 51.0), (8.0, 48.0)),
        ],
        8,
    );
    let mut body_px = map(&tf, &body);
    body_px.pop(); // o último ponto repete o primeiro
    fill_star(painter, tf.p(61.0, 46.0), &body_px, YELLOW);

    // Sombra chapada (meia-lua de baixo).
    let outer = path((17.0, 55.0), &[((25.0, 67.0), (41.0, 73.0), (60.0, 73.0)), ((80.0, 73.0), (96.0, 64.0), (103.0, 51.0))], 8);
    let mut inner = path((103.0, 51.0), &[((92.0, 61.0), (78.0, 66.0), (60.0, 66.0)), ((42.0, 66.0), (27.0, 62.0), (17.0, 55.0))], 8);
    inner.reverse();
    fill_strip(painter, &map(&tf, &outer), &map(&tf, &inner), Y2);

    for (x, y, r) in [(40.0, 45.0, 1.3), (52.0, 38.0, 1.1), (70.0, 44.0, 1.3), (84.0, 36.0, 1.1), (62.0, 54.0, 1.2), (88.0, 52.0, 1.1), (30.0, 38.0, 1.0)] {
        painter.circle_filled(tf.p(x, y), r * k, Y2);
    }
    // Brilho.
    let shine = path((29.0, 33.0), &[((36.0, 26.0), (46.0, 22.0), (57.0, 21.5))], 8);
    round_line(painter, map(&tf, &shine), 4.5 * k, Color32::WHITE);
    painter.circle_filled(tf.p(66.0, 21.5), 2.3 * k, Color32::WHITE);

    // Contorno.
    painter.add(Shape::closed_line(body_px, Stroke::new(4.5 * k, INK)));

    // Folha preta com nervura branca.
    let mut leaf = map(&tf, &path((108.0, 41.0), &[((106.0, 27.0), (115.0, 15.0), (127.0, 12.0)), ((129.0, 26.0), (121.0, 38.0), (108.0, 41.0))], 8));
    leaf.pop();
    painter.add(Shape::convex_polygon(leaf, LEAF, Stroke::new(4.0 * k, INK)));
    let vein = path((110.0, 38.0), &[((114.0, 30.0), (119.0, 22.0), (124.0, 16.0))], 8);
    round_line(painter, map(&tf, &vein), 2.2 * k, VEIN);
}

/// Limão cortado (gomos, parte branca e sementes). Fecha a parte de trás.
pub fn lemon_cut(painter: &Painter, rect: Rect) {
    lemon_cut_hover(painter, rect, 0.0)
}

pub fn lemon_cut_hover(painter: &Painter, rect: Rect, hover: f32) {
    let tf = fit(rect, 100.0, 100.0, -10.0 * hover, 1.0 + 0.1 * hover);
    let k = tf.k();
    let c = tf.p(50.0, 50.0);
    let pp = |r: f32, deg: f32| {
        let a = deg.to_radians();
        (50.0 + r * a.cos(), 50.0 + r * a.sin())
    };

    painter.circle(c, 44.0 * k, YELLOW, Stroke::new(4.5 * k, INK));
    // Brilho: arco de 90° (topo → direita), deslocado 3 para baixo e girado −150°.
    let arc_tf = tf.then_before(Tf::rotate_about(-150.0, 50.0, 50.0)).then_before(Tf::translate(0.0, 3.0));
    let arc: Vec<Pos2> = (0..=12)
        .map(|i| {
            let a = (-90.0 + 90.0 * i as f32 / 12.0f32).to_radians();
            arc_tf.p(50.0 + 44.0 * a.cos(), 50.0 + 44.0 * a.sin())
        })
        .collect();
    round_line(painter, arc, 3.0 * k, alpha(Color32::WHITE, 0.55));

    painter.circle(c, 37.0 * k, PITH, Stroke::new(2.4 * k, INK));
    for i in 0..9 {
        let a0 = i as f32 * 40.0 - 90.0 + 3.5;
        let a1 = (i + 1) as f32 * 40.0 - 90.0 - 3.5;
        let mut seg = Vec::with_capacity(12);
        seg.push(pp(7.0, a1 - 9.0));
        seg.push(pp(7.0, a0 + 9.0));
        for j in 0..=8 {
            seg.push(pp(31.0, a0 + (a1 - a0) * j as f32 / 8.0));
        }
        painter.add(Shape::convex_polygon(map(&tf, &seg), PULP, Stroke::new(2.2 * k, INK)));
        let mid = (a0 + a1) / 2.0 - 6.0;
        let (hx, hy) = pp(22.0, mid);
        painter.add(Shape::convex_polygon(ellipse(&tf, hx, hy, 3.2, 1.3, mid + 90.0), alpha(Color32::WHITE, 0.9), Stroke::NONE));
    }
    for a in [-70.0f32, 130.0] {
        let (x, y) = pp(13.0, a);
        painter.add(Shape::convex_polygon(ellipse(&tf, x, y, 2.4, 4.0, a + 90.0), SEED, Stroke::new(1.6 * k, INK)));
    }
    painter.circle(c, 3.2 * k, PITH, Stroke::new(1.6 * k, INK));
}

/// Ícone de salvar (16×16 no protótipo): disquete preto com etiqueta azul.
pub fn save_icon(painter: &Painter, rect: Rect) {
    let tf = fit(rect, 16.0, 16.0, 0.0, 1.0);
    let k = tf.k();
    let outline = vec![tf.p(3.0, 2.0), tf.p(11.0, 2.0), tf.p(14.0, 5.0), tf.p(14.0, 14.0), tf.p(2.0, 14.0), tf.p(2.0, 2.0)];
    painter.add(Shape::closed_line(outline, Stroke::new(1.5 * k, INK)));
    painter.rect_filled(Rect::from_min_max(tf.p(5.0, 2.0), tf.p(10.0, 6.0)), 0.0, INK);
    painter.rect_stroke(
        Rect::from_min_max(tf.p(5.0, 9.0), tf.p(11.0, 13.0)),
        0.5 * k,
        Stroke::new(1.3 * k, BLUE),
        nih_plug_egui::egui::StrokeKind::Middle,
    );
}

/// Setinha cheia ◀ (dir = -1) ou ▶ (dir = 1).
pub fn arrow(painter: &Painter, center: Pos2, size: f32, dir: f32, color: Color32) {
    let h = size * 0.5;
    let w = size * 0.45;
    let pts = vec![
        Pos2::new(center.x + dir * w, center.y),
        Pos2::new(center.x - dir * w, center.y + h),
        Pos2::new(center.x - dir * w, center.y - h),
    ];
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Floco de neve ❄ desenhado (não depende de a fonte ter o glifo).
pub fn snowflake(painter: &Painter, center: Pos2, r: f32, color: Color32) {
    let st = Stroke::new((r * 0.22).max(0.9), color);
    for i in 0..3 {
        let a = i as f32 * PI / 3.0 + PI / 2.0;
        let d = nih_plug_egui::egui::vec2(a.cos(), a.sin()) * r;
        painter.line_segment([center - d, center + d], st);
        for s in [-1.0f32, 1.0] {
            let tip = center + d * s;
            let back = center + d * s * 0.55;
            let n = nih_plug_egui::egui::vec2(-d.y, d.x) * 0.3;
            painter.line_segment([back + n, tip - d * s * 0.1], st);
            painter.line_segment([back - n, tip - d * s * 0.1], st);
        }
    }
}
