//! Vitrine da tela do hope: abre uma janela standalone (wrapper standalone do nih-plug, backend de
//! áudio "dummy") com a frente e a parte de trás de verdade, alimentadas por um áudio sintético
//! (pad + melodia, como em `docs/design/portal-reage-ao-som.html`) que passa pelo `Analyzer` real.
//!
//! ```text
//! ~/.cargo/bin/cargo run -p hope-ui --example vitrine --release
//! ```
//!
//! Variáveis de ambiente (para prints automáticos):
//! - `HOPE_VITRINE_BACK=1`   começa com a parte de trás aberta;
//! - `HOPE_VITRINE_SCALE=1.25` escala inicial;
//! - `HOPE_VITRINE_QUALITY=leve|desligada`;
//! - `HOPE_VITRINE_FROZEN=1` / `HOPE_VITRINE_REC=1` estado do CAPTURAR;
//! - `HOPE_VITRINE_EXIT=8`   fecha sozinha depois de 8 s (imprime as medições no terminal).
//!
//! No canto de baixo aparece `quadros/s · tempo por quadro` (tempo de CPU do `draw_editor`).
//! Também é como a Tarefa 13 pode aplicar o `WindowRequest` (ver `apply_size`).

use hope_graph::presets;
use hope_ui::{
    draw_editor, theme, AnimQuality, AtomicGlobals, Global, HopeEditorState, UiEvent, UiShared, WindowRequest,
};
use nih_plug::params::persist::PersistentField;
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui, EguiState};
use std::sync::{Arc, RwLock};
use std::time::Instant;

const SR: f32 = 48_000.0;

struct Vitrine {
    params: Arc<VitrineParams>,
}

#[derive(Params)]
struct VitrineParams {
    #[persist = "editor-state"]
    editor_state: Arc<EguiState>,
}

impl Default for Vitrine {
    fn default() -> Self {
        Vitrine { params: Arc::new(VitrineParams { editor_state: EguiState::from_size(360, 510) }) }
    }
}

/// Áudio sintético: acordes de serra num passa-baixa que abre e fecha + melodia em triângulo.
struct Synth {
    n: u64,
    lp: f32,
    phases: [f32; 5],
}

impl Synth {
    fn midi(m: f32) -> f32 {
        440.0 * 2f32.powf((m - 69.0) / 12.0)
    }
    fn sample(&mut self) -> f32 {
        const CHORDS: [[f32; 4]; 4] = [[57., 60., 64., 67.], [53., 57., 60., 64.], [55., 59., 62., 67.], [52., 55., 59., 64.]];
        const MEL: [f32; 16] = [76., 79., 81., 79., 76., 74., 72., 74., 76., 0., 79., 83., 81., 0., 79., 76.];
        let t = self.n as f32 / SR;
        self.n += 1;
        let ci = ((t / 4.0) as usize) % 4;
        let tc = t % 4.0;
        let env = (tc / 1.2).min(1.0) * (1.0 - ((tc - 3.0) / 1.2).clamp(0.0, 1.0));
        let mut pad = 0.0;
        for (i, m) in CHORDS[ci].iter().enumerate() {
            self.phases[i] = (self.phases[i] + Self::midi(*m) / SR).fract();
            pad += self.phases[i] * 2.0 - 1.0;
        }
        // Passa-baixa de 1 polo, corte indo e voltando entre 300 Hz e 3,8 kHz.
        let cut = 300.0 + 3500.0 * (0.5 - 0.5 * (t * std::f32::consts::PI / 4.0).cos());
        let a = 1.0 - (-2.0 * std::f32::consts::PI * cut / SR).exp();
        self.lp += a * (pad * 0.05 * env - self.lp);
        let mi = ((t - 2.0).max(0.0) as usize) % 16;
        let tm = (t - 2.0).max(0.0) % 1.0;
        let mel = if t < 2.0 || MEL[mi] == 0.0 {
            0.0
        } else {
            self.phases[4] = (self.phases[4] + Self::midi(MEL[mi]) / SR).fract();
            let tri = 4.0 * (self.phases[4] - 0.5).abs() - 1.0;
            tri * 0.09 * (-tm * 5.0).exp()
        };
        (self.lp * 4.0 + mel) * 0.8
    }
}

struct VitrineUi {
    st: HopeEditorState,
    shared: UiShared,
    globals: Arc<AtomicGlobals>,
    producer: std::sync::Mutex<rtrb::Producer<f32>>,
    synth: Synth,
    preset: usize,
    last: Option<Instant>,
    // medições
    frames: u32,
    cpu: f64,
    window_start: Instant,
    shown: (u32, f64),
    started: Instant,
}

fn env_f32(k: &str) -> Option<f32> {
    std::env::var(k).ok().and_then(|v| v.parse().ok())
}

impl VitrineUi {
    fn new() -> VitrineUi {
        let globals = Arc::new(AtomicGlobals::default());
        let patch = Arc::new(RwLock::new(presets::neblina()));
        let shared = UiShared::new(patch, SR, globals.clone());
        let (producer, consumer) = rtrb::RingBuffer::new(16_384);
        *shared.audio.lock().unwrap() = Some(consumer);
        let mut st = HopeEditorState::default();
        if std::env::var("HOPE_VITRINE_BACK").is_ok() {
            st.open_back = true;
            st.curtain_t = 1.0;
        }
        if let Some(s) = env_f32("HOPE_VITRINE_SCALE") {
            st.scale = s;
        }
        match std::env::var("HOPE_VITRINE_QUALITY").as_deref() {
            Ok("leve") => st.quality = AnimQuality::Light,
            Ok("desligada") => st.quality = AnimQuality::Off,
            _ => {}
        }
        if std::env::var("HOPE_VITRINE_FROZEN").is_ok() {
            globals.set(Global::Capture, 1.0);
        } else if std::env::var("HOPE_VITRINE_REC").is_ok() {
            globals.set(Global::Capture, 0.5);
        }
        let now = Instant::now();
        VitrineUi {
            st,
            shared,
            globals,
            producer: std::sync::Mutex::new(producer),
            synth: Synth { n: 0, lp: 0.0, phases: [0.0; 5] },
            preset: 0,
            last: None,
            frames: 0,
            cpu: 0.0,
            window_start: now,
            shown: (0, 0.0),
            started: now,
        }
    }

    /// Faz o papel da thread de áudio: empurra as amostras do tempo que passou.
    fn feed_audio(&mut self) {
        let now = Instant::now();
        let dt = self.last.map(|l| (now - l).as_secs_f32()).unwrap_or(0.0);
        self.last = Some(now);
        let mut producer = self.producer.lock().unwrap();
        let n = ((dt * SR) as usize).min(8192).min(producer.slots());
        let synth = &mut self.synth;
        let res = producer.write_chunk(n);
        if let Ok(mut chunk) = res {
            let (a, b) = chunk.as_mut_slices();
            for x in a.iter_mut().chain(b.iter_mut()) {
                *x = synth.sample();
            }
            chunk.commit_all();
        }
    }

    fn handle(&mut self, req: &WindowRequest) {
        for ev in &req.events {
            match ev {
                UiEvent::SetGlobal(g, v) => self.globals.set(*g, *v),
                UiEvent::BeginEdit(_) | UiEvent::EndEdit(_) => {}
                UiEvent::Back(a) => println!("parte de trás: {a:?}"),
                UiEvent::PrevPreset | UiEvent::NextPreset => {
                    let all = presets::all();
                    let n = all.len();
                    self.preset = if *ev == UiEvent::NextPreset { (self.preset + 1) % n } else { (self.preset + n - 1) % n };
                    let p = all[self.preset].clone();
                    self.globals.set(Global::X, p.xy.0);
                    self.globals.set(Global::Y, p.xy.1);
                    self.globals.set(Global::Vintage, if p.vintage { 1.0 } else { 0.0 });
                    self.globals.set(Global::Capture, 0.0);
                    *self.shared.reference.write().unwrap() = p.clone();
                    *self.shared.patch.write().unwrap() = p;
                }
                UiEvent::SavePreset => println!("salvar preset (a Tarefa 13 pergunta o nome)"),
            }
        }
    }
}

/// Como aplicar `WindowRequest::size` com o `nih_plug_egui` atual: o `set_requested_size` do
/// `EguiState` é privado, então grava o tamanho pelo `PersistentField`, pede ao host e, se ele
/// aceitar, redimensiona a janela do egui-baseview com `ViewportCommand::InnerSize`.
fn apply_size(ctx: &egui::Context, setter: &ParamSetter, egui_state: &Arc<EguiState>, (w, h): (u32, u32)) {
    let old = egui_state.size();
    egui_state.set(Arc::try_unwrap(EguiState::from_size(w, h)).unwrap());
    if setter.raw_context.request_resize() {
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w as f32, h as f32)));
    } else {
        egui_state.set(Arc::try_unwrap(EguiState::from_size(old.0, old.1)).unwrap());
        println!("o host recusou {w}×{h}: a parte de trás rola dentro da janela");
    }
}

impl Plugin for Vitrine {
    const NAME: &'static str = "hope vitrine";
    const VENDOR: &'static str = "Pakenome";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        let egui_state = self.params.editor_state.clone();
        let es = egui_state.clone();
        create_egui_editor(
            egui_state,
            VitrineUi::new(),
            |ctx, _| theme::install_fonts(ctx),
            move |ctx, setter, ui| {
                ui.feed_audio();
                let t0 = Instant::now();
                let req = draw_editor(ctx, &mut ui.st, &ui.shared);
                let cpu = t0.elapsed().as_secs_f64() * 1000.0;
                ui.handle(&req);
                if let Some(size) = req.size {
                    apply_size(ctx, setter, &es, size);
                }

                ui.frames += 1;
                ui.cpu += cpu;
                let el = ui.window_start.elapsed().as_secs_f64();
                if el >= 1.0 {
                    ui.shown = (ui.frames, ui.cpu / ui.frames.max(1) as f64);
                    println!(
                        "quadros/s: {} · tempo por quadro: {:.2} ms · {} · qualidade {:?}",
                        ui.shown.0,
                        ui.shown.1,
                        if ui.st.open_back { "trás" } else { "frente" },
                        ui.st.quality
                    );
                    ui.frames = 0;
                    ui.cpu = 0.0;
                    ui.window_start = Instant::now();
                }
                let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("vitrine-fps")));
                let screen = ctx.screen_rect();
                let txt = format!("quadros/s: {} · tempo por quadro: {:.2} ms", ui.shown.0, ui.shown.1);
                painter.text(
                    screen.left_bottom() + egui::vec2(4.0, -3.0),
                    egui::Align2::LEFT_BOTTOM,
                    txt,
                    egui::FontId::monospace(9.0),
                    egui::Color32::from_rgb(0xaa, 0xaa, 0xaa),
                );
                if let Some(secs) = env_f32("HOPE_VITRINE_EXIT") {
                    if ui.started.elapsed().as_secs_f32() > secs {
                        std::process::exit(0);
                    }
                }
            },
        )
    }

    fn process(&mut self, _: &mut Buffer, _: &mut AuxiliaryBuffers, _: &mut impl ProcessContext<Self>) -> ProcessStatus {
        ProcessStatus::Normal
    }
}

fn main() {
    let args = ["hope-vitrine", "--backend", "dummy", "--sample-rate", "48000", "--period-size", "512"];
    nih_export_standalone_with_args::<Vitrine, _>(args.iter().map(|s| s.to_string()));
}
