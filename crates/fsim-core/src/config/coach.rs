//! ИИ тренера по ходу матча (`REQ-M6-008`, `docs/06-match-rules.md` §4): замены,
//! сдвиг стиля по счёту и анализ метрик в перерыве. Все числа здесь.

use super::{check_order, check_range, parse, ConfigError};
use serde::Deserialize;

const FILE: &str = "coach.json";

/// Предельные сдвиги параметров стиля относительно базового стиля матча.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoachShift {
    pub directness: f32,
    pub width_in: f32,
    pub press_intensity: f32,
    pub block_height: f32,
    pub line_height: f32,
    pub tempo: f32,
    pub compactness: f32,
}

/// Анализ метрик в перерыве: пороги и шаги сдвига.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HalftimeConfig {
    /// Доля ударов соперника с одного фланга, выше которой блок сжимается.
    pub flank_share_threshold: f32,
    pub compactness_step: f32,
    /// Минимум отборов и перехватов на пас соперника, ниже которого прессинг слабеет.
    pub press_yield_threshold: f32,
    pub press_intensity_step: f32,
    /// Доля своих пасов, выше которой владение считается высоким.
    pub possession_threshold: f32,
    /// Ударов на свой пас, ниже которых владение считается бесплодным.
    pub shots_per_pass_threshold: f32,
    pub directness_step: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoachConfig {
    pub max_subs: u8,
    pub max_windows: u8,
    /// Минимальный интервал между заменами, с.
    pub min_gap_s: f32,
    /// Период оценки решений тренера, с.
    pub eval_period_s: f32,
    /// Минута, раньше которой усталость не повод для замены.
    pub fatigue_min_minute: f32,
    pub fatigue_threshold: f32,
    pub yellow_minute: f32,
    /// Порог силы атаки соперника для замены игрока с жёлтой карточкой.
    pub yellow_risk_threshold: f32,
    pub trail_minute: f32,
    pub lead_minute: f32,
    /// Разница счёта для полного сдвига стиля.
    pub score_diff_ref: u8,
    /// Длина линейного разгона сдвига после пороговой минуты.
    pub ramp_minutes: f32,
    pub shift: CoachShift,
    pub halftime: HalftimeConfig,
}

impl CoachConfig {
    pub fn from_json(json: &str) -> Result<Self, ConfigError> {
        let c: CoachConfig = parse(FILE, json)?;
        c.validate()?;
        Ok(c)
    }

    fn validate(&self) -> Result<(), ConfigError> {
        let f = |name: &str, v: f32, lo: f64, hi: f64| check_range(FILE, name, v as f64, lo, hi);
        let ord =
            |lo: &str, hi: &str, a: f32, b: f32| check_order(FILE, lo, hi, a as f64, b as f64);
        check_range(FILE, "max_subs", self.max_subs as f64, 0.0, 12.0)?;
        check_range(FILE, "max_windows", self.max_windows as f64, 1.0, 10.0)?;
        f("min_gap_s", self.min_gap_s, 0.0, 3600.0)?;
        f("eval_period_s", self.eval_period_s, 1.0, 600.0)?;
        f("fatigue_min_minute", self.fatigue_min_minute, 0.0, 90.0)?;
        f("fatigue_threshold", self.fatigue_threshold, 0.0, 1.0)?;
        f("yellow_minute", self.yellow_minute, 0.0, 90.0)?;
        f(
            "yellow_risk_threshold",
            self.yellow_risk_threshold,
            0.0,
            1.0,
        )?;
        f("trail_minute", self.trail_minute, 0.0, 90.0)?;
        f("lead_minute", self.lead_minute, 0.0, 90.0)?;
        ord(
            "trail_minute",
            "lead_minute",
            self.trail_minute,
            self.lead_minute,
        )?;
        check_range(FILE, "score_diff_ref", self.score_diff_ref as f64, 1.0, 4.0)?;
        f("ramp_minutes", self.ramp_minutes, 1.0, 45.0)?;
        let s = &self.shift;
        for (name, v) in [
            ("directness", s.directness),
            ("width_in", s.width_in),
            ("press_intensity", s.press_intensity),
            ("block_height", s.block_height),
            ("line_height", s.line_height),
            ("tempo", s.tempo),
            ("compactness", s.compactness),
        ] {
            f(&format!("shift.{name}"), v, 0.0, 0.5)?;
        }
        let h = &self.halftime;
        f(
            "halftime.flank_share_threshold",
            h.flank_share_threshold,
            0.0,
            1.0,
        )?;
        f("halftime.compactness_step", h.compactness_step, 0.0, 0.3)?;
        f(
            "halftime.press_yield_threshold",
            h.press_yield_threshold,
            0.0,
            1.0,
        )?;
        f(
            "halftime.press_intensity_step",
            h.press_intensity_step,
            0.0,
            0.3,
        )?;
        f(
            "halftime.possession_threshold",
            h.possession_threshold,
            0.0,
            1.0,
        )?;
        f(
            "halftime.shots_per_pass_threshold",
            h.shots_per_pass_threshold,
            0.0,
            1.0,
        )?;
        f("halftime.directness_step", h.directness_step, 0.0, 0.3)?;
        Ok(())
    }
}
