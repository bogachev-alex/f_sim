//! Стандарты (`REQ-M6-006`): ауты и удары от ворот. Геометрия площадей — константы поля
//! в `setpieces`, здесь только настраиваемые расстояния, скорости и маркировка.

use super::{check_order, check_range, parse, ConfigError};
use serde::Deserialize;

const FILE: &str = "setpieces.json";

/// Точка варианта аута в системе бьющей команды: вперёд вдоль линии и внутрь поля.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outlet {
    pub ahead_m: f32,
    pub inside_m: f32,
}

/// Аут: допустимая дальность, скорость и расстановка принимающих и опекающих.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThrowInConfig {
    /// Базовая дальность броска; с `long_throw_gain_m × long_pass` даёт `max_pass_m`.
    pub base_m: f32,
    pub long_throw_gain_m: f32,
    /// Потолок горизонтальной скорости броска, м/с.
    pub speed_max_ms: f32,
    /// Минимальная оценённая вероятность первого паса с аута.
    pub min_pass_p: f32,
    /// Добавка к угловой ошибке броска, °.
    pub angle_sigma_extra_deg: f32,
    pub short: Outlet,
    pub medium: Outlet,
    pub long: Outlet,
    /// Сколько ближайших соперников опекают варианты.
    pub markers: u32,
    /// Смещение опекуна в сторону ворот соперника от варианта, м.
    pub marker_depth_m: f32,
}

/// Удар от ворот: глубина защитников, ширина и линия соперников.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalKickConfig {
    /// Расстояние между центральными защитниками, м.
    pub cb_spread_m: f32,
    /// Глубина центральных защитников от своей линии ворот, м.
    pub cb_x_m: f32,
    /// Глубина фланговых защитников, м.
    pub fullback_x_m: f32,
    /// Отступ фланговых защитников от боковой границы штрафной, м.
    pub fullback_inset_m: f32,
    /// Глубина опорного полузащитника, м.
    pub dm_x_m: f32,
    /// Запас соперников за границей штрафной, м.
    pub opp_edge_m: f32,
    /// Сдвиг линии соперников от границы штрафной в прессинге, м.
    pub opp_line_inset_m: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetPiecesConfig {
    pub throw_in: ThrowInConfig,
    pub goal_kick: GoalKickConfig,
}

impl SetPiecesConfig {
    pub fn from_json(json: &str) -> Result<Self, ConfigError> {
        let c: SetPiecesConfig = parse(FILE, json)?;
        let f = |n: &str, v: f32, lo: f64, hi: f64| check_range(FILE, n, v as f64, lo, hi);
        let t = &c.throw_in;
        f("throw_in.base_m", t.base_m, 0.0, 80.0)?;
        f("throw_in.long_throw_gain_m", t.long_throw_gain_m, 0.0, 80.0)?;
        f("throw_in.speed_max_ms", t.speed_max_ms, 1.0, 40.0)?;
        f("throw_in.min_pass_p", t.min_pass_p, 0.0, 1.0)?;
        f(
            "throw_in.angle_sigma_extra_deg",
            t.angle_sigma_extra_deg,
            0.0,
            30.0,
        )?;
        for (name, o) in [
            ("throw_in.short", &t.short),
            ("throw_in.medium", &t.medium),
            ("throw_in.long", &t.long),
        ] {
            f(&format!("{name}.ahead_m"), o.ahead_m, 0.0, 80.0)?;
            f(&format!("{name}.inside_m"), o.inside_m, 0.0, 40.0)?;
        }
        check_range(FILE, "throw_in.markers", t.markers as f64, 0.0, 6.0)?;
        f("throw_in.marker_depth_m", t.marker_depth_m, 0.0, 10.0)?;
        let g = &c.goal_kick;
        f("goal_kick.cb_spread_m", g.cb_spread_m, 0.0, 40.0)?;
        f("goal_kick.cb_x_m", g.cb_x_m, 0.0, 40.0)?;
        f("goal_kick.fullback_x_m", g.fullback_x_m, 0.0, 50.0)?;
        f("goal_kick.fullback_inset_m", g.fullback_inset_m, 0.0, 20.0)?;
        f("goal_kick.dm_x_m", g.dm_x_m, 0.0, 50.0)?;
        f("goal_kick.opp_edge_m", g.opp_edge_m, 0.0, 10.0)?;
        f("goal_kick.opp_line_inset_m", g.opp_line_inset_m, 0.0, 20.0)?;
        check_order(
            FILE,
            "cb_x_m",
            "fullback_x_m",
            g.cb_x_m as f64,
            g.fullback_x_m as f64,
        )?;
        Ok(c)
    }
}
