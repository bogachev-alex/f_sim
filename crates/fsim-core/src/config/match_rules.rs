//! Структура матча (`REQ-M6-002`): добавленное время по остановкам и перерыв.
//! Длительность тайма — `physics.time.half_minutes`, здесь не дублируется.

use super::{check_order, check_range, parse, ConfigError};
use serde::Deserialize;

const FILE: &str = "match.json";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchConfig {
    /// Доля времени остановок, попадающая в добавленное, 0..1.
    pub stoppage_factor: f32,
    /// Минимум и максимум добавленного времени тайма, мин.
    pub added_min_minutes: u32,
    pub added_max_minutes: u32,
    /// Жёсткий стоп после добавленного, с: тайм кончается даже с живым мячом.
    pub hard_stop_s: f32,
    /// Восстановление в перерыве, с.
    pub halftime_recovery_s: f32,
}

impl MatchConfig {
    pub fn from_json(json: &str) -> Result<Self, ConfigError> {
        let c: MatchConfig = parse(FILE, json)?;
        check_range(FILE, "stoppage_factor", c.stoppage_factor as f64, 0.0, 1.0)?;
        check_range(
            FILE,
            "added_min_minutes",
            c.added_min_minutes as f64,
            0.0,
            15.0,
        )?;
        check_range(
            FILE,
            "added_max_minutes",
            c.added_max_minutes as f64,
            0.0,
            30.0,
        )?;
        check_order(
            FILE,
            "added_min_minutes",
            "added_max_minutes",
            c.added_min_minutes as f64,
            c.added_max_minutes as f64,
        )?;
        check_range(FILE, "hard_stop_s", c.hard_stop_s as f64, 0.0, 120.0)?;
        check_range(
            FILE,
            "halftime_recovery_s",
            c.halftime_recovery_s as f64,
            0.0,
            3600.0,
        )?;
        Ok(c)
    }
}
