//! O motor de tempo real: `compile()` transforma um `Patch` num `CompiledPatch` (fora da thread de
//! áudio) e o `Engine` o executa sem alocar e sem travar.
//!
//! Regras (plano, Tarefa 8):
//! - a entrada de cada caixa **soma** todos os cabos que chegam; sem cabo = silêncio;
//! - caixa cuja saída não chega à SAÍDA não é processada;
//! - knob efetivo = `clamp(base_ou_link + Σ amount·fonte, 0, 1)`, com `base_ou_link = min + (max-min)·fonte_link`
//!   quando há ligação (X = `g.x`, Y = `1 - g.y`, Macro = `g.macros[i]`);
//! - LFO em -1..1; Segue Volume em 0..1, lendo a entrada ao vivo do plugin;
//! - `vintage_on` de cada Resample = `g.vintage`; `g.capture` vai para todas as caixas Resample;
//! - `Load` faz crossfade de 30 ms; o patch velho volta por `garbage`;
//! - saída: `soft_clip`.
//!
//! Além do plano: o motor trabalha em sub-blocos de `CONTROL_BLOCK` amostras (knobs e modulação são
//! atualizados a cada sub-bloco, sem "degraus" longos com buffers grandes do host), e no `Load` as
//! caixas com o mesmo id e tipo **passam o estado** (cauda do reverb, captura congelada, fase do LFO)
//! do patch velho para o novo.

use crate::kind::ModuleKind;
use crate::msg::{EngineMsg, GlobalControls};
use crate::nodes::{self, GraphNode, ModSource};
use crate::patch::{LinkSource, ModuleId, Patch};
use hope_dsp::ProcessCtx;
use rtrb::{Consumer, Producer, PushError, RingBuffer};

/// Tamanho do sub-bloco interno: o `max_block` com que as caixas são preparadas e a taxa de controle.
pub const CONTROL_BLOCK: usize = 64;
/// Duração do crossfade de `EngineMsg::Load`.
pub const LOAD_FADE_SECONDS: f32 = 0.03;
/// Capacidade da fila de mensagens tela → motor.
pub const MSG_CAPACITY: usize = 1024;
/// Capacidade da fila de lixo motor → tela.
pub const GARBAGE_CAPACITY: usize = 16;

/// Índice do knob `vintage` na tabela do Resample.
const RESAMPLE_VINTAGE_KNOB: usize = 3;

#[derive(Clone, Copy, Debug)]
enum Src {
    Input,
    Node(usize),
}

#[derive(Clone, Copy, Debug)]
enum Target {
    Node(usize),
    Mod(usize),
}

struct CNode {
    id: ModuleId,
    kind: ModuleKind,
    node: Box<dyn GraphNode>,
    inputs: Vec<Src>,
    base: Vec<f32>,
    eff: Vec<f32>,
    l: Vec<f32>,
    r: Vec<f32>,
}

struct CModSrc {
    id: ModuleId,
    kind: ModuleKind,
    src: ModSource,
    base: Vec<f32>,
    eff: Vec<f32>,
    value: f32,
}

struct CMod {
    src: usize,
    dst: usize,
    knob: usize,
    amount: f32,
    src_id: ModuleId,
    dst_id: ModuleId,
}

struct CLink {
    source: LinkSource,
    target: Target,
    knob: usize,
    min: f32,
    max: f32,
}

/// Um patch pronto para tocar: ordem topológica, caixas preparadas, buffers e tabelas de modulação.
/// Criado por `compile` (aloca); executado e descartado sem alocar pelo `Engine`.
pub struct CompiledPatch {
    sample_rate: f32,
    input_id: Option<ModuleId>,
    output_id: Option<ModuleId>,
    nodes: Vec<CNode>,
    out_inputs: Vec<Src>,
    mod_srcs: Vec<CModSrc>,
    mods: Vec<CMod>,
    links: Vec<CLink>,
}

fn clamp01(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Compila o patch. **Aloca**: chamar fora da thread de áudio.
pub fn compile(patch: &Patch, sample_rate: f32, max_block: usize) -> Box<CompiledPatch> {
    let _ = max_block; // as caixas sempre recebem no máximo CONTROL_BLOCK amostras
    let sr = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48000.0 };
    let input_id = patch.input_id();
    let output_id = patch.output_id();

    // 1. caixas de som cuja saída chega à SAÍDA (busca para trás a partir da SAÍDA)
    let mut alive: Vec<ModuleId> = Vec::new();
    if let Some(out) = output_id {
        let mut stack = vec![out];
        while let Some(n) = stack.pop() {
            for c in patch.cables.iter().filter(|c| c.to == n) {
                if !alive.contains(&c.from) {
                    alive.push(c.from);
                    stack.push(c.from);
                }
            }
        }
    }
    let is_sound = |id: ModuleId| {
        patch
            .module(id)
            .map(|m| m.kind.has_audio_in() && m.kind.has_audio_out())
            .unwrap_or(false)
    };
    // ordem do patch, para o resultado ser determinístico
    let candidates: Vec<ModuleId> =
        patch.modules.iter().map(|m| m.id).filter(|id| alive.contains(id) && is_sound(*id)).collect();

    // 2. ordem topológica (Kahn). Caixas presas num ciclo (patch inválido) ficam de fora.
    let mut indeg: Vec<usize> = candidates
        .iter()
        .map(|id| patch.cables.iter().filter(|c| c.to == *id && candidates.contains(&c.from)).count())
        .collect();
    let mut order: Vec<ModuleId> = Vec::with_capacity(candidates.len());
    let mut ready: Vec<usize> = (0..candidates.len()).filter(|&i| indeg[i] == 0).collect();
    while let Some(i) = ready.pop() {
        let id = candidates[i];
        order.push(id);
        for c in patch.cables.iter().filter(|c| c.from == id) {
            if let Some(j) = candidates.iter().position(|x| *x == c.to) {
                indeg[j] -= 1;
                if indeg[j] == 0 {
                    ready.push(j);
                }
            }
        }
    }

    let src_of = |from: ModuleId, order: &[ModuleId], limit: usize| -> Option<Src> {
        if Some(from) == input_id {
            Some(Src::Input)
        } else {
            order[..limit].iter().position(|x| *x == from).map(Src::Node)
        }
    };

    let nodes: Vec<CNode> = order
        .iter()
        .enumerate()
        .map(|(i, &id)| {
            let m = patch.module(id).expect("id vem do patch");
            let inputs = patch.cables.iter().filter(|c| c.to == id).filter_map(|c| src_of(c.from, &order, i)).collect();
            let mut node = nodes::make_node(m.kind);
            node.prepare(sr, CONTROL_BLOCK);
            let base: Vec<f32> = m.values.iter().map(|v| clamp01(*v)).collect();
            CNode {
                id,
                kind: m.kind,
                node,
                inputs,
                eff: base.clone(),
                base,
                l: vec![0.0; CONTROL_BLOCK],
                r: vec![0.0; CONTROL_BLOCK],
            }
        })
        .collect();

    let out_inputs: Vec<Src> = match output_id {
        Some(out) => patch.cables.iter().filter(|c| c.to == out).filter_map(|c| src_of(c.from, &order, order.len())).collect(),
        None => Vec::new(),
    };

    // 3. fontes de modulação (sempre calculadas: são baratas)
    let mod_srcs: Vec<CModSrc> = patch
        .modules
        .iter()
        .filter_map(|m| {
            let src = ModSource::new(m.kind, sr)?;
            let base: Vec<f32> = m.values.iter().map(|v| clamp01(*v)).collect();
            Some(CModSrc { id: m.id, kind: m.kind, src, eff: base.clone(), base, value: 0.0 })
        })
        .collect();

    let node_index = |id: ModuleId| nodes.iter().position(|n| n.id == id);
    let mods: Vec<CMod> = patch
        .mods
        .iter()
        .filter_map(|mc| {
            let src = mod_srcs.iter().position(|s| s.id == mc.src)?;
            let dst = node_index(mc.dst)?;
            let knob = mc.knob as usize;
            if knob >= nodes[dst].base.len() {
                return None;
            }
            let amount = if mc.amount.is_finite() { mc.amount.clamp(-1.0, 1.0) } else { 0.0 };
            Some(CMod { src, dst, knob, amount, src_id: mc.src, dst_id: mc.dst })
        })
        .collect();

    let links: Vec<CLink> = patch
        .links
        .iter()
        .filter_map(|l| {
            if matches!(l.source, LinkSource::Macro(i) if i >= 8) {
                return None;
            }
            let knob = l.knob as usize;
            let (target, n) = if let Some(i) = node_index(l.dst) {
                (Target::Node(i), nodes[i].base.len())
            } else {
                let i = mod_srcs.iter().position(|s| s.id == l.dst)?;
                (Target::Mod(i), mod_srcs[i].base.len())
            };
            if knob >= n {
                return None;
            }
            Some(CLink { source: l.source, target, knob, min: clamp01(l.min), max: clamp01(l.max) })
        })
        .collect();

    Box::new(CompiledPatch { sample_rate: sr, input_id, output_id, nodes, out_inputs, mod_srcs, mods, links })
}

impl CompiledPatch {
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// `true` se a caixa entra no processamento (caixas de som que chegam à SAÍDA, fontes de
    /// modulação, ENTRADA e SAÍDA).
    pub fn is_processed(&self, id: ModuleId) -> bool {
        Some(id) == self.input_id
            || Some(id) == self.output_id
            || self.nodes.iter().any(|n| n.id == id)
            || self.mod_srcs.iter().any(|m| m.id == id)
    }

    /// Valor efetivo de um knob no último sub-bloco processado (`None` se a caixa não é processada).
    pub fn knob_value(&self, id: ModuleId, knob: u8) -> Option<f32> {
        let k = knob as usize;
        if let Some(n) = self.nodes.iter().find(|n| n.id == id) {
            return n.eff.get(k).copied();
        }
        self.mod_srcs.iter().find(|m| m.id == id).and_then(|m| m.eff.get(k).copied())
    }

    fn set_value(&mut self, id: ModuleId, knob: u8, value: f32) {
        let k = knob as usize;
        let v = clamp01(value);
        if let Some(slot) = self.nodes.iter_mut().find(|n| n.id == id).and_then(|n| n.base.get_mut(k)) {
            *slot = v;
        } else if let Some(slot) = self.mod_srcs.iter_mut().find(|m| m.id == id).and_then(|m| m.base.get_mut(k)) {
            *slot = v;
        }
    }

    fn set_mod_amount(&mut self, src: ModuleId, dst: ModuleId, knob: u8, amount: f32) {
        if !amount.is_finite() {
            return;
        }
        for m in self.mods.iter_mut().filter(|m| m.src_id == src && m.dst_id == dst && m.knob == knob as usize) {
            m.amount = amount.clamp(-1.0, 1.0);
        }
    }

    fn reset(&mut self) {
        for n in &mut self.nodes {
            n.node.reset();
            n.l.fill(0.0);
            n.r.fill(0.0);
        }
        for m in &mut self.mod_srcs {
            m.src.reset();
            m.value = 0.0;
        }
    }

    /// Passa o estado das caixas com o mesmo id e tipo de `old` para `self` (troca de ponteiros, sem
    /// alocar). `old` fica com as caixas novas, recém-preparadas.
    fn take_state_from(&mut self, old: &mut CompiledPatch) {
        if self.sample_rate != old.sample_rate {
            return;
        }
        for n in &mut self.nodes {
            if let Some(o) = old.nodes.iter_mut().find(|o| o.id == n.id && o.kind == n.kind) {
                std::mem::swap(&mut n.node, &mut o.node);
            }
        }
        for m in &mut self.mod_srcs {
            if let Some(o) = old.mod_srcs.iter_mut().find(|o| o.id == m.id && o.kind == m.kind) {
                std::mem::swap(&mut m.src, &mut o.src);
                m.value = o.value;
            }
        }
    }

    /// Processa um sub-bloco (`n <= CONTROL_BLOCK`). Não aloca.
    fn render(
        &mut self,
        ctx: &ProcessCtx,
        g: &GlobalControls,
        in_l: &[f32],
        in_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) {
        let n = in_l.len();

        // knobs: base → ligação X/Y/macro
        for m in &mut self.mod_srcs {
            m.eff.copy_from_slice(&m.base);
        }
        for nd in &mut self.nodes {
            nd.eff.copy_from_slice(&nd.base);
        }
        for l in &self.links {
            let s = match l.source {
                LinkSource::X => g.x,
                LinkSource::Y => 1.0 - g.y,
                LinkSource::Macro(i) => g.macros[i as usize],
            };
            let v = l.min + (l.max - l.min) * s;
            match l.target {
                Target::Node(i) => self.nodes[i].eff[l.knob] = v,
                Target::Mod(i) => self.mod_srcs[i].eff[l.knob] = v,
            }
        }
        // fontes de modulação (leem a entrada ao vivo)
        for m in &mut self.mod_srcs {
            for v in &mut m.eff {
                *v = clamp01(*v);
            }
            m.value = m.src.next_block(ctx, &m.eff, in_l, in_r);
        }
        // + Σ amount·fonte
        for c in &self.mods {
            self.nodes[c.dst].eff[c.knob] += c.amount * self.mod_srcs[c.src].value;
        }

        // caixas de som, em ordem topológica
        for i in 0..self.nodes.len() {
            let (before, rest) = self.nodes.split_at_mut(i);
            let CNode { kind, node, inputs, eff, l, r, .. } = &mut rest[0];
            for v in eff.iter_mut() {
                *v = clamp01(*v);
            }
            if *kind == ModuleKind::Resample {
                if let Some(v) = eff.get_mut(RESAMPLE_VINTAGE_KNOB) {
                    *v = if g.vintage { 1.0 } else { 0.0 };
                }
                node.set_capture(g.capture);
            }
            let (l, r) = (&mut l[..n], &mut r[..n]);
            l.fill(0.0);
            r.fill(0.0);
            for s in inputs.iter() {
                let (sl, sr): (&[f32], &[f32]) = match *s {
                    Src::Input => (in_l, in_r),
                    Src::Node(j) => (&before[j].l[..n], &before[j].r[..n]),
                };
                for k in 0..n {
                    l[k] += sl[k];
                    r[k] += sr[k];
                }
            }
            node.process(ctx, eff, l, r);
            // uma caixa que gerou NaN/inf é zerada e reiniciada, para não contaminar o resto
            if !l.iter().chain(r.iter()).all(|v| v.is_finite()) {
                node.reset();
                l.fill(0.0);
                r.fill(0.0);
            }
        }

        // SAÍDA = soma dos cabos que chegam nela
        let (out_l, out_r) = (&mut out_l[..n], &mut out_r[..n]);
        out_l.fill(0.0);
        out_r.fill(0.0);
        for s in &self.out_inputs {
            let (sl, sr): (&[f32], &[f32]) = match *s {
                Src::Input => (in_l, in_r),
                Src::Node(j) => (&self.nodes[j].l[..n], &self.nodes[j].r[..n]),
            };
            for k in 0..n {
                out_l[k] += sl[k];
                out_r[k] += sr[k];
            }
        }
    }
}

/// O lado da tela/host: manda mensagens e recolhe (libera) os patches velhos.
pub struct EngineHandle {
    pub tx: Producer<EngineMsg>,
    pub garbage: Consumer<Box<CompiledPatch>>,
}

impl EngineHandle {
    /// Libera os patches velhos devolvidos pelo motor. Chamar com frequência, fora da thread de áudio
    /// (o motor só aceita um novo `Load` quando há espaço na fila de lixo). Retorna quantos liberou.
    pub fn collect_garbage(&mut self) -> usize {
        let mut n = 0;
        while let Ok(p) = self.garbage.pop() {
            drop(p);
            n += 1;
        }
        n
    }

    /// Recolhe o lixo, compila o patch e o envia ao motor. `false` se a fila estava cheia.
    pub fn load(&mut self, patch: &Patch, sample_rate: f32, max_block: usize) -> bool {
        self.collect_garbage();
        self.tx.push(EngineMsg::Load(compile(patch, sample_rate, max_block))).is_ok()
    }

    /// `false` se a fila estava cheia.
    pub fn set_value(&mut self, module: ModuleId, knob: u8, value: f32) -> bool {
        self.tx.push(EngineMsg::SetValue { module, knob, value }).is_ok()
    }

    /// `false` se a fila estava cheia.
    pub fn set_mod_amount(&mut self, src: ModuleId, dst: ModuleId, knob: u8, amount: f32) -> bool {
        self.tx.push(EngineMsg::SetModAmount { src, dst, knob, amount }).is_ok()
    }
}

/// O motor. Vive na thread de áudio; `process` não aloca, não trava e não faz I/O.
pub struct Engine {
    cur: Box<CompiledPatch>,
    fading: Option<Box<CompiledPatch>>,
    fade_pos: usize,
    fade_len: usize,
    pending_garbage: Option<Box<CompiledPatch>>,
    rx: Consumer<EngineMsg>,
    garbage_tx: Producer<Box<CompiledPatch>>,
    max_block: usize,
    tap: Vec<f32>,
    tap_len: usize,
    in_l: [f32; CONTROL_BLOCK],
    in_r: [f32; CONTROL_BLOCK],
    old_l: [f32; CONTROL_BLOCK],
    old_r: [f32; CONTROL_BLOCK],
}

impl Engine {
    /// Aloca: chamar fora da thread de áudio (no `initialize` do plugin).
    pub fn new(patch: &Patch, sample_rate: f32, max_block: usize) -> (Engine, EngineHandle) {
        let max_block = max_block.max(1);
        let (tx, rx) = RingBuffer::new(MSG_CAPACITY);
        let (garbage_tx, garbage) = RingBuffer::new(GARBAGE_CAPACITY);
        let engine = Engine {
            cur: compile(patch, sample_rate, max_block),
            fading: None,
            fade_pos: 0,
            fade_len: 1,
            pending_garbage: None,
            rx,
            garbage_tx,
            max_block,
            tap: vec![0.0; max_block],
            tap_len: 0,
            in_l: [0.0; CONTROL_BLOCK],
            in_r: [0.0; CONTROL_BLOCK],
            old_l: [0.0; CONTROL_BLOCK],
            old_r: [0.0; CONTROL_BLOCK],
        };
        (engine, EngineHandle { tx, garbage })
    }

    /// Mono `(l + r) / 2` da entrada do último bloco (no máximo `max_block` amostras, as últimas).
    pub fn input_tap(&self) -> &[f32] {
        &self.tap[..self.tap_len]
    }

    /// Valor efetivo de um knob no último sub-bloco (para testes e depuração).
    pub fn knob_value(&self, id: ModuleId, knob: u8) -> Option<f32> {
        self.cur.knob_value(id, knob)
    }

    /// `true` se a caixa entra no processamento do patch atual.
    pub fn is_processed(&self, id: ModuleId) -> bool {
        self.cur.is_processed(id)
    }

    /// Limpa o estado de todas as caixas (reverb, delay, captura, fases). Não aloca.
    pub fn reset(&mut self) {
        self.cur.reset();
        if let Some(old) = self.fading.take() {
            self.retire(old);
        }
    }

    fn retire(&mut self, old: Box<CompiledPatch>) {
        debug_assert!(self.pending_garbage.is_none());
        if let Err(PushError::Full(old)) = self.garbage_tx.push(old) {
            self.pending_garbage = Some(old);
        }
    }

    fn flush_garbage(&mut self) {
        if let Some(p) = self.pending_garbage.take() {
            if let Err(PushError::Full(p)) = self.garbage_tx.push(p) {
                self.pending_garbage = Some(p);
            }
        }
    }

    fn handle_messages(&mut self) {
        loop {
            let is_load = match self.rx.peek() {
                Ok(EngineMsg::Load(_)) => true,
                Ok(_) => false,
                Err(_) => break,
            };
            // um Load por vez: espera o crossfade anterior terminar e o lixo ter para onde ir
            if is_load && (self.fading.is_some() || self.pending_garbage.is_some()) {
                break;
            }
            let Ok(msg) = self.rx.pop() else { break };
            match msg {
                EngineMsg::SetValue { module, knob, value } => {
                    self.cur.set_value(module, knob, value);
                    if let Some(f) = &mut self.fading {
                        f.set_value(module, knob, value);
                    }
                }
                EngineMsg::SetModAmount { src, dst, knob, amount } => {
                    self.cur.set_mod_amount(src, dst, knob, amount);
                    if let Some(f) = &mut self.fading {
                        f.set_mod_amount(src, dst, knob, amount);
                    }
                }
                EngineMsg::Load(mut new) => {
                    new.take_state_from(&mut self.cur);
                    self.fade_len = ((LOAD_FADE_SECONDS * new.sample_rate) as usize).max(1);
                    self.fade_pos = 0;
                    let old = std::mem::replace(&mut self.cur, new);
                    self.fading = Some(old);
                }
            }
        }
    }

    /// Processa um bloco estéreo no lugar. Qualquer tamanho (blocos maiores que `max_block` também
    /// funcionam). Não aloca, não trava.
    pub fn process(&mut self, ctx: &ProcessCtx, g: &GlobalControls, l: &mut [f32], r: &mut [f32]) {
        self.flush_garbage();
        self.handle_messages();

        let n = l.len().min(r.len());
        let (l, r) = (&mut l[..n], &mut r[..n]);

        // entrada para a tela
        let t0 = n.saturating_sub(self.max_block);
        self.tap_len = n - t0;
        for i in 0..self.tap_len {
            let v = 0.5 * (l[t0 + i] + r[t0 + i]);
            self.tap[i] = if v.is_finite() { v } else { 0.0 };
        }

        let mut g = *g;
        g.x = if g.x.is_finite() { g.x.clamp(0.0, 1.0) } else { 0.5 };
        g.y = if g.y.is_finite() { g.y.clamp(0.0, 1.0) } else { 0.5 };
        for m in &mut g.macros {
            *m = clamp01(*m);
        }
        let beats_per_sample = ctx.tempo_or_default() as f64 / 60.0 / ctx.sample_rate.max(1.0) as f64;

        let mut off = 0;
        while off < n {
            let m = (n - off).min(CONTROL_BLOCK);
            let mut sub = *ctx;
            sub.beat_pos = ctx.beat_pos + off as f64 * beats_per_sample;
            for k in 0..m {
                let (a, b) = (l[off + k], r[off + k]);
                self.in_l[k] = if a.is_finite() { a } else { 0.0 };
                self.in_r[k] = if b.is_finite() { b } else { 0.0 };
            }
            let (in_l, in_r) = (&self.in_l[..m], &self.in_r[..m]);
            let (ol, or) = (&mut l[off..off + m], &mut r[off..off + m]);
            self.cur.render(&sub, &g, in_l, in_r, ol, or);

            if let Some(old) = &mut self.fading {
                old.render(&sub, &g, in_l, in_r, &mut self.old_l[..m], &mut self.old_r[..m]);
                for k in 0..m {
                    let t = ((self.fade_pos + k) as f32 / self.fade_len as f32).min(1.0);
                    let w = 0.5 - 0.5 * (std::f32::consts::PI * t).cos();
                    ol[k] = self.old_l[k] + (ol[k] - self.old_l[k]) * w;
                    or[k] = self.old_r[k] + (or[k] - self.old_r[k]) * w;
                }
                self.fade_pos += m;
                if self.fade_pos >= self.fade_len {
                    if let Some(old) = self.fading.take() {
                        self.retire(old);
                    }
                }
            }

            for k in 0..m {
                ol[k] = nodes::soft_clip(ol[k]);
                or[k] = nodes::soft_clip(or[k]);
            }
            off += m;
        }
    }
}
