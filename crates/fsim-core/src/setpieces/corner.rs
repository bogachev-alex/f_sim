//! Угловой (`REQ-M6-006`): расстановка в штрафной по росту и верховой игре, зоны подачи и
//! защита штанг/зон/опеки. Всё в системе разыгрывающей команды: `X` — к чужим воротам.

use super::util::{clear_of, inside_pitch};
use super::{Layout, LayoutInput, PitchDims, SLOTS};
use crate::config::CornerConfig;
use crate::positioning::team::{Group, TeamSetup};
use delivery::ZONE_EPS;
use glam::Vec2;

mod delivery;
pub use delivery::{choose_delivery, zone_point, Delivery, ZONE_COUNT};

pub(super) fn apply(input: &LayoutInput, l: &mut Layout) {
    let cfg = &input.cfg.corner;
    let pitch = input.pitch;
    let side = if input.point.y >= 0.0 { 1.0 } else { -1.0 };
    l.own[input.taker] = input.point;

    let n_attack = attackers(&input.own_team.style, cfg);
    let rest_n = rest_defenders(&input.own_team.style, cfg);
    let mut chosen = [false; SLOTS];
    let anchors = attack_anchors(side, pitch, cfg);
    let mut used_anchor = [false; SLOTS];
    for _ in 0..n_attack {
        let Some(slot) = best_attacker(input.own_team, &chosen, input.taker) else {
            break;
        };
        chosen[slot] = true;
        let a = (0..SLOTS).find(|&i| !used_anchor[i]).unwrap_or(0);
        used_anchor[a] = true;
        l.own[slot] = inside_pitch(anchors[a], pitch);
    }
    place_short_option(input, side, pitch, cfg, &mut chosen, l);
    place_rest(input.own_team, &chosen, input.taker, rest_n, pitch, cfg, l);
    place_defense(input, side, pitch, cfg, l);
}

pub(super) fn attackers(style: &crate::config::Style, cfg: &CornerConfig) -> usize {
    let shape = 0.5 * (style.directness + style.final_third.crosses);
    let n = cfg.attackers_base as i32
        + libm::roundf(cfg.attackers_style_gain * (shape - 0.5) * 2.0) as i32;
    n.clamp(cfg.attackers_min as i32, cfg.attackers_max as i32) as usize
}

pub(super) fn rest_defenders(style: &crate::config::Style, cfg: &CornerConfig) -> usize {
    let n = cfg.rest_defenders as i32
        + libm::roundf(
            cfg.rest_counter_gain * style.counter_attack
                + cfg.rest_direct_gain * (style.directness - 0.5),
        ) as i32;
    n.clamp(1, 7) as usize
}

/// Готовые точки атакующих: ближняя штанга, центр вратарской, пенальти, дальняя штанга, край
/// штрафной и две дополнительные точки для набегающих.
pub(super) fn attack_anchors(side: f32, pitch: PitchDims, cfg: &CornerConfig) -> [Vec2; SLOTS] {
    let goal = pitch.length_m;
    let mut a = [Vec2::ZERO; SLOTS];
    a[0] = Vec2::new(goal - cfg.post_x_m, side * cfg.near_post_y_m);
    a[1] = Vec2::new(goal - cfg.six_yard_x_m, side * cfg.far_post_y_m * 0.4);
    a[2] = Vec2::new(goal - cfg.penalty_spot_x_m, 0.0);
    a[3] = Vec2::new(goal - cfg.post_x_m, -side * cfg.far_post_y_m);
    a[4] = Vec2::new(goal - cfg.edge_box_x_m, -side * cfg.edge_box_width_m * 0.3);
    a[5] = Vec2::new(goal - cfg.six_yard_x_m, -side * cfg.far_post_y_m * 0.4);
    a[6] = Vec2::new(goal - cfg.edge_box_x_m, side * cfg.edge_box_width_m * 0.3);
    a
}

/// Лучший по (рост, `aerial`) среди полевых, кроме исполнителя.
pub(super) fn best_attacker(
    team: &TeamSetup,
    chosen: &[bool; SLOTS],
    taker: usize,
) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    for (i, &is_chosen) in chosen.iter().enumerate().skip(1) {
        if i == taker || is_chosen || is_keeper(team, i) {
            continue;
        }
        let v = team.height_m[i] + ZONE_EPS * team.skills[i].aerial;
        if best.is_none_or(|(bv, _)| v > bv) {
            best = Some((v, i));
        }
    }
    best.map(|(_, i)| i)
}

fn is_keeper(team: &TeamSetup, slot: usize) -> bool {
    team.slots
        .get(slot)
        .is_some_and(|s| s.group == Group::Keeper)
}

/// Короткий вариант: лучший по контролю из оставшихся встаёт рядом с углом.
fn place_short_option(
    input: &LayoutInput,
    side: f32,
    pitch: PitchDims,
    cfg: &CornerConfig,
    chosen: &mut [bool; SLOTS],
    l: &mut Layout,
) {
    let mut best: Option<(f32, usize)> = None;
    for (i, &is_chosen) in chosen.iter().enumerate().skip(1) {
        if i == input.taker || is_chosen || is_keeper(input.own_team, i) {
            continue;
        }
        let control = input.own_team.skills[i].control;
        if best.is_none_or(|(b, _)| control > b) {
            best = Some((control, i));
        }
    }
    if let Some((_, i)) = best {
        chosen[i] = true;
        let zp = zone_point(Delivery::Short, side, input.point, pitch, cfg);
        l.own[i] = zp;
    }
}

/// Остающиеся сзади: глубже средней линии, парами по ширине.
pub(super) fn place_rest(
    team: &TeamSetup,
    chosen: &[bool; SLOTS],
    taker: usize,
    n: usize,
    pitch: PitchDims,
    cfg: &CornerConfig,
    l: &mut Layout,
) {
    let half = pitch.length_m * 0.5;
    let mut placed = 0usize;
    for (i, &is_chosen) in chosen.iter().enumerate().skip(1) {
        if placed >= n || i == taker || is_chosen || is_keeper(team, i) {
            continue;
        }
        let depth = half - cfg.rest_inset_x_m - cfg.rest_spacing_x_m * placed as f32;
        let side = if placed.is_multiple_of(2) { 1.0 } else { -1.0 };
        let y = side * cfg.rest_spread_m * (0.25 + 0.25 * (placed / 2) as f32);
        l.own[i] = inside_pitch(Vec2::new(depth.max(1.0), y), pitch);
        placed += 1;
    }
}

/// Защита: вратарь, штанги, зоны вратарской, остальные — опека по `marking`.
fn place_defense(
    input: &LayoutInput,
    side: f32,
    pitch: PitchDims,
    cfg: &CornerConfig,
    l: &mut Layout,
) {
    let goal = pitch.length_m;
    l.opp[0] = inside_pitch(Vec2::new(goal - cfg.keeper_depth_m, 0.0), pitch);
    let mut used = [false; SLOTS];
    used[0] = true;
    let mut placed = 0usize;
    let posts = cfg.post_defenders as usize;
    for p in 0..posts {
        let Some(j) = next_free(&used, l) else { break };
        used[j] = true;
        let y = if p % 2 == 0 {
            side * cfg.near_post_y_m
        } else {
            -side * cfg.far_post_y_m
        };
        l.opp[j] = inside_pitch(Vec2::new(goal - cfg.post_x_m, y), pitch);
        placed += 1;
    }
    let zones = cfg.zone_defenders as usize;
    for z in 0..zones {
        let Some(j) = next_free(&used, l) else { break };
        used[j] = true;
        let frac = if zones <= 1 {
            0.0
        } else {
            (z as f32 / (zones - 1) as f32 - 0.5) * 2.0
        };
        let y = side * cfg.near_post_y_m * 1.6 * frac;
        l.opp[j] = inside_pitch(Vec2::new(goal - cfg.six_yard_x_m, y), pitch);
        placed += 1;
    }
    let _ = placed;
    mark_attackers(input, pitch, cfg, &mut used, l);
}

fn next_free(used: &[bool; SLOTS], l: &Layout) -> Option<usize> {
    (1..SLOTS).find(|&i| !used[i] && !crate::rules::is_parked(l.opp[i]))
}

/// Опека атакующих в штрафной: ближайший свободный защитник, доля `marking` от зоны к игроку.
pub(super) fn mark_attackers(
    input: &LayoutInput,
    pitch: PitchDims,
    cfg: &CornerConfig,
    used: &mut [bool; SLOTS],
    l: &mut Layout,
) {
    let marking = input.opp_team.style.marking.clamp(0.0, 1.0);
    let goal = pitch.length_m;
    for i in 1..SLOTS {
        if i == input.taker {
            continue;
        }
        let a = l.own[i];
        if a.x < goal - super::PENALTY_AREA_DEPTH_M {
            continue;
        }
        let Some(j) = nearest_free(a, l, used) else {
            return;
        };
        used[j] = true;
        l.markers += 1;
        let toward_goal = Vec2::new(a.x + cfg.marker_depth_m, a.y * 0.9);
        let man = clear_of(toward_goal, a, 0.4);
        let blended = l.opp[j] + (man - l.opp[j]) * marking;
        l.opp[j] = inside_pitch(blended, pitch);
    }
}

fn nearest_free(target: Vec2, l: &Layout, used: &[bool; SLOTS]) -> Option<usize> {
    (1..SLOTS)
        .filter(|&i| !used[i] && !crate::rules::is_parked(l.opp[i]))
        .map(|i| (target.distance(l.opp[i]), i))
        .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
        .map(|(_, i)| i)
}
