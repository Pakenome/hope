//! hope — made by Pakenome.
//!
//! A cola: parâmetros do host, estado salvo no projeto, o motor (`hope-graph`) na thread de áudio e
//! a tela (`hope-ui`) no editor.

mod params;
pub mod user_presets;

pub use params::{Capture, HopeParams, PatchState, PARAM_IDS};

use hope_graph::{Engine, EngineHandle, GlobalControls, Patch};
use hope_ui::{draw_editor, theme, BackAction, Global, GlobalSource, HopeEditorState, UiEvent, UiShared};
use nih_plug::params::persist::PersistentField;
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui, EguiState};
use params::with_global_param;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Tamanho da fila de áudio para o analisador da tela (amostras mono).
const ANALYZER_QUEUE: usize = 16_384;

/// O que o plugin e a tela compartilham além dos parâmetros.
struct Shared {
    /// Lado da tela do motor (só a thread da tela usa; o `Mutex` nunca é tocado pelo áudio).
    handle: Mutex<Option<EngineHandle>>,
    sample_rate: AtomicU32,
    max_block: AtomicUsize,
    /// A fila para o analisador. A thread de áudio só usa `try_lock` (nunca espera).
    analyzer_tx: Mutex<Option<rtrb::Producer<f32>>>,
}

impl Shared {
    fn sample_rate(&self) -> f32 {
        f32::from_bits(self.sample_rate.load(Ordering::Relaxed))
    }
    fn load(&self, patch: &Patch) {
        let sr = self.sample_rate();
        let mb = self.max_block.load(Ordering::Relaxed);
        if let Some(h) = self.handle.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            h.load(patch, sr, mb);
        }
    }
}

pub struct Hope {
    params: Arc<HopeParams>,
    shared: Arc<Shared>,
    engine: Option<Engine>,
    dry_l: Vec<f32>,
    dry_r: Vec<f32>,
}

impl Default for Hope {
    fn default() -> Self {
        Hope {
            params: Arc::new(HopeParams::default()),
            shared: Arc::new(Shared {
                handle: Mutex::new(None),
                sample_rate: AtomicU32::new(48_000f32.to_bits()),
                max_block: AtomicUsize::new(1024),
                analyzer_tx: Mutex::new(None),
            }),
            engine: None,
            dry_l: Vec::new(),
            dry_r: Vec::new(),
        }
    }
}

/// Saída: MIX (seco/molhado), STEREO (mid/side, 0–200%), PAN (balanço) e VOLUME (ganho linear).
#[inline]
pub fn output_sample(dry: (f32, f32), wet: (f32, f32), mix: f32, width: f32, pan: f32, gain: f32) -> (f32, f32) {
    let l = dry.0 + (wet.0 - dry.0) * mix;
    let r = dry.1 + (wet.1 - dry.1) * mix;
    let m = 0.5 * (l + r);
    let s = 0.5 * (l - r) * width;
    let (l, r) = (m + s, m - s);
    let gl = (1.0 - pan).min(1.0);
    let gr = (1.0 + pan).min(1.0);
    let clean = |v: f32| if v.is_finite() { v } else { 0.0 };
    (clean(l * gl * gain), clean(r * gr * gain))
}

/// A tela lê os parâmetros do host direto.
struct ParamGlobals(Arc<HopeParams>);
impl GlobalSource for ParamGlobals {
    fn get(&self, g: Global) -> f32 {
        self.0.global(g)
    }
}

struct EditorUi {
    st: HopeEditorState,
    ui: UiShared,
    params: Arc<HopeParams>,
    shared: Arc<Shared>,
    generation: u32,
    preset: usize,
    status: Option<(String, f64)>,
}

impl EditorUi {
    fn new(params: Arc<HopeParams>, shared: Arc<Shared>) -> EditorUi {
        let globals: Arc<dyn GlobalSource> = Arc::new(ParamGlobals(params.clone()));
        let ui = UiShared::new(params.patch.patch.clone(), shared.sample_rate(), globals);
        // Fila nova para o analisador a cada vez que a janela abre.
        let (tx, rx) = rtrb::RingBuffer::new(ANALYZER_QUEUE);
        *ui.audio.lock().unwrap_or_else(|e| e.into_inner()) = Some(rx);
        *shared.analyzer_tx.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
        let generation = params.patch.generation.load(Ordering::Acquire);
        let name = params.patch.get().name;
        let preset = user_presets::list_presets().iter().position(|p| p.name == name).unwrap_or(0);
        EditorUi { st: HopeEditorState::default(), ui, params, shared, generation, preset, status: None }
    }

    /// O host carregou outro estado: o "valor de fábrica" dos dois cliques passa a ser ele.
    fn sync_reference(&mut self) {
        let g = self.params.patch.generation.load(Ordering::Acquire);
        if g != self.generation {
            self.generation = g;
            *self.ui.reference.write().unwrap_or_else(|e| e.into_inner()) = self.params.patch.get();
        }
    }

    fn load_preset(&mut self, setter: &ParamSetter, p: Patch) {
        set_global(setter, &self.params, Global::X, p.xy.0);
        set_global(setter, &self.params, Global::Y, p.xy.1);
        set_global(setter, &self.params, Global::Vintage, if p.vintage { 1.0 } else { 0.0 });
        set_global(setter, &self.params, Global::Capture, 0.0);
        *self.ui.reference.write().unwrap_or_else(|e| e.into_inner()) = p.clone();
        *self.ui.patch.write().unwrap_or_else(|e| e.into_inner()) = p.clone();
        self.shared.load(&p);
    }

    fn handle(&mut self, ctx: &egui::Context, setter: &ParamSetter, events: &[UiEvent]) {
        for ev in events {
            match *ev {
                UiEvent::BeginEdit(g) => with_global_param!(self.params, g, |p| setter.begin_set_parameter(p)),
                UiEvent::SetGlobal(g, v) => {
                    with_global_param!(self.params, g, |p| setter.set_parameter_normalized(p, v))
                }
                UiEvent::EndEdit(g) => with_global_param!(self.params, g, |p| setter.end_set_parameter(p)),
                UiEvent::Back(BackAction::Changed) => {
                    let p = self.params.patch.get();
                    self.shared.load(&p);
                }
                UiEvent::Back(BackAction::Value { module, knob, value }) => {
                    if let Some(h) = self.shared.handle.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                        h.set_value(module, knob, value);
                    }
                }
                UiEvent::Back(BackAction::ModAmount { src, dst, knob, amount }) => {
                    if let Some(h) = self.shared.handle.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                        h.set_mod_amount(src, dst, knob, amount);
                    }
                }
                UiEvent::Back(BackAction::Rejected(_)) => {}
                UiEvent::PrevPreset | UiEvent::NextPreset => {
                    let all = user_presets::list_presets();
                    let n = all.len().max(1);
                    self.preset =
                        if *ev == UiEvent::NextPreset { (self.preset + 1) % n } else { (self.preset + n - 1) % n };
                    if let Some(p) = all.get(self.preset).cloned() {
                        self.load_preset(setter, p);
                    }
                }
                UiEvent::SavePreset => {
                    let p = self.params.patch.get();
                    let msg = match user_presets::save(&p) {
                        Ok(name) => format!("salvo: {name}"),
                        Err(_) => "não deu para salvar".to_string(),
                    };
                    self.status = Some((msg, ctx.input(|i| i.time)));
                }
            }
        }
    }
}

fn set_global(setter: &ParamSetter, params: &HopeParams, g: Global, v: f32) {
    with_global_param!(params, g, |p| {
        setter.begin_set_parameter(p);
        setter.set_parameter_normalized(p, v);
        setter.end_set_parameter(p);
    })
}

/// Redimensiona a janela pelo `nih_plug_egui` (o `set_requested_size` dele é privado): grava o
/// tamanho no `EguiState`, pede ao host e, se ele aceitar, muda a janela do egui. Se o host recusar,
/// a parte de trás rola dentro da janela.
fn apply_size(ctx: &egui::Context, setter: &ParamSetter, egui_state: &Arc<EguiState>, (w, h): (u32, u32)) {
    let old = egui_state.size();
    if old == (w, h) {
        return;
    }
    if let Ok(s) = Arc::try_unwrap(EguiState::from_size(w, h)) {
        egui_state.set(s);
    }
    if setter.raw_context.request_resize() {
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w as f32, h as f32)));
    } else if let Ok(s) = Arc::try_unwrap(EguiState::from_size(old.0, old.1)) {
        egui_state.set(s);
    }
}

impl Plugin for Hope {
    const NAME: &'static str = "hope";
    const VENDOR: &'static str = "Pakenome";
    const URL: &'static str = "https://github.com/Pakenome/hope";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        let sr = config.sample_rate;
        let max_block = (config.max_buffer_size as usize).max(1);
        self.shared.sample_rate.store(sr.to_bits(), Ordering::Relaxed);
        self.shared.max_block.store(max_block, Ordering::Relaxed);
        let patch = self.params.patch.get();
        let (engine, handle) = Engine::new(&patch, sr, max_block);
        self.engine = Some(engine);
        *self.shared.handle.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
        self.dry_l = vec![0.0; max_block];
        self.dry_r = vec![0.0; max_block];
        true
    }

    fn reset(&mut self) {
        if let Some(e) = self.engine.as_mut() {
            e.reset();
        }
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        let egui_state = self.params.editor_state.clone();
        let es = egui_state.clone();
        create_egui_editor(
            egui_state,
            EditorUi::new(self.params.clone(), self.shared.clone()),
            |ctx, _| theme::install_fonts(ctx),
            move |ctx, setter, ui| {
                ui.sync_reference();
                if let Some(h) = ui.shared.handle.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                    h.collect_garbage();
                }
                let sr = ui.shared.sample_rate();
                ui.ui.analyzer.lock().unwrap_or_else(|e| e.into_inner()).set_sample_rate(sr);
                let req = draw_editor(ctx, &mut ui.st, &ui.ui);
                ui.handle(ctx, setter, &req.events);
                if let Some(size) = req.size {
                    apply_size(ctx, setter, &es, size);
                }
                if let Some((msg, t)) = &ui.status {
                    let now = ctx.input(|i| i.time);
                    if now - t < 2.5 {
                        let painter =
                            ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("hope-status")));
                        let r = ctx.screen_rect();
                        painter.text(
                            egui::pos2(r.center().x, r.top() + 64.0),
                            egui::Align2::CENTER_CENTER,
                            msg,
                            egui::FontId::monospace(10.0),
                            egui::Color32::from_rgb(0x1f, 0x6b, 0xff),
                        );
                        ctx.request_repaint_after(std::time::Duration::from_millis(250));
                    } else {
                        ui.status = None;
                    }
                }
            },
        )
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _ftz = hope_dsp::enable_ftz();
        let Some(engine) = self.engine.as_mut() else {
            return ProcessStatus::Normal;
        };
        let n = buffer.samples();
        let chans = buffer.as_slice();
        if chans.len() < 2 || n == 0 {
            return ProcessStatus::Normal;
        }
        let n = n.min(self.dry_l.len());
        let (left, right) = chans.split_at_mut(1);
        let (l, r) = (&mut left[0][..n], &mut right[0][..n]);
        self.dry_l[..n].copy_from_slice(l);
        self.dry_r[..n].copy_from_slice(r);

        // Entrada para o portal da tela: descarta se a fila estiver cheia, nunca espera.
        if let Ok(mut guard) = self.shared.analyzer_tx.try_lock() {
            if let Some(tx) = guard.as_mut() {
                let k = n.min(tx.slots());
                if let Ok(mut chunk) = tx.write_chunk(k) {
                    let (a, b) = chunk.as_mut_slices();
                    for (i, x) in a.iter_mut().chain(b.iter_mut()).enumerate() {
                        let j = n - k + i;
                        *x = 0.5 * (self.dry_l[j] + self.dry_r[j]);
                    }
                    chunk.commit_all();
                }
            }
        }

        let t = context.transport();
        let ctx = hope_dsp::ProcessCtx {
            sample_rate: t.sample_rate,
            tempo_bpm: t.tempo.unwrap_or(0.0) as f32,
            playing: t.playing,
            beat_pos: t.pos_beats().unwrap_or(0.0),
        };
        let p = &self.params;
        let g = GlobalControls {
            x: p.x.value(),
            y: p.y.value(),
            macros: std::array::from_fn(|i| p.macro_param(i).value()),
            capture: p.capture.value().to_dsp(),
            vintage: p.vintage.value(),
        };
        engine.process(&ctx, &g, l, r);

        for i in 0..n {
            let mix = p.mix.smoothed.next();
            let gain = hope_dsp::db_to_gain(p.volume.smoothed.next());
            let pan = p.pan.smoothed.next();
            let width = p.stereo.smoothed.next();
            let (ol, or) = output_sample((self.dry_l[i], self.dry_r[i]), (l[i], r[i]), mix, width, pan, gain);
            l[i] = ol;
            r[i] = or;
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for Hope {
    const CLAP_ID: &'static str = "com.pakenome.hope";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Resample, granular, chorus, delay e reverb ligados por cabos");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Granular, ClapFeature::Delay, ClapFeature::Reverb];
}

impl Vst3Plugin for Hope {
    const VST3_CLASS_ID: [u8; 16] = *b"PakenomeHopeV1\0\0";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Delay, Vst3SubCategory::Reverb];
}

nih_export_clap!(Hope);
nih_export_vst3!(Hope);

/// Só para testes: o patch salvo como o host o veria.
#[doc(hidden)]
pub fn persist_roundtrip(params: &HopeParams) -> Patch {
    let json = params.patch.map(|s| s.clone());
    let fresh = PatchState::default();
    fresh.set(json);
    fresh.get()
}
