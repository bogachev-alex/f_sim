//! Судья (`REQ-M6-005`): фол, вызов, преимущество и карточки. Все вероятности —
//! логистики от навыков, усталости и профиля судьи; контекст матча даёт строгость,
//! склонность к преимуществу и домашний сдвиг.

use super::{check_order, check_range, parse, ConfigError};
use serde::Deserialize;

const FILE: &str = "referee.json";

/// Фол как исход единоборства: вклад агрессии, темперамента, отбора сзади, усталости,
/// проигранного отбора и навыка отбирающего.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FoulConfig {
    pub base: f32,
    pub aggression_gain: f32,
    pub temperament_gain: f32,
    pub behind_gain: f32,
    pub fatigue_gain: f32,
    pub lost_gain: f32,
    pub skill_gain: f32,
}

/// Вероятность, что судья зафиксирует фол: база, строгость и домашний сдвиг против гостей.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallConfig {
    pub base: f32,
    pub strictness_gain: f32,
    pub home_bias_gain: f32,
    pub min: f32,
    pub max: f32,
}

/// Преимущество: окно ожидания и нижняя граница склонности судьи.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdvantageConfig {
    pub duration_s: f32,
    pub min_tendency: f32,
}

/// Тяжесть нарушения и пороги карточек; жёлтая — по строгости, прямая красная редко.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardConfig {
    pub base: f32,
    pub aggression_gain: f32,
    pub temperament_gain: f32,
    pub behind_gain: f32,
    pub fatigue_gain: f32,
    pub lost_gain: f32,
    pub skill_gain: f32,
    pub yellow_threshold: f32,
    pub red_threshold: f32,
    /// Сдвиг порогов вниз при строгости 1 (и вверх при 0).
    pub strictness_shift: f32,
    /// Падение морали команды и уверенности игрока после карточки.
    pub morale_loss: f32,
    pub confidence_loss: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefereeConfig {
    /// Полуугол конуса «отбор сзади» относительно направления движения владельца, °.
    pub behind_cone_deg: f32,
    /// Пауза перед розыгрышем штрафного, с.
    pub restart_dead_s: f32,
    pub foul: FoulConfig,
    pub call: CallConfig,
    pub advantage: AdvantageConfig,
    pub card: CardConfig,
}

impl RefereeConfig {
    pub fn from_json(json: &str) -> Result<Self, ConfigError> {
        let c: RefereeConfig = parse(FILE, json)?;
        check_range(
            FILE,
            "behind_cone_deg",
            c.behind_cone_deg as f64,
            0.0,
            180.0,
        )?;
        let f = &c.foul;
        check_range(FILE, "foul.base", f.base as f64, -20.0, 20.0)?;
        for (name, v) in [
            ("foul.aggression_gain", f.aggression_gain),
            ("foul.temperament_gain", f.temperament_gain),
            ("foul.behind_gain", f.behind_gain),
            ("foul.fatigue_gain", f.fatigue_gain),
            ("foul.lost_gain", f.lost_gain),
            ("foul.skill_gain", f.skill_gain),
        ] {
            check_range(FILE, name, v as f64, -20.0, 20.0)?;
        }
        let k = &c.call;
        check_range(FILE, "call.base", k.base as f64, -20.0, 20.0)?;
        check_range(
            FILE,
            "call.strictness_gain",
            k.strictness_gain as f64,
            -10.0,
            10.0,
        )?;
        check_range(
            FILE,
            "call.home_bias_gain",
            k.home_bias_gain as f64,
            -10.0,
            10.0,
        )?;
        check_range(FILE, "call.min", k.min as f64, 0.0, 1.0)?;
        check_range(FILE, "call.max", k.max as f64, 0.0, 1.0)?;
        check_order(FILE, "call.min", "call.max", k.min as f64, k.max as f64)?;
        let a = &c.advantage;
        check_range(FILE, "advantage.duration_s", a.duration_s as f64, 0.0, 10.0)?;
        check_range(
            FILE,
            "advantage.min_tendency",
            a.min_tendency as f64,
            0.0,
            1.0,
        )?;
        let cd = &c.card;
        check_range(FILE, "card.base", cd.base as f64, -20.0, 20.0)?;
        for (name, v) in [
            ("card.aggression_gain", cd.aggression_gain),
            ("card.temperament_gain", cd.temperament_gain),
            ("card.behind_gain", cd.behind_gain),
            ("card.fatigue_gain", cd.fatigue_gain),
            ("card.lost_gain", cd.lost_gain),
            ("card.skill_gain", cd.skill_gain),
        ] {
            check_range(FILE, name, v as f64, -20.0, 20.0)?;
        }
        check_range(
            FILE,
            "card.yellow_threshold",
            cd.yellow_threshold as f64,
            -10.0,
            10.0,
        )?;
        check_range(
            FILE,
            "card.red_threshold",
            cd.red_threshold as f64,
            -10.0,
            10.0,
        )?;
        check_order(
            FILE,
            "card.yellow_threshold",
            "card.red_threshold",
            cd.yellow_threshold as f64,
            cd.red_threshold as f64,
        )?;
        check_range(
            FILE,
            "card.strictness_shift",
            cd.strictness_shift as f64,
            0.0,
            5.0,
        )?;
        check_range(FILE, "card.morale_loss", cd.morale_loss as f64, 0.0, 1.0)?;
        check_range(
            FILE,
            "card.confidence_loss",
            cd.confidence_loss as f64,
            0.0,
            1.0,
        )?;
        Ok(c)
    }
}
