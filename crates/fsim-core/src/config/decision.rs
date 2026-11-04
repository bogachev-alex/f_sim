use super::rules::OffsideConfig;
use super::{check_order, check_range, parse, ConfigError};
use serde::Deserialize;

const FILE: &str = "decision.json";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reaction {
    /// Задержка перед решением после получения мяча: от `max_s` при слабом `awareness` до `min_s`.
    pub min_s: f32,
    pub max_s: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Candidates {
    /// Сколько кандидатов остаётся после эвристики (этап 1) и после точной оценки (этап 2).
    pub stage1_keep: u32,
    pub stage2_keep: u32,
    /// Из `stage1_keep` столько мест резервируется под безопасные пасы в ноги и ведение, чтобы
    /// быстрая оценка по приросту xT не вытесняла их рискованными пасами вперёд.
    pub stage1_reserve: u32,
    pub dribble_dirs: u32,
    pub dribble_min_m: f32,
    pub dribble_max_m: f32,
    pub dribble_spread_deg: f32,
    /// Пасы в пространство: точек на партнёра и шаг вперёд от его позиции.
    pub space_points: u32,
    pub space_step_m: f32,
    /// Пас за спину защитникам: насколько глубже линии защитников соперника.
    pub through_depth_m: f32,
    pub long_pass_min_m: f32,
    /// Вынос: дальность и зона у своих ворот, в которой он рассматривается.
    pub clearance_distance_m: f32,
    pub clearance_zone_m: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PassModel {
    pub speed_min_ms: f32,
    pub speed_max_ms: f32,
    /// Скорость мяча у получателя, к которой стремится расчёт силы паса.
    pub receive_speed_ms: f32,
    pub loft_deg: f32,
    /// Точек траектории для проверки перехвата.
    pub lane_points: u32,
    pub intercept_softness_s: f32,
    pub receiver_softness_s: f32,
    /// Радиус, в котором получатель принимает неточный пас.
    pub catch_radius_m: f32,
    pub angle_sigma_best_deg: f32,
    pub angle_sigma_worst_deg: f32,
    pub speed_sigma_best: f32,
    pub speed_sigma_worst: f32,
    /// Рост ошибки с давлением (умножается на `1 − press_resist`).
    pub pressure_gain: f32,
    /// Задержка реакции соперников при оценке перехвата.
    pub defender_react_s: f32,
    /// Поправка вероятности успеха верхового паса: борьба за мяч в воздухе, отскок и качение
    /// после приземления в оценке не моделируются; значение по итогам калибровки на матчах.
    pub loft_success_scale: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pressure {
    pub radius_m: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Utility {
    pub risk_weight: f32,
    pub loss_base: f32,
    pub patience_risk_gain: f32,
    pub ahead_gain: f32,
    pub short_gain: f32,
    pub direct_gain: f32,
    pub long_gain: f32,
    pub width_gain: f32,
    pub tempo_gain: f32,
    pub dribble_gain: f32,
    pub carry_cost_m: f32,
    pub shield_value: f32,
    /// Пасы с вероятностью успеха ниже порога почти не выбираются: порог `min_pass_success −
    /// min_pass_success_directness·(directness − 0,5)` ниже у прямолинейных стилей; штраф
    /// `low_success_penalty` вычитается из полезности такого паса.
    pub min_pass_success: f32,
    pub min_pass_success_directness: f32,
    pub low_success_penalty: f32,
    /// Штраф удержания мяча: растёт с временем владения, вытесняет бесконечное ведение.
    pub hold_cost_per_s: f32,
    pub lane_clear_ref_m: f32,
    /// Сколько секунд владения укрывание остаётся стабильным вариантом.
    pub shield_max_s: f32,
    /// Дополнительный штраф укрывания за каждую секунду сверх `shield_max_s`.
    pub shield_overstay_per_s: f32,
    /// Порог вероятности успеха, с которого пас при затянувшемся владении освобождается от
    /// `low_success_penalty` (безопасный выход из залипания).
    pub escape_min_p: f32,
    /// Насколько пас вперёд разрешён при выходе из залипания, м: назад и в сторону — можно.
    pub escape_back_ok_m: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Softmax {
    pub base: f32,
    pub k_decisions: f32,
    pub k_morale: f32,
    pub k_fatigue: f32,
    pub k_pressure: f32,
    /// Мораль и усталость до M6 постоянны.
    pub morale: f32,
    pub fatigue: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Commit {
    pub margin: f32,
    pub time_s: f32,
}

/// Командное намерение (`docs/03-decisions.md` §5, `REQ-M5-004`): период выбора, гистерезис,
/// веса выбора и бонусы полезности по видам намерения.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Intent {
    /// Период пересчёта намерения, с (1,0..2,0).
    pub period_s: f32,
    /// Минимальное удержание намерения после смены, с.
    pub min_hold_s: f32,
    /// Предельное удержание: раз в 1–2 с команда пересматривает выбор (`docs/03-decisions.md` §5).
    pub max_hold_s: f32,
    /// Насколько новый вариант должен быть лучше прошлого для смены.
    pub commit_margin: f32,
    /// Влияние слабого канала и стиля на выбор намерения.
    pub weak_zone_gain: f32,
    /// Влияние положения мяча на выбор намерения.
    pub ball_gain: f32,
    pub style_weight: f32,
    /// Влияние счёта: удержание при преимуществе и погоня при отставании (на гол).
    pub score_gain: f32,
    pub chase_gain: f32,
    /// Минута, после которой ведущая команда бережёт счёт.
    pub minute_late: f32,
    pub late_hold_gain: f32,
    /// Опорная дистанция нормировки бонусов, м.
    pub distance_ref_m: f32,
    /// Бонусы полезности (`intent.*_gain`).
    pub progress_gain: f32,
    pub switch_gain: f32,
    pub recycle_gain: f32,
    pub fast_break_gain: f32,
    pub overload_gain: f32,
}

/// Один ход вперёд: вес продолжения γ и его горизонт (`docs/03-decisions.md` §4).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lookahead {
    /// γ от `gamma_min` при слабой и до `gamma_max` при сильной игре пасующего.
    pub gamma_min: f32,
    pub gamma_max: f32,
    /// Ниже этой средней оценки `vision` и `decisions` предвидение выключено.
    pub min_quality: f32,
    /// Горизонт прогноза позиций партнёров, с.
    pub horizon_s: f32,
    /// Опорная ширина свободного коридора паса, м.
    pub lane_ref_m: f32,
}

/// Окно статистики комбинаций: пас-в-пас и стенка (`REQ-M5-002`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Combo {
    /// Максимальная пауза между приёмом паса и следующим пасом, с.
    pub window_s: f32,
    /// Минимальный выигрыш вперёд для цепочки, м.
    pub min_gain_m: f32,
}

/// Стилевой множитель вида рывка: `base + directness·directness + tempo·tempo`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunStyle {
    pub base: f32,
    pub directness: f32,
    pub tempo: f32,
}

/// Рывки без мяча (`docs/04-off-ball.md` §4, `REQ-M5-003`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunsConfig {
    /// Максимум одновременных рывков команды (не больше 3) и новых за одно решение.
    pub max_active: u32,
    pub max_new_per_decision: u32,
    /// Минимальная пауза между порциями новых рывков команды, с.
    pub min_interval_s: f32,
    /// Порог оценки, ниже которого рывок не начинается.
    pub min_score: f32,
    /// Глубина цели за спину и допустимый заход за линию офсайда, м.
    pub behind_depth_m: f32,
    pub behind_overshoot_m: f32,
    /// Запас, в котором бегунок ещё считается в своей позиции.
    pub onside_margin_m: f32,
    /// Прибавка к оценке рывка за спину за глубину слота.
    pub behind_depth_gain: f32,
    /// Наложение: вперёд от владельца, ширина и порог «владелец на фланге».
    pub overlap_ahead_m: f32,
    pub overlap_width_m: f32,
    pub overlap_wide_frac: f32,
    /// Открывание: сколько метров к мячу и при каком давлении/закрытом коридоре.
    pub check_back_m: f32,
    pub check_pressure_m: f32,
    pub check_lane_closed_m: f32,
    /// Оценка скорости: опорная максимальная скорость и вес отклонения.
    pub speed_ref_ms: f32,
    pub speed_gain: f32,
    /// Вклад `work_rate` в оценку рывка.
    pub work_rate_gain: f32,
    /// Бонус вида за командное намерение.
    pub intent_gain: f32,
    /// Длительность рывка по видам, с.
    pub duration_behind_s: f32,
    pub duration_overlap_s: f32,
    pub duration_check_s: f32,
    /// Дистанция, на которой цель рывка считается достигнутой.
    pub reach_m: f32,
    /// Окно после конца рывка, в котором приём мяча ещё засчитывается.
    pub recent_receive_s: f32,
    /// Отступ цели от бровки, м.
    pub touchline_margin_m: f32,
    /// Стилевые множители видов.
    pub behind_style: RunStyle,
    pub overlap_style: RunStyle,
    pub check_style: RunStyle,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Control {
    pub reach_m: f32,
    pub reach_height_m: f32,
    /// Логит приёма: `base + skill_gain·control − speed_cost·v_отн − pressure_cost·давление`.
    pub base: f32,
    pub skill_gain: f32,
    pub speed_cost: f32,
    pub pressure_cost: f32,
    /// Прибавка к логиту у соперника, перехватывающего мяч.
    pub intercept_bonus: f32,
    pub lockout_s: f32,
    pub deflect_speed_ms: f32,
    pub carry_offset_m: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Duel {
    pub range_m: f32,
    pub attempt_rate_hz: f32,
    pub aggression_gain: f32,
    pub skill_gain: f32,
    pub speed_gain: f32,
    pub win_possession_share: f32,
    pub stumble_s: f32,
    pub cooldown_s: f32,
    pub push_ms: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Restart {
    pub dead_s: f32,
    pub goal_dead_s: f32,
    pub arrive_m: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Xg {
    /// Логит xG: `a − b·ln(d) + c·ln(угол/угол с 11 м) − pressure·давление + skill_gain·(finish − 0,5)`.
    pub a: f32,
    pub b_ln_dist: f32,
    pub c_angle: f32,
    pub pressure: f32,
    pub skill_gain: f32,
    pub min_dist_m: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Save {
    /// Досягаемость вратаря (по земле и по высоте).
    pub reach_m: f32,
    pub reach_height_m: f32,
    /// Логит сейва: `base + gain·gk_shot_stop − speed_cost·скорость удара`.
    pub base: f32,
    pub gain: f32,
    pub speed_cost: f32,
    /// Доля сейвов, закончившихся ловлей; остальные отбиты.
    pub catch_share: f32,
    /// Доля отбивов, ушедших за линию ворот на угловой; остальные — в поле.
    pub parry_behind_share: f32,
    pub parry_speed_ms: f32,
    pub lockout_s: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub max_distance_m: f32,
    pub xg: Xg,
    /// Ценность гола в единицах xT и цена промаха (потеря мяча без ценной позиции у соперника).
    pub goal_value: f32,
    pub miss_cost: f32,
    /// Прицел: отступ от штанги, высота и доля ударов в дальний от вратаря угол.
    pub aim_inset_m: f32,
    pub aim_height_m: f32,
    pub far_corner_share: f32,
    pub speed_min_ms: f32,
    pub speed_max_ms: f32,
    pub angle_sigma_best_deg: f32,
    pub angle_sigma_worst_deg: f32,
    pub pressure_gain: f32,
    /// Доля заблокированных ударов, отскочивших в случайную сторону (иначе блок накрывает мяч).
    pub block_deflect_p: f32,
    /// Скорость отскока от блока, м/с.
    pub block_deflect_speed_ms: f32,
    /// Бонус стиля за дальние удары: `long_shot_gain × (вес long_shots − 0,15)` при дистанции от 20 м.
    pub long_shot_gain: f32,
    pub save: Save,
}

/// Решения владельца мяча и исполнение (`docs/03-decisions.md`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionConfig {
    pub period_s: f32,
    pub reaction: Reaction,
    pub candidates: Candidates,
    pub pass: PassModel,
    pub pressure: Pressure,
    pub utility: Utility,
    pub softmax: Softmax,
    pub commit: Commit,
    pub intent: Intent,
    pub lookahead: Lookahead,
    pub combo: Combo,
    pub runs: RunsConfig,
    pub control: Control,
    pub duel: Duel,
    pub restart: Restart,
    pub shot: Shot,
    /// Геометрия офсайда из `rules.json`: оценка риска паса, не поле `decision.json`.
    #[serde(skip, default)]
    pub offside: OffsideConfig,
}

impl DecisionConfig {
    pub fn from_json(json: &str) -> Result<Self, ConfigError> {
        let c: DecisionConfig = parse(FILE, json)?;
        let f = |n: &str, v: f32, lo: f64, hi: f64| check_range(FILE, n, v as f64, lo, hi);
        let o = |a: &str, b: &str, x: f32, y: f32| check_order(FILE, a, b, x as f64, y as f64);
        f("period_s", c.period_s, 0.05, 2.0)?;
        f("reaction.min_s", c.reaction.min_s, 0.0, 2.0)?;
        f("reaction.max_s", c.reaction.max_s, 0.0, 2.0)?;
        o(
            "reaction.min_s",
            "reaction.max_s",
            c.reaction.min_s,
            c.reaction.max_s,
        )?;
        let k = &c.candidates;
        check_range(
            FILE,
            "candidates.stage1_keep",
            k.stage1_keep as f64,
            1.0,
            40.0,
        )?;
        check_range(
            FILE,
            "candidates.stage2_keep",
            k.stage2_keep as f64,
            1.0,
            12.0,
        )?;
        o(
            "stage2_keep",
            "stage1_keep",
            k.stage2_keep as f32,
            k.stage1_keep as f32,
        )?;
        check_range(
            FILE,
            "candidates.dribble_dirs",
            k.dribble_dirs as f64,
            1.0,
            9.0,
        )?;
        f("candidates.dribble_min_m", k.dribble_min_m, 0.5, 20.0)?;
        f("candidates.dribble_max_m", k.dribble_max_m, 0.5, 30.0)?;
        o(
            "dribble_min_m",
            "dribble_max_m",
            k.dribble_min_m,
            k.dribble_max_m,
        )?;
        f(
            "candidates.dribble_spread_deg",
            k.dribble_spread_deg,
            0.0,
            180.0,
        )?;
        check_range(
            FILE,
            "candidates.space_points",
            k.space_points as f64,
            0.0,
            4.0,
        )?;
        f("candidates.space_step_m", k.space_step_m, 1.0, 30.0)?;
        f("candidates.through_depth_m", k.through_depth_m, 0.0, 30.0)?;
        f("candidates.long_pass_min_m", k.long_pass_min_m, 10.0, 80.0)?;
        f(
            "candidates.clearance_distance_m",
            k.clearance_distance_m,
            10.0,
            100.0,
        )?;
        f("candidates.clearance_zone_m", k.clearance_zone_m, 5.0, 60.0)?;
        let p = &c.pass;
        f("pass.speed_min_ms", p.speed_min_ms, 5.0, 40.0)?;
        f("pass.speed_max_ms", p.speed_max_ms, 5.0, 40.0)?;
        o(
            "speed_min_ms",
            "speed_max_ms",
            p.speed_min_ms,
            p.speed_max_ms,
        )?;
        f("pass.receive_speed_ms", p.receive_speed_ms, 0.5, 20.0)?;
        f("pass.loft_deg", p.loft_deg, 5.0, 60.0)?;
        check_range(FILE, "pass.lane_points", p.lane_points as f64, 3.0, 32.0)?;
        f(
            "pass.intercept_softness_s",
            p.intercept_softness_s,
            0.01,
            2.0,
        )?;
        f("pass.receiver_softness_s", p.receiver_softness_s, 0.01, 2.0)?;
        f("pass.catch_radius_m", p.catch_radius_m, 0.3, 4.0)?;
        f(
            "pass.angle_sigma_best_deg",
            p.angle_sigma_best_deg,
            0.0,
            30.0,
        )?;
        f(
            "pass.angle_sigma_worst_deg",
            p.angle_sigma_worst_deg,
            0.0,
            45.0,
        )?;
        o(
            "angle_sigma_best_deg",
            "angle_sigma_worst_deg",
            p.angle_sigma_best_deg,
            p.angle_sigma_worst_deg,
        )?;
        f("pass.speed_sigma_best", p.speed_sigma_best, 0.0, 0.5)?;
        f("pass.speed_sigma_worst", p.speed_sigma_worst, 0.0, 0.5)?;
        o(
            "speed_sigma_best",
            "speed_sigma_worst",
            p.speed_sigma_best,
            p.speed_sigma_worst,
        )?;
        f("pass.pressure_gain", p.pressure_gain, 0.0, 5.0)?;
        f("pass.defender_react_s", p.defender_react_s, 0.0, 2.0)?;
        f("pass.loft_success_scale", p.loft_success_scale, 0.1, 1.0)?;
        f("pressure.radius_m", c.pressure.radius_m, 1.0, 20.0)?;
        let u = &c.utility;
        f("utility.risk_weight", u.risk_weight, 0.0, 5.0)?;
        f("utility.loss_base", u.loss_base, 0.0, 0.1)?;
        f("utility.patience_risk_gain", u.patience_risk_gain, 0.0, 2.0)?;
        f("utility.ahead_gain", u.ahead_gain, 0.0, 1.0)?;
        for (n, v) in [
            ("short_gain", u.short_gain),
            ("direct_gain", u.direct_gain),
            ("long_gain", u.long_gain),
            ("width_gain", u.width_gain),
            ("tempo_gain", u.tempo_gain),
            ("dribble_gain", u.dribble_gain),
            ("shield_value", u.shield_value),
        ] {
            f(&format!("utility.{n}"), v, -0.1, 0.1)?;
        }
        f("utility.carry_cost_m", u.carry_cost_m, 0.0, 0.01)?;
        f("utility.hold_cost_per_s", u.hold_cost_per_s, 0.0, 0.1)?;
        f("utility.min_pass_success", u.min_pass_success, 0.0, 1.0)?;
        f(
            "utility.min_pass_success_directness",
            u.min_pass_success_directness,
            0.0,
            1.0,
        )?;
        f(
            "utility.low_success_penalty",
            u.low_success_penalty,
            0.0,
            1.0,
        )?;
        f("utility.lane_clear_ref_m", u.lane_clear_ref_m, 0.5, 20.0)?;
        f("utility.shield_max_s", u.shield_max_s, 1.0, 8.0)?;
        f(
            "utility.shield_overstay_per_s",
            u.shield_overstay_per_s,
            0.0,
            1.0,
        )?;
        f("utility.escape_min_p", u.escape_min_p, 0.3, 0.9)?;
        f("utility.escape_back_ok_m", u.escape_back_ok_m, 0.0, 20.0)?;
        let s = &c.softmax;
        f("softmax.base", s.base, 0.0005, 1.0)?;
        for (n, v) in [
            ("k_decisions", s.k_decisions),
            ("k_morale", s.k_morale),
            ("k_fatigue", s.k_fatigue),
            ("k_pressure", s.k_pressure),
        ] {
            f(&format!("softmax.{n}"), v, 0.0, 1.0)?;
        }
        f("softmax.morale", s.morale, 0.0, 1.0)?;
        f("softmax.fatigue", s.fatigue, 0.0, 1.0)?;
        f("commit.margin", c.commit.margin, 0.0, 0.1)?;
        f("commit.time_s", c.commit.time_s, 0.0, 5.0)?;
        let it = &c.intent;
        f("intent.period_s", it.period_s, 1.0, 2.0)?;
        f("intent.min_hold_s", it.min_hold_s, 0.5, 2.0)?;
        f("intent.max_hold_s", it.max_hold_s, 1.0, 5.0)?;
        o(
            "intent.min_hold_s",
            "intent.max_hold_s",
            it.min_hold_s,
            it.max_hold_s,
        )?;
        f("intent.commit_margin", it.commit_margin, 0.0, 0.1)?;
        f("intent.weak_zone_gain", it.weak_zone_gain, 0.0, 2.0)?;
        f("intent.ball_gain", it.ball_gain, 0.0, 10.0)?;
        f("intent.style_weight", it.style_weight, 0.0, 1.0)?;
        f("intent.score_gain", it.score_gain, 0.0, 2.0)?;
        f("intent.chase_gain", it.chase_gain, 0.0, 2.0)?;
        f("intent.minute_late", it.minute_late, 0.0, 120.0)?;
        f("intent.late_hold_gain", it.late_hold_gain, 0.0, 1.0)?;
        f("intent.distance_ref_m", it.distance_ref_m, 1.0, 60.0)?;
        f("intent.progress_gain", it.progress_gain, 0.0, 0.2)?;
        f("intent.switch_gain", it.switch_gain, 0.0, 0.2)?;
        f("intent.recycle_gain", it.recycle_gain, 0.0, 0.2)?;
        f("intent.fast_break_gain", it.fast_break_gain, 0.0, 0.2)?;
        f("intent.overload_gain", it.overload_gain, 0.0, 0.2)?;
        let la = &c.lookahead;
        f("lookahead.gamma_min", la.gamma_min, 0.0, 1.0)?;
        f("lookahead.gamma_max", la.gamma_max, 0.0, 1.0)?;
        o("gamma_min", "gamma_max", la.gamma_min, la.gamma_max)?;
        f("lookahead.min_quality", la.min_quality, 0.0, 1.0)?;
        f("lookahead.horizon_s", la.horizon_s, 0.0, 2.0)?;
        f("lookahead.lane_ref_m", la.lane_ref_m, 0.5, 10.0)?;
        f("combo.window_s", c.combo.window_s, 0.2, 5.0)?;
        f("combo.min_gain_m", c.combo.min_gain_m, 0.0, 30.0)?;
        let rn = &c.runs;
        check_range(FILE, "runs.max_active", rn.max_active as f64, 1.0, 3.0)?;
        check_range(
            FILE,
            "runs.max_new_per_decision",
            rn.max_new_per_decision as f64,
            1.0,
            3.0,
        )?;
        f("runs.min_interval_s", rn.min_interval_s, 0.5, 60.0)?;
        f("runs.min_score", rn.min_score, 0.0, 10.0)?;
        f("runs.behind_depth_m", rn.behind_depth_m, 0.0, 40.0)?;
        f("runs.behind_overshoot_m", rn.behind_overshoot_m, 0.0, 40.0)?;
        f("runs.onside_margin_m", rn.onside_margin_m, 0.0, 5.0)?;
        f("runs.behind_depth_gain", rn.behind_depth_gain, 0.0, 5.0)?;
        f("runs.overlap_ahead_m", rn.overlap_ahead_m, 0.0, 40.0)?;
        f("runs.overlap_width_m", rn.overlap_width_m, 0.0, 20.0)?;
        f("runs.overlap_wide_frac", rn.overlap_wide_frac, 0.0, 0.5)?;
        f("runs.check_back_m", rn.check_back_m, 0.0, 30.0)?;
        f("runs.check_pressure_m", rn.check_pressure_m, 0.5, 20.0)?;
        f(
            "runs.check_lane_closed_m",
            rn.check_lane_closed_m,
            0.0,
            20.0,
        )?;
        f("runs.speed_ref_ms", rn.speed_ref_ms, 1.0, 12.0)?;
        f("runs.speed_gain", rn.speed_gain, 0.0, 2.0)?;
        f("runs.work_rate_gain", rn.work_rate_gain, 0.0, 2.0)?;
        f("runs.intent_gain", rn.intent_gain, 0.0, 1.0)?;
        f("runs.duration_behind_s", rn.duration_behind_s, 0.5, 15.0)?;
        f("runs.duration_overlap_s", rn.duration_overlap_s, 0.5, 15.0)?;
        f("runs.duration_check_s", rn.duration_check_s, 0.5, 15.0)?;
        f("runs.reach_m", rn.reach_m, 0.2, 5.0)?;
        f("runs.recent_receive_s", rn.recent_receive_s, 0.0, 5.0)?;
        f("runs.touchline_margin_m", rn.touchline_margin_m, 0.0, 10.0)?;
        for (name, s) in [
            ("behind_style", &rn.behind_style),
            ("overlap_style", &rn.overlap_style),
            ("check_style", &rn.check_style),
        ] {
            f(&format!("runs.{name}.base"), s.base, 0.0, 5.0)?;
            f(&format!("runs.{name}.directness"), s.directness, -2.0, 2.0)?;
            f(&format!("runs.{name}.tempo"), s.tempo, -2.0, 2.0)?;
        }
        let ct = &c.control;
        f("control.reach_m", ct.reach_m, 0.3, 3.0)?;
        f("control.reach_height_m", ct.reach_height_m, 0.3, 3.0)?;
        f("control.base", ct.base, -5.0, 10.0)?;
        f("control.skill_gain", ct.skill_gain, 0.0, 20.0)?;
        f("control.speed_cost", ct.speed_cost, 0.0, 3.0)?;
        f("control.pressure_cost", ct.pressure_cost, 0.0, 10.0)?;
        f("control.intercept_bonus", ct.intercept_bonus, -5.0, 5.0)?;
        f("control.lockout_s", ct.lockout_s, 0.0, 3.0)?;
        f("control.deflect_speed_ms", ct.deflect_speed_ms, 0.0, 15.0)?;
        f("control.carry_offset_m", ct.carry_offset_m, 0.2, 2.0)?;
        let d = &c.duel;
        f("duel.range_m", d.range_m, 0.3, 3.0)?;
        f("duel.attempt_rate_hz", d.attempt_rate_hz, 0.0, 10.0)?;
        f("duel.aggression_gain", d.aggression_gain, 0.0, 3.0)?;
        f("duel.skill_gain", d.skill_gain, 0.0, 20.0)?;
        f("duel.speed_gain", d.speed_gain, 0.0, 2.0)?;
        f(
            "duel.win_possession_share",
            d.win_possession_share,
            0.0,
            1.0,
        )?;
        f("duel.stumble_s", d.stumble_s, 0.0, 5.0)?;
        f("duel.cooldown_s", d.cooldown_s, 0.0, 10.0)?;
        f("duel.push_ms", d.push_ms, 0.0, 15.0)?;
        let sh = &c.shot;
        f("shot.max_distance_m", sh.max_distance_m, 5.0, 60.0)?;
        f("shot.xg.a", sh.xg.a, -20.0, 30.0)?;
        f("shot.xg.b_ln_dist", sh.xg.b_ln_dist, 0.0, 10.0)?;
        f("shot.xg.c_angle", sh.xg.c_angle, 0.0, 10.0)?;
        f("shot.xg.pressure", sh.xg.pressure, 0.0, 10.0)?;
        f("shot.xg.skill_gain", sh.xg.skill_gain, 0.0, 10.0)?;
        f("shot.xg.min_dist_m", sh.xg.min_dist_m, 1.0, 20.0)?;
        f("shot.goal_value", sh.goal_value, 0.1, 10.0)?;
        f("shot.miss_cost", sh.miss_cost, 0.0, 0.1)?;
        f("shot.aim_inset_m", sh.aim_inset_m, 0.0, 3.0)?;
        f("shot.aim_height_m", sh.aim_height_m, 0.1, 2.4)?;
        f("shot.far_corner_share", sh.far_corner_share, 0.0, 1.0)?;
        f("shot.speed_min_ms", sh.speed_min_ms, 10.0, 40.0)?;
        f("shot.speed_max_ms", sh.speed_max_ms, 10.0, 45.0)?;
        o(
            "speed_min_ms",
            "speed_max_ms",
            sh.speed_min_ms,
            sh.speed_max_ms,
        )?;
        f(
            "shot.angle_sigma_best_deg",
            sh.angle_sigma_best_deg,
            0.0,
            20.0,
        )?;
        f(
            "shot.angle_sigma_worst_deg",
            sh.angle_sigma_worst_deg,
            0.0,
            30.0,
        )?;
        o(
            "angle_sigma_best_deg",
            "angle_sigma_worst_deg",
            sh.angle_sigma_best_deg,
            sh.angle_sigma_worst_deg,
        )?;
        f("shot.pressure_gain", sh.pressure_gain, 0.0, 5.0)?;
        f("shot.long_shot_gain", sh.long_shot_gain, -0.1, 0.1)?;
        let sv = &sh.save;
        f("shot.save.reach_m", sv.reach_m, 0.5, 4.0)?;
        f(
            "shot.save.parry_behind_share",
            sv.parry_behind_share,
            0.0,
            1.0,
        )?;
        f("shot.save.reach_height_m", sv.reach_height_m, 0.5, 4.0)?;
        f("shot.save.base", sv.base, -10.0, 10.0)?;
        f("shot.save.gain", sv.gain, 0.0, 20.0)?;
        f("shot.save.speed_cost", sv.speed_cost, 0.0, 2.0)?;
        f("shot.save.catch_share", sv.catch_share, 0.0, 1.0)?;
        f("shot.save.parry_speed_ms", sv.parry_speed_ms, 0.0, 20.0)?;
        f("shot.save.lockout_s", sv.lockout_s, 0.0, 5.0)?;
        f("restart.dead_s", c.restart.dead_s, 0.0, 30.0)?;
        f("restart.goal_dead_s", c.restart.goal_dead_s, 0.0, 30.0)?;
        f("restart.arrive_m", c.restart.arrive_m, 0.1, 10.0)?;
        Ok(c)
    }
}
