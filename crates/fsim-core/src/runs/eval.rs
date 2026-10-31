//! Оценка кандидатов на рывок (`docs/04-off-ball.md` §4): вид, цель и вес по навыкам,
//! роли, стилю, намерению и скорости. Детерминированно, без аллокаций.

use super::{Candidate, RunKind, RunsInput, TeamRuns, TIE_EPS};
use crate::data::Position;
use crate::intent::Attack;
use crate::team_play::SLOTS;
use glam::Vec2;

/// Среднее `off_the_ball` и `anticipation` в оценке рывка (`docs/04-off-ball.md` §4).
const MENTAL_SHARE: f32 = 0.5;
/// Середина шкалы `work_rate` после кривых.
const UNIT_CENTER: f32 = 0.5;
/// Минимальный множитель стиля и вида.
const MIN_FACTOR: f32 = 0.02;
/// Нижняя граница множителя оценки: отрицательный стиль не должен менять знак.
const MIN_SCALE: f32 = 0.05;
/// Доля пути к мячу, которую пробегает открывающийся.
const CHECK_BACK_SHARE: f32 = 0.8;

pub(super) fn best_for(kind: RunKind, inp: &RunsInput, runs: &TeamRuns) -> Option<Candidate> {
    let mut best: Option<Candidate> = None;
    for slot in 1..SLOTS {
        if slot == inp.carrier || runs.has(slot as u8) || crate::rules::is_parked(inp.mates[slot]) {
            continue;
        }
        let Some((target, mut score)) = evaluate(kind, slot, inp) else {
            continue;
        };
        score *= mental(inp, slot)
            * role_bias(inp, slot, kind)
            * style_factor(inp, kind)
            * intent_factor(kind, inp.intent, inp.cfg.intent_gain)
            * speed_factor(inp, slot)
            * work_rate_factor(inp, slot);
        if score < inp.cfg.min_score {
            continue;
        }
        let better = match best {
            None => true,
            Some(b) => score > b.score + TIE_EPS,
        };
        if better {
            best = Some(Candidate {
                score,
                slot: slot as u8,
                kind,
                target,
            });
        }
    }
    best
}

fn mental(inp: &RunsInput, slot: usize) -> f32 {
    MENTAL_SHARE * (inp.team.off_the_ball[slot] + inp.team.mental[slot].anticipation)
}

fn role_bias(inp: &RunsInput, slot: usize, kind: RunKind) -> f32 {
    inp.team.run_bias[slot][kind.index()]
}

fn style_factor(inp: &RunsInput, kind: RunKind) -> f32 {
    let (base, d, t) = match kind {
        RunKind::Behind => (
            inp.cfg.behind_style.base,
            inp.cfg.behind_style.directness,
            inp.cfg.behind_style.tempo,
        ),
        RunKind::Overlap => (
            inp.cfg.overlap_style.base,
            inp.cfg.overlap_style.directness,
            inp.cfg.overlap_style.tempo,
        ),
        RunKind::Check => (
            inp.cfg.check_style.base,
            inp.cfg.check_style.directness,
            inp.cfg.check_style.tempo,
        ),
    };
    (base + d * inp.team.style.directness + t * inp.team.style.tempo).max(MIN_FACTOR)
}

fn intent_factor(kind: RunKind, attack: Attack, gain: f32) -> f32 {
    let boost = match (kind, attack) {
        (
            RunKind::Behind,
            Attack::FastBreak
            | Attack::ProgressLeft
            | Attack::ProgressCentre
            | Attack::ProgressRight,
        ) => gain,
        (RunKind::Overlap, Attack::Overload) => gain,
        (RunKind::Check, Attack::Recycle) => gain,
        (RunKind::Behind, Attack::Recycle) => -gain,
        (RunKind::Overlap, Attack::FastBreak) => -gain,
        _ => 0.0,
    };
    (1.0 + boost).max(MIN_SCALE)
}

fn speed_factor(inp: &RunsInput, slot: usize) -> f32 {
    let r = inp.team.body[slot].max_speed / inp.cfg.speed_ref_ms;
    (1.0 + inp.cfg.speed_gain * (r - 1.0)).max(MIN_SCALE)
}

fn work_rate_factor(inp: &RunsInput, slot: usize) -> f32 {
    (1.0 + inp.cfg.work_rate_gain * (inp.team.work_rate[slot] - UNIT_CENTER)).max(MIN_SCALE)
}

fn evaluate(kind: RunKind, slot: usize, inp: &RunsInput) -> Option<(Vec2, f32)> {
    match kind {
        RunKind::Behind => behind(slot, inp),
        RunKind::Overlap => overlap(slot, inp),
        RunKind::Check => check(slot, inp),
    }
}

fn behind(slot: usize, inp: &RunsInput) -> Option<(Vec2, f32)> {
    let runner = inp.mates[slot];
    let line = inp.opp_offside_x;
    if runner.x > line + inp.cfg.onside_margin_m {
        return None;
    }
    let extra = inp.cfg.behind_depth_m.min(inp.cfg.behind_overshoot_m);
    let x = line + extra;
    let y = channel_gap(inp.opp, runner, inp.width_m);
    let score = 1.0 + inp.cfg.behind_depth_gain * inp.team.slots[slot].depth;
    Some((Vec2::new(x, y), score))
}

fn overlap(slot: usize, inp: &RunsInput) -> Option<(Vec2, f32)> {
    if !matches!(
        inp.team.slots[slot].pos,
        Position::FB | Position::WB | Position::W
    ) {
        return None;
    }
    let carrier = inp.mates[inp.carrier];
    let runner = inp.mates[slot];
    let half = inp.width_m * 0.5;
    if carrier.y.abs() < inp.width_m * inp.cfg.overlap_wide_frac {
        return None;
    }
    let side = if carrier.y >= 0.0 { 1.0 } else { -1.0 };
    if runner.y * side <= 0.0 || runner.y.abs() >= carrier.y.abs() {
        return None;
    }
    let limit = (half - inp.cfg.touchline_margin_m).max(0.0);
    let y = (carrier.y + side * inp.cfg.overlap_width_m).clamp(-limit, limit);
    let x = carrier.x + inp.cfg.overlap_ahead_m;
    Some((Vec2::new(x, y), 1.0))
}

fn check(slot: usize, inp: &RunsInput) -> Option<(Vec2, f32)> {
    if !matches!(
        inp.team.slots[slot].pos,
        Position::ST | Position::AM | Position::W
    ) {
        return None;
    }
    let carrier = inp.mates[inp.carrier];
    let runner = inp.mates[slot];
    if nearest_opp(inp.opp, carrier) > inp.cfg.check_pressure_m || runner.x <= carrier.x {
        return None;
    }
    if segment_dist(carrier, runner, inp.opp) > inp.cfg.check_lane_closed_m {
        return None;
    }
    let dist = runner.distance(carrier);
    if dist < 1e-3 {
        return None;
    }
    let back = inp.cfg.check_back_m.min(dist * CHECK_BACK_SHARE);
    let target = runner + (carrier - runner) / dist * back;
    Some((target, 1.0))
}

/// Середина коридора между двумя ближайшими защитниками (без вратаря).
fn channel_gap(opp: &[Vec2; SLOTS], runner: Vec2, width: f32) -> f32 {
    let mut first = (f32::MAX, 0.0);
    let mut second = (f32::MAX, 0.0);
    for o in opp.iter().skip(1).filter(|o| !crate::rules::is_parked(**o)) {
        let d = o.distance(runner);
        if d < first.0 {
            second = first;
            first = (d, o.y);
        } else if d < second.0 {
            second = (d, o.y);
        }
    }
    let y = if second.0 == f32::MAX {
        first.1
    } else {
        0.5 * (first.1 + second.1)
    };
    let half = width * 0.5;
    y.clamp(-half, half)
}

fn nearest_opp(opp: &[Vec2; SLOTS], p: Vec2) -> f32 {
    opp.iter()
        .filter(|o| !crate::rules::is_parked(**o))
        .map(|o| o.distance(p))
        .fold(f32::MAX, f32::min)
}

/// Минимальное расстояние от соперника до отрезка `a`–`b`.
fn segment_dist(a: Vec2, b: Vec2, opp: &[Vec2; SLOTS]) -> f32 {
    let ab = b - a;
    let len2 = ab.length_squared();
    if len2 < 1e-6 {
        return nearest_opp(opp, a);
    }
    opp.iter()
        .filter(|o| !crate::rules::is_parked(**o))
        .map(|o| {
            let t = ((*o - a).dot(ab) / len2).clamp(0.0, 1.0);
            o.distance(a + ab * t)
        })
        .fold(f32::MAX, f32::min)
}
