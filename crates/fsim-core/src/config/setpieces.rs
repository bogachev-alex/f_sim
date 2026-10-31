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

/// Угловой (`REQ-M6-006`): число идущих в штрафную, остающиеся сзади, точки зон и подача.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CornerConfig {
    /// Базовое число атакующих в штрафной.
    pub attackers_base: u32,
    /// Прибавка к числу атакующих от стиля (округляется).
    pub attackers_style_gain: f32,
    pub attackers_min: u32,
    pub attackers_max: u32,
    /// Базовое число остающихся сзади.
    pub rest_defenders: u32,
    /// Прибавка к остающимся от `counter_attack`.
    pub rest_counter_gain: f32,
    /// Прибавка к остающимся от `directness − 0,5`.
    pub rest_direct_gain: f32,
    /// Глубина остающихся от средней линии, м.
    pub rest_inset_x_m: f32,
    /// Шаг по глубине между остающимися, м.
    pub rest_spacing_x_m: f32,
    /// Разброс остающихся по ширине, м.
    pub rest_spread_m: f32,
    /// Глубина штанг от линии ворот, м.
    pub post_x_m: f32,
    /// Смещение штанг от центра ворот, м.
    pub near_post_y_m: f32,
    pub far_post_y_m: f32,
    /// Глубина линии вратарской от линии ворот, м.
    pub six_yard_x_m: f32,
    /// Глубина точки пенальти от линии ворот, м.
    pub penalty_spot_x_m: f32,
    /// Глубина края штрафной от линии ворот, м.
    pub edge_box_x_m: f32,
    /// Полуширина слота на краю штрафной, м.
    pub edge_box_width_m: f32,
    /// Короткий вариант: смещение вперёд и внутрь от угла, м.
    pub short_ahead_m: f32,
    pub short_inside_m: f32,
    /// Точка отката: глубина от линии ворот и полуширина, м.
    pub cutback_x_m: f32,
    pub cutback_width_m: f32,
    /// Радиус поиска исполнителя углового, м.
    pub taker_search_m: f32,
    /// Глубина вратаря от линии ворот, м.
    pub keeper_depth_m: f32,
    /// Защитники в зонах у вратарской и на штангах.
    pub zone_defenders: u32,
    pub post_defenders: u32,
    /// Смещение опекуна в сторону своих ворот от атакующего, м.
    pub marker_depth_m: f32,
    /// Окно после подачи, в котором гол считается забитым с углового, с.
    pub goal_window_s: f32,
    /// Вклад точности подачи в оценку зоны.
    pub delivery_accuracy_gain: f32,
    /// Бонус короткого варианта от `buildup_short`.
    pub delivery_short_bonus: f32,
    /// Штраф зоны за досягаемость вратаря.
    pub delivery_keeper_cost: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetPiecesConfig {
    pub throw_in: ThrowInConfig,
    pub goal_kick: GoalKickConfig,
    pub corner: CornerConfig,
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
        let k = &c.corner;
        for (name, v, lo, hi) in [
            ("corner.attackers_base", k.attackers_base as f32, 1.0, 10.0),
            ("corner.attackers_min", k.attackers_min as f32, 1.0, 10.0),
            ("corner.attackers_max", k.attackers_max as f32, 1.0, 10.0),
            ("corner.rest_defenders", k.rest_defenders as f32, 0.0, 8.0),
            ("corner.zone_defenders", k.zone_defenders as f32, 0.0, 8.0),
            ("corner.post_defenders", k.post_defenders as f32, 0.0, 4.0),
        ] {
            check_range(FILE, name, v as f64, lo, hi)?;
        }
        check_order(
            FILE,
            "corner.attackers_min",
            "corner.attackers_base",
            k.attackers_min as f64,
            k.attackers_base as f64,
        )?;
        check_order(
            FILE,
            "corner.attackers_base",
            "corner.attackers_max",
            k.attackers_base as f64,
            k.attackers_max as f64,
        )?;
        for (name, v, lo, hi) in [
            (
                "corner.attackers_style_gain",
                k.attackers_style_gain,
                0.0,
                6.0,
            ),
            ("corner.rest_counter_gain", k.rest_counter_gain, 0.0, 6.0),
            ("corner.rest_direct_gain", k.rest_direct_gain, 0.0, 6.0),
            ("corner.rest_inset_x_m", k.rest_inset_x_m, 0.0, 40.0),
            ("corner.rest_spacing_x_m", k.rest_spacing_x_m, 0.0, 20.0),
            ("corner.rest_spread_m", k.rest_spread_m, 0.0, 30.0),
            ("corner.post_x_m", k.post_x_m, 0.0, 12.0),
            ("corner.near_post_y_m", k.near_post_y_m, 0.0, 12.0),
            ("corner.far_post_y_m", k.far_post_y_m, 0.0, 12.0),
            ("corner.six_yard_x_m", k.six_yard_x_m, 0.0, 20.0),
            ("corner.penalty_spot_x_m", k.penalty_spot_x_m, 0.0, 25.0),
            ("corner.edge_box_x_m", k.edge_box_x_m, 0.0, 35.0),
            ("corner.edge_box_width_m", k.edge_box_width_m, 0.0, 25.0),
            ("corner.short_ahead_m", k.short_ahead_m, 0.0, 25.0),
            ("corner.short_inside_m", k.short_inside_m, 0.0, 20.0),
            ("corner.cutback_x_m", k.cutback_x_m, 0.0, 35.0),
            ("corner.cutback_width_m", k.cutback_width_m, 0.0, 25.0),
            ("corner.taker_search_m", k.taker_search_m, 1.0, 60.0),
            ("corner.keeper_depth_m", k.keeper_depth_m, 0.0, 10.0),
            ("corner.marker_depth_m", k.marker_depth_m, 0.0, 6.0),
            ("corner.goal_window_s", k.goal_window_s, 1.0, 60.0),
            (
                "corner.delivery_accuracy_gain",
                k.delivery_accuracy_gain,
                0.0,
                5.0,
            ),
            (
                "corner.delivery_short_bonus",
                k.delivery_short_bonus,
                0.0,
                5.0,
            ),
            (
                "corner.delivery_keeper_cost",
                k.delivery_keeper_cost,
                0.0,
                5.0,
            ),
        ] {
            check_range(FILE, name, v as f64, lo, hi)?;
        }
        check_order(
            FILE,
            "corner.six_yard_x_m",
            "corner.edge_box_x_m",
            k.six_yard_x_m as f64,
            k.edge_box_x_m as f64,
        )?;
        Ok(c)
    }
}
