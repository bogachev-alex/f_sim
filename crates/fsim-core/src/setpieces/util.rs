//! Геометрические помощники расстановок: границы поля и минимальные расстояния.

use super::PitchDims;
use glam::Vec2;

/// Небольшой запас от линий поля для целей игроков, м.
const LINE_MARGIN_M: f32 = 0.6;

pub(super) fn inside_pitch(p: Vec2, pitch: PitchDims) -> Vec2 {
    Vec2::new(
        p.x.clamp(LINE_MARGIN_M, pitch.length_m - LINE_MARGIN_M),
        p.y.clamp(
            -pitch.half_wid() + LINE_MARGIN_M,
            pitch.half_wid() - LINE_MARGIN_M,
        ),
    )
}

/// Точка не ближе `radius` от `center`: при совпадении сдвигаем к чужим воротам.
pub(super) fn clear_of(p: Vec2, center: Vec2, radius: f32) -> Vec2 {
    let d = p - center;
    let len = d.length();
    if len >= radius {
        return p;
    }
    let dir = if len > 1e-4 { d / len } else { Vec2::X };
    center + dir * (radius + 1e-3)
}

/// Соперник вне штрафной с запасом: выталкиваем по `X`, если он в створе площади.
pub(super) fn outside_penalty(p: Vec2, depth: f32, half_width: f32) -> Vec2 {
    if p.x < depth && p.y.abs() < half_width {
        Vec2::new(depth, p.y)
    } else {
        p
    }
}
