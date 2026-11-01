//! Ввод мяча вратарём (`docs/06-match-rules.md` §1): длинный или короткий по стилю и
//! давлению. Выбор действия затем исполняется через `IntentBonus`.

use crate::config::{KeeperDistribution, Style};

/// Выбранный ввод.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Бросок рукой на короткую дистанцию.
    Throw,
    /// Короткий пас ногой.
    Short,
    /// Длинный удар или вынос.
    Long,
}

/// Доля длинных вводов: стиль (`directness` минус `buildup_short`) и давление.
pub fn long_share(style: &Style, pressure: f32, cfg: &KeeperDistribution) -> f32 {
    (cfg.long_base + cfg.long_direct_gain * style.directness
        - cfg.long_buildup_gain * style.buildup_short
        + cfg.long_pressure_gain * pressure.clamp(0.0, 1.0))
    .clamp(0.0, 1.0)
}

/// Доля бросков рукой среди коротких вводов.
pub fn throw_share(style: &Style, cfg: &KeeperDistribution) -> f32 {
    (cfg.throw_base + cfg.throw_buildup_gain * style.buildup_short).clamp(0.0, 1.0)
}

/// Выбор ввода по двум равномерным числам.
pub fn action(
    style: &Style,
    pressure: f32,
    long_roll: f32,
    short_roll: f32,
    cfg: &KeeperDistribution,
) -> Action {
    if long_roll < long_share(style, pressure, cfg) {
        return Action::Long;
    }
    if short_roll < throw_share(style, cfg) {
        Action::Throw
    } else {
        Action::Short
    }
}

/// Сколько тиков вратарь держит мяч: давление сокращает удержание.
pub fn hold_ticks(pressure: f32, hz: u32, cfg: &KeeperDistribution) -> u32 {
    let t = cfg.hold_max_s
        - (cfg.hold_max_s - cfg.hold_s) * pressure.clamp(0.0, 1.0) * cfg.hold_pressure_gain;
    (t.max(0.0) * hz as f32).ceil() as u32
}

/// Дополнительный множитель сигмы ввода при слабом `gk_distribution`.
pub fn sigma_scale(gk_distribution: f32, cfg: &KeeperDistribution) -> f32 {
    1.0 + cfg.sigma_gain * (1.0 - gk_distribution.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::KeeperConfig;
    use crate::embedded;

    fn cfg() -> KeeperDistribution {
        KeeperConfig::from_json(include_str!("../../../../config/keeper.json"))
            .unwrap()
            .distribution
    }

    #[test]
    fn direct_style_longs_more_than_patient() {
        let c = embedded::config().unwrap();
        let direct = &c.styles["direct_long_ball"];
        let patient = &c.styles["positional"];
        let d = long_share(direct, 0.0, &cfg());
        let p = long_share(patient, 0.0, &cfg());
        assert!(d - p >= 0.15, "direct {d}, patient {p}");
    }

    #[test]
    fn pressure_raises_long_share_and_shortens_hold() {
        let c = embedded::config().unwrap();
        let st = &c.styles["balanced"];
        let cfg = cfg();
        assert!(long_share(st, 1.0, &cfg) > long_share(st, 0.0, &cfg));
        assert!(hold_ticks(1.0, 20, &cfg) < hold_ticks(0.0, 20, &cfg));
    }
}
