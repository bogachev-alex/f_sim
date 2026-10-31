//! Верховая борьба (`REQ-M6-006`): рост и прыжок, веса единоборства, удары головой и игра
//! вратаря на навесах. Геометрия площадей — константы поля, здесь только настраиваемые числа.

use super::{check_order, check_range, parse, ConfigError};
use serde::Deserialize;

const FILE: &str = "aerial.json";

/// Веса борьбы за верховой мяч.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContestConfig {
    /// Вклад эффективного `aerial`.
    pub k_skill: f32,
    /// Вклад превышения досягаемости над опорной, 1/м.
    pub k_height: f32,
    /// Вклад раннего прихода к точке, 1/с.
    pub k_arrival: f32,
    /// Штраф за каждого соперника в радиусе блока.
    pub k_crowd: f32,
    /// Бонус вратаря в своей штрафной.
    pub k_keeper: f32,
    /// Опорная досягаемость для вклада роста, м.
    pub height_ref_m: f32,
    /// Радиус блока вокруг претендента, м.
    pub block_radius_m: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AerialConfig {
    /// Рост игрока по умолчанию для `TeamSetup::uniform`, м.
    pub default_height_m: f32,
    /// Прибавка досягаемости на единицу `aerial`, м.
    pub jump_gain_m: f32,
    /// Горизонтальный радиус, в котором игрок борется за верховой мяч, м.
    pub header_radius_m: f32,
    /// Дальность удара головой от чужих ворот, м.
    pub header_shot_max_m: f32,
    /// Минимальный угол обзора ворот для удара головой, рад.
    pub header_shot_min_angle_rad: f32,
    /// Множитель навыка завершения для удара головой (аэриал вместо финиша).
    pub header_finish_penalty: f32,
    /// Множитель силы удара головой.
    pub header_power_scale: f32,
    /// Добавка к сигме направления удара головой, °.
    pub header_sigma_extra_deg: f32,
    /// Добавка вратарю к досягаемости за единицу `aerial`, м.
    pub keeper_reach_bonus: f32,
    /// База вероятности ловли на выходе.
    pub keeper_claim_base: f32,
    /// Вклад навыка вратаря в ловлю.
    pub keeper_claim_gain: f32,
    /// Скорость отбива кулаком, м/с.
    pub keeper_punch_speed_ms: f32,
    /// Расход усталости каждым участником верхового единоборства (прыжок), за борьбу.
    pub jump_fatigue: f32,
    pub contest: ContestConfig,
}

impl AerialConfig {
    pub fn from_json(json: &str) -> Result<Self, ConfigError> {
        let c: AerialConfig = parse(FILE, json)?;
        let f = |n: &str, v: f32, lo: f64, hi: f64| check_range(FILE, n, v as f64, lo, hi);
        f("default_height_m", c.default_height_m, 1.4, 2.2)?;
        f("jump_gain_m", c.jump_gain_m, 0.0, 2.0)?;
        f("header_radius_m", c.header_radius_m, 0.3, 4.0)?;
        f("header_shot_max_m", c.header_shot_max_m, 2.0, 40.0)?;
        f(
            "header_shot_min_angle_rad",
            c.header_shot_min_angle_rad,
            0.0,
            1.5,
        )?;
        f("header_finish_penalty", c.header_finish_penalty, 0.1, 2.0)?;
        f("header_power_scale", c.header_power_scale, 0.1, 1.5)?;
        f(
            "header_sigma_extra_deg",
            c.header_sigma_extra_deg,
            0.0,
            30.0,
        )?;
        f("keeper_reach_bonus", c.keeper_reach_bonus, 0.0, 1.5)?;
        f("keeper_claim_base", c.keeper_claim_base, -5.0, 5.0)?;
        f("keeper_claim_gain", c.keeper_claim_gain, 0.0, 10.0)?;
        f("keeper_punch_speed_ms", c.keeper_punch_speed_ms, 1.0, 40.0)?;
        f("jump_fatigue", c.jump_fatigue, 0.0, 0.05)?;
        let t = &c.contest;
        f("contest.k_skill", t.k_skill, 0.0, 10.0)?;
        f("contest.k_height", t.k_height, 0.0, 10.0)?;
        f("contest.k_arrival", t.k_arrival, 0.0, 10.0)?;
        f("contest.k_crowd", t.k_crowd, 0.0, 10.0)?;
        f("contest.k_keeper", t.k_keeper, 0.0, 10.0)?;
        f("contest.height_ref_m", t.height_ref_m, 1.0, 2.5)?;
        f("contest.block_radius_m", t.block_radius_m, 0.5, 5.0)?;
        check_order(
            FILE,
            "contest.height_ref_m",
            "default_height_m",
            t.height_ref_m as f64,
            c.default_height_m as f64,
        )?;
        Ok(c)
    }
}
