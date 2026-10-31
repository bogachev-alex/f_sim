//! Правила матча (`REQ-M6-004`): офсайд. Геометрия линии общая с решением о пасе.

use super::{check_range, parse, ConfigError};
use serde::Deserialize;

const FILE: &str = "rules.json";

/// Офсайд: линия на момент паса, допуск, ошибка судьи и мягкость оценки риска.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OffsideConfig {
    pub enabled: bool,
    /// Запас линии в пользу атакующего, м: в офсайде только `x > линия + margin_m`.
    pub margin_m: f32,
    /// Стандартное отклонение ошибки измерения положения судьёй, м.
    pub error_m: f32,
    /// Мягкость логистики вероятности офсайда для оценки паса, м.
    pub flag_scale_m: f32,
}

impl Default for OffsideConfig {
    fn default() -> Self {
        // Значения совпадают с `config/rules.json`; нужны только при разборе без этого файла.
        OffsideConfig {
            enabled: true,
            margin_m: 0.0,
            error_m: 0.3,
            flag_scale_m: 0.5,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RulesConfig {
    pub offside: OffsideConfig,
}

impl RulesConfig {
    pub fn from_json(json: &str) -> Result<Self, ConfigError> {
        let c: RulesConfig = parse(FILE, json)?;
        let o = &c.offside;
        check_range(FILE, "offside.margin_m", o.margin_m as f64, 0.0, 10.0)?;
        check_range(FILE, "offside.error_m", o.error_m as f64, 0.0, 5.0)?;
        check_range(
            FILE,
            "offside.flag_scale_m",
            o.flag_scale_m as f64,
            0.05,
            10.0,
        )?;
        Ok(c)
    }
}
