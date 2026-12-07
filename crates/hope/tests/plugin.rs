use hope::{output_sample, persist_roundtrip, user_presets, HopeParams, PatchState, PARAM_IDS};
use hope_graph::presets;
use nih_plug::params::persist::PersistentField;
use nih_plug::prelude::*;

#[test]
fn param_ids_are_stable() {
    let p = HopeParams::default();
    let ids: Vec<String> = p.param_map().into_iter().map(|(id, _, _)| id).collect();
    assert_eq!(ids, PARAM_IDS.iter().map(|s| s.to_string()).collect::<Vec<_>>());
}

#[test]
fn param_defaults_match_the_ui() {
    use hope_ui::Global;
    let p = HopeParams::default();
    for i in 0..Global::COUNT {
        let g = Global::from_index(i);
        assert!((p.global(g) - g.default_value()).abs() < 1e-4, "{g:?}: {} vs {}", p.global(g), g.default_value());
    }
}

#[test]
fn state_roundtrip_through_persist() {
    let p = HopeParams::default();
    *p.patch.patch.write().unwrap() = presets::coro_distante();
    assert_eq!(persist_roundtrip(&p), presets::coro_distante());
}

#[test]
fn load_corrupt_state_falls_back_to_neblina() {
    let s = PatchState::default();
    *s.patch.write().unwrap() = presets::vidro_quebrado();
    s.set("{ isso não é um patch".to_string());
    assert_eq!(s.get(), presets::neblina());
    s.set(String::new());
    assert_eq!(s.get(), presets::neblina());
}

#[test]
fn user_preset_save_and_list() {
    let dir = std::env::temp_dir().join(format!("hope-presets-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut p = presets::neblina();
    p.name = "MEU/PRESET".into();
    let a = user_presets::save_in(&dir, &p).unwrap();
    let b = user_presets::save_in(&dir, &p).unwrap();
    assert_ne!(a, b, "não sobrescreve");
    let all = user_presets::list_presets_in(Some(&dir));
    let factory = presets::all().len();
    assert_eq!(all.len(), factory + 2);
    assert_eq!(all[..factory], presets::all()[..]);
    assert_eq!(all[factory].name, a);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fast_mix_automation_has_no_clicks() {
    // MIX alternando 0↔1 a cada bloco de 32, seno 0 dBFS no seco e silêncio no molhado.
    let sr = 48_000.0;
    let mix = Smoother::<f32>::new(SmoothingStyle::Linear(20.0));
    mix.reset(0.0);
    let mut prev = 0.0f32;
    let mut max_jump = 0.0f32;
    let mut phase = 0.0f32;
    for block in 0..400 {
        mix.set_target(sr, if block % 2 == 0 { 1.0 } else { 0.0 });
        for _ in 0..32 {
            phase += 2.0 * std::f32::consts::PI * 100.0 / sr;
            let dry = phase.sin();
            let (l, _) = output_sample((dry, dry), (0.0, 0.0), mix.next(), 1.0, 0.0, 1.0);
            max_jump = max_jump.max((l - prev).abs());
            prev = l;
        }
    }
    assert!(max_jump < 0.2, "salto {max_jump}");
}

#[test]
fn output_stage_basics() {
    // MIX 0 = seco, 1 = molhado; STEREO 0 = mono; PAN todo à esquerda cala a direita.
    assert_eq!(output_sample((0.5, -0.5), (0.1, 0.1), 0.0, 1.0, 0.0, 1.0), (0.5, -0.5));
    let (l, r) = output_sample((0.5, -0.5), (0.1, 0.2), 1.0, 1.0, 0.0, 1.0);
    assert!((l - 0.1).abs() < 1e-6 && (r - 0.2).abs() < 1e-6);
    let (l, r) = output_sample((0.6, 0.2), (0.0, 0.0), 0.0, 0.0, 0.0, 1.0);
    assert!((l - r).abs() < 1e-6);
    let (_, r) = output_sample((0.6, 0.2), (0.0, 0.0), 0.0, 1.0, -1.0, 1.0);
    assert_eq!(r, 0.0);
    let (l, r) = output_sample((f32::NAN, f32::INFINITY), (0.0, 0.0), 0.0, 1.0, 0.0, 1.0);
    assert!(l.is_finite() && r.is_finite());
}
