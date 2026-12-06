//! hope — made by Pakenome.
//!
//! Tarefa 0: esqueleto. O som passa sem mudança e a janela mostra só o nome.

use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui, EguiState};
use std::sync::Arc;

pub struct Hope {
    params: Arc<HopeParams>,
}

#[derive(Params)]
pub struct HopeParams {
    #[persist = "editor-state"]
    editor_state: Arc<EguiState>,
}

impl Default for HopeParams {
    fn default() -> Self {
        Self { editor_state: EguiState::from_size(360, 510) }
    }
}

impl Default for Hope {
    fn default() -> Self {
        Self { params: Arc::new(HopeParams::default()) }
    }
}

impl Plugin for Hope {
    const NAME: &'static str = "hope";
    const VENDOR: &'static str = "Pakenome";
    const URL: &'static str = "";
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

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        create_egui_editor(
            self.params.editor_state.clone(),
            (),
            |_, _| {},
            |ctx, _setter, _state| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(egui::Color32::from_rgb(0xf7, 0xf7, 0xf4)))
                    .show(ctx, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(200.0);
                            ui.label(
                                egui::RichText::new("hope")
                                    .size(40.0)
                                    .strong()
                                    .color(egui::Color32::from_rgb(0x11, 0x11, 0x11)),
                            );
                            ui.label(
                                egui::RichText::new("esqueleto · o som passa direto")
                                    .size(11.0)
                                    .color(egui::Color32::GRAY),
                            );
                        });
                    });
            },
        )
    }

    fn process(
        &mut self,
        _buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // Passthrough: entrada e saída compartilham o mesmo buffer.
        ProcessStatus::Normal
    }
}

impl ClapPlugin for Hope {
    const CLAP_ID: &'static str = "com.pakenome.hope";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Resample, granular, chorus, delay e reverb ligados por cabos");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Granular,
        ClapFeature::Delay,
        ClapFeature::Reverb,
    ];
}

impl Vst3Plugin for Hope {
    const VST3_CLASS_ID: [u8; 16] = *b"PakenomeHopeV1\0\0";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Delay, Vst3SubCategory::Reverb];
}

nih_export_clap!(Hope);
nih_export_vst3!(Hope);
