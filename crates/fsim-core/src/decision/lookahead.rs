//! Один ход вперёд (`docs/03-decisions.md` §4): лучшее продолжение после приёма паса по
//! дешёвой эвристике этапа 1. Без физики полёта и без аллокаций.

use super::candidates::lane_gap;
use super::{Candidate, Ctx, NO_SLOT, SLOTS};
use crate::positioning::lerp;
use glam::Vec2;

/// Вес продолжения γ: от `gamma_min` до `gamma_max` по средней `vision` и `decisions`
/// пасующего; ниже `min_quality` предвидение выключено.
pub(super) fn gamma(ctx: &Ctx) -> f32 {
    let m = &ctx.team.mental[ctx.me];
    let q = 0.5 * (m.vision + m.decisions);
    let la = &ctx.cfg.lookahead;
    if q < la.min_quality {
        0.0
    } else {
        lerp(la.gamma_min, la.gamma_max, q)
    }
}

/// Лучшее продолжение получателя паса: прирост xT любого варианта над xT в точке приёма,
/// взвешенный свободой коридора. Не пас или пас без адресата — 0.
pub(super) fn second_move(ctx: &Ctx, c: &Candidate) -> f32 {
    if c.slot == NO_SLOT || !c.kind.is_pass() {
        return 0.0;
    }
    // Пас назад не начало комбинации: продолжение ценно, только если сам пас двигает атаку.
    // Иначе пара партнёров обменивается мячом, каждый раз «видя» в ответе ход вперёд.
    if c.point.x <= ctx.mates_pos[ctx.me].x {
        return 0.0;
    }
    let recv = c.slot as usize;
    if recv >= SLOTS {
        return 0.0;
    }
    let la = &ctx.cfg.lookahead;
    let base = ctx.xt.at(c.point);
    let mut best = 0.0f32;
    // Пас каждому партнёру, кроме получателя; прежний пасующий даёт стенку.
    for j in 0..SLOTS {
        if j == recv {
            continue;
        }
        let target = ctx.mates_pos[j] + ctx.mates_vel[j] * la.horizon_s;
        best = best.max(option_value(ctx, c.point, target, base));
    }
    // Ведение вперёд на дистанцию, которую получатель пробежит за горизонт.
    let carry = c.point + Vec2::new(ctx.team.body[recv].max_speed * la.horizon_s, 0.0);
    best.max(option_value(ctx, c.point, carry, base))
}

/// Ценность варианта: прирост xT, умноженный на долю свободного коридора, но не ниже нуля.
fn option_value(ctx: &Ctx, from: Vec2, to: Vec2, base: f32) -> f32 {
    let la = &ctx.cfg.lookahead;
    let clear = (lane_gap(ctx, from, to) / la.lane_ref_m).clamp(0.0, 1.0);
    ((ctx.xt.at(to) - base) * clear).max(0.0)
}
