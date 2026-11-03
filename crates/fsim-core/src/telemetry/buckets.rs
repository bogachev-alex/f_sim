//! Корзины и зоны телеметрии (`REQ-M7-001`): чистые функции, границы включительно в
//! старшую корзину.

use crate::positioning::world_to_team;
use crate::setpieces::{
    GOAL_AREA_DEPTH_M, GOAL_AREA_WIDTH_M, PENALTY_AREA_DEPTH_M, PENALTY_AREA_WIDTH_M,
};
use glam::Vec2;

/// Число 15-минутных корзин голов: 0–15 … 75–90 и добавленное время.
pub const GOAL_BUCKET_COUNT: usize = 7;
/// Ширина корзины минут, мин.
pub const GOAL_BUCKET_MINUTES: f32 = 15.0;
/// Зоны удара: вратарская, остальная штрафная, вне штрафной.
pub const SHOT_ZONE_COUNT: usize = 3;
/// Корзины дистанции удара по 3 м, последняя открытая.
pub const SHOT_DIST_BINS: usize = 12;
/// Ширина корзины дистанции удара, м.
pub const SHOT_DIST_BIN_M: f32 = 3.0;
/// Корзины xG удара по 0,05, последняя открытая.
pub const SHOT_XG_BINS: usize = 10;
/// Ширина корзины xG.
pub const SHOT_XG_BIN: f32 = 0.05;
/// Корзины длины паса: 0–5, 5–10, 10–15, 15–20, 20–30, 30–40, 40–50, 50+ м.
pub const PASS_LEN_BINS: usize = 8;
/// Нижние границы корзин длины паса, м (включительно).
pub const PASS_LEN_EDGES_M: [f32; PASS_LEN_BINS - 1] = [5.0, 10.0, 15.0, 20.0, 30.0, 40.0, 50.0];
/// Корзины числа передач во владении: 0..=9 и 10+.
pub const POSS_PASS_BINS: usize = 11;
/// Число полей `ShapeMetrics`, попадающих в сумму.
pub const SHAPE_FIELDS: usize = 6;
/// Порог скорости спринта, м/с.
pub const SPRINT_SPEED_MS: f32 = 7.0;
/// Минимальная длительность спринта, с.
pub const SPRINT_MIN_S: f32 = 1.0;

/// Корзина минуты гола: `15·b <= минута < 15·(b+1)`; добавленное время первого тайма — в
/// корзину 2, второго — в корзину 6.
pub fn minute_bucket(half: usize, minute: f32) -> usize {
    let b = (minute.max(0.0) / GOAL_BUCKET_MINUTES) as usize;
    if half == 0 {
        b.min(2)
    } else {
        b.clamp(3, GOAL_BUCKET_COUNT - 1)
    }
}

/// Корзина дистанции удара: `3·b <= d < 3·(b+1)`, последняя открытая.
pub fn distance_bin(d: f32) -> usize {
    ((d.max(0.0) / SHOT_DIST_BIN_M) as usize).min(SHOT_DIST_BINS - 1)
}

/// Корзина xG удара: `0.05·b <= xg < 0.05·(b+1)`, последняя открытая.
pub fn xg_bin(xg: f32) -> usize {
    ((xg.max(0.0) / SHOT_XG_BIN) as usize).min(SHOT_XG_BINS - 1)
}

/// Корзина длины паса: число нижних границ `PASS_LEN_EDGES_M`, не больших длины (граница
/// входит в старшую корзину).
pub fn pass_len_bin(len: f32) -> usize {
    let mut bin = 0;
    for edge in PASS_LEN_EDGES_M {
        if len >= edge {
            bin += 1;
        }
    }
    bin
}

/// Зона удара в координатах атакующей команды: 0 — вратарская, 1 — остальная штрафная,
/// 2 — вне штрафной.
pub fn shot_zone_of(team: usize, from: Vec2, pitch_len: f32) -> usize {
    let half = pitch_len * 0.5;
    let p = world_to_team(team, from, half);
    let depth = pitch_len - p.x;
    let y = p.y.abs();
    if depth <= GOAL_AREA_DEPTH_M && y <= GOAL_AREA_WIDTH_M * 0.5 {
        0
    } else if depth <= PENALTY_AREA_DEPTH_M && y <= PENALTY_AREA_WIDTH_M * 0.5 {
        1
    } else {
        2
    }
}
