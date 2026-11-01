//! Вратарь (`REQ-M6-007`): позиция на биссектрисе, выходы, игра на навесах и ввод мяча.

use super::{check_order, check_range, parse, ConfigError};
use serde::Deserialize;

const FILE: &str = "keeper.json";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeeperPosition {
    pub depth_min_m: f32,
    pub depth_max_m: f32,
    /// Подъём вратаря-чистильщика при высокой линии обороны.
    pub sweeper_gain: f32,
    /// Влияние `gk_positioning` на глубину.
    pub skill_gain: f32,
    /// Угроза падает от единицы у штрафной до нуля на этой дистанции от ворот.
    pub threat_range_m: f32,
    pub threat_near_m: f32,
    /// Вратарь остаётся внутри створа плюс этот запас.
    pub lateral_margin_m: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeeperRush {
    /// Период пересмотра решения о выходе, с.
    pub eval_period_s: f32,
    /// Выход, только если вратарь успевает раньше нападающего на этот запас.
    pub time_margin_s: f32,
    /// Дистанция от своих ворот, в которой рассматривается выход.
    pub range_m: f32,
    /// Соперник дальше этого от точки не считается угрозой.
    pub attacker_near_m: f32,
    /// Радиус один-на-один от своих ворот.
    pub one_on_one_range_m: f32,
    /// База и вклад `gk_rush` в вероятность выхода.
    pub p_base: f32,
    pub p_gain: f32,
    pub p_max: f32,
    /// Радиус броска вратаря на выходе, м.
    pub dive_reach_m: f32,
    /// База и вклад `gk_rush` в выигранный один-на-один.
    pub duel_base: f32,
    pub duel_gain: f32,
    /// Расширение ошибки удара при сближении на единицу скорости, ° на м/с.
    pub sigma_gain_deg: f32,
    /// Опорная скорость сближения, м/с.
    pub closing_ref_ms: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeeperCross {
    /// Вратарь выходит на навес, если успевает к мячу на этот запас.
    pub commit_margin_s: f32,
    /// Вратарь выходит, только если соперник может сыграть головой не раньше этого.
    pub head_horizon_s: f32,
    /// Вероятность выхода: база и вклад `gk_command`.
    pub commit_base: f32,
    pub commit_gain: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeeperDistribution {
    pub hold_s: f32,
    pub hold_max_s: f32,
    /// Давление сокращает удержание.
    pub hold_pressure_gain: f32,
    pub throw_max_m: f32,
    /// Радиус давления, внутри которого соперник торопит ввод.
    pub press_radius_m: f32,
    /// Доля длинных вводов: база, вклад `directness`, минус `buildup_short`, плюс давление.
    pub long_base: f32,
    pub long_direct_gain: f32,
    pub long_buildup_gain: f32,
    pub long_pressure_gain: f32,
    /// Доля бросков среди коротких вводов.
    pub throw_base: f32,
    pub throw_buildup_gain: f32,
    /// Дополнительная сигма ввода при слабом `gk_distribution`.
    pub sigma_gain: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeeperConfig {
    pub position: KeeperPosition,
    pub rush: KeeperRush,
    pub cross: KeeperCross,
    pub distribution: KeeperDistribution,
}

impl KeeperConfig {
    pub fn from_json(json: &str) -> Result<Self, ConfigError> {
        let c: KeeperConfig = parse(FILE, json)?;
        c.check_position()?;
        c.check_rush()?;
        c.check_cross()?;
        c.check_distribution()?;
        Ok(c)
    }

    fn check_position(&self) -> Result<(), ConfigError> {
        let p = &self.position;
        range("position.depth_min_m", p.depth_min_m, 0.5, 10.0)?;
        range("position.depth_max_m", p.depth_max_m, 1.0, 30.0)?;
        order("depth_min_m", "depth_max_m", p.depth_min_m, p.depth_max_m)?;
        range("position.sweeper_gain", p.sweeper_gain, 0.0, 3.0)?;
        range("position.skill_gain", p.skill_gain, 0.0, 3.0)?;
        range("position.threat_range_m", p.threat_range_m, 5.0, 80.0)?;
        range("position.threat_near_m", p.threat_near_m, 0.0, 20.0)?;
        order(
            "threat_near_m",
            "threat_range_m",
            p.threat_near_m,
            p.threat_range_m,
        )?;
        range("position.lateral_margin_m", p.lateral_margin_m, 0.0, 3.0)
    }

    fn check_rush(&self) -> Result<(), ConfigError> {
        let r = &self.rush;
        range("rush.eval_period_s", r.eval_period_s, 0.1, 5.0)?;
        range("rush.time_margin_s", r.time_margin_s, 0.0, 2.0)?;
        range("rush.range_m", r.range_m, 5.0, 60.0)?;
        range("rush.attacker_near_m", r.attacker_near_m, 1.0, 30.0)?;
        range("rush.one_on_one_range_m", r.one_on_one_range_m, 3.0, 40.0)?;
        range("rush.p_base", r.p_base, 0.0, 1.0)?;
        range("rush.p_gain", r.p_gain, 0.0, 2.0)?;
        range("rush.p_max", r.p_max, 0.0, 1.0)?;
        order("p_base", "p_max", r.p_base, r.p_max)?;
        range("rush.dive_reach_m", r.dive_reach_m, 0.3, 5.0)?;
        range("rush.duel_base", r.duel_base, 0.0, 1.0)?;
        range("rush.duel_gain", r.duel_gain, 0.0, 2.0)?;
        range("rush.sigma_gain_deg", r.sigma_gain_deg, 0.0, 40.0)?;
        range("rush.closing_ref_ms", r.closing_ref_ms, 0.5, 15.0)
    }

    fn check_cross(&self) -> Result<(), ConfigError> {
        let x = &self.cross;
        range("cross.commit_margin_s", x.commit_margin_s, 0.0, 2.0)?;
        range("cross.head_horizon_s", x.head_horizon_s, 0.0, 10.0)?;
        range("cross.commit_base", x.commit_base, 0.0, 1.0)?;
        range("cross.commit_gain", x.commit_gain, 0.0, 2.0)
    }

    fn check_distribution(&self) -> Result<(), ConfigError> {
        let d = &self.distribution;
        range("distribution.hold_s", d.hold_s, 0.0, 5.0)?;
        range("distribution.hold_max_s", d.hold_max_s, 0.0, 8.0)?;
        order("hold_s", "hold_max_s", d.hold_s, d.hold_max_s)?;
        range(
            "distribution.hold_pressure_gain",
            d.hold_pressure_gain,
            0.0,
            1.0,
        )?;
        range("distribution.throw_max_m", d.throw_max_m, 3.0, 40.0)?;
        range("distribution.press_radius_m", d.press_radius_m, 1.0, 20.0)?;
        range("distribution.long_base", d.long_base, 0.0, 1.0)?;
        range(
            "distribution.long_direct_gain",
            d.long_direct_gain,
            0.0,
            1.5,
        )?;
        range(
            "distribution.long_buildup_gain",
            d.long_buildup_gain,
            0.0,
            1.5,
        )?;
        range(
            "distribution.long_pressure_gain",
            d.long_pressure_gain,
            0.0,
            1.5,
        )?;
        range("distribution.throw_base", d.throw_base, 0.0, 1.0)?;
        range(
            "distribution.throw_buildup_gain",
            d.throw_buildup_gain,
            0.0,
            1.0,
        )?;
        range("distribution.sigma_gain", d.sigma_gain, 0.0, 5.0)
    }
}

fn range(name: &str, v: f32, lo: f64, hi: f64) -> Result<(), ConfigError> {
    check_range(FILE, name, v as f64, lo, hi)
}

fn order(a: &str, b: &str, x: f32, y: f32) -> Result<(), ConfigError> {
    check_order(FILE, a, b, x as f64, y as f64)
}
