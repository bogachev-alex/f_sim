//! Контекст матча (`docs/01-data-model.md` §7, `REQ-M6-003`): погода, поле, домашний матч,
//! ставки и профиль судьи. Нейтральное значение не меняет ни одного тика; коэффициенты
//! влияния лежат в `config/context.json`.

use crate::config::ContextConfig;
use glam::Vec2;

/// Температура нейтрального контекста, °C (совпадает с прежним `dynamics.default_temperature_c`).
pub const NEUTRAL_TEMPERATURE_C: f32 = 15.0;
/// Ставки нейтрального контекста (совпадает с прежним `dynamics.default_stakes`).
pub const NEUTRAL_STAKES: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefereeProfile {
    pub strictness: f32,
    pub advantage_tendency: f32,
    pub home_bias: f32,
}

impl Default for RefereeProfile {
    fn default() -> Self {
        RefereeProfile {
            strictness: 0.5,
            advantage_tendency: 0.5,
            home_bias: 0.5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchContext {
    pub rain: f32,
    pub wind_x_ms: f32,
    pub wind_y_ms: f32,
    pub temperature_c: f32,
    pub pitch_quality: f32,
    /// Индекс домашней команды (0 или 1).
    pub home: Option<u8>,
    pub crowd_fill: f32,
    pub stakes: f32,
    pub referee: RefereeProfile,
}

impl Default for MatchContext {
    fn default() -> Self {
        MatchContext {
            rain: 0.0,
            wind_x_ms: 0.0,
            wind_y_ms: 0.0,
            temperature_c: NEUTRAL_TEMPERATURE_C,
            pitch_quality: 0.5,
            home: None,
            crowd_fill: 0.0,
            stakes: NEUTRAL_STAKES,
            referee: RefereeProfile::default(),
        }
    }
}

impl MatchContext {
    pub fn wind(&self) -> Vec2 {
        Vec2::new(self.wind_x_ms, self.wind_y_ms)
    }

    /// Множитель `control`, `long_pass` и `cross` от дождя; при дожде 0 равен 1.
    pub fn rain_skill_scale(&self, cfg: &ContextConfig) -> f32 {
        (1.0 - cfg.rain_skill_gain * self.rain).clamp(0.0, 1.0)
    }

    /// Штраф к вероятности приёма от качества поля; при нейтральном качестве равен 0.
    pub fn reception_penalty(&self, cfg: &ContextConfig) -> f32 {
        let norm = (self.pitch_quality / cfg.pitch_quality_ref).clamp(0.0, 1.0);
        cfg.pitch_noise_gain * (1.0 - norm)
    }

    /// Домашний сдвиг `(мораль, уверенность)` для команды `team`; у гостей нули.
    pub fn home_shift(&self, team: usize, cfg: &ContextConfig) -> (f32, f32) {
        if self.home != Some(team as u8) {
            return (0.0, 0.0);
        }
        let c = self.crowd_fill;
        (cfg.home_morale_gain * c, cfg.home_confidence_gain * c)
    }

    /// Добавка к размаху уверенности от ставок: `stakes_swing_gain·(stakes − ref)`.
    pub fn stakes_delta(&self, cfg: &ContextConfig) -> f32 {
        cfg.stakes_swing_gain * (self.stakes - cfg.stakes_ref)
    }
}
