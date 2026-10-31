//! Контекст матча (`docs/01-data-model.md` §7, `REQ-M6-003`): значения по умолчанию и
//! коэффициенты влияния. Все числа здесь.

use super::{check_range, parse, ConfigError};
use crate::context::MatchContext;
use serde::Deserialize;

const FILE: &str = "context.json";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContextConfig {
    /// Нейтральный контекст по умолчанию: не меняет матч.
    pub default: MatchContext,
    /// Доля падения `control`, `long_pass`, `cross` при дожде 1.
    pub rain_skill_gain: f32,
    /// Штраф приёма при качестве поля ниже опорного.
    pub pitch_noise_gain: f32,
    /// Качество поля, при котором приём нейтрален.
    pub pitch_quality_ref: f32,
    /// Сдвиг морали домашней команды при полном стадионе.
    pub home_morale_gain: f32,
    /// Сдвиг уверенности домашней команды при полном стадионе.
    pub home_confidence_gain: f32,
    /// Добавка к размаху уверенности на единицу ставок выше опорных.
    pub stakes_swing_gain: f32,
    /// Опорные ставки, при которых размах уверенности нейтрален.
    pub stakes_ref: f32,
}

impl ContextConfig {
    pub fn from_json(json: &str) -> Result<Self, ConfigError> {
        let c: ContextConfig = parse(FILE, json)?;
        c.validate()?;
        Ok(c)
    }

    fn validate(&self) -> Result<(), ConfigError> {
        let f = |name: &str, v: f32, lo: f64, hi: f64| check_range(FILE, name, v as f64, lo, hi);
        f("rain_skill_gain", self.rain_skill_gain, 0.0, 0.6)?;
        f("pitch_noise_gain", self.pitch_noise_gain, 0.0, 0.6)?;
        f("pitch_quality_ref", self.pitch_quality_ref, 0.05, 1.0)?;
        f("home_morale_gain", self.home_morale_gain, 0.0, 0.3)?;
        f("home_confidence_gain", self.home_confidence_gain, 0.0, 0.3)?;
        f("stakes_swing_gain", self.stakes_swing_gain, 0.0, 1.0)?;
        f("stakes_ref", self.stakes_ref, 0.0, 1.0)?;
        let d = &self.default;
        f("default.rain", d.rain, 0.0, 1.0)?;
        f("default.wind_x_ms", d.wind_x_ms, -30.0, 30.0)?;
        f("default.wind_y_ms", d.wind_y_ms, -30.0, 30.0)?;
        f("default.temperature_c", d.temperature_c, -30.0, 50.0)?;
        f("default.pitch_quality", d.pitch_quality, 0.0, 1.0)?;
        f("default.crowd_fill", d.crowd_fill, 0.0, 1.0)?;
        f("default.stakes", d.stakes, 0.0, 1.0)?;
        if d.home.is_some_and(|h| h > 1) {
            return Err(ConfigError::Range {
                file: FILE.into(),
                field: "default.home".into(),
                value: d.home.unwrap_or(0) as f64,
                min: 0.0,
                max: 1.0,
            });
        }
        let r = &d.referee;
        f("default.referee.strictness", r.strictness, 0.0, 1.0)?;
        f(
            "default.referee.advantage_tendency",
            r.advantage_tendency,
            0.0,
            1.0,
        )?;
        f("default.referee.home_bias", r.home_bias, 0.0, 1.0)?;
        Ok(())
    }
}
