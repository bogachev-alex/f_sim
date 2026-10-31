//! Штрафные (`REQ-M6-006`): стенка, вратарь, толпа в штрафной и удар поверх стенки. Чистые
//! функции в системе разыгрывающей команды: `X` — к чужим воротам.

use super::corner;
use super::util::{clear_of, inside_pitch};
use super::{Layout, LayoutInput, PitchDims, PENALTY_AREA_DEPTH_M, SLOTS};
use crate::config::FreeKickConfig;
use crate::positioning::team::{Group, TeamSetup};
use crate::rules::RestartKind;
use glam::Vec2;

/// Расстояние стенки от мяча по правилам, м.
pub const WALL_DISTANCE_M: f32 = 9.15;
/// Радиус игрока стенки для оценки перекрытия створа, м (модельная константа).
const WALL_BLOCK_RADIUS_M: f32 = 0.3;
/// Размер стенки в штрафной при непрямом штрафном (`REQ-M6-006`).
const WALL_IN_BOX: usize = 5;

/// Размер стенки: таблица по расстоянию до центра ворот; в штрафной — особые правила.
pub fn wall_size(cfg: &FreeKickConfig, kind: RestartKind, point: Vec2, pitch: PitchDims) -> usize {
    if point.x >= pitch.length_m - PENALTY_AREA_DEPTH_M {
        return match kind {
            RestartKind::IndirectFreeKick => WALL_IN_BOX,
            _ => 0,
        };
    }
    let goal = Vec2::new(pitch.length_m, 0.0);
    let d = goal.distance(point);
    cfg.wall
        .iter()
        .find(|row| d <= row.max_m)
        .map_or(0, |row| row.n as usize)
}

/// Исполнитель: лучший `free_kick` в радиусе, иначе ближайший полевой.
pub fn choose_taker(
    team: &TeamSetup,
    pos: &[Vec2; SLOTS],
    sent_off: &[bool],
    base: usize,
    point: Vec2,
    search_m: f32,
) -> usize {
    let available = |i: usize| !sent_off.get(base + i).copied().unwrap_or(false);
    let mut best: Option<(f32, usize)> = None;
    let mut nearest = (f32::MAX, 1usize);
    for (i, p) in pos.iter().enumerate().skip(1) {
        if !available(i) {
            continue;
        }
        let d = p.distance(point);
        if d <= search_m && best.is_none_or(|(b, _)| team.skills[i].free_kick > b) {
            best = Some((team.skills[i].free_kick, i));
        }
        if d < nearest.0 {
            nearest = (d, i);
        }
    }
    best.map_or(nearest.1, |(_, i)| i)
}

/// Расстановка прямого или непрямого штрафного.
pub(super) fn apply(kind: RestartKind, input: &LayoutInput, l: &mut Layout) {
    let cfg = &input.cfg.free_kick;
    let side = if input.point.y >= 0.0 { 1.0 } else { -1.0 };
    l.own[input.taker] = input.point;
    place_wall_and_keeper(kind, input, cfg, side, l);
    place_attack(kind, input, cfg, side, l);
}

fn place_wall_and_keeper(
    kind: RestartKind,
    input: &LayoutInput,
    cfg: &FreeKickConfig,
    side: f32,
    l: &mut Layout,
) {
    let pitch = input.pitch;
    let goal = Vec2::new(pitch.length_m, 0.0);
    let dir = (goal - input.point).normalize_or_zero();
    let mut perp = Vec2::new(-dir.y, dir.x);
    if perp.y * side < 0.0 {
        perp = -perp;
    }
    let n = wall_size(cfg, kind, input.point, pitch);
    let mut picked = [usize::MAX; SLOTS];
    let mut count = 0usize;
    for _ in 0..n {
        let mut best: Option<(f32, usize)> = None;
        for i in 1..SLOTS {
            if picked.contains(&i) || crate::rules::is_parked(input.opp[i]) {
                continue;
            }
            let score = input.opp_team.height_m[i]
                - cfg.wall_proximity_bias * input.opp[i].distance(input.point);
            if best.is_none_or(|(b, _)| score > b) {
                best = Some((score, i));
            }
        }
        let Some((_, i)) = best else { break };
        picked[count] = i;
        count += 1;
    }
    let centre = input.point + dir * WALL_DISTANCE_M + perp * cfg.wall_shift_m;
    let mid = (count as f32 - 1.0) * 0.5;
    for (k, &i) in picked[..count].iter().enumerate() {
        let off = (k as f32 - mid) * cfg.wall_spacing_m;
        l.opp[i] = inside_pitch(centre + perp * off, pitch);
        l.wall |= 1u16 << i;
    }
    l.opp[0] = inside_pitch(
        Vec2::new(
            pitch.length_m - cfg.keeper_depth_m,
            -side * cfg.keeper_shift_m,
        ),
        pitch,
    );
}

fn place_attack(
    kind: RestartKind,
    input: &LayoutInput,
    cfg: &FreeKickConfig,
    side: f32,
    l: &mut Layout,
) {
    let pitch = input.pitch;
    let corner_cfg = &input.cfg.corner;
    let n_attack = corner::attackers(&input.own_team.style, corner_cfg);
    let anchors = corner::attack_anchors(side, pitch, corner_cfg);
    let mut chosen = [false; SLOTS];
    chosen[input.taker] = true;
    for a in 0..n_attack {
        let Some(i) = corner::best_attacker(input.own_team, &chosen, input.taker) else {
            break;
        };
        chosen[i] = true;
        l.own[i] = inside_pitch(anchors[a.min(SLOTS - 1)], pitch);
    }
    l.dummy = usize::MAX;
    if kind == RestartKind::DirectFreeKick {
        place_dummy(input, cfg, side, &mut chosen, l);
    }
    let rest_n = corner::rest_defenders(&input.own_team.style, corner_cfg);
    corner::place_rest(
        input.own_team,
        &chosen,
        input.taker,
        rest_n,
        pitch,
        corner_cfg,
        l,
    );
    // Никто из атакующих, кроме исполнителя и «ложного», не подходит к мячу ближе 9,15 м.
    for i in 1..SLOTS {
        if i == input.taker || i == l.dummy || is_keeper(input.own_team, i) {
            continue;
        }
        l.own[i] = inside_pitch(clear_of(l.own[i], input.point, WALL_DISTANCE_M), pitch);
    }
    let mut used = [false; SLOTS];
    used[0] = true;
    for (i, u) in used.iter_mut().enumerate().skip(1) {
        *u = l.wall & (1u16 << i) != 0;
    }
    corner::mark_attackers(input, pitch, corner_cfg, &mut used, l);
}

/// «Ложный» бьющий рядом с исполнителем, со стороны, противоположной стенке.
fn place_dummy(
    input: &LayoutInput,
    cfg: &FreeKickConfig,
    side: f32,
    chosen: &mut [bool; SLOTS],
    l: &mut Layout,
) {
    let Some(i) = corner::best_attacker(input.own_team, chosen, input.taker) else {
        return;
    };
    chosen[i] = true;
    l.dummy = i;
    let pitch = input.pitch;
    let goal = Vec2::new(pitch.length_m, 0.0);
    let dir = (goal - input.point).normalize_or_zero();
    let perp = Vec2::new(-dir.y * side.signum(), dir.x * side.signum());
    l.own[i] = inside_pitch(input.point + perp * cfg.dummy_offset_m, pitch);
}

fn is_keeper(team: &TeamSetup, slot: usize) -> bool {
    team.slots
        .get(slot)
        .is_some_and(|s| s.group == Group::Keeper)
}

/// Доля створа, скрытая стенкой, превращённая в множитель вероятности удара: `1 − hidden`.
/// Навесной удар навыка `skill` снимает часть перекрытия (`loft_over_wall`).
pub fn shot_scale(
    cfg: &FreeKickConfig,
    skill: f32,
    point: Vec2,
    pitch: PitchDims,
    goal_width_m: f32,
    opp_pos: &[Vec2; SLOTS],
    wall_mask: u16,
) -> f32 {
    let goal = Vec2::new(pitch.length_m, 0.0);
    let angle = |p: Vec2| libm::atan2f(p.y - point.y, p.x - point.x);
    let (a, b) = (
        angle(Vec2::new(goal.x, -goal_width_m * 0.5)),
        angle(Vec2::new(goal.x, goal_width_m * 0.5)),
    );
    let (lo, hi) = (a.min(b), a.max(b));
    let mouth = hi - lo;
    if mouth <= 1e-4 {
        return 1.0;
    }
    let mut spans = [(0.0f32, 0.0f32); SLOTS];
    let mut n = 0usize;
    for (i, p) in opp_pos.iter().enumerate().skip(1) {
        if wall_mask & (1u16 << i) == 0 {
            continue;
        }
        let d = p.distance(point).max(1e-3);
        let centre = angle(*p);
        let half = libm::atanf(WALL_BLOCK_RADIUS_M / d);
        spans[n] = (centre - half, centre + half);
        n += 1;
    }
    spans[..n].sort_unstable_by(|x, y| x.0.partial_cmp(&y.0).unwrap());
    let (mut covered, mut cur_lo, mut cur_hi) = (0.0f32, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for &(s, e) in &spans[..n] {
        if s > cur_hi {
            covered += (cur_hi.min(hi) - cur_lo.max(lo)).max(0.0);
            cur_lo = s;
            cur_hi = e;
        } else {
            cur_hi = cur_hi.max(e);
        }
    }
    covered += (cur_hi.min(hi) - cur_lo.max(lo)).max(0.0);
    let hidden = (covered / mouth).clamp(0.0, 1.0);
    let loft = (cfg.loft_over_wall * skill).clamp(0.0, 1.0);
    (1.0 - hidden * (1.0 - loft)).clamp(0.0, 1.0)
}
