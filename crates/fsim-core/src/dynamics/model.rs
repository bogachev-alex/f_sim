//! Чистые формулы динамики (`docs/06-match-rules.md` §5, `REQ-M6-001`): расход и
//! восстановление усталости, модификаторы навыков, амплитуды уверенности и морали, форма дня.

use crate::config::DynamicsConfig;
use crate::rng::Rng;

/// Дополнительные атрибуты, которые читает динамика. Значения после кривых, 0–1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DynAttrs {
    pub stamina: f32,
    pub natural_fitness: f32,
    pub recovery: f32,
    pub consistency: f32,
    pub big_matches: f32,
    pub pressure_handling: f32,
    pub leadership: f32,
}

#[inline]
pub fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// Температурный множитель скорости усталости: выше опорной температуры — быстрее.
#[inline]
pub fn temperature_factor(temperature_c: f32, cfg: &DynamicsConfig) -> f32 {
    (1.0 + cfg.temperature_gain * (temperature_c - cfg.temperature_ref_c)).clamp(0.5, 2.0)
}

/// Расход усталости за секунду при относительной скорости `speed / max_speed`.
#[inline]
pub fn drain_per_s(
    speed: f32,
    max_speed: f32,
    attrs: &DynAttrs,
    temperature_c: f32,
    cfg: &DynamicsConfig,
) -> f32 {
    let t = &cfg.fatigue;
    let rel = if max_speed > 0.0 {
        (speed / max_speed).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let sprint = if rel > t.sprint_frac { t.k_sprint } else { 0.0 };
    let load = t.base_per_s + t.k_speed * rel * rel + sprint;
    let scale =
        (1.0 - t.stamina_gain * attrs.stamina - t.fitness_gain * attrs.natural_fitness).max(0.05);
    load * scale * temperature_factor(temperature_c, cfg)
}

/// Восстановление усталости за секунду паузы.
#[inline]
pub fn recovery_per_s(attrs: &DynAttrs, cfg: &DynamicsConfig) -> f32 {
    let t = &cfg.fatigue;
    t.recovery_per_s * (1.0 - t.recovery_gain * attrs.recovery).max(0.05)
}

/// Физический модификатор: `1 − max_drop · fatigue^shape`.
#[inline]
pub fn phys_mult(fatigue: f32, cfg: &DynamicsConfig) -> f32 {
    1.0 - cfg.fatigue.max_drop * libm::powf(clamp01(fatigue), cfg.fatigue.shape)
}

/// Модификатор технических навыков от усталости.
#[inline]
pub fn tech_mult(fatigue: f32, cfg: &DynamicsConfig) -> f32 {
    1.0 - cfg.fatigue.tech_drop * libm::powf(clamp01(fatigue), cfg.fatigue.shape)
}

/// Модификатор концентрации от усталости.
#[inline]
pub fn concentration_mult(fatigue: f32, cfg: &DynamicsConfig) -> f32 {
    1.0 - cfg.fatigue.concentration_drop * libm::powf(clamp01(fatigue), cfg.fatigue.shape)
}

/// Модификатор навыков от уверенности: `1 + conf_gain·(confidence − 0.5)`.
#[inline]
pub fn conf_mult(confidence: f32, cfg: &DynamicsConfig) -> f32 {
    1.0 + cfg.confidence.conf_gain * (clamp01(confidence) - 0.5)
}

/// Амплитуда колебаний уверенности: низкий `pressure_handling` даёт больший размах.
#[inline]
pub fn confidence_swing(pressure_handling: f32, cfg: &DynamicsConfig) -> f32 {
    1.0 + cfg.confidence.pressure_swing * (0.5 - clamp01(pressure_handling)) * 2.0
}

/// Падение морали после пропущенного гола с учётом лидерства команды.
#[inline]
pub fn morale_conceded(leadership: f32, cfg: &DynamicsConfig) -> f32 {
    cfg.morale.conceded_loss * (1.0 - cfg.morale.k_lead * clamp01(leadership))
}

/// Разброс формы дня: `consistency` его уменьшает.
#[inline]
pub fn form_sd(consistency: f32, cfg: &DynamicsConfig) -> f32 {
    cfg.form.sd_base * (1.0 - cfg.form.consistency_gain * clamp01(consistency))
}

/// Сдвиг среднего формы дня от ставок матча и `big_matches`.
#[inline]
pub fn form_shift(big_matches: f32, stakes: f32, cfg: &DynamicsConfig) -> f32 {
    cfg.form.stakes_gain * clamp01(big_matches) * clamp01(stakes)
}

/// Один отсчёт формы дня: N(1 + shift, sd), обрезанный по [min, max].
pub fn sample_form(rng: &mut Rng, attrs: &DynAttrs, stakes: f32, cfg: &DynamicsConfig) -> f32 {
    let sd = form_sd(attrs.consistency, cfg);
    let mean = 1.0 + form_shift(attrs.big_matches, stakes, cfg);
    (mean + sd * rng.next_normal()).clamp(cfg.form.min, cfg.form.max)
}

/// Лидерство команды: среднее трёх наибольших значений.
pub fn top_leadership(attrs: &[DynAttrs]) -> f32 {
    let mut top = [0.0f32; 3];
    for a in attrs {
        if a.leadership > top[2] {
            top[2] = a.leadership;
            top.sort_unstable_by(|x, y| y.partial_cmp(x).unwrap());
        }
    }
    top.iter().sum::<f32>() / 3.0
}
