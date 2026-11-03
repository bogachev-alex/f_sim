//! Определения корзин и порогов детекторов патологий (`REQ-M7-002`).

/// Период отсчёта дрожания по живому времени, с.
pub const JITTER_PERIOD_S: f32 = 0.25;
/// Минимальная скорость обоих отсчётов для смены направления, м/с.
pub const JITTER_MIN_SPEED_MS: f32 = 1.5;
/// Минимальный угол между отсчётами скорости для смены направления, градусы.
pub const JITTER_MIN_ANGLE_DEG: f32 = 120.0;
/// Радиус «роя» игроков вокруг мяча, м.
pub const SWARM_RADIUS_M: f32 = 10.0;
/// Число корзин роя: 0..=9 и 10+.
pub const SWARM_BINS: usize = 11;
/// Число корзин длины завершённой цепочки пинг-понга: 0..=10 и 11+.
pub const PINGPONG_BINS: usize = 12;
/// Число корзин длительности залипания мяча у границы.
pub const STUCK_BINS: usize = 5;
/// Нижние границы корзин залипания, с: 3, 6, 10, 20.
pub const STUCK_EDGES_S: [f32; STUCK_BINS - 1] = [3.0, 6.0, 10.0, 20.0];
/// Половина ширины центральной зоны штрафной, м.
pub const BOX_CENTRE_HALF_WIDTH_M: f32 = 9.16;
/// Граница «далеко от ворот» для вратаря, м.
pub const KEEPER_FAR_M: f32 = 18.0;
/// Порог длинного паса, м.
pub const LONG_PASS_REF_M: f32 = 40.0;
/// Начало атакующей трети в координатах команды, доля длины поля.
pub const ATTACK_THIRD_START_FRAC: f32 = 2.0 / 3.0;
/// Число корзин глубины обороны по 5 м, последняя открытая.
pub const DEPTH_BINS: usize = 10;
/// Ширина корзины глубины обороны, м.
pub const DEPTH_BIN_M: f32 = 5.0;
/// Пороги растяжения формы, м: 30, 40 и 50.
pub const STRETCH_REF_M: [f32; 3] = [30.0, 40.0, 50.0];

/// Корзина длительности залипания: граница входит в старшую корзину.
pub fn stuck_bin(seconds: f32) -> usize {
    let mut b = 0;
    for edge in STUCK_EDGES_S {
        if seconds >= edge {
            b += 1;
        }
    }
    b
}

/// Корзина длины цепочки пинг-понга: 0..=10 и 11+.
pub fn pingpong_bin(len: u32) -> usize {
    (len as usize).min(PINGPONG_BINS - 1)
}

/// Корзина глубины обороны по 5 м, последняя открытая.
pub fn depth_bin(depth: f32) -> usize {
    ((depth.max(0.0) / DEPTH_BIN_M) as usize).min(DEPTH_BINS - 1)
}
