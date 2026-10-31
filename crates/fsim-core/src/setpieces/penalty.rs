//! Пенальти (`REQ-M6-006`): площадь, исполнитель, расстановка и вероятность угадать
//! сторону вратарём. Чистые функции в системе атакующей команды: `X` — к чужим воротам.

use super::util::inside_pitch;
use super::{Layout, LayoutInput, PitchDims, SLOTS};
use crate::config::PenaltyConfig;
use crate::positioning::team::TeamSetup;
use glam::Vec2;

/// Расстояние точки пенальти от линии ворот, м.
pub const PENALTY_MARK_M: f32 = 11.0;
/// Радиус дуги, на которой ждут остальные игроки, м (чуть больше 9,15).
const ARC_RADIUS_M: f32 = 9.4;
/// Начало и конец дуги за штрафной площадью, °.
const ARC_START_DEG: f32 = 132.0;
const ARC_END_DEG: f32 = 228.0;
/// Отступ вратаря от линии ворот, м.
const KEEPER_LINE_INSET_M: f32 = 0.2;

/// Точка в штрафной площади защищающейся команды `defending_team` (0 — свои ворота на `−X`).
pub fn in_penalty_area(p: Vec2, defending_team: usize, pitch: PitchDims) -> bool {
    let side = if defending_team == 0 { -1.0 } else { 1.0 };
    let depth = pitch.half_len() - side * p.x;
    (0.0..=super::PENALTY_AREA_DEPTH_M).contains(&depth)
        && p.y.abs() <= super::PENALTY_AREA_WIDTH_M * 0.5
}

/// Исполнитель: лучший `penalty` среди полевых (вратарь не бьёт), с учётом удалений.
pub fn choose_penalty_taker(
    team: &TeamSetup,
    sent_off: &[bool],
    base: usize,
    forced: Option<usize>,
) -> usize {
    let available = |i: usize| i > 0 && !sent_off.get(base + i).copied().unwrap_or(false);
    if let Some(t) = forced.filter(|&t| available(t)) {
        return t;
    }
    let mut best = (f32::MIN, 1usize);
    for i in 1..SLOTS {
        if !available(i) {
            continue;
        }
        let skill = team.skills[i].penalty;
        if skill > best.0 {
            best = (skill, i);
        }
    }
    best.1
}

/// Вероятность, что вратарь угадает сторону удара.
pub fn keeper_correct_p(gk_shot_stop: f32, penalty: f32, cfg: &PenaltyConfig) -> f32 {
    (0.5f32 + cfg.keeper_gain * (gk_shot_stop - penalty)).clamp(cfg.keeper_p_min, cfg.keeper_p_max)
}

/// Слоты атакующих (без бьющего) и защитников для дуги.
fn arc_slots(taker: usize) -> ([usize; SLOTS], usize, [usize; SLOTS], usize) {
    let mut a_slots = [0usize; SLOTS];
    let mut d_slots = [0usize; SLOTS];
    let (mut n_a, mut n_d) = (0usize, 0usize);
    for i in 1..SLOTS {
        if i != taker {
            a_slots[n_a] = i;
            n_a += 1;
        }
        d_slots[n_d] = i;
        n_d += 1;
    }
    (a_slots, n_a, d_slots, n_d)
}

/// Дуга за штрафной: игроки чередуются, атакующие и защитники.
fn place_arc(
    l: &mut Layout,
    point: Vec2,
    pitch: PitchDims,
    a_slots: [usize; SLOTS],
    n_a: usize,
    d_slots: [usize; SLOTS],
    n_d: usize,
) {
    let total = n_a + n_d;
    let (mut ai, mut di) = (0usize, 0usize);
    for j in 0..total {
        let t = if total > 1 {
            j as f32 / (total - 1) as f32
        } else {
            0.5
        };
        let ang = (ARC_START_DEG + t * (ARC_END_DEG - ARC_START_DEG)).to_radians();
        let p = inside_pitch(
            Vec2::new(
                point.x + ARC_RADIUS_M * libm::cosf(ang),
                point.y + ARC_RADIUS_M * libm::sinf(ang),
            ),
            pitch,
        );
        let attacker_turn = j % 2 == 0;
        if (attacker_turn && ai < n_a) || di >= n_d {
            l.own[a_slots[ai]] = p;
            ai += 1;
        } else {
            l.opp[d_slots[di]] = p;
            di += 1;
        }
    }
}

/// Расстановка: бьющий на точке, вратарь на линии, остальные за дугой штрафной.
pub(super) fn apply(input: &LayoutInput, l: &mut Layout) {
    let pitch = input.pitch;
    let point = Vec2::new(pitch.length_m - PENALTY_MARK_M, 0.0);
    l.own[input.taker] = point;
    l.opp[0] = Vec2::new(pitch.length_m - KEEPER_LINE_INSET_M, 0.0);
    let (a_slots, n_a, d_slots, n_d) = arc_slots(input.taker);
    place_arc(l, point, pitch, a_slots, n_a, d_slots, n_d);
}
