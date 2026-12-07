use hope_graph::{presets, Cable, ModCable, Module, ModuleId, ModuleKind, Patch, AREA_WIDTH};
use hope_ui::layout::{
    audio_in_pos, audio_out_pos, clamp_module_pos, drawn_knobs, knob_center, knob_jack_pos, module_rect, mod_out_pos,
    MIN_AREA_H,
};
use hope_ui::{cable_path, content_height, free_spot, jacks, nearest_compatible, Jack, JackKind};
use nih_plug_egui::egui::{pos2, Pos2};

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f32) / (1u64 << 31) as f32
    }
}

const KINDS: [ModuleKind; 9] = ModuleKind::ALL;

fn module(id: u32, kind: ModuleKind, pos: (f32, f32)) -> Module {
    Module { id: ModuleId(id), kind, pos, values: kind.knobs().iter().map(|k| k.default).collect() }
}

/// Um patch vazio, sem depender de construtores do hope-graph além dos presets.
fn empty() -> Patch {
    let mut p = presets::neblina();
    p.modules.clear();
    p.cables.clear();
    p.mods.clear();
    p.links.clear();
    p
}

fn random_patch(rng: &mut Lcg) -> Patch {
    let mut p = empty();
    let n = 2 + (rng.next() * 12.0) as u32;
    for i in 0..n {
        let kind = KINDS[(rng.next() * KINDS.len() as f32) as usize % KINDS.len()];
        let pos = clamp_module_pos(kind, (rng.next() * 400.0 - 50.0, rng.next() * 900.0));
        p.modules.push(module(1000 + i, kind, pos));
    }
    let ids: Vec<(ModuleId, ModuleKind)> = p.modules.iter().map(|m| (m.id, m.kind)).collect();
    for _ in 0..20 {
        let a = ids[(rng.next() * ids.len() as f32) as usize % ids.len()];
        let b = ids[(rng.next() * ids.len() as f32) as usize % ids.len()];
        if a.1.has_audio_out() && b.1.has_audio_in() {
            p.cables.push(Cable { from: a.0, to: b.0 });
        }
        if a.1.is_mod_source() && !b.1.is_mod_source() && !b.1.knobs().is_empty() {
            let k = drawn_knobs(b.1)[0];
            p.mods.push(ModCable { src: a.0, dst: b.0, knob: k, amount: 0.5 });
        }
    }
    p
}

fn all_cable_paths(p: &Patch) -> Vec<[Pos2; 4]> {
    let mut v = Vec::new();
    for c in &p.cables {
        let (a, b) = (p.module(c.from).unwrap(), p.module(c.to).unwrap());
        v.push(cable_path(audio_out_pos(a), audio_in_pos(b), false));
    }
    for c in &p.mods {
        let (a, b) = (p.module(c.src).unwrap(), p.module(c.dst).unwrap());
        v.push(cable_path(mod_out_pos(a), knob_jack_pos(b, c.knob).unwrap(), true));
    }
    v
}

#[test]
fn cables_stay_inside_width() {
    let mut rng = Lcg(42);
    let mut patches = presets::all();
    for _ in 0..100 {
        patches.push(random_patch(&mut rng));
    }
    let mut checked = 0;
    for p in &patches {
        for path in all_cable_paths(p) {
            for q in path {
                assert!((0.0..=AREA_WIDTH).contains(&q.x), "{}: ponto {q:?} fora da largura", p.name);
            }
            // Pontos de controle na mesma coluna das pontas: a curva fica entre os x das pontas.
            assert_eq!(path[0].x, path[1].x);
            assert_eq!(path[2].x, path[3].x);
            checked += 1;
        }
    }
    assert!(checked > 100);
}

#[test]
fn cable_path_goes_down_for_audio_and_up_for_mod() {
    let a = pos2(50.0, 100.0);
    let b = pos2(200.0, 300.0);
    let p = cable_path(a, b, false);
    assert!(p[1].y > a.y && p[2].y < b.y);
    let m = cable_path(a, b, true);
    assert!(m[1].y < a.y && m[2].y > b.y);
    // Pontas próximas ainda têm curva de pelo menos 22.
    let c = cable_path(pos2(10.0, 10.0), pos2(10.0, 12.0), false);
    assert_eq!(c[1].y - c[0].y, 22.0);
}

#[test]
fn jacks_match_prototype_positions() {
    let p = presets::neblina();
    let js = jacks(&p);
    // Toda caixa de som tem entrada/saída conforme o tipo; mod tem uma bolinha azul no topo.
    for m in &p.modules {
        let mine: Vec<&Jack> = js.iter().filter(|j| j.module == m.id).collect();
        assert_eq!(mine.iter().any(|j| j.kind == JackKind::AudioIn), m.kind.has_audio_in());
        assert_eq!(mine.iter().any(|j| j.kind == JackKind::AudioOut), m.kind.has_audio_out());
        assert_eq!(mine.iter().any(|j| j.kind == JackKind::ModOut), m.kind.is_mod_source());
        let knob_jacks = mine.iter().filter(|j| j.kind == JackKind::KnobIn).count();
        if m.kind.is_mod_source() {
            assert_eq!(knob_jacks, 0);
        } else {
            assert_eq!(knob_jacks, drawn_knobs(m.kind).len());
        }
    }
    // Uma caixa de 140×70 em (4,150): entrada (74,150), saída (74,220), knob 0 em (32,190) r 11.
    let g = module(1, ModuleKind::Granular, (4.0, 150.0));
    assert_eq!(audio_in_pos(&g), pos2(74.0, 150.0));
    assert_eq!(audio_out_pos(&g), pos2(74.0, 220.0));
    assert_eq!(knob_center(&g, 0), Some((pos2(32.0, 190.0), 11.0)));
    let kj = knob_jack_pos(&g, 0).unwrap();
    assert!((kj.x - 40.8).abs() < 1e-4 && (kj.y - 198.8).abs() < 1e-4);
    // RESAMPLE: 6 knobs desenhados (o "vintage" vira a chave do título).
    let r = module(2, ModuleKind::Resample, (6.0, 40.0));
    assert_eq!(drawn_knobs(ModuleKind::Resample), &[0, 1, 2, 4, 5, 6]);
    assert!(knob_center(&r, 3).is_none());
    assert_eq!(knob_center(&r, 4), Some((pos2(176.0, 88.0), 10.0)));
    // LFO: knobs menores, mais altos.
    let l = module(3, ModuleKind::Lfo, (4.0, 356.0));
    assert_eq!(knob_center(&l, 0).unwrap().1, 8.0);
    assert_eq!(mod_out_pos(&l), pos2(74.0, 356.0));
}

fn overlaps(p: &Patch, kind: ModuleKind, at: (f32, f32)) -> bool {
    let (w, h) = kind.size();
    p.modules.iter().any(|m| {
        let r = module_rect(m);
        at.0 < r.right() && at.0 + w > r.left() && at.1 < r.bottom() && at.1 + h > r.top()
    })
}

#[test]
fn free_spot_does_not_overlap() {
    let mut rng = Lcg(7);
    let mut patches = presets::all();
    for _ in 0..50 {
        patches.push(random_patch(&mut rng));
    }
    for p in &patches {
        for kind in KINDS {
            let at = free_spot(p, kind);
            assert!(!overlaps(p, kind, at), "{}: {kind:?} em {at:?} sobrepõe", p.name);
            let (w, _) = kind.size();
            assert!(at.0 >= 0.0 && at.0 + w <= AREA_WIDTH);
        }
    }
    // Com espaço livre no meio, a caixa entra lá (não embaixo de tudo).
    let mut p = empty();
    p.modules.push(module(1, ModuleKind::Input, (115.0, 0.0)));
    p.modules.push(module(2, ModuleKind::Output, (115.0, 340.0)));
    let at = free_spot(&p, ModuleKind::Delay);
    assert!(at.1 < 340.0, "{at:?}");
}

#[test]
fn free_spot_goes_below_when_full() {
    let mut p = presets::neblina();
    let mut prev_bottom = hope_ui::layout::lowest_bottom(&p);
    for i in 0..3 {
        let at = free_spot(&p, ModuleKind::Delay);
        assert!(!overlaps(&p, ModuleKind::Delay, at));
        p.modules.push(module(500 + i, ModuleKind::Delay, at));
        if i == 2 {
            assert!(at.1 > prev_bottom, "último delay em y {} não ficou abaixo de {prev_bottom}", at.1);
        }
        prev_bottom = hope_ui::layout::lowest_bottom(&p).max(prev_bottom);
    }
    assert!(content_height(&p) > 410.0);
}

#[test]
fn content_height_grows_and_shrinks() {
    let mut p = empty();
    assert_eq!(content_height(&p), MIN_AREA_H);
    p.modules.push(module(1, ModuleKind::Delay, (4.0, 100.0)));
    assert_eq!(content_height(&p), MIN_AREA_H);
    p.modules[0].pos.1 = 600.0;
    assert_eq!(content_height(&p), 600.0 + 70.0 + 12.0);
    p.modules[0].pos.1 = 800.0;
    assert_eq!(content_height(&p), 882.0);
    p.modules[0].pos.1 = 20.0;
    assert_eq!(content_height(&p), MIN_AREA_H);
    assert_eq!(content_height(&presets::neblina()), MIN_AREA_H.max(402.0 + 12.0));
}

#[test]
fn snap_finds_compatible_only() {
    let near = pos2(100.0, 100.0);
    let js = vec![
        Jack { kind: JackKind::KnobIn, module: ModuleId(1), knob: 0, pos: pos2(101.0, 100.0) },
        Jack { kind: JackKind::AudioIn, module: ModuleId(2), knob: 0, pos: pos2(108.0, 100.0) },
        Jack { kind: JackKind::AudioIn, module: ModuleId(3), knob: 0, pos: pos2(140.0, 100.0) },
    ];
    let j = nearest_compatible(&js, JackKind::AudioOut, near, ModuleId(9)).unwrap();
    assert_eq!(j.kind, JackKind::AudioIn);
    assert_eq!(j.module, ModuleId(2));
    // A própria caixa não conta.
    assert!(nearest_compatible(&js, JackKind::AudioOut, near, ModuleId(2)).is_none());
    // Longe demais (> 14 unidades): nada.
    assert!(nearest_compatible(&js, JackKind::AudioOut, pos2(100.0, 130.0), ModuleId(9)).is_none());
    // De uma bolinha de knob, só a saída de modulação serve.
    let js2 = vec![
        Jack { kind: JackKind::AudioOut, module: ModuleId(4), knob: 0, pos: pos2(100.0, 100.0) },
        Jack { kind: JackKind::ModOut, module: ModuleId(5), knob: 0, pos: pos2(110.0, 100.0) },
    ];
    assert_eq!(nearest_compatible(&js2, JackKind::KnobIn, near, ModuleId(9)).unwrap().module, ModuleId(5));
    assert_eq!(nearest_compatible(&js2, JackKind::AudioIn, near, ModuleId(9)).unwrap().module, ModuleId(4));
}

#[test]
fn modules_are_clamped_inside_area() {
    for kind in KINDS {
        let (w, _) = kind.size();
        let (x, y) = clamp_module_pos(kind, (1e6, -50.0));
        assert_eq!(x, AREA_WIDTH - w);
        assert_eq!(y, 0.0);
        let (x, y) = clamp_module_pos(kind, (f32::NAN, 5000.0));
        assert_eq!((x, y), (0.0, 1400.0));
    }
}
