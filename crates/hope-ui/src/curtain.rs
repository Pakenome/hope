//! A cortina (spec §5.2): a parte de trás desce como uma persiana em 0,7 s, ease in-out.

/// Duração da cortina, em segundos.
pub const CURTAIN_SECONDS: f32 = 0.7;

/// Quanto da parte de trás está à mostra (0..1), `t_seconds` depois do clique no limão.
/// Ease in-out cúbico (simétrico: metade do tempo = metade da cortina).
pub fn curtain_progress(t_seconds: f32) -> f32 {
    if !t_seconds.is_finite() || t_seconds <= 0.0 {
        return 0.0;
    }
    let t = (t_seconds / CURTAIN_SECONDS).min(1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        let u = -2.0 * t + 2.0;
        1.0 - u * u * u / 2.0
    }
}

/// Avança o tempo da cortina (`curtain_t`, 0..1 em fração de [`CURTAIN_SECONDS`]) em direção a
/// aberta (`open = true`) ou fechada. Devolve `true` enquanto ainda está andando.
pub fn step_curtain(curtain_t: &mut f32, open: bool, dt: f32) -> bool {
    let dt = if dt.is_finite() { dt.clamp(0.0, 0.1) } else { 0.0 };
    let step = dt / CURTAIN_SECONDS;
    if open {
        *curtain_t = (*curtain_t + step).min(1.0);
        *curtain_t < 1.0
    } else {
        *curtain_t = (*curtain_t - step).max(0.0);
        *curtain_t > 0.0
    }
}
