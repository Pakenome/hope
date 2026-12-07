//! Testes da Tarefa 12: a cortina e o editor inteiro rodando sem janela (egui "headless").

use hope_graph::{presets, Patch};
use hope_ui::{
    curtain_progress, draw_editor, AtomicGlobals, BackAction, Global, GlobalSource, HopeEditorState, UiEvent, UiShared,
    WindowRequest,
};
use nih_plug_egui::egui::{self, pos2, vec2, Event, PointerButton, Pos2, RawInput, Rect};
use std::sync::{Arc, RwLock};

#[test]
fn curtain_endpoints() {
    assert_eq!(curtain_progress(0.0), 0.0);
    assert_eq!(curtain_progress(0.7), 1.0);
    assert!(curtain_progress(0.35) > 0.4 && curtain_progress(0.35) < 0.6);
    assert_eq!(curtain_progress(-1.0), 0.0);
    assert_eq!(curtain_progress(5.0), 1.0);
    assert_eq!(curtain_progress(f32::NAN), 0.0);
    // Monótona.
    let mut last = 0.0;
    for i in 0..=70 {
        let v = curtain_progress(i as f32 * 0.01);
        assert!(v >= last);
        last = v;
    }
}

struct Harness {
    ctx: egui::Context,
    st: HopeEditorState,
    shared: UiShared,
    globals: Arc<AtomicGlobals>,
    t: f64,
    size: (f32, f32),
}

impl Harness {
    fn new(patch: Patch) -> Harness {
        let globals = Arc::new(AtomicGlobals::default());
        let shared = UiShared::new(Arc::new(RwLock::new(patch)), 48_000.0, globals.clone());
        Harness { ctx: egui::Context::default(), st: HopeEditorState::default(), shared, globals, t: 0.0, size: (360.0, 510.0) }
    }

    fn frame(&mut self, events: Vec<Event>) -> WindowRequest {
        self.t += 1.0 / 30.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(self.size.0, self.size.1))),
            time: Some(self.t),
            events,
            ..Default::default()
        };
        let mut req = WindowRequest::default();
        let _ = self.ctx.run(input, |ctx| {
            req = draw_editor(ctx, &mut self.st, &self.shared);
        });
        // Aplica as edições como o plugin faria.
        for ev in &req.events {
            if let UiEvent::SetGlobal(g, v) = ev {
                self.globals.set(*g, *v);
            }
        }
        if let Some((w, h)) = req.size {
            self.size = (w as f32, h as f32);
        }
        req
    }

    fn click(&mut self, p: Pos2) -> Vec<UiEvent> {
        let mut evs = Vec::new();
        evs.extend(self.frame(vec![Event::PointerMoved(p)]).events);
        evs.extend(self.frame(vec![press(p, true)]).events);
        evs.extend(self.frame(vec![press(p, false)]).events);
        evs
    }

    fn drag(&mut self, from: Pos2, to: Pos2, steps: usize) -> Vec<UiEvent> {
        let mut evs = Vec::new();
        evs.extend(self.frame(vec![Event::PointerMoved(from)]).events);
        evs.extend(self.frame(vec![press(from, true)]).events);
        for i in 1..=steps {
            let q = from + (to - from) * (i as f32 / steps as f32);
            evs.extend(self.frame(vec![Event::PointerMoved(q)]).events);
        }
        evs.extend(self.frame(vec![press(to, false)]).events);
        evs.extend(self.frame(vec![]).events);
        evs
    }
}

fn press(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() }
}

#[test]
fn editor_runs_headless_and_requests_front_size() {
    let mut h = Harness::new(presets::neblina());
    let first = h.frame(vec![]);
    assert!(first.events.is_empty());
    let mut size = first.size;
    for _ in 0..3 {
        let r = h.frame(vec![]);
        size = size.or(r.size);
    }
    assert_eq!(size, Some((360, 510)));
}

#[test]
fn front_knob_drag_emits_gesture() {
    let mut h = Harness::new(presets::neblina());
    for _ in 0..2 {
        h.frame(vec![]);
    }
    // MIX: primeira coluna, lua de 46 px em y 406.5..452.5.
    let mix = pos2(18.0 + 4.5 + 36.0, 406.5 + 23.0);
    let evs = h.drag(mix, mix + vec2(0.0, -30.0), 6);
    assert!(matches!(evs.first(), Some(UiEvent::BeginEdit(Global::Mix))), "{evs:?}");
    assert!(matches!(evs.last(), Some(UiEvent::EndEdit(Global::Mix))), "{evs:?}");
    let v = h.globals.get(Global::Mix);
    assert!((v - 0.92).abs() < 0.03, "MIX {v}");
}

#[test]
fn portal_drag_moves_xy_inside_circle() {
    let mut h = Harness::new(presets::neblina());
    for _ in 0..2 {
        h.frame(vec![]);
    }
    let c = pos2(180.0, (79.0 + 352.5) / 2.0);
    let evs = h.drag(c, c + vec2(200.0, 0.0), 5);
    assert!(evs.contains(&UiEvent::BeginEdit(Global::X)));
    let x = h.globals.get(Global::X);
    assert!((x - 0.92).abs() < 1e-3, "x {x}");
    let patch = h.shared.patch.read().unwrap();
    assert!((patch.xy.0 - 0.92).abs() < 1e-3);
}

#[test]
fn capture_pill_cycles_through_host_param() {
    let mut h = Harness::new(presets::neblina());
    for _ in 0..2 {
        h.frame(vec![]);
    }
    // Pílula CAPTURAR: à esquerda do centro, y 368.5..392.5.
    let p = pos2(150.0, 380.5);
    h.click(p);
    assert_eq!(h.globals.get(Global::Capture), 0.5);
    h.click(p);
    assert_eq!(h.globals.get(Global::Capture), 1.0);
    h.click(p);
    assert_eq!(h.globals.get(Global::Capture), 0.0);
}

#[test]
fn lemon_opens_back_and_window_grows_then_closes() {
    let mut h = Harness::new(presets::neblina());
    for _ in 0..2 {
        h.frame(vec![]);
    }
    h.click(pos2(40.0, 30.0));
    assert!(h.st.open_back);
    for _ in 0..30 {
        h.frame(vec![]);
    }
    assert_eq!(h.st.curtain_t, 1.0);
    assert!(h.size.1 > 510.0, "janela {:?}", h.size);
    let back_h = h.size.1;

    // Macro M1: arrastar para cima muda o parâmetro macro1.
    let m1 = pos2(18.0 + 324.0 / 16.0, 79.0 + 11.0);
    let evs = h.drag(m1, m1 + vec2(0.0, -75.0), 5);
    assert!(evs.contains(&UiEvent::BeginEdit(Global::Macro(0))), "{evs:?}");
    assert!((h.globals.get(Global::Macro(0)) - 0.5).abs() < 0.02);

    // Limão cortado fecha; a janela só encolhe depois da cortina subir.
    h.click(pos2(34.0, 30.0));
    assert!(!h.st.open_back);
    assert_eq!(h.size.1, back_h);
    for _ in 0..30 {
        h.frame(vec![]);
    }
    assert_eq!(h.st.curtain_t, 0.0);
    assert_eq!(h.size, (360.0, 510.0));
}

#[test]
fn back_knob_drag_sends_value_and_double_click_restores_preset() {
    let mut h = Harness::new(presets::neblina());
    h.st.open_back = true;
    h.st.curtain_t = 1.0;
    for _ in 0..3 {
        h.frame(vec![]);
    }
    let k = 324.0 / 300.0;
    let area = pos2(18.0, 79.0 + 36.0 + 4.0);
    let patch = h.shared.patch.read().unwrap().clone();
    let gran = patch.modules.iter().find(|m| m.kind == hope_graph::ModuleKind::Granular).unwrap().clone();
    let (cu, _) = hope_ui::layout::knob_center(&gran, 1).unwrap();
    let at = area + cu.to_vec2() * k;
    let before = gran.values[1];
    let evs = h.drag(at, at + vec2(0.0, -45.0), 5);
    let vals: Vec<f32> = evs
        .iter()
        .filter_map(|e| match e {
            UiEvent::Back(BackAction::Value { module, knob: 1, value }) if *module == gran.id => Some(*value),
            _ => None,
        })
        .collect();
    assert!(!vals.is_empty(), "{evs:?}");
    let after = h.shared.patch.read().unwrap().module(gran.id).unwrap().values[1];
    let expected = (before + 45.0 / 150.0).min(1.0);
    assert!((after - expected).abs() < 0.02, "antes {before}, depois {after}");

    // Dois cliques: volta ao valor do preset (a referência).
    h.frame(vec![Event::PointerMoved(at)]);
    for _ in 0..2 {
        h.frame(vec![press(at, true)]);
        h.frame(vec![press(at, false)]);
    }
    h.frame(vec![]);
    let restored = h.shared.patch.read().unwrap().module(gran.id).unwrap().values[1];
    assert_eq!(restored, before);
}

#[test]
fn cable_that_makes_a_loop_is_rejected() {
    let mut h = Harness::new(presets::neblina());
    h.st.open_back = true;
    h.st.curtain_t = 1.0;
    for _ in 0..3 {
        h.frame(vec![]);
    }
    let k = 324.0 / 300.0;
    let area = pos2(18.0, 79.0 + 36.0 + 4.0);
    let patch = h.shared.patch.read().unwrap().clone();
    let find = |kind| patch.modules.iter().find(|m| m.kind == kind).unwrap().clone();
    let delay = find(hope_graph::ModuleKind::Delay);
    let gran = find(hope_graph::ModuleKind::Granular);
    // Granular → Delay já existe: puxar da saída do Delay até a entrada do Granular faz loop.
    let from = area + hope_ui::layout::audio_out_pos(&delay).to_vec2() * k;
    let to = area + hope_ui::layout::audio_in_pos(&gran).to_vec2() * k;
    let cables_before = patch.cables.len();
    let evs = h.drag(from, to, 8);
    assert!(evs.contains(&UiEvent::Back(BackAction::Rejected(hope_graph::PatchError::WouldLoop))), "{evs:?}");
    assert_eq!(h.shared.patch.read().unwrap().cables.len(), cables_before);
}

#[test]
fn ring_drag_changes_mod_amount_without_recompiling() {
    let mut h = Harness::new(presets::neblina());
    h.st.open_back = true;
    h.st.curtain_t = 1.0;
    for _ in 0..3 {
        h.frame(vec![]);
    }
    let k = 324.0 / 300.0;
    let area = pos2(18.0, 79.0 + 36.0 + 4.0);
    let patch = h.shared.patch.read().unwrap().clone();
    let (mi, mc) = patch.mods.iter().enumerate().next().expect("neblina tem modulação");
    let dst = patch.module(mc.dst).unwrap().clone();
    let (cu, r) = hope_ui::layout::knob_center(&dst, mc.knob).unwrap();
    // Topo do anel (fora da lua, longe da bolinha do knob).
    let at = area + (cu.to_vec2() + vec2(0.0, -(r + 3.5))) * k;
    let before = mc.amount;
    let evs = h.drag(at, at + vec2(0.0, -30.0), 5);
    assert!(
        evs.iter().any(|e| matches!(e, UiEvent::Back(BackAction::ModAmount { src, dst: d, knob, .. }) if *src == mc.src && *d == mc.dst && *knob == mc.knob)),
        "{evs:?}"
    );
    assert!(!evs.contains(&UiEvent::Back(BackAction::Changed)), "arrastar o anel não pode recompilar: {evs:?}");
    let after = h.shared.patch.read().unwrap().mods[mi].amount;
    assert!((after - (before + 0.4).min(1.0)).abs() < 0.03, "antes {before}, depois {after}");
}
