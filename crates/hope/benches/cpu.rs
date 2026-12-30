//! CPU de cada preset: 60 s de áudio a 48 kHz em blocos de 256, em % de um núcleo.
//!
//!   cargo bench -p hope --bench cpu
//!
//! Sai com erro se a NEBLINA passar da meta da v1 (15%).

use hope_dsp::{enable_ftz, CaptureState, ProcessCtx};
use hope_graph::{presets, Engine, GlobalControls};
use std::time::Instant;

const SR: f32 = 48000.0;
const BLOCK: usize = 256;
const SECONDS: f64 = 60.0;
const GOAL: f64 = 15.0;

fn main() {
    let _ftz = enable_ftz();
    let mut over = false;
    println!("{:<18}{:>10}{:>16}", "preset", "média", "pior bloco");
    for p in presets::all() {
        let (mut e, _h) = Engine::new(&p, SR, BLOCK);
        let mut g = GlobalControls { x: p.xy.0, y: p.xy.1, vintage: p.vintage, ..GlobalControls::default() };
        let blocks = (SECONDS * SR as f64 / BLOCK as f64) as usize;
        let mut rng = 0x1234_5678u32;
        let (mut spent, mut worst) = (0.0f64, 0.0f64);
        for b in 0..blocks {
            // congela na segunda metade, para medir os dois caminhos do RESAMPLE
            g.capture = if b < blocks / 2 { CaptureState::Recording } else { CaptureState::Frozen };
            let mut l = [0.0f32; BLOCK];
            for v in &mut l {
                rng ^= rng << 13;
                rng ^= rng >> 17;
                rng ^= rng << 5;
                *v = rng as f32 / u32::MAX as f32 - 0.5;
            }
            let mut r = l;
            let beat_pos = (b * BLOCK) as f64 / SR as f64 * 2.0;
            let c = ProcessCtx { sample_rate: SR, tempo_bpm: 120.0, playing: true, beat_pos };
            let t = Instant::now();
            e.process(&c, &g, &mut l, &mut r);
            let dt = t.elapsed().as_secs_f64();
            std::hint::black_box((&l, &r));
            spent += dt;
            worst = worst.max(dt);
        }
        let avg = 100.0 * spent / SECONDS;
        println!("{:<18}{:>9.2}%{:>15.1}%", p.name, avg, 100.0 * worst * SR as f64 / BLOCK as f64);
        over |= p.name == "NEBLINA" && avg >= GOAL;
    }
    if over {
        eprintln!("NEBLINA passou da meta de {GOAL}%");
        std::process::exit(1);
    }
}
