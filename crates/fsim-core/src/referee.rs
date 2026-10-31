//! Судья (`REQ-M6-005`): фол как исход единоборства, вызов фола с преимуществом, карточки
//! и удаление. Чистые формулы — здесь, состояние матча — в `live_match`.

use crate::config::RefereeConfig;
use glam::Vec2;

/// Ниже этой скорости направление владельца берётся по взгляду, а не по движению, м/с.
const FACING_SPEED_MS: f32 = 0.5;

/// Вклад единоборства в вероятность фола и тяжесть нарушения. Значения 0–1, кроме `lost`.
#[derive(Clone, Copy, Debug, Default)]
pub struct FoulTerms {
    pub aggression: f32,
    pub temperament: f32,
    pub from_behind: f32,
    pub fatigue: f32,
    /// Отбор проигран: защитник не успел к мячу.
    pub lost: f32,
    pub tackle: f32,
}

/// Вид карточки.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum CardKind {
    Yellow,
    /// Вторая жёлтая в матче — удаление.
    SecondYellow,
    /// Прямая красная за особо грубое нарушение.
    RedDirect,
}

impl CardKind {
    pub fn is_red(self) -> bool {
        !matches!(self, CardKind::Yellow)
    }
}

/// Карточка: тик, команда и слот игрока.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardEvent {
    pub tick: u32,
    pub team: u8,
    pub slot: u8,
    pub kind: CardKind,
}

/// Фол: тик, команда-нарушитель, слот, точка, зафиксирован ли судьёй и карточка.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoulEvent {
    pub tick: u32,
    pub team: u8,
    pub slot: u8,
    pub spot: Vec2,
    pub called: bool,
    pub card: Option<CardKind>,
}

#[inline]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + libm::expf(-x))
}

/// Защитник подходит к владельцу сзади: угол между «владелец → защитник» и направлением
/// владельца больше `180 − behind_cone_deg/2`. Возвращает 1 или 0.
pub fn from_behind(
    carrier_vel: Vec2,
    carrier_facing: f32,
    carrier_pos: Vec2,
    defender_pos: Vec2,
    cone_deg: f32,
) -> f32 {
    let heading = if carrier_vel.length() >= FACING_SPEED_MS {
        carrier_vel.normalize()
    } else {
        Vec2::new(libm::cosf(carrier_facing), libm::sinf(carrier_facing))
    };
    let to_def = (defender_pos - carrier_pos).normalize_or_zero();
    let limit = -libm::cosf(cone_deg.to_radians() * 0.5);
    if to_def.dot(heading) < limit {
        1.0
    } else {
        0.0
    }
}

/// Вероятность фола в единоборстве.
pub fn foul_probability(cfg: &RefereeConfig, t: &FoulTerms) -> f32 {
    let f = &cfg.foul;
    sigmoid(
        f.base
            + f.aggression_gain * t.aggression
            + f.temperament_gain * (t.temperament - 0.5)
            + f.behind_gain * t.from_behind
            + f.fatigue_gain * t.fatigue
            + f.lost_gain * t.lost
            - f.skill_gain * t.tackle,
    )
}

/// Тяжесть нарушения: те же вклады, что у фола, но в шкале карточек.
pub fn card_severity(cfg: &RefereeConfig, t: &FoulTerms) -> f32 {
    let c = &cfg.card;
    c.base
        + c.aggression_gain * t.aggression
        + c.temperament_gain * (t.temperament - 0.5)
        + c.behind_gain * t.from_behind
        + c.fatigue_gain * t.fatigue
        + c.lost_gain * t.lost
        - c.skill_gain * t.tackle
}

/// Карточка по тяжести и строгости. Вратаря не удаляют (может получить жёлтую); вторая
/// жёлтая всегда красная. Выше строгость — ниже пороги.
pub fn classify_card(
    cfg: &RefereeConfig,
    severity: f32,
    strictness: f32,
    already_yellow: bool,
    is_keeper: bool,
) -> Option<CardKind> {
    let shift = cfg.card.strictness_shift * (0.5 - strictness);
    let yellow = cfg.card.yellow_threshold + shift;
    let red = cfg.card.red_threshold + shift;
    if severity >= red && !is_keeper {
        return Some(CardKind::RedDirect);
    }
    if severity >= yellow {
        if already_yellow && !is_keeper {
            return Some(CardKind::SecondYellow);
        }
        return Some(CardKind::Yellow);
    }
    None
}

/// Вероятность, что фол будет зафиксирован. Домашний сдвиг помогает хозяевам: фолы гостей
/// фиксируются охотнее.
pub fn call_probability(
    cfg: &RefereeConfig,
    strictness: f32,
    home_bias: f32,
    home: Option<u8>,
    offender_team: usize,
) -> f32 {
    let k = &cfg.call;
    let shift = 2.0 * home_bias - 1.0;
    let away = match home {
        Some(h) => (offender_team as u8 != h) as u8 as f32,
        None => 0.0,
    };
    (k.base + k.strictness_gain * (strictness - 0.5) + k.home_bias_gain * shift * away)
        .clamp(k.min, k.max)
}

/// Судья даёт преимущество, если склонность выше нижней границы.
pub fn advantage_allowed(cfg: &RefereeConfig, tendency: f32) -> bool {
    tendency > cfg.advantage.min_tendency
}
