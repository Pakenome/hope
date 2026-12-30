//! Patch, regras dos cabos e presets.

use hope_graph::{presets, LinkSource, ModuleId, ModuleKind, Patch, PatchError, MAX_MODULES, PATCH_VERSION};

fn ids_of(p: &Patch, kind: ModuleKind) -> Vec<ModuleId> {
    p.modules.iter().filter(|m| m.kind == kind).map(|m| m.id).collect()
}
fn one(p: &Patch, kind: ModuleKind) -> ModuleId {
    let v = ids_of(p, kind);
    assert_eq!(v.len(), 1, "esperava uma caixa {kind:?}");
    v[0]
}

#[test]
fn neblina_is_valid_and_roundtrips() {
    let p = presets::neblina();
    assert_eq!(Patch::from_json(&p.to_json()).unwrap(), p)
}

#[test]
fn every_preset_roundtrips() {
    for p in presets::all() {
        assert_eq!(Patch::from_json(&p.to_json()).unwrap(), p, "preset {}", p.name);
        assert_eq!(p.version, PATCH_VERSION);
    }
}

#[test]
fn every_preset_has_input_and_output() {
    let all = presets::all();
    assert!(all.len() >= 3);
    for p in &all {
        assert_eq!(ids_of(p, ModuleKind::Input).len(), 1, "{}", p.name);
        assert_eq!(ids_of(p, ModuleKind::Output).len(), 1, "{}", p.name);
        assert!(p.modules.len() <= MAX_MODULES);
        for m in &p.modules {
            assert_eq!(m.values.len(), m.kind.knobs().len(), "{} {:?}", p.name, m.kind);
        }
    }
}

#[test]
fn presets_match_prototype() {
    let n = presets::neblina();
    assert_eq!(n.name, "NEBLINA");
    assert_eq!(n.modules.len(), 9);
    assert_eq!(n.cables.len(), 7);
    assert_eq!(n.mods.len(), 2);
    assert_eq!(n.links.len(), 2);
    assert_eq!(n.xy, (0.5, 0.5));
    assert!(!n.vintage);
    let r = n.module(one(&n, ModuleKind::Resample)).unwrap();
    assert_eq!(r.pos, (6.0, 40.0));
    assert_eq!(r.values, vec![0.5, 0.3, 0.5, 0.0, 0.35, 0.5, 0.4]);

    let v = presets::vidro_quebrado();
    assert_eq!(v.name, "VIDRO QUEBRADO");
    assert!(v.vintage);
    assert_eq!(v.xy, (0.7, 0.35));
    let r = v.module(one(&v, ModuleKind::Resample)).unwrap();
    // protótipo [.3,.6,.7,.15,.25,.6] sem o knob vintage → vintage 0 entra no índice 3
    assert_eq!(r.values, vec![0.3, 0.6, 0.7, 0.0, 0.15, 0.25, 0.6]);
    let g = one(&v, ModuleKind::Granular);
    assert_eq!(v.mods.len(), 1);
    assert_eq!((v.mods[0].dst, v.mods[0].knob, v.mods[0].amount), (g, 2, 0.5));

    let c = presets::coro_distante();
    assert_eq!(c.name, "CORO DISTANTE");
    assert_eq!(c.modules.len(), 6);
    assert_eq!(c.cables.len(), 5);
    let x = c.links.iter().find(|l| l.source == LinkSource::X).unwrap();
    assert_eq!((x.dst, x.knob, x.min, x.max), (one(&c, ModuleKind::Chorus), 1, 0.0, 1.0));
}

#[test]
fn connect_rejects_loop() {
    let mut p = presets::neblina();
    let g = one(&p, ModuleKind::Granular);
    let d = one(&p, ModuleKind::Delay);
    assert!(p.cables.iter().any(|c| c.from == g && c.to == d));
    let before = p.cables.clone();
    assert_eq!(p.connect(d, g), Err(PatchError::WouldLoop));
    assert_eq!(p.cables, before);
    // loop indireto: reverb → resample (R→G→D→V já existe)
    let v = one(&p, ModuleKind::Reverb);
    let r = one(&p, ModuleKind::Resample);
    assert_eq!(p.connect(v, r), Err(PatchError::WouldLoop));
    assert_eq!(p.cables, before);
}

#[test]
fn self_connection_is_loop() {
    let mut p = Patch::new("T");
    let d = p.add_module(ModuleKind::Delay, (4.0, 100.0)).unwrap();
    assert_eq!(p.connect(d, d), Err(PatchError::WouldLoop));
    assert!(p.cables.is_empty());
}

#[test]
fn many_cables_into_one_input_and_out_of_one_output() {
    let mut p = Patch::new("T");
    let i = p.input_id().unwrap();
    let o = p.output_id().unwrap();
    let a = p.add_module(ModuleKind::Delay, (0.0, 50.0)).unwrap();
    let b = p.add_module(ModuleKind::Chorus, (0.0, 100.0)).unwrap();
    let c = p.add_module(ModuleKind::Reverb, (0.0, 150.0)).unwrap();
    for m in [a, b, c] {
        assert_eq!(p.connect(i, m), Ok(()));
        assert_eq!(p.connect(m, o), Ok(()));
    }
    assert_eq!(p.cables.len(), 6);
}

#[test]
fn incompatible_ports_rejected() {
    let mut p = Patch::new("T");
    let i = p.input_id().unwrap();
    let o = p.output_id().unwrap();
    let l = p.add_module(ModuleKind::Lfo, (0.0, 200.0)).unwrap();
    assert_eq!(p.connect(o, i), Err(PatchError::IncompatiblePorts));
    assert_eq!(p.connect(l, o), Err(PatchError::IncompatiblePorts));
    assert_eq!(p.connect(i, l), Err(PatchError::IncompatiblePorts));
    assert_eq!(p.connect(i, ModuleId(999)), Err(PatchError::NoSuchModule));
}

#[test]
fn duplicate_cable_rejected() {
    let mut p = Patch::new("T");
    let i = p.input_id().unwrap();
    let o = p.output_id().unwrap();
    assert_eq!(p.connect(i, o), Ok(()));
    assert_eq!(p.connect(i, o), Err(PatchError::Duplicate));
    assert_eq!(p.cables.len(), 1);
}

#[test]
fn disconnect_removes_by_index() {
    let mut p = presets::neblina();
    let n = p.cables.len();
    let second = p.cables[1];
    p.disconnect(0);
    assert_eq!(p.cables.len(), n - 1);
    assert_eq!(p.cables[0], second);
    p.disconnect(999); // fora do intervalo: nada acontece
    assert_eq!(p.cables.len(), n - 1);
}

#[test]
fn one_lfo_modulates_many_knobs() {
    let mut p = presets::neblina();
    let l = one(&p, ModuleKind::Lfo);
    let g = one(&p, ModuleKind::Granular);
    let c = one(&p, ModuleKind::Chorus);
    let before = p.mods.len();
    assert_eq!(p.connect_mod(l, g, 0), Ok(()));
    assert_eq!(p.connect_mod(l, g, 3), Ok(()));
    assert_eq!(p.connect_mod(l, c, 1), Ok(()));
    assert_eq!(p.mods.len(), before + 3);
    assert!(p.mods.iter().all(|m| m.amount == 0.5));
    assert_eq!(p.connect_mod(l, g, 0), Err(PatchError::Duplicate));
    // knob fora da tabela
    assert_eq!(p.connect_mod(l, c, 3), Err(PatchError::IncompatiblePorts));
    p.disconnect_mod(before);
    assert_eq!(p.mods.len(), before + 2);
}

#[test]
fn mod_from_non_source_rejected() {
    let mut p = presets::neblina();
    let g = one(&p, ModuleKind::Granular);
    let d = one(&p, ModuleKind::Delay);
    let l = one(&p, ModuleKind::Lfo);
    let f = one(&p, ModuleKind::Follow);
    let before = p.mods.clone();
    assert_eq!(p.connect_mod(g, d, 0), Err(PatchError::IncompatiblePorts));
    // caixas de modulação não têm entrada de knob (como no protótipo)
    assert_eq!(p.connect_mod(l, f, 0), Err(PatchError::IncompatiblePorts));
    assert_eq!(p.mods, before);
}

#[test]
fn fifteenth_module_rejected() {
    let mut p = Patch::new("T");
    while p.modules.len() < MAX_MODULES {
        p.add_module(ModuleKind::Delay, (4.0, 40.0)).unwrap();
    }
    assert_eq!(p.add_module(ModuleKind::Delay, (4.0, 40.0)), Err(PatchError::TooManyModules));
    assert_eq!(p.modules.len(), MAX_MODULES);
}

#[test]
fn new_module_gets_defaults_and_fresh_id() {
    let mut p = presets::neblina();
    let max = p.modules.iter().map(|m| m.id).max().unwrap();
    let id = p.add_module(ModuleKind::Reverb, (4.0, 400.0)).unwrap();
    assert!(id > max);
    let m = p.module(id).unwrap();
    assert_eq!(m.values, vec![0.7, 0.4, 0.2]);
    assert_eq!(m.pos, (4.0, 400.0));
    // ids não são reaproveitados depois de remover
    p.remove_module(id).unwrap();
    let id2 = p.add_module(ModuleKind::Reverb, (4.0, 400.0)).unwrap();
    assert!(id2 > id);
    // o next_id sobrevive ao JSON
    let q = Patch::from_json(&p.to_json()).unwrap();
    let mut q2 = q.clone();
    assert!(q2.add_module(ModuleKind::Delay, (0.0, 0.0)).unwrap() > id2);
}

#[test]
fn second_input_or_output_rejected() {
    let mut p = Patch::new("T");
    assert_eq!(p.add_module(ModuleKind::Input, (0.0, 0.0)), Err(PatchError::Duplicate));
    assert_eq!(p.add_module(ModuleKind::Output, (0.0, 0.0)), Err(PatchError::Duplicate));
}

#[test]
fn input_output_not_removable() {
    let mut p = presets::neblina();
    let i = one(&p, ModuleKind::Input);
    let o = one(&p, ModuleKind::Output);
    assert_eq!(p.remove_module(i), Err(PatchError::NotRemovable));
    assert_eq!(p.remove_module(o), Err(PatchError::NotRemovable));
    assert_eq!(p.remove_module(ModuleId(999)), Err(PatchError::NoSuchModule));
    assert_eq!(p, presets::neblina());
}

#[test]
fn removing_module_removes_its_cables_mods_links() {
    let mut p = presets::neblina();
    let g = one(&p, ModuleKind::Granular);
    let l = one(&p, ModuleKind::Lfo);
    p.connect_mod(l, g, 1).unwrap();
    p.link(LinkSource::Macro(2), g, 2);
    assert!(p.cables.iter().any(|c| c.from == g || c.to == g));
    assert!(p.links.iter().any(|k| k.dst == g));
    p.remove_module(g).unwrap();
    assert!(p.module(g).is_none());
    assert!(!p.cables.iter().any(|c| c.from == g || c.to == g));
    assert!(!p.mods.iter().any(|m| m.src == g || m.dst == g));
    assert!(!p.links.iter().any(|k| k.dst == g));
    // os outros continuam
    assert!(p.mods.iter().any(|m| m.src == l));
    // remover a fonte apaga os cabos de modulação que saem dela
    p.remove_module(l).unwrap();
    assert!(!p.mods.iter().any(|m| m.src == l));
}

#[test]
fn link_replaces_existing_on_same_knob() {
    let mut p = presets::neblina();
    let g = one(&p, ModuleKind::Granular);
    let n = p.links.len();
    p.link(LinkSource::Y, g, 0); // o X já está em granular knob 0
    assert_eq!(p.links.len(), n);
    let k = p.links.iter().find(|k| k.dst == g && k.knob == 0).unwrap();
    assert_eq!(k.source, LinkSource::Y);
    assert_eq!((k.min, k.max), (0.0, 1.0));
    // o mesmo eixo pode controlar vários knobs
    p.link(LinkSource::Y, g, 1);
    assert_eq!(p.links.len(), n + 1);
    p.unlink(g, 1);
    assert_eq!(p.links.len(), n);
    // entradas inválidas são ignoradas
    p.link(LinkSource::Macro(8), g, 2);
    p.link(LinkSource::X, g, 9);
    p.link(LinkSource::X, ModuleId(999), 0);
    assert_eq!(p.links.len(), n);
}

#[test]
fn set_value_clamps() {
    let mut p = presets::neblina();
    let d = one(&p, ModuleKind::Delay);
    p.set_value(d, 1, 3.0);
    assert_eq!(p.module(d).unwrap().values[1], 1.0);
    p.set_value(d, 1, -1.0);
    assert_eq!(p.module(d).unwrap().values[1], 0.0);
    p.set_value(d, 1, f32::NAN);
    assert_eq!(p.module(d).unwrap().values[1], 0.0);
    p.set_value(d, 7, 0.5); // knob inexistente: ignorado
    p.set_value(ModuleId(999), 0, 0.5);
}

#[test]
fn set_mod_amount_clamps() {
    let mut p = presets::neblina();
    p.set_mod_amount(0, -3.0);
    assert_eq!(p.mods[0].amount, -1.0);
    p.set_mod_amount(0, 0.25);
    assert_eq!(p.mods[0].amount, 0.25);
    p.set_mod_amount(99, 0.25);
}

#[test]
fn load_corrupt_state_falls_back_to_neblina() {
    assert_eq!(Patch::from_json_or_default("{lixo"), presets::neblina());
    assert_eq!(Patch::from_json_or_default(r#"{"version":99}"#), presets::neblina());
    assert_eq!(Patch::from_json_or_default(""), presets::neblina());
    // versão futura, mesmo com o resto válido
    let mut v: serde_json::Value = serde_json::from_str(&presets::coro_distante().to_json()).unwrap();
    v["version"] = serde_json::json!(2);
    assert_eq!(Patch::from_json(&v.to_string()), Err(PatchError::BadData));
    // estado válido de outro preset é carregado normalmente
    assert_eq!(Patch::from_json_or_default(&presets::coro_distante().to_json()), presets::coro_distante());
}

#[test]
fn structurally_invalid_json_rejected() {
    let base: serde_json::Value = serde_json::from_str(&presets::neblina().to_json()).unwrap();
    let bad = |f: &dyn Fn(&mut serde_json::Value)| {
        let mut v = base.clone();
        f(&mut v);
        Patch::from_json(&v.to_string())
    };
    // loop
    assert_eq!(
        bad(&|v| {
            let c = v["cables"][0].clone();
            let mut r = c.clone();
            r["from"] = c["to"].clone();
            r["to"] = c["from"].clone();
            v["cables"].as_array_mut().unwrap().push(r);
        }),
        Err(PatchError::BadData)
    );
    // cabo para caixa que não existe
    assert_eq!(bad(&|v| v["cables"][0]["to"] = serde_json::json!(999)), Err(PatchError::BadData));
    // knob a mais
    assert_eq!(bad(&|v| v["modules"][1]["values"].as_array_mut().unwrap().push(serde_json::json!(0.5))), Err(PatchError::BadData));
    // sem SAÍDA
    assert_eq!(
        bad(&|v| {
            v["modules"].as_array_mut().unwrap().retain(|m| m["kind"] != "Output");
            v["cables"].as_array_mut().unwrap().retain(|c| c["to"] != serde_json::json!(7));
        }),
        Err(PatchError::BadData)
    );
    // valores fora da faixa são corrigidos (não rejeitados)
    let p = bad(&|v| v["modules"][2]["values"][0] = serde_json::json!(5.0)).unwrap();
    assert_eq!(p.modules[2].values[0], 1.0);
}

#[test]
fn new_patch_has_input_and_output_only() {
    let p = Patch::new("INIT");
    assert_eq!(p.name, "INIT");
    assert_eq!(p.modules.len(), 2);
    assert!(p.input_id().is_some() && p.output_id().is_some());
    assert!(p.cables.is_empty());
    assert_eq!(p.validate(), Ok(()));
    assert!(!p.has_resample());
    assert!(presets::neblina().has_resample());
}

#[test]
fn twelve_factory_presets_are_complete() {
    let all = presets::all();
    assert_eq!(all.len(), 12);
    for (i, p) in all.iter().enumerate() {
        assert_eq!(p.validate(), Ok(()), "{}", p.name);
        assert!(all[..i].iter().all(|o| o.name != p.name), "nome repetido: {}", p.name);
        for source in [LinkSource::X, LinkSource::Y] {
            assert!(p.links.iter().any(|l| l.source == source), "{}: {source:?} solto", p.name);
        }
        assert!(!p.mods.is_empty(), "{}: sem movimento", p.name);
        // Os três do protótipo mantêm as posições originais; os outros não podem ter caixas sobrepostas.
        for (k, a) in p.modules.iter().enumerate().filter(|_| i >= 3) {
            let (aw, ah) = a.kind.size();
            assert!(a.pos.0 >= 0.0 && a.pos.0 + aw <= hope_graph::AREA_WIDTH, "{}: {:?} fora da largura", p.name, a.kind);
            for b in &p.modules[..k] {
                let (bw, bh) = b.kind.size();
                let apart = a.pos.0 >= b.pos.0 + bw
                    || b.pos.0 >= a.pos.0 + aw
                    || a.pos.1 >= b.pos.1 + bh
                    || b.pos.1 >= a.pos.1 + ah;
                assert!(apart, "{}: {:?} em cima de {:?}", p.name, a.kind, b.kind);
            }
        }
    }
}
