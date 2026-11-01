//! Выходы вратаря (`docs/06-match-rules.md` §1): решение по модели прибытия и бросок
//! один-на-один. Чистые функции, случайность приходит снаружи.

use crate::config::KeeperRush;

/// Вход решения о выходе. Времена — модель прибытия, `defender_closer` — свой защитник
/// ближе к точке, чем вратарь.
#[derive(Clone, Copy, Debug)]
pub struct RushInput {
    pub t_gk: f32,
    pub t_att: f32,
    pub defender_closer: bool,
    pub gk_rush: f32,
    pub roll: f32,
}

/// Выход: строго раньше нападающего на запас, без более близкого защитника и по Bernoulli
/// на `gk_rush`.
pub fn should_rush(i: RushInput, cfg: &KeeperRush) -> bool {
    if i.defender_closer || i.t_gk + cfg.time_margin_s >= i.t_att {
        return false;
    }
    let p = (cfg.p_base + cfg.p_gain * i.gk_rush.clamp(0.0, 1.0)).min(cfg.p_max);
    i.roll < p
}

/// Выигранный один-на-один: бросок-подкат, вероятность от `gk_rush`.
pub fn one_on_one_win(gk_rush: f32, roll: f32, cfg: &KeeperRush) -> bool {
    let p = (cfg.duel_base + cfg.duel_gain * gk_rush.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    roll < p
}

/// Дополнительная сигма удара при сближении, рад.
pub fn closing_sigma(closing_speed: f32, cfg: &KeeperRush) -> f32 {
    let k = (closing_speed / cfg.closing_ref_ms.max(1e-3)).clamp(0.0, 2.0);
    (cfg.sigma_gain_deg * k).to_radians()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::KeeperConfig;

    fn cfg() -> KeeperRush {
        KeeperConfig::from_json(include_str!("../../../../config/keeper.json"))
            .unwrap()
            .rush
    }

    fn inp(dt: f32, closer: bool, roll: f32) -> RushInput {
        RushInput {
            t_gk: 1.0,
            t_att: 1.0 + dt,
            defender_closer: closer,
            gk_rush: 0.7,
            roll,
        }
    }

    #[test]
    fn decision_is_monotone_in_time_advantage() {
        let c = cfg();
        let mut prev = false;
        for dt in [0.05, 0.15, 0.3, 0.6, 1.0] {
            let yes = should_rush(inp(dt, false, 0.0), &c);
            assert!(yes || !prev, "выход пропал при росте преимущества");
            prev = yes;
        }
        assert!(prev, "при явном преимуществе выход должен быть");
    }

    #[test]
    fn closer_defender_blocks_rush() {
        let c = cfg();
        assert!(!should_rush(inp(1.0, true, 0.0), &c));
    }

    #[test]
    fn better_rush_skill_wins_more() {
        let c = cfg();
        let wins = |skill: f32| {
            (0..1000)
                .filter(|i| one_on_one_win(skill, (*i as f32 + 0.5) / 1000.0, &c))
                .count()
        };
        assert!(wins(0.9) > wins(0.2));
    }
}
