//! Motor de tempo real.

use assert_no_alloc::{assert_no_alloc, reset_violation_count, violation_count, AllocDisabler};
use hope_dsp::{CaptureState, ProcessCtx};
use hope_graph::{compile, presets, Engine, EngineMsg, GlobalControls, LinkSource, ModuleId, ModuleKind, Patch};

#[global_allocator]
static A: AllocDisabler = AllocDisabler;

fn ctx(sr: f32) -> ProcessCtx {
    ProcessCtx { sample_rate: sr, tempo_bpm: 120.0, playing: true, beat_pos: 0.0 }
}

/// Ruído branco determinístico em -1..1.
struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn one(p: &Patch, kind: ModuleKind) -> ModuleId {
    p.modules.iter().find(|m| m.kind == kind).unwrap().id
}

fn passthrough() -> Patch {
    let mut p = Patch::new("PASS");
    p.connect(p.input_id().unwrap(), p.output_id().unwrap()).unwrap();
    p
}

/// Avança o `beat_pos` como um host faria.
fn advance(c: &mut ProcessCtx, n: usize) {
    c.beat_pos += n as f64 / c.sample_rate as f64 * c.tempo_bpm as f64 / 60.0;
}

#[test]
fn alloc_detector_is_active() {
    // garante que `process_does_not_allocate` prova alguma coisa neste perfil (inclusive --release)
    reset_violation_count();
    assert_no_alloc(|| {
        let v = vec![1u8; 64];
        std::hint::black_box(&v);
    });
    assert!(violation_count() > 0);
    reset_violation_count();
}

#[test]
fn passthrough_patch_is_identity() {
    let (mut e, _h) = Engine::new(&passthrough(), 48000.0, 512);
    let g = GlobalControls::default();
    let mut c = ctx(48000.0);
    let mut n = Noise(1);
    for _ in 0..200 {
        let x: Vec<f32> = (0..256).map(|_| n.next() * 0.01).collect();
        let (mut l, mut r) = (x.clone(), x.clone());
        e.process(&c, &g, &mut l, &mut r);
        advance(&mut c, 256);
        for i in 0..256 {
            assert!((l[i] - x[i]).abs() < 2e-4 && (r[i] - x[i]).abs() < 2e-4, "{} vs {}", l[i], x[i]);
        }
    }
}

#[test]
fn process_does_not_allocate() {
    let p = presets::neblina();
    let (mut e, mut h) = Engine::new(&p, 48000.0, 1024);
    let g_id = one(&p, ModuleKind::Granular);
    let d_id = one(&p, ModuleKind::Delay);
    let alt = presets::vidro_quebrado();
    let mut g = GlobalControls::default();
    let mut c = ctx(48000.0);
    let mut n = Noise(7);
    let mut l = vec![0.0f32; 1024];
    let mut r = vec![0.0f32; 1024];
    let sizes = [1usize, 7, 64, 511, 1024, 256];
    reset_violation_count();
    for i in 0..1000 {
        // fora da thread de áudio: enfileira mensagens, compila patches, recolhe o lixo
        if i % 3 == 0 {
            let _ = h.tx.push(EngineMsg::SetValue { module: g_id, knob: (i % 4) as u8, value: (i % 10) as f32 / 10.0 });
            let _ = h.tx.push(EngineMsg::SetModAmount { src: ModuleId(9), dst: d_id, knob: 1, amount: -0.5 });
        }
        if i % 37 == 0 {
            let next = if (i / 37) % 2 == 0 { &alt } else { &p };
            let _ = h.tx.push(EngineMsg::Load(compile(next, 48000.0, 1024)));
        }
        if i % 300 == 299 {
            h.collect_garbage();
        }
        g.capture = match (i / 100) % 4 {
            0 => CaptureState::Free,
            1 => CaptureState::Recording,
            2 => CaptureState::Frozen,
            _ => CaptureState::Free,
        };
        g.vintage = (i / 50) % 2 == 1;
        g.x = (i % 100) as f32 / 100.0;
        g.macros[0] = 1.0 - g.x;
        let len = sizes[i % sizes.len()];
        for k in 0..len {
            l[k] = n.next();
            r[k] = n.next();
        }
        let (bl, br) = (&mut l[..len], &mut r[..len]);
        assert_no_alloc(|| {
            e.process(&c, &g, bl, br);
            if i == 500 {
                e.reset();
            }
            std::hint::black_box(e.input_tap());
        });
        advance(&mut c, len);
    }
    assert_eq!(violation_count(), 0, "process() alocou ou liberou memória");
    h.collect_garbage();
}

#[test]
fn engine_variable_block_sizes() {
    let max_block = 1024;
    let sizes = [1usize, 7, 64, 511, max_block];
    for p in presets::all() {
        for sr in [44100.0f32, 48000.0, 96000.0] {
            let (mut e, _h) = Engine::new(&p, sr, max_block);
            let mut g = GlobalControls::default();
            let mut c = ctx(sr);
            let mut n = Noise(3);
            let total = (sr * 10.0) as usize;
            let mut done = 0usize;
            let mut k = 0usize;
            let mut l = vec![0.0f32; max_block];
            let mut r = vec![0.0f32; max_block];
            while done < total {
                let t = done as f32 / sr;
                g.capture = if t < 2.0 {
                    CaptureState::Free
                } else if t < 4.0 {
                    CaptureState::Recording
                } else if t < 7.0 {
                    CaptureState::Frozen
                } else {
                    CaptureState::Free
                };
                let len = sizes[k % sizes.len()];
                k += 1;
                for i in 0..len {
                    let ph = (done + i) as f32 / sr;
                    l[i] = 0.5 * (ph * 440.0 * std::f32::consts::TAU).sin() + 0.3 * n.next();
                    r[i] = l[i];
                }
                e.process(&c, &g, &mut l[..len], &mut r[..len]);
                for i in 0..len {
                    assert!(l[i].is_finite() && r[i].is_finite(), "{} @ {sr}", p.name);
                    assert!(l[i].abs() <= 1.0 && r[i].abs() <= 1.0);
                }
                assert_eq!(e.input_tap().len(), len);
                advance(&mut c, len);
                done += len;
            }
        }
    }
}

#[test]
fn block_bigger_than_max_block_is_handled() {
    let (mut e, _h) = Engine::new(&presets::neblina(), 48000.0, 64);
    let mut l = vec![0.5f32; 1000];
    let mut r = vec![0.5f32; 1000];
    e.process(&ctx(48000.0), &GlobalControls::default(), &mut l, &mut r);
    assert!(l.iter().chain(&r).all(|v| v.is_finite() && v.abs() <= 1.0));
    assert!(e.input_tap().len() <= 64);
}

#[test]
fn two_engines_are_independent() {
    let p = presets::neblina();
    let (mut a, _ha) = Engine::new(&p, 48000.0, 256);
    let (mut b, _hb) = Engine::new(&p, 48000.0, 256);
    let (mut b_ref, _hr) = Engine::new(&p, 48000.0, 256);
    let mut ga = GlobalControls::default();
    let g = GlobalControls::default();
    let mut c = ctx(48000.0);
    let mut n = Noise(11);
    let mut a_differs = false;
    for blk in 0..(48000 * 3 / 256) {
        let x: Vec<f32> = (0..256).map(|_| n.next() * 0.5).collect();
        if blk == 48000 / 256 {
            ga.capture = CaptureState::Frozen;
        }
        let (mut al, mut ar) = (x.clone(), x.clone());
        let (mut bl, mut br) = (x.clone(), x.clone());
        let (mut rl, mut rr) = (x.clone(), x.clone());
        a.process(&c, &ga, &mut al, &mut ar);
        b.process(&c, &g, &mut bl, &mut br);
        b_ref.process(&c, &g, &mut rl, &mut rr);
        advance(&mut c, 256);
        assert_eq!(bl, rl);
        assert_eq!(br, rr);
        if al != bl {
            a_differs = true;
        }
    }
    assert!(a_differs, "congelar a captura em A deveria mudar a saída de A");
}

#[test]
fn link_x_overrides_base_within_range() {
    let mut p = presets::neblina();
    let gr = one(&p, ModuleKind::Granular);
    let rv = one(&p, ModuleKind::Reverb);
    let dl = one(&p, ModuleKind::Delay);
    assert!(p.links.iter().any(|l| l.source == LinkSource::X && l.dst == gr && l.knob == 0));
    p.set_link_range(gr, 0, 0.2, 0.6);
    p.set_value(gr, 0, 0.9); // a base é ignorada enquanto existe a ligação
    p.link(LinkSource::Macro(2), dl, 2);
    let (mut e, _h) = Engine::new(&p, 48000.0, 256);
    let mut g = GlobalControls { x: 0.5, y: 0.25, ..GlobalControls::default() };
    g.macros[2] = 0.3;
    let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
    e.process(&ctx(48000.0), &g, &mut l, &mut r);
    assert!((e.knob_value(gr, 0).unwrap() - 0.4).abs() < 1e-6);
    // Y = 1 - g.y (a tela cresce para baixo)
    assert!((e.knob_value(rv, 0).unwrap() - 0.75).abs() < 1e-6);
    assert!((e.knob_value(dl, 2).unwrap() - 0.3).abs() < 1e-6);
    // sem ligação: a base
    assert!((e.knob_value(gr, 1).unwrap() - 0.6).abs() < 1e-6);
}

#[test]
fn set_value_message_changes_knob() {
    let p = presets::neblina();
    let gr = one(&p, ModuleKind::Granular);
    let (mut e, mut h) = Engine::new(&p, 48000.0, 256);
    assert!(h.set_value(gr, 1, 0.123));
    let (mut l, mut r) = (vec![0.0; 64], vec![0.0; 64]);
    e.process(&ctx(48000.0), &GlobalControls::default(), &mut l, &mut r);
    assert!((e.knob_value(gr, 1).unwrap() - 0.123).abs() < 1e-6);
    // fora da faixa: clamp
    assert!(h.set_value(gr, 1, 7.0));
    e.process(&ctx(48000.0), &GlobalControls::default(), &mut l, &mut r);
    assert_eq!(e.knob_value(gr, 1).unwrap(), 1.0);
}

fn lfo_patch(base: f32, amount: f32) -> (Patch, ModuleId) {
    let mut p = Patch::new("LFO");
    let (i, o) = (p.input_id().unwrap(), p.output_id().unwrap());
    let d = p.add_module(ModuleKind::Delay, (4.0, 100.0)).unwrap();
    let lfo = p.add_module(ModuleKind::Lfo, (4.0, 200.0)).unwrap();
    p.connect(i, d).unwrap();
    p.connect(d, o).unwrap();
    p.connect_mod(lfo, d, 0).unwrap();
    p.set_mod_amount(0, amount);
    p.set_value(d, 0, base);
    (p, d)
}

#[test]
fn lfo_adds_on_top_and_clamps() {
    let (p, d) = lfo_patch(0.9, 1.0);
    let (mut e, _h) = Engine::new(&p, 48000.0, 64);
    let g = GlobalControls::default();
    let mut c = ctx(48000.0);
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    let (mut l, mut r) = (vec![0.0; 64], vec![0.0; 64]);
    // 20 s a 120 BPM = 10 compassos: cobre ao menos 2 ciclos de qualquer velocidade de LFO
    for _ in 0..(48000 * 20 / 64) {
        e.process(&c, &g, &mut l, &mut r);
        advance(&mut c, 64);
        let v = e.knob_value(d, 0).unwrap();
        assert!((0.0..=1.0).contains(&v));
        lo = lo.min(v);
        hi = hi.max(v);
    }
    assert_eq!(hi, 1.0, "0.9 + LFO deveria bater no teto");
    assert!(lo < 0.8, "o LFO também desce abaixo da base (min = {lo})");
}

#[test]
fn mod_amount_message_changes_depth() {
    let (p, d) = lfo_patch(0.5, 0.5);
    let lfo = one(&p, ModuleKind::Lfo);
    let (mut e, mut h) = Engine::new(&p, 48000.0, 64);
    assert!(h.set_mod_amount(lfo, d, 0, 0.0));
    let g = GlobalControls::default();
    let mut c = ctx(48000.0);
    let (mut l, mut r) = (vec![0.0; 64], vec![0.0; 64]);
    for _ in 0..(48000 * 4 / 64) {
        e.process(&c, &g, &mut l, &mut r);
        advance(&mut c, 64);
        assert_eq!(e.knob_value(d, 0).unwrap(), 0.5);
    }
}

#[test]
fn follower_reads_live_input() {
    let mut p = Patch::new("F");
    let (i, o) = (p.input_id().unwrap(), p.output_id().unwrap());
    let d = p.add_module(ModuleKind::Delay, (4.0, 100.0)).unwrap();
    let f = p.add_module(ModuleKind::Follow, (4.0, 200.0)).unwrap();
    p.connect(i, d).unwrap();
    p.connect(d, o).unwrap();
    p.connect_mod(f, d, 1).unwrap();
    p.set_mod_amount(0, 1.0);
    p.set_value(d, 1, 0.0);
    let (mut e, _h) = Engine::new(&p, 48000.0, 128);
    let g = GlobalControls::default();
    let c = ctx(48000.0);
    let (mut l, mut r) = (vec![0.0; 128], vec![0.0; 128]);
    for _ in 0..100 {
        l.fill(0.0);
        r.fill(0.0);
        e.process(&c, &g, &mut l, &mut r);
    }
    assert!(e.knob_value(d, 1).unwrap() < 0.05);
    let mut ph = 0.0f32;
    for _ in 0..(48000 / 2 / 128) {
        for k in 0..128 {
            l[k] = (ph * std::f32::consts::TAU).sin();
            r[k] = l[k];
            ph = (ph + 440.0 / 48000.0).fract();
        }
        e.process(&c, &g, &mut l, &mut r);
    }
    assert!(e.knob_value(d, 1).unwrap() > 0.3, "{}", e.knob_value(d, 1).unwrap());
}

#[test]
fn load_crossfade_has_no_click() {
    let a = passthrough();
    let silent = Patch::new("MUDO"); // SAÍDA sem cabo: silêncio
    let (mut e, mut h) = Engine::new(&a, 48000.0, 128);
    let g = GlobalControls::default();
    let mut c = ctx(48000.0);
    let mut ph = 0.0f32;
    let mut prev = 0.0f32;
    let mut max_jump = 0.0f32;
    let mut tail_energy = [0.0f32; 3];
    for blk in 0..(48000 * 3 / 128) {
        // trocas fora do zero do seno (997 Hz não fecha ciclo em fronteira de bloco)
        if blk == 377 {
            assert!(h.load(&silent, 48000.0, 128));
        }
        if blk == 755 {
            assert!(h.load(&a, 48000.0, 128));
        }
        let mut l = [0.0f32; 128];
        for s in l.iter_mut() {
            *s = (ph * std::f32::consts::TAU).sin();
            ph = (ph + 997.0 / 48000.0).fract();
        }
        let mut r = l;
        e.process(&c, &g, &mut l, &mut r);
        advance(&mut c, 128);
        for s in l {
            max_jump = max_jump.max((s - prev).abs());
            prev = s;
        }
        // energia do fim de cada segundo: prova que as trocas aconteceram
        let sec = blk * 128 / 48000;
        if (blk * 128) % 48000 > 40000 {
            tail_energy[sec] += l.iter().map(|v| v * v).sum::<f32>();
        }
        h.collect_garbage();
    }
    assert!(tail_energy[0] > 100.0 && tail_energy[1] == 0.0 && tail_energy[2] > 100.0, "{tail_energy:?}");
    // seno de ~1 kHz após o soft clip pula ~0.13 por amostra; sem crossfade o salto chegaria a ~0.76
    assert!(max_jump < 0.2, "salto máximo {max_jump}");
}

#[test]
fn old_patch_comes_back_as_garbage() {
    let (mut e, mut h) = Engine::new(&passthrough(), 48000.0, 128);
    assert!(h.load(&presets::neblina(), 48000.0, 128));
    let (mut l, mut r) = (vec![0.0; 128], vec![0.0; 128]);
    for _ in 0..20 {
        e.process(&ctx(48000.0), &GlobalControls::default(), &mut l, &mut r);
    }
    assert_eq!(h.collect_garbage(), 1);
    assert!(e.is_processed(one(&presets::neblina(), ModuleKind::Reverb)));
}

#[test]
fn unreachable_module_is_skipped() {
    let mut p = passthrough();
    let (i, o) = (p.input_id().unwrap(), p.output_id().unwrap());
    let dangling = p.add_module(ModuleKind::Delay, (4.0, 100.0)).unwrap();
    p.connect(i, dangling).unwrap();
    let ch = p.add_module(ModuleKind::Chorus, (156.0, 100.0)).unwrap();
    let rv = p.add_module(ModuleKind::Reverb, (156.0, 200.0)).unwrap();
    p.connect(i, ch).unwrap();
    p.connect(ch, rv).unwrap();
    let lonely = p.add_module(ModuleKind::Granular, (4.0, 200.0)).unwrap();
    // sem entrada mas chegando à SAÍDA: é processada (recebe silêncio)
    let fed_by_nothing = p.add_module(ModuleKind::Delay, (4.0, 300.0)).unwrap();
    p.connect(fed_by_nothing, o).unwrap();
    let cp = compile(&p, 48000.0, 256);
    for id in [dangling, ch, rv, lonely] {
        assert!(!cp.is_processed(id), "{id:?} não chega à SAÍDA");
    }
    assert!(cp.is_processed(fed_by_nothing));
    let (mut e, _h) = Engine::new(&p, 48000.0, 256);
    assert!(!e.is_processed(dangling));
    let mut n = Noise(5);
    let x: Vec<f32> = (0..256).map(|_| n.next() * 0.01).collect();
    let (mut l, mut r) = (x.clone(), x.clone());
    e.process(&ctx(48000.0), &GlobalControls::default(), &mut l, &mut r);
    assert!(e.knob_value(dangling, 0).is_none());
}

#[test]
fn input_tap_is_mono_of_last_block() {
    let (mut e, _h) = Engine::new(&passthrough(), 48000.0, 256);
    let mut l: Vec<f32> = (0..100).map(|i| i as f32 / 100.0).collect();
    let mut r: Vec<f32> = vec![0.2; 100];
    let want: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect();
    e.process(&ctx(48000.0), &GlobalControls::default(), &mut l, &mut r);
    assert_eq!(e.input_tap(), &want[..]);
}

#[test]
fn output_never_exceeds_one() {
    for mut p in presets::all() {
        let ids: Vec<(ModuleId, usize)> = p.modules.iter().map(|m| (m.id, m.values.len())).collect();
        for (id, n) in ids {
            for k in 0..n {
                p.set_value(id, k as u8, 1.0);
            }
        }
        for i in 0..p.mods.len() {
            p.set_mod_amount(i, 1.0);
        }
        let (mut e, _h) = Engine::new(&p, 48000.0, 512);
        let mut g = GlobalControls { x: 1.0, y: 0.0, vintage: true, ..GlobalControls::default() };
        g.macros = [1.0; 8];
        let mut c = ctx(48000.0);
        let mut n = Noise(13);
        for blk in 0..(48000 * 5 / 512) {
            g.capture = match blk / 100 {
                0 => CaptureState::Recording,
                1 | 2 => CaptureState::Frozen,
                _ => CaptureState::Free,
            };
            let mut l: Vec<f32> = (0..512).map(|_| n.next()).collect();
            let mut r: Vec<f32> = (0..512).map(|_| n.next()).collect();
            e.process(&c, &g, &mut l, &mut r);
            advance(&mut c, 512);
            for v in l.iter().chain(&r) {
                assert!(v.is_finite() && v.abs() <= 1.0, "{}: {v}", p.name);
            }
        }
    }
}

#[test]
fn garbage_input_never_produces_nan() {
    let (mut e, _h) = Engine::new(&presets::vidro_quebrado(), 48000.0, 64);
    let g = GlobalControls { x: f32::NAN, y: f32::INFINITY, ..GlobalControls::default() };
    let mut l = [f32::NAN, f32::INFINITY, -f32::INFINITY, 1e30, 0.0, 0.5, 0.0, 0.0];
    let mut r = l;
    e.process(&ctx(48000.0), &g, &mut l, &mut r);
    for _ in 0..100 {
        let (mut l2, mut r2) = ([0.1f32; 64], [0.1f32; 64]);
        e.process(&ctx(48000.0), &g, &mut l2, &mut r2);
        assert!(l2.iter().chain(&r2).all(|v| v.is_finite()));
    }
    assert!(l.iter().chain(&r).all(|v| v.is_finite()));
}

/// Anti-meta da v1: "abrir um preset de fábrica e ele soar mudo". Vale também com a captura congelada.
#[test]
fn no_factory_preset_is_silent() {
    for p in presets::all() {
        let (mut e, _h) = Engine::new(&p, 48000.0, 256);
        let mut g = GlobalControls { x: p.xy.0, y: p.xy.1, vintage: p.vintage, ..GlobalControls::default() };
        let mut c = ctx(48000.0);
        let mut n = Noise(21);
        let (mut free, mut frozen) = (0.0f64, 0.0f64);
        let blocks = 48000 * 12 / 256;
        for blk in 0..blocks {
            let t = blk as f32 / blocks as f32;
            g.capture = if t < 0.25 {
                CaptureState::Free
            } else if t < 0.5 {
                CaptureState::Recording
            } else {
                CaptureState::Frozen
            };
            let mut l: Vec<f32> = (0..256).map(|_| n.next() * 0.3).collect();
            let mut r = l.clone();
            e.process(&c, &g, &mut l, &mut r);
            advance(&mut c, 256);
            let sum: f64 = l.iter().chain(&r).map(|v| (*v as f64).powi(2)).sum();
            if t < 0.5 {
                free += sum;
            } else {
                frozen += sum;
            }
        }
        for (state, sum) in [("livre", free), ("congelado", frozen)] {
            let rms = (sum / (blocks as f64 * 256.0)).sqrt();
            assert!(rms > 0.01, "{} ({state}): RMS {rms}", p.name);
        }
    }
}
