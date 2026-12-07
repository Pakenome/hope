//! hope-ui — a tela do hope, desenhada à mão com egui (via `nih_plug_egui::egui`).
//!
//! Ponto de entrada: [`draw_editor`], chamado a cada quadro pelo editor do plugin.
//!
//! # Como o plugin liga a tela (Tarefa 13)
//!
//! ```ignore
//! // build (uma vez por janela):   hope_ui::theme::install_fonts(ctx);
//! // update (todo quadro):
//! let req = hope_ui::draw_editor(ctx, &mut editor_state, &shared);
//! for ev in req.events {
//!     match ev {
//!         UiEvent::BeginEdit(g)     => setter.begin_set_parameter(param_of(g)),
//!         UiEvent::SetGlobal(g, v)  => setter.set_parameter_normalized(param_of(g), v),
//!         UiEvent::EndEdit(g)       => setter.end_set_parameter(param_of(g)),
//!         UiEvent::Back(BackAction::Changed) => /* compile(&patch) e EngineMsg::Load */,
//!         UiEvent::Back(BackAction::Value { module, knob, value }) => /* EngineMsg::SetValue */,
//!         UiEvent::Back(BackAction::ModAmount { src, dst, knob, amount }) => /* EngineMsg::SetModAmount */,
//!         UiEvent::Back(BackAction::Rejected(_)) => {}
//!         UiEvent::PrevPreset | UiEvent::NextPreset | UiEvent::SavePreset => /* presets */,
//!     }
//! }
//! if let Some((w, h)) = req.size { /* redimensionar: ver WindowRequest */ }
//! ```

pub mod analyzer;
pub mod back;
pub mod curtain;
pub mod front;
pub mod icons;
pub mod knob;
pub mod layout;
mod menu;
pub mod pills;
pub mod portal;
pub mod theme;

pub use analyzer::{Analyzer, VisFrame, BANDS};
pub use back::{back_panel, back_panel_ex, back_panel_height, BackAction, BackOptions};
pub use curtain::{curtain_progress, CURTAIN_SECONDS};
pub use icons::{lemon_cut, lemon_whole};
pub use knob::{drag_to_value, knob_angle, moon_knob, KnobResponse};
pub use layout::{cable_path, content_height, free_spot, jacks, nearest_compatible, Jack, JackKind};
pub use pills::{capture_pill, vintage_switch, CapturePill};
pub use portal::{clamp_xy, portal, ring_radius, AnimQuality, PortalState};

use hope_graph::{LinkSource, ModuleKind, Patch};
use nih_plug_egui::egui::{self, pos2, vec2, Id, Pos2, Rect, Sense, Stroke, UiBuilder};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};

/// Um controle global (parâmetro do host). Todos normalizados 0..1:
/// - `Y`: posição na tela (0 = topo), como `Patch::xy`.
/// - `Capture`: 0.0 livre, 0.5 gravando, 1.0 congelado (enum de 3 valores do nih-plug).
/// - `Vintage`: 0.0 / 1.0.
/// - `Volume`: faixa linear de −24 a +12 dB (0 dB = 2/3). `Stereo`: 0–200% (120% = 0.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Global {
    X,
    Y,
    Mix,
    Volume,
    Pan,
    Stereo,
    Capture,
    Vintage,
    /// 0..8
    Macro(u8),
}

impl Global {
    pub const COUNT: usize = 16;
    pub fn index(self) -> usize {
        match self {
            Global::X => 0,
            Global::Y => 1,
            Global::Mix => 2,
            Global::Volume => 3,
            Global::Pan => 4,
            Global::Stereo => 5,
            Global::Capture => 6,
            Global::Vintage => 7,
            Global::Macro(i) => 8 + (i as usize).min(7),
        }
    }
    pub fn from_index(i: usize) -> Global {
        match i {
            0 => Global::X,
            1 => Global::Y,
            2 => Global::Mix,
            3 => Global::Volume,
            4 => Global::Pan,
            5 => Global::Stereo,
            6 => Global::Capture,
            7 => Global::Vintage,
            i => Global::Macro((i - 8).min(7) as u8),
        }
    }
    /// Valor padrão (normalizado) de cada controle.
    pub fn default_value(self) -> f32 {
        match self {
            Global::X | Global::Y | Global::Pan => 0.5,
            Global::Mix => front::MIX_DEFAULT,
            Global::Volume => front::VOLUME_DEFAULT,
            Global::Stereo => front::STEREO_DEFAULT,
            Global::Capture | Global::Vintage => 0.0,
            Global::Macro(_) => back::MACRO_DEFAULT,
        }
    }
}

pub fn capture_to_normalized(c: CapturePill) -> f32 {
    match c {
        CapturePill::Free => 0.0,
        CapturePill::Recording => 0.5,
        CapturePill::Frozen => 1.0,
    }
}
pub fn capture_from_normalized(v: f32) -> CapturePill {
    if v < 0.25 {
        CapturePill::Free
    } else if v < 0.75 {
        CapturePill::Recording
    } else {
        CapturePill::Frozen
    }
}

/// De onde a tela lê o valor atual dos controles globais (o plugin lê dos parâmetros do host,
/// que podem estar sendo automatizados).
pub trait GlobalSource: Send + Sync {
    /// Valor normalizado 0..1 (sem a modulação do host).
    fn get(&self, g: Global) -> f32;
}

/// `GlobalSource` simples com atômicos (para a vitrine e testes).
pub struct AtomicGlobals {
    vals: [AtomicU32; Global::COUNT],
}
impl Default for AtomicGlobals {
    fn default() -> Self {
        AtomicGlobals { vals: std::array::from_fn(|i| AtomicU32::new(Global::from_index(i).default_value().to_bits())) }
    }
}
impl AtomicGlobals {
    pub fn set(&self, g: Global, v: f32) {
        self.vals[g.index()].store(v.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
}
impl GlobalSource for AtomicGlobals {
    fn get(&self, g: Global) -> f32 {
        f32::from_bits(self.vals[g.index()].load(Ordering::Relaxed))
    }
}

/// O que a tela pede ao plugin neste quadro.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UiEvent {
    /// Gesto de edição de um controle global (para a automação do host gravar certinho).
    BeginEdit(Global),
    SetGlobal(Global, f32),
    EndEdit(Global),
    /// Mudança na parte de trás. O `Patch` em [`UiShared::patch`] já está atualizado.
    Back(BackAction),
    PrevPreset,
    NextPreset,
    /// Botão de salvar (o plugin pergunta o nome e grava).
    SavePreset,
}

/// Resposta de [`draw_editor`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowRequest {
    /// Novo tamanho da janela em px lógicos (já multiplicado pela escala 100/125/150%), só
    /// quando muda: frente 360×510; atrás 360×(topo + macros + conteúdo + botão + assinatura).
    /// Se o host recusar, a parte de trás rola dentro da janela.
    pub size: Option<(u32, u32)>,
    /// Edições para aplicar com o `ParamSetter` e mensagens para o motor, em ordem.
    pub events: Vec<UiEvent>,
}

/// O que o plugin compartilha com a tela.
///
/// - `patch`: o patch vivo. A tela edita direto (com `write()` uma vez por quadro) e avisa por
///   [`UiEvent::Back`] o que o motor precisa saber.
/// - `reference`: o patch como foi carregado do preset; os dois cliques num knob voltam ao valor
///   dele. O plugin atualiza ao trocar de preset.
/// - `audio`: amostras mono da entrada, empurradas pela thread de áudio com `push` (descartando
///   se a fila estiver cheia). A tela esvazia a fila todo quadro.
/// - `analyzer`: só a thread da tela usa (o `Mutex` é só para o `UiShared` ser `Sync`).
/// - `globals`: valores atuais dos parâmetros do host.
pub struct UiShared {
    pub patch: Arc<RwLock<Patch>>,
    pub reference: Arc<RwLock<Patch>>,
    pub audio: Mutex<Option<rtrb::Consumer<f32>>>,
    pub analyzer: Mutex<Analyzer>,
    pub globals: Arc<dyn GlobalSource>,
}

impl UiShared {
    pub fn new(patch: Arc<RwLock<Patch>>, sample_rate: f32, globals: Arc<dyn GlobalSource>) -> UiShared {
        let reference = Arc::new(RwLock::new(patch.read().map(|p| p.clone()).unwrap_or_else(|e| e.into_inner().clone())));
        UiShared {
            patch,
            reference,
            audio: Mutex::new(None),
            analyzer: Mutex::new(Analyzer::new(sample_rate)),
            globals,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TopMenu {
    Scale(Pos2),
    Quality(Pos2),
}

struct Inner {
    last_time: Option<f64>,
    last_vis_time: f64,
    vis: VisFrame,
    editing: [bool; Global::COUNT],
    last_size: Option<(u32, u32)>,
    menu: Option<TopMenu>,
}

impl Default for Inner {
    fn default() -> Self {
        Inner {
            last_time: None,
            last_vis_time: f64::NEG_INFINITY,
            vis: VisFrame::default(),
            editing: [false; Global::COUNT],
            last_size: None,
            menu: None,
        }
    }
}

/// Estado só da tela (persiste entre aberturas da janela).
pub struct HopeEditorState {
    /// Parte de trás aberta (ou abrindo).
    pub open_back: bool,
    /// Tempo da cortina em fração de 0,7 s (0 = frente, 1 = trás). A posição visível é
    /// `curtain_progress(curtain_t * CURTAIN_SECONDS)`.
    pub curtain_t: f32,
    /// 1.0, 1.25 ou 1.5 (menu do botão direito no topo).
    pub scale: f32,
    /// Menu do botão direito no portal.
    pub quality: AnimQuality,
    inner: Inner,
}

impl Default for HopeEditorState {
    fn default() -> Self {
        HopeEditorState { open_back: false, curtain_t: 0.0, scale: 1.0, quality: AnimQuality::Full, inner: Inner::default() }
    }
}

/// Altura total da parte de trás (px lógicos, escala 100%) para um patch.
pub fn back_height(patch: &Patch) -> f32 {
    front::HEADER_H + back_panel_height(patch, front::WIDTH - 2.0 * front::PAD_X) + 2.0 + 27.5 + front::PAD_BOTTOM
}

/// Tamanho da janela (escala 100%) para frente (`back = false`) ou trás.
pub fn window_size(patch: &Patch, back: bool) -> (f32, f32) {
    if back {
        (front::WIDTH, back_height(patch).max(front::FRONT_HEIGHT))
    } else {
        (front::WIDTH, front::FRONT_HEIGHT)
    }
}

fn target_name(patch: &Patch, src: LinkSource) -> String {
    patch
        .links
        .iter()
        .find(|l| l.source == src)
        .and_then(|l| {
            let m = patch.module(l.dst)?;
            let k = m.kind.knobs().get(l.knob as usize)?;
            Some(format!("{} {}", m.kind.label().to_lowercase(), k.label))
        })
        .unwrap_or_else(|| "—".to_owned())
}

struct Edits<'a> {
    events: &'a mut Vec<UiEvent>,
    editing: &'a mut [bool; Global::COUNT],
}
impl Edits<'_> {
    fn set(&mut self, g: Global, v: f32) {
        let i = g.index();
        if !self.editing[i] {
            self.editing[i] = true;
            self.events.push(UiEvent::BeginEdit(g));
        }
        self.events.push(UiEvent::SetGlobal(g, v.clamp(0.0, 1.0)));
    }
}

/// Desenha a tela inteira (frente, cortina e parte de trás) e devolve o que o plugin precisa fazer.
///
/// Pede quadros novos (`request_repaint_after`) só enquanto algo anima: no máximo a cada 33 ms
/// (qualidade completa), 66 ms (leve) ou nunca (desligada, fora a cortina e os gestos).
pub fn draw_editor(ctx: &egui::Context, st: &mut HopeEditorState, shared: &UiShared) -> WindowRequest {
    let mut req = WindowRequest::default();

    // Fontes: precisam existir antes de qualquer texto (valem a partir do quadro seguinte).
    let fonts_id = Id::new("hope-fonts-installed");
    if !ctx.data(|d| d.get_temp::<bool>(fonts_id).unwrap_or(false)) {
        theme::install_fonts(ctx);
        ctx.data_mut(|d| d.insert_temp(fonts_id, true));
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(theme::BG)).show(ctx, |_| {});
        ctx.request_repaint();
        return req;
    }
    let scale = if st.scale.is_finite() { st.scale.clamp(0.5, 3.0) } else { 1.0 };
    if (ctx.zoom_factor() - scale).abs() > 1e-3 {
        ctx.set_zoom_factor(scale);
    }

    let now = ctx.input(|i| i.time);
    let dt = st.inner.last_time.map(|t| (now - t) as f32).unwrap_or(0.0);
    st.inner.last_time = Some(now);
    let curtain_moving = curtain::step_curtain(&mut st.curtain_t, st.open_back, dt);
    let p = curtain_progress(st.curtain_t * CURTAIN_SECONDS);

    // Áudio → analisador (sempre esvazia a fila; a FFT só roda quando o portal aparece).
    let mut analyzer = shared.analyzer.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(mut audio) = shared.audio.lock() {
        if let Some(cons) = audio.as_mut() {
            loop {
                let n = cons.slots().min(8192);
                if n == 0 {
                    break;
                }
                match cons.read_chunk(n) {
                    Ok(chunk) => {
                        let (a, b) = chunk.as_slices();
                        analyzer.push(a);
                        analyzer.push(b);
                        chunk.commit_all();
                    }
                    Err(_) => break,
                }
            }
        }
    }

    let g = &shared.globals;
    let capture = capture_from_normalized(g.get(Global::Capture));
    let frozen = capture == CapturePill::Frozen;
    let front_visible = p < 1.0;
    let portal_live = front_visible && !st.open_back && st.quality != AnimQuality::Off && !frozen;
    if portal_live {
        let interval = st.quality.frame_interval().map(|d| d.as_secs_f64()).unwrap_or(1.0);
        // `now < last` acontece quando a janela reabre (o relógio do egui recomeça do zero).
        if now - st.inner.last_vis_time >= interval * 0.9 || now < st.inner.last_vis_time {
            st.inner.vis = analyzer.frame();
            st.inner.last_vis_time = now;
        }
    }
    drop(analyzer);

    let mut patch = shared.patch.write().unwrap_or_else(|e| e.into_inner());
    let reference = shared.reference.read().unwrap_or_else(|e| e.into_inner());
    let mut edits = Edits { events: &mut req.events, editing: &mut st.inner.editing };
    let mut open_back = st.open_back;
    let mut top_menu = st.inner.menu;

    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(theme::BG)).show(ctx, |ui| {
        let screen = ui.max_rect();
        let origin = screen.min;

        // ---------------- frente ----------------
        if front_visible {
            let xy = clamp_xy((g.get(Global::X), g.get(Global::Y)));
            let mut model = front::FrontModel {
                preset_name: patch.name.clone(),
                portal: PortalState { xy, frozen, vintage: g.get(Global::Vintage) > 0.5, quality: st.quality },
                mix: g.get(Global::Mix),
                volume: g.get(Global::Volume),
                pan: g.get(Global::Pan),
                stereo: g.get(Global::Stereo),
                capture,
                capture_enabled: patch.modules.iter().any(|m| m.kind == ModuleKind::Resample),
                x_target: target_name(&patch, LinkSource::X),
                y_target: target_name(&patch, LinkSource::Y),
            };
            let interactive = p == 0.0 && !open_back && top_menu.is_none();
            let vis = st.inner.vis;
            let out = front::front(ui, origin, &mut model, &vis, now, interactive);
            if out.header.lemon {
                open_back = true;
            }
            if out.header.prev {
                edits.events.push(UiEvent::PrevPreset);
            }
            if out.header.next {
                edits.events.push(UiEvent::NextPreset);
            }
            if out.header.save {
                edits.events.push(UiEvent::SavePreset);
            }
            if let Some(pos) = out.header.menu {
                top_menu = Some(TopMenu::Scale(pos));
            }
            if let Some(pos) = out.portal_menu {
                top_menu = Some(TopMenu::Quality(pos));
            }
            if out.xy_changed {
                let (x, y) = model.portal.xy;
                edits.set(Global::X, x);
                edits.set(Global::Y, y);
                patch.xy = (x, y);
            }
            if out.capture_clicked {
                edits.set(Global::Capture, capture_to_normalized(capture.next()));
            }
            if out.vintage_clicked {
                edits.set(Global::Vintage, if model.portal.vintage { 1.0 } else { 0.0 });
                patch.vintage = model.portal.vintage;
            }
            let globals = [Global::Mix, Global::Volume, Global::Pan, Global::Stereo];
            let vals = [model.mix, model.volume, model.pan, model.stereo];
            for i in 0..4 {
                if out.knobs[i].changed {
                    edits.set(globals[i], vals[i]);
                }
            }
        }

        // ---------------- parte de trás (cortina) ----------------
        if p > 0.0 {
            let curtain_h = (screen.height() * p).round();
            let clip = Rect::from_min_size(origin, vec2(screen.width(), curtain_h));
            let painter = ui.painter().with_clip_rect(clip);
            painter.rect_filled(clip, 0.0, theme::BG);
            let interactive = p >= 1.0 && open_back && top_menu.is_none();
            let mut child = ui.new_child(UiBuilder::new().max_rect(screen).id_salt("hope-back-layer"));
            child.set_clip_rect(clip);
            egui::ScrollArea::vertical()
                .id_salt("hope-back-scroll")
                .auto_shrink([false, false])
                .drag_to_scroll(false)
                .show(&mut child, |ui| {
                let total = back_height(&patch).max(screen.height());
                let (rect, _) = ui.allocate_exact_size(vec2(screen.width(), total), Sense::hover());
                let hout = front::header(ui, rect.min, &patch.name, true, interactive);
                if hout.lemon {
                    open_back = false;
                }
                if hout.prev {
                    edits.events.push(UiEvent::PrevPreset);
                }
                if hout.next {
                    edits.events.push(UiEvent::NextPreset);
                }
                if hout.save {
                    edits.events.push(UiEvent::SavePreset);
                }
                if let Some(pos) = hout.menu {
                    top_menu = Some(TopMenu::Scale(pos));
                }
                let inner_w = front::WIDTH - 2.0 * front::PAD_X;
                let prect = Rect::from_min_size(
                    pos2(rect.left() + front::PAD_X, rect.top() + front::HEADER_H),
                    vec2(inner_w, back_panel_height(&patch, inner_w)),
                );
                let mut pui = ui.new_child(UiBuilder::new().max_rect(prect).id_salt("hope-back-panel"));
                let mut macros: [f32; 8] = std::array::from_fn(|i| g.get(Global::Macro(i as u8)));
                let before = macros;
                let vint_before = patch.vintage;
                let opts = BackOptions {
                    reference: Some(&reference),
                    capture,
                    animate: st.quality != AnimQuality::Off,
                    interactive,
                };
                for a in back_panel_ex(&mut pui, &mut patch, &mut macros, &opts) {
                    edits.events.push(UiEvent::Back(a));
                }
                for i in 0..8 {
                    if macros[i] != before[i] {
                        edits.set(Global::Macro(i as u8), macros[i]);
                    }
                }
                if patch.vintage != vint_before {
                    edits.set(Global::Vintage, if patch.vintage { 1.0 } else { 0.0 });
                }
                let sig_y = prect.bottom() + 2.0 + 27.5 / 2.0;
                front::signature(ui, pos2(rect.center().x, sig_y), 22.0);
            });
            if p < 1.0 {
                // Borda de baixo da persiana.
                ui.painter().hline(screen.x_range(), clip.bottom(), Stroke::new(1.0f32, theme::BORDER));
            }
        }
    });

    // Menus do botão direito (escala no topo, qualidade no portal).
    match top_menu {
        Some(TopMenu::Scale(pos)) => {
            let mark = [1.0f32, 1.25, 1.5].iter().position(|s| (s - st.scale).abs() < 1e-3);
            match menu::popup_menu(ctx, Id::new("hope-scale-menu"), pos, &["100%", "125%", "150%"], mark) {
                menu::MenuOutcome::Open => {}
                menu::MenuOutcome::Closed => top_menu = None,
                menu::MenuOutcome::Picked(i) => {
                    st.scale = [1.0, 1.25, 1.5][i];
                    top_menu = None;
                }
            }
        }
        Some(TopMenu::Quality(pos)) => {
            let mark = Some(match st.quality {
                AnimQuality::Full => 0,
                AnimQuality::Light => 1,
                AnimQuality::Off => 2,
            });
            match menu::popup_menu(ctx, Id::new("hope-quality-menu"), pos, &["completa", "leve", "desligada"], mark) {
                menu::MenuOutcome::Open => {}
                menu::MenuOutcome::Closed => top_menu = None,
                menu::MenuOutcome::Picked(i) => {
                    st.quality = [AnimQuality::Full, AnimQuality::Light, AnimQuality::Off][i];
                    top_menu = None;
                }
            }
        }
        None => {}
    }
    st.inner.menu = top_menu;
    st.open_back = open_back;

    // Fim dos gestos quando o botão do mouse sobe.
    if !ctx.input(|i| i.pointer.primary_down()) {
        for i in 0..Global::COUNT {
            if st.inner.editing[i] {
                st.inner.editing[i] = false;
                req.events.push(UiEvent::EndEdit(Global::from_index(i)));
            }
        }
    }

    // Tamanho da janela: abre já no tamanho da parte de trás; volta para a frente só quando a
    // cortina termina de subir.
    let (w, h) = window_size(&patch, st.open_back || st.curtain_t > 0.0);
    let size = ((w * st.scale).round() as u32, (h * st.scale).ceil() as u32);
    if st.inner.last_size != Some(size) {
        st.inner.last_size = Some(size);
        req.size = Some(size);
    }
    drop(reference);
    drop(patch);

    // Quadros novos só enquanto algo anima.
    let back_visible = st.curtain_t > 0.0;
    let anim = st.quality.frame_interval();
    let mut next: Option<std::time::Duration> = None;
    if curtain_moving || st.open_back != (st.curtain_t >= 1.0) {
        next = Some(std::time::Duration::from_millis(33));
    }
    if (front_visible && !st.open_back && !frozen) || back_visible {
        if let Some(d) = anim {
            next = Some(next.map_or(d, |n| n.min(d)));
        }
    }
    if let Some(d) = next {
        ctx.request_repaint_after(d);
    }
    req
}
