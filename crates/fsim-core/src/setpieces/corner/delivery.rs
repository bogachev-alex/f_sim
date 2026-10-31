//! Зоны подачи с углового и мягкий выбор зоны.

use crate::config::CornerConfig;
use crate::setpieces::util::inside_pitch;
use crate::setpieces::PitchDims;
use glam::Vec2;

/// Число зон подачи.
pub const ZONE_COUNT: usize = 5;
/// Высота опорной точки для сравнения подач, м (не настройка: только порядок зон).
pub(super) const ZONE_EPS: f32 = 1e-3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    NearPost = 0,
    FarPost = 1,
    PenaltySpot = 2,
    Short = 3,
    Cutback = 4,
}

impl Delivery {
    pub const ALL: [Delivery; ZONE_COUNT] = [
        Delivery::NearPost,
        Delivery::FarPost,
        Delivery::PenaltySpot,
        Delivery::Short,
        Delivery::Cutback,
    ];

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Точка зоны подачи в системе разыгрывающей команды.
pub fn zone_point(
    zone: Delivery,
    side: f32,
    point: Vec2,
    pitch: PitchDims,
    cfg: &CornerConfig,
) -> Vec2 {
    let goal = pitch.length_m;
    let p = match zone {
        Delivery::NearPost => Vec2::new(goal - cfg.post_x_m, side * cfg.near_post_y_m),
        Delivery::FarPost => Vec2::new(goal - cfg.post_x_m, -side * cfg.far_post_y_m),
        Delivery::PenaltySpot => Vec2::new(goal - cfg.penalty_spot_x_m, 0.0),
        Delivery::Short => Vec2::new(
            point.x - cfg.short_ahead_m,
            point.y - side * cfg.short_inside_m,
        ),
        Delivery::Cutback => Vec2::new(goal - cfg.cutback_x_m, -side * cfg.cutback_width_m * 0.25),
    };
    inside_pitch(p, pitch)
}

/// Мягкий выбор зоны подачи: softmax по очкам зон.
pub fn choose_delivery(
    scores: &[f32; ZONE_COUNT],
    temperature: f32,
    rng: &mut crate::rng::Rng,
) -> Delivery {
    let t = temperature.max(1e-4);
    let best = scores.iter().copied().fold(f32::MIN, f32::max);
    let mut total = 0.0;
    for s in scores {
        total += libm::expf((s - best) / t);
    }
    let mut pick = rng.next_f32() * total;
    let mut chosen = Delivery::NearPost;
    for (i, s) in scores.iter().enumerate() {
        let w = libm::expf((s - best) / t);
        if pick < w {
            chosen = Delivery::ALL[i];
            break;
        }
        pick -= w;
    }
    chosen
}
