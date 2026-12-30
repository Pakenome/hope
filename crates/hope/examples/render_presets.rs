//! Um WAV de 15 s por preset de fábrica, com o motor completo e a saída do plugin (MIX padrão).
//!
//!   cargo run -p hope --example render_presets --release     # em demo-out/presets/
//!
//! Grava a captura de 5 a 9 s, toca congelado de 9 a 13 s e solta.

#[path = "../../hope-dsp/examples/common/mod.rs"]
mod common;

use common::{demo_input, repo_root, write_wav, INPUT_SECONDS, SR};
use hope::{output_sample, HopeParams};
use hope_dsp::{db_to_gain, enable_ftz, CaptureState, ProcessCtx};
use hope_graph::{presets, Engine, GlobalControls};

const BLOCK: usize = 256;
const SECONDS: f32 = 15.0;

fn main() {
    let dir = repo_root().join("demo-out").join("presets");
    std::fs::create_dir_all(&dir).expect("criar demo-out/presets/");
    let (il, ir) = demo_input();
    let total = (SECONDS.min(INPUT_SECONDS) * SR) as usize;
    let defaults = HopeParams::default();
    let mix = defaults.mix.value();
    let gain = db_to_gain(defaults.volume.value());
    let _ftz = enable_ftz();
    println!("{:<18}{:>10}{:>14}{:>10}", "preset", "RMS livre", "RMS congelado", "pico");
    for (i, p) in presets::all().iter().enumerate() {
        let (mut e, _h) = Engine::new(p, SR, BLOCK);
        let mut g = GlobalControls { x: p.xy.0, y: p.xy.1, vintage: p.vintage, ..GlobalControls::default() };
        let (mut l, mut r) = (il[..total].to_vec(), ir[..total].to_vec());
        for t in (0..total).step_by(BLOCK) {
            let end = (t + BLOCK).min(total);
            let s = t as f32 / SR;
            g.capture = match s {
                s if s < 5.0 => CaptureState::Free,
                s if s < 9.0 => CaptureState::Recording,
                s if s < 13.0 => CaptureState::Frozen,
                _ => CaptureState::Free,
            };
            let c = ProcessCtx { sample_rate: SR, tempo_bpm: 120.0, playing: true, beat_pos: t as f64 / SR as f64 * 2.0 };
            e.process(&c, &g, &mut l[t..end], &mut r[t..end]);
            for k in t..end {
                (l[k], r[k]) = output_sample((il[k], ir[k]), (l[k], r[k]), mix, 1.0, 0.0, gain);
            }
        }
        let db = |a: f32, b: f32| {
            let (a, b) = ((a * SR) as usize, (b * SR) as usize);
            let sum: f64 = l[a..b].iter().chain(&r[a..b]).map(|v| (*v as f64).powi(2)).sum();
            10.0 * (sum / (2 * (b - a)) as f64).max(1e-12).log10()
        };
        let peak = l.iter().chain(&r).fold(0.0f32, |a, v| a.max(v.abs()));
        println!("{:<18}{:>7.1} dB{:>11.1} dB{:>10.2}", p.name, db(1.0, 9.0), db(9.0, 13.0), peak);
        write_wav(&dir.join(format!("{:02} {}.wav", i + 1, p.name)), &l, &r);
    }
    println!("em {}", dir.display());
}
