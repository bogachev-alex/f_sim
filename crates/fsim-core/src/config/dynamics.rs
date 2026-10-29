//! Динамика игрока внутри матча (`docs/06-match-rules.md` §5, `REQ-M6-001`):
//! усталость, уверенность, мораль и форма дня. Все коэффициенты здесь.

use super::{check_order, check_range, parse, ConfigError};
use serde::Deserialize;

const FILE: &str = "dynamics.json";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fatigue {
    /// Базовый расход усталости за секунду, 0..1.
    pub base_per_s: f32,
    /// Добавка за квадрат относительной скорости.
    pub k_speed: f32,
    /// Добавка за спринт выше `sprint_frac` от максимума.
    pub k_sprint: f32,
    pub sprint_frac: f32,
    /// Снижение расхода от `stamina` и `natural_fitness`.
    pub stamina_gain: f32,
    pub fitness_gain: f32,
    /// Восстановление в паузах за секунду и его рост от `recovery`.
    pub recovery_per_s: f32,
    pub recovery_gain: f32,
    /// Максимальная потеря физических качеств к усталости 1 и форма кривой.
    pub max_drop: f32,
    pub shape: f32,
    /// Потеря технических навыков и концентрации к усталости 1.
    pub tech_drop: f32,
    pub concentration_drop: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Confidence {
    pub start: f32,
    /// Наклон модификатора навыков: `1 + conf_gain·(confidence − 0.5)`.
    pub conf_gain: f32,
    pub pass_ok_gain: f32,
    pub pass_lost_loss: f32,
    pub tackle_won_gain: f32,
    pub tackle_lost_loss: f32,
    pub shot_on_target_gain: f32,
    pub goal_gain: f32,
    pub conceded_loss: f32,
    /// Пропущенный гол вратарём штрафует его сильнее.
    pub keeper_conceded_loss: f32,
    pub bad_touch_loss: f32,
    /// Скорость возврата к 0.5, 1/с.
    pub decay_per_s: f32,
    /// Разброс амплитуды от `pressure_handling`: 0 — нет, 1 — вдвое.
    pub pressure_swing: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Morale {
    pub start: f32,
    pub goal_gain: f32,
    pub conceded_loss: f32,
    /// Сглаживание падения лидерством: `drop · (1 − k_lead·leadership)`.
    pub k_lead: f32,
    pub decay_per_s: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Form {
    /// Разброс формы при `consistency = 0`.
    pub sd_base: f32,
    /// Доля снижения разброса от `consistency`.
    pub consistency_gain: f32,
    /// Сдвиг формы от `big_matches · stakes`.
    pub stakes_gain: f32,
    pub min: f32,
    pub max: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DynamicsConfig {
    /// Температура воздуха по умолчанию, °C: до M6-003 контекст матча не задан.
    pub default_temperature_c: f32,
    pub temperature_ref_c: f32,
    /// Рост скорости усталости на градус выше опорной температуры.
    pub temperature_gain: f32,
    /// Ставки матча 0..1 по умолчанию: до M6-003 контекст матча не задан.
    pub default_stakes: f32,
    pub fatigue: Fatigue,
    pub confidence: Confidence,
    pub morale: Morale,
    pub form: Form,
}

impl DynamicsConfig {
    pub fn from_json(json: &str) -> Result<Self, ConfigError> {
        let c: DynamicsConfig = parse(FILE, json)?;
        c.validate()?;
        Ok(c)
    }

    fn validate(&self) -> Result<(), ConfigError> {
        let f = |name: &str, v: f32, lo: f64, hi: f64| check_range(FILE, name, v as f64, lo, hi);
        let ord =
            |lo: &str, hi: &str, a: f32, b: f32| check_order(FILE, lo, hi, a as f64, b as f64);
        f(
            "default_temperature_c",
            self.default_temperature_c,
            -30.0,
            50.0,
        )?;
        f("temperature_ref_c", self.temperature_ref_c, -30.0, 50.0)?;
        f("temperature_gain", self.temperature_gain, 0.0, 0.2)?;
        f("default_stakes", self.default_stakes, 0.0, 1.0)?;

        let t = &self.fatigue;
        f("fatigue.base_per_s", t.base_per_s, 0.0, 0.01)?;
        f("fatigue.k_speed", t.k_speed, 0.0, 0.01)?;
        f("fatigue.k_sprint", t.k_sprint, 0.0, 0.01)?;
        f("fatigue.sprint_frac", t.sprint_frac, 0.1, 1.0)?;
        f("fatigue.stamina_gain", t.stamina_gain, 0.0, 1.0)?;
        f("fatigue.fitness_gain", t.fitness_gain, 0.0, 1.0)?;
        f("fatigue.recovery_per_s", t.recovery_per_s, 0.0, 0.01)?;
        f("fatigue.recovery_gain", t.recovery_gain, 0.0, 2.0)?;
        f("fatigue.max_drop", t.max_drop, 0.0, 0.6)?;
        f("fatigue.shape", t.shape, 0.5, 4.0)?;
        f("fatigue.tech_drop", t.tech_drop, 0.0, 0.5)?;
        f("fatigue.concentration_drop", t.concentration_drop, 0.0, 0.8)?;

        let c = &self.confidence;
        f("confidence.start", c.start, 0.0, 1.0)?;
        f("confidence.conf_gain", c.conf_gain, 0.0, 0.5)?;
        for (name, v) in [
            ("pass_ok_gain", c.pass_ok_gain),
            ("pass_lost_loss", c.pass_lost_loss),
            ("tackle_won_gain", c.tackle_won_gain),
            ("tackle_lost_loss", c.tackle_lost_loss),
            ("shot_on_target_gain", c.shot_on_target_gain),
            ("goal_gain", c.goal_gain),
            ("conceded_loss", c.conceded_loss),
            ("keeper_conceded_loss", c.keeper_conceded_loss),
            ("bad_touch_loss", c.bad_touch_loss),
        ] {
            f(&format!("confidence.{name}"), v, 0.0, 0.3)?;
        }
        f("confidence.decay_per_s", c.decay_per_s, 0.0, 0.01)?;
        f("confidence.pressure_swing", c.pressure_swing, 0.0, 1.0)?;

        let m = &self.morale;
        f("morale.start", m.start, 0.0, 1.0)?;
        f("morale.goal_gain", m.goal_gain, 0.0, 0.3)?;
        f("morale.conceded_loss", m.conceded_loss, 0.0, 0.3)?;
        f("morale.k_lead", m.k_lead, 0.0, 1.0)?;
        f("morale.decay_per_s", m.decay_per_s, 0.0, 0.01)?;

        let g = &self.form;
        f("form.sd_base", g.sd_base, 0.0, 0.3)?;
        f("form.consistency_gain", g.consistency_gain, 0.0, 1.0)?;
        f("form.stakes_gain", g.stakes_gain, 0.0, 0.3)?;
        f("form.min", g.min, 0.5, 1.0)?;
        f("form.max", g.max, 1.0, 1.5)?;
        ord("form.min", "form.max", g.min, g.max)?;
        Ok(())
    }
}
