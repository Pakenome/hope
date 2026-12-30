//! Gera WAVs de demonstração de cada caixa de som, para ouvir antes do motor existir.
//!
//! Uso:
//!   cargo run -p hope-dsp --example render --release                       # tudo, em demo-out/
//!   cargo run -p hope-dsp --example render --release -- <efeito> <knobs...> <saida.wav>
//!
//! Efeitos: entrada, delay, chorus, reverb, granular, vintage, resample, neblina.
//! A entrada é sempre a mesma: pad de serra com filtro ressonante + melodia de triângulo,
//! igual à demo de `docs/design/portal-reage-ao-som.html` (120 BPM).
//! O `resample` grava a partir de 2 s, congela em 6 s e solta em 14 s.
//! A `neblina` é a cadeia do preset (sem o motor): ENTRADA → RESAMPLE → (GRANULAR → DELAY, CHORUS) → REVERB,
//! com o LFO no início do resample, o Segue Volume no feedback do delay e MIX 72%.

mod common;

use common::{demo_input, repo_root, write_wav, INPUT_SECONDS, SR};
use hope_dsp::*;
use std::path::PathBuf;
use std::time::Instant;

const BLOCK: usize = 256;
const TAIL_SECONDS: f32 = 6.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let input = demo_input();
    if args.is_empty() {
        render_all(&input);
        return;
    }
    if args.len() < 2 {
        eprintln!("uso: render <efeito> <knobs...> <saida.wav>");
        std::process::exit(2);
    }
    let effect = args[0].as_str();
    let out = PathBuf::from(args.last().unwrap());
    let knobs: Vec<f32> = args[1..args.len() - 1].iter().map(|s| s.parse().expect("knob deve ser um número 0..1")).collect();
    let (l, r, secs) = run_effect(effect, &knobs, &input);
    write_wav(&out, &l, &r);
    println!("{} ({:.2}% de um núcleo)", out.display(), 100.0 * secs / (l.len() as f64 / SR as f64));
}

fn render_all(input: &(Vec<f32>, Vec<f32>)) {
    let dir = repo_root().join("demo-out");
    std::fs::create_dir_all(&dir).expect("criar demo-out/");
    write_wav(&dir.join("entrada.wav"), &input.0, &input.1);
    println!("{}", dir.join("entrada.wav").display());

    let table: &[(&str, &[f32])] = &[
        ("delay", &[0.5, 0.45, 0.6]),
        ("chorus", &[0.3, 0.6, 0.5]),
        ("reverb", &[0.7, 0.4, 0.2]),
        ("granular", &[0.4, 0.6, 0.5, 0.3]),
        ("vintage", &[0.35, 0.5, 0.4]),
        ("resample", &[0.5, 0.3, 0.5, 0.0, 0.35, 0.5, 0.4]),
    ];
    for (name, defaults) in table {
        let n = defaults.len();
        for (tag, knobs) in [("padrao", defaults.to_vec()), ("min", vec![0.0; n]), ("max", vec![1.0; n])] {
            let (l, r, secs) = run_effect(name, &knobs, input);
            let path = dir.join(format!("{name}-{tag}.wav"));
            write_wav(&path, &l, &r);
            println!("{}  knobs={knobs:?}  CPU {:.2}%", path.display(), 100.0 * secs / (l.len() as f64 / SR as f64));
        }
    }
    // extras que mostram o caráter
    let extras: &[(&str, &str, &[f32])] = &[
        ("resample", "resample-vintage", &[0.5, 0.3, 0.5, 1.0, 0.35, 0.5, 0.4]),
        ("resample", "resample-meia-velocidade", &[0.5, 0.0, 0.25, 0.0, 0.35, 0.5, 0.4]),
        ("granular", "granular-oitava-acima", &[0.5, 0.8, 1.0, 0.2]),
        ("granular", "granular-nuvem", &[0.9, 1.0, 0.5, 0.8]),
        ("delay", "delay-colcheia-pontuada", &[2.0 / 6.0, 0.6, 0.4]),
        ("reverb", "reverb-catedral", &[1.0, 0.3, 0.5]),
    ];
    for (effect, file, knobs) in extras {
        let (l, r, _) = run_effect(effect, knobs, input);
        let path = dir.join(format!("{file}.wav"));
        write_wav(&path, &l, &r);
        println!("{}  knobs={knobs:?}", path.display());
    }
    let (l, r, secs) = run_effect("neblina", &[], input);
    let path = dir.join("neblina.wav");
    write_wav(&path, &l, &r);
    println!("{}  CPU da cadeia inteira {:.2}%", path.display(), 100.0 * secs / (l.len() as f64 / SR as f64));
}

fn ctx_at(t: usize) -> ProcessCtx {
    ProcessCtx { sample_rate: SR, tempo_bpm: 120.0, playing: true, beat_pos: t as f64 / SR as f64 * 2.0 }
}

/// Roda o efeito sobre a entrada (+ cauda de silêncio). Devolve L, R e os segundos de CPU gastos.
fn run_effect(effect: &str, knobs: &[f32], input: &(Vec<f32>, Vec<f32>)) -> (Vec<f32>, Vec<f32>, f64) {
    let total = ((INPUT_SECONDS + TAIL_SECONDS) * SR) as usize;
    let mut l = input.0.clone();
    let mut r = input.1.clone();
    l.resize(total, 0.0);
    r.resize(total, 0.0);
    let _ftz = enable_ftz();
    let secs = match effect {
        "entrada" => 0.0,
        "delay" => run_node(Delay::default(), knobs, &mut l, &mut r, |_, _| {}),
        "chorus" => run_node(Chorus::default(), knobs, &mut l, &mut r, |_, _| {}),
        "reverb" => run_node(Reverb::default(), knobs, &mut l, &mut r, |_, _| {}),
        "granular" => run_node(Granular::default(), knobs, &mut l, &mut r, |_, _| {}),
        "vintage" => run_node(Vintage::default(), knobs, &mut l, &mut r, |_, _| {}),
        "resample" => run_node(Resample::default(), knobs, &mut l, &mut r, |n, t| {
            let s = t as f32 / SR;
            n.set_capture(if s < 2.0 {
                CaptureState::Free
            } else if s < 6.0 {
                CaptureState::Recording
            } else if s < 14.0 {
                CaptureState::Frozen
            } else {
                CaptureState::Free
            })
        }),
        "neblina" => run_neblina(&mut l, &mut r),
        other => {
            eprintln!("efeito desconhecido: {other}");
            std::process::exit(2);
        }
    };
    (l, r, secs)
}

fn run_node<N: SoundNode>(mut node: N, knobs: &[f32], l: &mut [f32], r: &mut [f32], mut hook: impl FnMut(&mut N, usize)) -> f64 {
    node.prepare(SR, BLOCK);
    let mut spent = 0.0;
    let mut t = 0;
    while t < l.len() {
        let n = BLOCK.min(l.len() - t);
        hook(&mut node, t);
        let t0 = Instant::now();
        node.process(&ctx_at(t), knobs, &mut l[t..t + n], &mut r[t..t + n]);
        spent += t0.elapsed().as_secs_f64();
        t += n;
    }
    spent
}

/// A cadeia da Neblina, ligada à mão (o motor de verdade é do hope-graph).
fn run_neblina(l: &mut [f32], r: &mut [f32]) -> f64 {
    let mut rs = Resample::default();
    let mut gr = Granular::default();
    let mut ch = Chorus::default();
    let mut dl = Delay::default();
    let mut rv = Reverb::default();
    let mut lfo = Lfo::default();
    let mut fol = Follower::default();
    rs.prepare(SR, BLOCK);
    gr.prepare(SR, BLOCK);
    ch.prepare(SR, BLOCK);
    dl.prepare(SR, BLOCK);
    rv.prepare(SR, BLOCK);
    lfo.prepare(SR);
    fol.prepare(SR);
    let (x, y) = (0.5f32, 0.5f32); // X → granular tam, Y → reverb tam (1 − y)
    let mix = 0.72;
    let mut bl = [[0.0f32; BLOCK]; 8];
    let mut spent = 0.0;
    let mut t = 0;
    while t < l.len() {
        let n = BLOCK.min(l.len() - t);
        let c = ctx_at(t);
        let t0 = Instant::now();
        let [dry_l, dry_r, a_l, a_r, b_l, b_r, c_l, c_r] = &mut bl;
        dry_l[..n].copy_from_slice(&l[t..t + n]);
        dry_r[..n].copy_from_slice(&r[t..t + n]);
        let lv = lfo.next_block(&c, &[0.5, 0.3], n);
        let fv = fol.next_block(&dry_l[..n], &dry_r[..n], &[0.6, 0.4]);
        // RESAMPLE (livre: passa o som), início modulado pelo LFO
        a_l[..n].copy_from_slice(&dry_l[..n]);
        a_r[..n].copy_from_slice(&dry_r[..n]);
        let inicio = (0.3 + 0.5 * lv).clamp(0.0, 1.0);
        rs.process(&c, &[0.5, inicio, 0.5, 0.0, 0.35, 0.5, 0.4], &mut a_l[..n], &mut a_r[..n]);
        // CHORUS (do resample)
        b_l[..n].copy_from_slice(&a_l[..n]);
        b_r[..n].copy_from_slice(&a_r[..n]);
        ch.process(&c, &[0.3, 0.6, 0.5], &mut b_l[..n], &mut b_r[..n]);
        // GRANULAR → DELAY (feedback com Segue Volume)
        c_l[..n].copy_from_slice(&a_l[..n]);
        c_r[..n].copy_from_slice(&a_r[..n]);
        gr.process(&c, &[x, 0.6, 0.5, 0.3], &mut c_l[..n], &mut c_r[..n]);
        let fb = (0.45 + 0.5 * fv).clamp(0.0, 1.0);
        dl.process(&c, &[0.5, fb, 0.6], &mut c_l[..n], &mut c_r[..n]);
        // REVERB recebe delay + chorus
        for i in 0..n {
            c_l[i] += b_l[i];
            c_r[i] += b_r[i];
        }
        rv.process(&c, &[1.0 - y, 0.4, 0.2], &mut c_l[..n], &mut c_r[..n]);
        for i in 0..n {
            l[t + i] = soft_clip(dry_l[i] * (1.0 - mix) + c_l[i] * mix);
            r[t + i] = soft_clip(dry_r[i] * (1.0 - mix) + c_r[i] * mix);
        }
        spent += t0.elapsed().as_secs_f64();
        t += n;
    }
    spent
}
